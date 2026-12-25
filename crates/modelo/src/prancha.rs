//! Prancha (etapa 6A do CAD 2D): a folha de papel do projeto, com formato, margens da NBR
//! 10068, carimbo e as janelas que mostram as vistas.
//!
//! # O que a prancha guarda
//!
//! A [`Prancha`] guarda só o que é dela: nome, número, formato, margens, carimbo e a referência
//! à tabela de penas (o campo; as penas em si vêm na etapa 6B). **Nunca guarda linhas copiadas
//! das vistas.** O conteúdo do papel (as janelas de vista, textos e linhas de papel) é a
//! [`Folha`](crate::Folha) do [`Desenho2D`](crate::Desenho2D) de dono
//! [`DonoDesenho::Prancha`](crate::DonoDesenho::Prancha), no máximo um por prancha: assim o
//! registro de desfazer da prancha usa a diferença de desenho já existente (mexer numa janela
//! custa o que a janela pesa, não a prancha inteira) e o DXF da prancha (6D) sai do mesmo
//! documento. Cada [`Janela`](crate::Janela) aponta para uma [`DefinicaoDeVista`] pelo campo
//! `vista`.
//!
//! # Coordenadas do papel
//!
//! Em mm, origem no canto inferior esquerdo da folha, Y para cima (como o espaço do papel do
//! DXF). A área útil é a folha menos as margens ([`Prancha::area_util`]).
//!
//! # Carimbo
//!
//! O [`Carimbo`] é um bloco com atributos: cada atributo tem uma etiqueta (`PROJETO`,
//! `ESCALA`...). Os valores dos **campos automáticos** ([`CampoAutomatico`]) saem do projeto
//! ([`valores_automaticos`]) e nunca são gravados; os demais o usuário preenche
//! ([`Carimbo::campos`]). O desenho gráfico do bloco é da parte 2 do 6A; aqui ficam a lista de
//! campos do carimbo padrão Axiordos ([`CAMPOS_DO_CARIMBO_PADRAO`]) e os valores.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::apresentacao::Desenho2D;
use crate::desenho2d::{Documento2D, Folha, Forma2D};
use crate::id::Id;
use crate::projeto::VistaProjeto;
use crate::vista::{DefinicaoDeVista, EscalaDaVista};

// ---------------------------------------------------------------------------------------
// Formato do papel
// ---------------------------------------------------------------------------------------

/// Menor lado de uma folha personalizada, em mm.
pub const PAPEL_LADO_MINIMO: f64 = 50.0;
/// Maior lado de uma folha personalizada, em mm (5 m: passa de qualquer plotter de rolo comum e
/// de A0 por mais de quatro vezes). Folha maior é recusada ao criar e ao abrir o arquivo:
/// uma folha de milhões de mm faria a exibição gerar uma área gigante.
pub const PAPEL_LADO_MAXIMO: f64 = 5_000.0;
/// Menor área útil, em cada eixo, que as margens deixam, em mm.
pub const AREA_UTIL_MINIMA: f64 = 10.0;
/// Margem esquerda da NBR 10068 (espaço de furar e encadernar), em mm, em todo formato.
pub const MARGEM_ESQUERDA_NBR_10068: f64 = 25.0;

/// A série A do papel (ISO 216, o que a NBR 10068 usa).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SerieDePapel {
    A0,
    A1,
    A2,
    A3,
    A4,
}

impl SerieDePapel {
    pub const TODAS: [SerieDePapel; 5] = [
        SerieDePapel::A0,
        SerieDePapel::A1,
        SerieDePapel::A2,
        SerieDePapel::A3,
        SerieDePapel::A4,
    ];

    /// Largura e altura em **retrato**, em mm (A4 = 210 x 297).
    pub const fn retrato(self) -> (f64, f64) {
        match self {
            SerieDePapel::A0 => (841.0, 1189.0),
            SerieDePapel::A1 => (594.0, 841.0),
            SerieDePapel::A2 => (420.0, 594.0),
            SerieDePapel::A3 => (297.0, 420.0),
            SerieDePapel::A4 => (210.0, 297.0),
        }
    }

    /// Margem direita, superior e inferior da NBR 10068, em mm: 10 em A0 e A1, 7 em A2, A3 e A4.
    pub const fn margem_nbr_10068(self) -> f64 {
        match self {
            SerieDePapel::A0 | SerieDePapel::A1 => 10.0,
            SerieDePapel::A2 | SerieDePapel::A3 | SerieDePapel::A4 => 7.0,
        }
    }

    pub const fn nome(self) -> &'static str {
        match self {
            SerieDePapel::A0 => "A0",
            SerieDePapel::A1 => "A1",
            SerieDePapel::A2 => "A2",
            SerieDePapel::A3 => "A3",
            SerieDePapel::A4 => "A4",
        }
    }
}

/// Orientação da folha.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Orientacao {
    Paisagem,
    Retrato,
}

/// O formato do papel: A0 a A4 em retrato ou paisagem, ou personalizado (com limites).
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "tipo", rename_all = "snake_case")]
pub enum FormatoDaPrancha {
    Normalizado {
        serie: SerieDePapel,
        orientacao: Orientacao,
    },
    /// Largura e altura em mm, cada uma entre [`PAPEL_LADO_MINIMO`] e [`PAPEL_LADO_MAXIMO`].
    Personalizado { largura: f64, altura: f64 },
}

impl FormatoDaPrancha {
    /// A3 em paisagem, o formato padrão de prancha.
    pub const A3_PAISAGEM: FormatoDaPrancha = FormatoDaPrancha::Normalizado {
        serie: SerieDePapel::A3,
        orientacao: Orientacao::Paisagem,
    };

    /// Largura e altura da folha, em mm (na orientação do formato).
    pub fn dimensoes(&self) -> (f64, f64) {
        match *self {
            FormatoDaPrancha::Normalizado { serie, orientacao } => {
                let (l, a) = serie.retrato();
                match orientacao {
                    Orientacao::Retrato => (l, a),
                    Orientacao::Paisagem => (a, l),
                }
            }
            FormatoDaPrancha::Personalizado { largura, altura } => (largura, altura),
        }
    }

    /// O texto do formato: `A3 paisagem`, `A4 retrato`, `297 x 600 mm`.
    pub fn rotulo(&self) -> String {
        match *self {
            FormatoDaPrancha::Normalizado { serie, orientacao } => format!(
                "{} {}",
                serie.nome(),
                match orientacao {
                    Orientacao::Paisagem => "paisagem",
                    Orientacao::Retrato => "retrato",
                }
            ),
            FormatoDaPrancha::Personalizado { largura, altura } => {
                format!("{largura} x {altura} mm")
            }
        }
    }
}

/// Margens da folha, em mm.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct MargensDaPrancha {
    pub esquerda: f64,
    pub direita: f64,
    pub superior: f64,
    pub inferior: f64,
}

impl MargensDaPrancha {
    /// As margens da NBR 10068 para o formato: 25 mm à esquerda e 10 mm (A0, A1) ou 7 mm (A2 a
    /// A4) nos outros lados. Folha personalizada usa 25 mm e 10 mm.
    pub fn nbr_10068(formato: &FormatoDaPrancha) -> Self {
        let outras = match formato {
            FormatoDaPrancha::Normalizado { serie, .. } => serie.margem_nbr_10068(),
            FormatoDaPrancha::Personalizado { .. } => 10.0,
        };
        MargensDaPrancha {
            esquerda: MARGEM_ESQUERDA_NBR_10068,
            direita: outras,
            superior: outras,
            inferior: outras,
        }
    }
}

// ---------------------------------------------------------------------------------------
// Carimbo
// ---------------------------------------------------------------------------------------

/// Um campo do carimbo cujo valor sai do projeto (nunca é gravado).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum CampoAutomatico {
    /// O nome do projeto (`Meta::nome`).
    Projeto,
    /// O cliente (`Meta::cliente`; vazio se não há).
    Cliente,
    /// O endereço da obra (`Meta::endereco`; vazio se não há).
    Endereco,
    /// O responsável técnico (`Meta::responsavel`; vazio se não há).
    Responsavel,
    /// A data de emissão: a do carimbo da prancha, ou a de hoje, que quem chama informa (o
    /// modelo não tem relógio).
    Data,
    /// A escala das vistas mostradas pela prancha: `1:50` se todas têm a mesma, `Indicadas` se
    /// há mais de uma, vazio se a prancha não mostra vista.
    EscalaDasVistas,
    /// `n de N`: a posição da prancha entre as pranchas do mesmo grupo, ordenadas por número, e o
    /// total do grupo. Nas pranchas do caderno dos móveis, `M-01 de N`.
    Folha,
    /// A revisão (`Carimbo::revisao`).
    Revisao,
    /// O título: o nome da prancha.
    Titulo,
}

impl CampoAutomatico {
    pub const TODOS: [CampoAutomatico; 9] = [
        CampoAutomatico::Projeto,
        CampoAutomatico::Cliente,
        CampoAutomatico::Endereco,
        CampoAutomatico::Responsavel,
        CampoAutomatico::Data,
        CampoAutomatico::EscalaDasVistas,
        CampoAutomatico::Folha,
        CampoAutomatico::Revisao,
        CampoAutomatico::Titulo,
    ];

    /// A etiqueta do atributo no bloco do carimbo (maiúsculas, sem acento).
    pub const fn etiqueta(self) -> &'static str {
        match self {
            CampoAutomatico::Projeto => "PROJETO",
            CampoAutomatico::Cliente => "CLIENTE",
            CampoAutomatico::Endereco => "ENDERECO",
            CampoAutomatico::Responsavel => "RESPONSAVEL",
            CampoAutomatico::Data => "DATA",
            CampoAutomatico::EscalaDasVistas => "ESCALA",
            CampoAutomatico::Folha => "FOLHA",
            CampoAutomatico::Revisao => "REVISAO",
            CampoAutomatico::Titulo => "TITULO",
        }
    }

    /// O texto que o carimbo mostra como legenda do campo.
    pub const fn rotulo(self) -> &'static str {
        match self {
            CampoAutomatico::Projeto => "Projeto",
            CampoAutomatico::Cliente => "Cliente",
            CampoAutomatico::Endereco => "Endereço",
            CampoAutomatico::Responsavel => "Responsável",
            CampoAutomatico::Data => "Data",
            CampoAutomatico::EscalaDasVistas => "Escala",
            CampoAutomatico::Folha => "Folha",
            CampoAutomatico::Revisao => "Revisão",
            CampoAutomatico::Titulo => "Título",
        }
    }

    /// O campo automático que tem esta etiqueta, se houver.
    pub fn da_etiqueta(etiqueta: &str) -> Option<CampoAutomatico> {
        Self::TODOS.into_iter().find(|c| c.etiqueta() == etiqueta)
    }
}

/// De onde vem o valor de um campo do carimbo.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OrigemDoCampo {
    /// Vem do projeto ([`valores_automaticos`]).
    Automatico(CampoAutomatico),
    /// O usuário preenche ([`Carimbo::campos`]).
    Livre,
}

/// Um atributo do bloco do carimbo.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CampoDoCarimbo {
    /// A etiqueta do atributo (`PROJETO`).
    pub etiqueta: &'static str,
    /// A legenda mostrada no carimbo.
    pub rotulo: &'static str,
    pub origem: OrigemDoCampo,
}

const fn automatico(c: CampoAutomatico) -> CampoDoCarimbo {
    CampoDoCarimbo {
        etiqueta: c.etiqueta(),
        rotulo: c.rotulo(),
        origem: OrigemDoCampo::Automatico(c),
    }
}

const fn livre(etiqueta: &'static str, rotulo: &'static str) -> CampoDoCarimbo {
    CampoDoCarimbo {
        etiqueta,
        rotulo,
        origem: OrigemDoCampo::Livre,
    }
}

/// Os atributos do carimbo padrão Axiordos, na ordem em que o bloco os desenha: os nove campos
/// automáticos e três que o usuário preenche (desenhista, fase e observações).
pub const CAMPOS_DO_CARIMBO_PADRAO: [CampoDoCarimbo; 12] = [
    automatico(CampoAutomatico::Projeto),
    automatico(CampoAutomatico::Titulo),
    automatico(CampoAutomatico::Cliente),
    automatico(CampoAutomatico::Endereco),
    automatico(CampoAutomatico::Responsavel),
    automatico(CampoAutomatico::Data),
    automatico(CampoAutomatico::EscalaDasVistas),
    automatico(CampoAutomatico::Folha),
    automatico(CampoAutomatico::Revisao),
    livre("DESENHISTA", "Desenhista"),
    livre("FASE", "Fase"),
    livre("OBSERVACOES", "Observações"),
];

/// Qual bloco desenha o carimbo.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "tipo", rename_all = "snake_case")]
pub enum ModeloDoCarimbo {
    /// O carimbo padrão Axiordos ([`CAMPOS_DO_CARIMBO_PADRAO`]), pronto.
    #[default]
    AxiordosPadrao,
    /// Um bloco com atributos, pelo nome, na tabela de blocos do desenho da prancha (a empresa
    /// troca o padrão pelo dela; o carregamento do bloco da empresa é do 6D).
    Bloco { nome: String },
}

/// O carimbo de uma prancha: o modelo, a revisão, a data de emissão e os campos que o usuário
/// preenche. Os valores automáticos não ficam aqui: saem do projeto na hora
/// ([`valores_automaticos`]).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Carimbo {
    #[serde(default)]
    pub modelo: ModeloDoCarimbo,
    /// A revisão (`R00`, `R01`...). Texto livre de 1 a [`MAX_CARACTERES_DA_REVISAO`] caracteres.
    pub revisao: String,
    /// A data de emissão, `AAAA-MM-DD`. `None`: vale a data de hoje na hora de mostrar.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub data: Option<String>,
    /// Os campos que o usuário preenche, por etiqueta (`DESENHISTA`). Uma etiqueta de campo
    /// automático não entra aqui.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub campos: BTreeMap<String, String>,
}

/// Teto da revisão.
pub const MAX_CARACTERES_DA_REVISAO: usize = 16;
/// Quantos campos livres um carimbo aceita.
pub const MAX_CAMPOS_LIVRES: usize = 64;
/// Teto de caracteres do valor de um campo livre.
pub const MAX_CARACTERES_DO_CAMPO: usize = 2_000;
/// A chave do carimbo que marca a prancha como do caderno dos móveis (D8). Está aqui porque o
/// `valores_automaticos` conta as pranchas de cada grupo (dos móveis, ou as outras) pela presença
/// dela; o caderno da cad2d a usa com o mesmo nome. Qualquer valor vale.
pub const CAMPO_ORIGEM_CADERNO_MOVEIS: &str = "ORIGEM_CADERNO_MOVEIS";

impl Default for Carimbo {
    fn default() -> Self {
        Carimbo {
            modelo: ModeloDoCarimbo::default(),
            revisao: "R00".to_owned(),
            data: None,
            campos: BTreeMap::new(),
        }
    }
}

/// Se `texto` é uma data `AAAA-MM-DD` de verdade (ano de 1900 a 2999, calendário gregoriano).
pub fn data_valida(texto: &str) -> bool {
    let partes: Vec<&str> = texto.split('-').collect();
    let [a, m, d] = partes[..] else {
        return false;
    };
    let numero = |t: &str, tamanho: usize| {
        (t.len() == tamanho && t.bytes().all(|b| b.is_ascii_digit()))
            .then(|| t.parse::<u32>().ok())
            .flatten()
    };
    let (Some(ano), Some(mes), Some(dia)) = (numero(a, 4), numero(m, 2), numero(d, 2)) else {
        return false;
    };
    if !(1900..=2999).contains(&ano) || !(1..=12).contains(&mes) {
        return false;
    }
    let bissexto = ano % 4 == 0 && (ano % 100 != 0 || ano % 400 == 0);
    let dias = match mes {
        2 if bissexto => 29,
        2 => 28,
        4 | 6 | 9 | 11 => 30,
        _ => 31,
    };
    (1..=dias).contains(&dia)
}

// ---------------------------------------------------------------------------------------
// Prancha
// ---------------------------------------------------------------------------------------

/// Quantas pranchas um projeto aceita. Passando disso a validação recusa (arquivo hostil). Teto de
/// 5.000 porque cada prancha grava uma entrada `desenhos/<id>.json` e o leitor do `.axarq` aceita
/// 10.000 entradas (`arquivo::Limites::max_entradas`): com 5.000 pranchas sobra metade para as vistas
/// anotadas e os recursos. O caderno da marcenaria pode ter uma ficha por peça (D8, formato 26). O
/// teto faz parte do formato 26: subir depois do lançamento faria o programa anterior recusar o
/// arquivo que este grava.
pub const MAX_PRANCHAS: usize = 5_000;

/// Prancha do projeto. Mora na tabela `pranchas`.
///
/// Regras de validação: nome não vazio (até
/// [`MAX_CARACTERES_DO_NOME`](crate::MAX_CARACTERES_DO_NOME)); número maior que zero e único
/// entre as pranchas; formato com lados entre [`PAPEL_LADO_MINIMO`] e [`PAPEL_LADO_MAXIMO`];
/// margens finitas, não negativas e que deixam pelo menos [`AREA_UTIL_MINIMA`] de área útil em
/// cada eixo; carimbo válido (ver [`Carimbo`]).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Prancha {
    pub nome: String,
    /// O número da prancha: maior que zero e único no projeto. Ordena as pranchas e dá o `n` do
    /// campo "folha n de N" do carimbo.
    pub numero: u32,
    pub formato: FormatoDaPrancha,
    pub margens: MargensDaPrancha,
    pub carimbo: Carimbo,
    /// O nome da tabela de penas da prancha (campo reservado para a etapa 6B, que define o que
    /// é a tabela). `None`: a tabela padrão do projeto. Só o campo existe no 6A.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tabela_de_penas: Option<String>,
}

impl Prancha {
    /// Prancha nova com as margens da NBR 10068 para o formato e o carimbo padrão Axiordos.
    pub fn nova(nome: impl Into<String>, numero: u32, formato: FormatoDaPrancha) -> Self {
        Prancha {
            nome: nome.into(),
            numero,
            formato,
            margens: MargensDaPrancha::nbr_10068(&formato),
            carimbo: Carimbo::default(),
            tabela_de_penas: None,
        }
    }

    /// A área útil, dentro das margens: `[x mínimo, y mínimo, x máximo, y máximo]` em mm do
    /// papel.
    pub fn area_util(&self) -> [f64; 4] {
        let (l, a) = self.formato.dimensoes();
        [
            self.margens.esquerda,
            self.margens.inferior,
            l - self.margens.direita,
            a - self.margens.superior,
        ]
    }

    /// O desenho da prancha (a folha com as janelas) que o projeto novo cria: um documento com
    /// uma folha de nome igual ao da prancha, que é a aberta.
    pub fn documento_inicial(&self) -> Documento2D {
        let mut documento = Documento2D::novo();
        let mut folha = Folha::nova(self.nome.clone());
        folha.ordem = 0;
        documento.folhas.push(folha);
        documento.folha_ativa = Some(0);
        documento
    }
}

// ---------------------------------------------------------------------------------------
// Valores automáticos do carimbo
// ---------------------------------------------------------------------------------------

/// As vistas que a prancha mostra, pela primeira vez em que cada uma aparece nas janelas
/// (com a escala delas). Conta o que a montagem da prancha desenha: só a **folha aberta** do
/// desenho (a `folha_ativa`, ou a primeira), e nela só as janelas **ligadas** que não são a
/// janela 1 (a da própria folha). Janela sem vista, desligada, de outra folha, ou com vista que
/// não existe, não conta.
pub fn vistas_da_prancha(
    projeto: VistaProjeto<'_>,
    prancha: Id<Prancha>,
) -> Vec<(Id<DefinicaoDeVista>, EscalaDaVista)> {
    match projeto.desenho_da_prancha(prancha) {
        Some((_, desenho)) => vistas_do_desenho(projeto, desenho),
        None => Vec::new(),
    }
}

/// As vistas que o desenho de uma prancha mostra (a mesma conta de [`vistas_da_prancha`], para
/// quem já tem o desenho em mãos: as listas do editor leem todos de uma vez).
pub fn vistas_do_desenho(
    projeto: VistaProjeto<'_>,
    desenho: &Desenho2D,
) -> Vec<(Id<DefinicaoDeVista>, EscalaDaVista)> {
    let mut vistas: Vec<(Id<DefinicaoDeVista>, EscalaDaVista)> = Vec::new();
    let documento = &desenho.documento;
    let Some(folha) = documento
        .folha_ativa
        .and_then(|i| documento.folhas.get(i))
        .or_else(|| documento.folhas.first())
    else {
        return vistas;
    };
    for entidade in &folha.entidades {
        let Forma2D::Janela(janela) = &entidade.forma else {
            continue;
        };
        if janela.numero == 1 || janela.estado == 0 {
            continue;
        }
        let Some(id) = janela.vista else { continue };
        let Some(vista) = projeto.obter(id) else {
            continue;
        };
        if !vistas.iter().any(|(v, _)| *v == id) {
            vistas.push((id, vista.escala));
        }
    }
    vistas
}

/// Os valores dos campos automáticos do carimbo da prancha, na ordem de
/// [`CampoAutomatico::TODOS`]. `hoje` é a data de hoje (`AAAA-MM-DD`), usada quando o carimbo
/// não tem data de emissão: o modelo não tem relógio, quem chama o informa. `None` se a prancha
/// não existe.
pub fn valores_automaticos(
    projeto: VistaProjeto<'_>,
    prancha: Id<Prancha>,
    hoje: &str,
) -> Option<Vec<(CampoAutomatico, String)>> {
    let p = projeto.obter(prancha)?;
    let meta = projeto.meta();
    // O `n` e o total contam só as pranchas do mesmo grupo: as dos móveis, ou as outras (D8).
    let dos_moveis = p.carimbo.campos.contains_key(CAMPO_ORIGEM_CADERNO_MOVEIS);
    let numeros: Vec<u32> = projeto
        .pranchas()
        .iter()
        .filter(|(_, q)| q.carimbo.campos.contains_key(CAMPO_ORIGEM_CADERNO_MOVEIS) == dos_moveis)
        .map(|(_, q)| q.numero)
        .collect();
    let n = 1 + numeros.iter().filter(|&&x| x < p.numero).count();
    let total = numeros.len();
    // "M-01 de 12" para as dos móveis; "1 de 4" para as outras.
    let folha = if dos_moveis {
        format!("M-{n:02} de {total}")
    } else {
        format!("{n} de {total}")
    };

    // A escala do carimbo é a das vistas de desenho: o quadro de peças ou de ferragens (1:1, sem
    // desenho de escala) não entra, e uma folha só com quadros fica sem escala, como o índice.
    let mut escalas: Vec<u32> = vistas_da_prancha(projeto, prancha)
        .into_iter()
        .filter(|(id, _)| {
            projeto
                .obter(*id)
                .is_some_and(|d| !d.tipo.e_quadro_de_marcenaria())
        })
        .map(|(_, e)| e.denominador())
        .collect();
    escalas.sort_unstable();
    escalas.dedup();
    let escala = match escalas[..] {
        [] => String::new(),
        [uma] => EscalaDaVista::nova(uma)
            .map(|e| e.rotulo())
            .unwrap_or_default(),
        _ => "Indicadas".to_owned(),
    };

    Some(
        CampoAutomatico::TODOS
            .into_iter()
            .map(|campo| {
                let valor = match campo {
                    CampoAutomatico::Projeto => meta.nome.clone(),
                    CampoAutomatico::Cliente => meta.cliente.clone().unwrap_or_default(),
                    CampoAutomatico::Endereco => meta.endereco.clone().unwrap_or_default(),
                    CampoAutomatico::Responsavel => meta.responsavel.clone().unwrap_or_default(),
                    CampoAutomatico::Data => {
                        p.carimbo.data.clone().unwrap_or_else(|| hoje.to_owned())
                    }
                    CampoAutomatico::EscalaDasVistas => escala.clone(),
                    CampoAutomatico::Folha => folha.clone(),
                    CampoAutomatico::Revisao => p.carimbo.revisao.clone(),
                    CampoAutomatico::Titulo => p.nome.clone(),
                };
                (campo, valor)
            })
            .collect(),
    )
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn dimensoes_dos_formatos_da_serie_a() {
        for (serie, l, a) in [
            (SerieDePapel::A0, 841.0, 1189.0),
            (SerieDePapel::A1, 594.0, 841.0),
            (SerieDePapel::A2, 420.0, 594.0),
            (SerieDePapel::A3, 297.0, 420.0),
            (SerieDePapel::A4, 210.0, 297.0),
        ] {
            let r = FormatoDaPrancha::Normalizado {
                serie,
                orientacao: Orientacao::Retrato,
            };
            let p = FormatoDaPrancha::Normalizado {
                serie,
                orientacao: Orientacao::Paisagem,
            };
            assert_eq!(r.dimensoes(), (l, a));
            assert_eq!(p.dimensoes(), (a, l));
        }
        assert_eq!(FormatoDaPrancha::A3_PAISAGEM.rotulo(), "A3 paisagem");
    }

    #[test]
    fn margens_da_nbr_10068() {
        let a0 = MargensDaPrancha::nbr_10068(&FormatoDaPrancha::Normalizado {
            serie: SerieDePapel::A0,
            orientacao: Orientacao::Paisagem,
        });
        assert_eq!(
            (a0.esquerda, a0.direita, a0.superior, a0.inferior),
            (25.0, 10.0, 10.0, 10.0)
        );
        let a4 = MargensDaPrancha::nbr_10068(&FormatoDaPrancha::Normalizado {
            serie: SerieDePapel::A4,
            orientacao: Orientacao::Retrato,
        });
        assert_eq!(
            (a4.esquerda, a4.direita, a4.superior, a4.inferior),
            (25.0, 7.0, 7.0, 7.0)
        );
    }

    #[test]
    fn area_util_desconta_as_margens() {
        let p = Prancha::nova("Planta", 1, FormatoDaPrancha::A3_PAISAGEM);
        assert_eq!(p.area_util(), [25.0, 7.0, 413.0, 290.0]);
    }

    #[test]
    fn datas_validas_e_invalidas() {
        for boa in ["2026-12-07", "2024-02-29", "1900-01-01", "2999-12-31"] {
            assert!(data_valida(boa), "{boa}");
        }
        for ruim in [
            "",
            "2026-13-01",
            "2026-00-10",
            "2026-02-29",
            "1900-02-29",
            "2026-1-1",
            "26-12-07",
            "2026/12/07",
            "2026-12-32",
            "0999-01-01",
            "3000-01-01",
            "2026-12-07 ",
            "+026-12-07",
            "2026-12-07-1",
        ] {
            assert!(!data_valida(ruim), "{ruim:?}");
        }
    }

    #[test]
    fn campos_do_carimbo_padrao_tem_etiquetas_unicas_e_todos_os_automaticos() {
        let mut etiquetas: Vec<&str> = CAMPOS_DO_CARIMBO_PADRAO
            .iter()
            .map(|c| c.etiqueta)
            .collect();
        etiquetas.sort_unstable();
        etiquetas.dedup();
        assert_eq!(etiquetas.len(), CAMPOS_DO_CARIMBO_PADRAO.len());
        for c in CampoAutomatico::TODOS {
            assert!(
                CAMPOS_DO_CARIMBO_PADRAO
                    .iter()
                    .any(|x| x.origem == OrigemDoCampo::Automatico(c))
            );
            assert_eq!(CampoAutomatico::da_etiqueta(c.etiqueta()), Some(c));
        }
    }
}
