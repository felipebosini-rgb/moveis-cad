//! Tipos públicos da conversão: opções, avisos, motivos de referência, relatório e o resultado.
//! Nenhum tipo da `ifc-lite` aparece aqui: a API só fala a linguagem do programa.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::fmt;
use std::sync::Arc;
use std::time::Duration;

use modelo::{
    Abertura, Ambiente, Comodo, Forro, Id, IdQualquer, Laje, Material, MotivoAConferir, Nivel,
    ObjetoMalha, Parede, Pilar, Piso, Transformacao, Uuid, Viga,
};

use super::geom::TOLERANCIA_MM;
use super::reimportacao::Comparacao;
use crate::opcoes::{Opcoes, PROFUNDIDADE_MAXIMA_REFERENCIAS};

/// Pontos de uma polilinha de contorno (cômodo, cobertura, perfil): o teto do modelo.
pub const PONTOS_MAXIMOS_POLILINHA: usize = modelo::MAX_PONTOS_CONTORNO;
/// Aberturas por parede até as quais a parede pode ser nativa: 256, o mesmo teto por hospedeiro
/// da geometria (`Opcoes::aberturas_maximas_por_hospedeiro`).
pub const ABERTURAS_MAXIMAS_POR_PAREDE: usize = 256;
/// Pé-direito dado ao último pavimento quando o arquivo não diz qual é: 2.800 mm (aviso IR003). Com
/// `OpcoesDoRevit::pe_direito_na_faixa`, também o do pavimento em que a distância até o próximo não serve.
pub const PE_DIREITO_DO_ULTIMO_NIVEL_MM: f64 = 2800.0;
/// Com `OpcoesDoRevit::pe_direito_na_faixa`, a menor distância entre pavimentos aceita como pé-direito, em mm.
pub const PE_DIREITO_MINIMO_DO_REVIT_MM: f64 = 2000.0;
/// E a maior, também aceita.
pub const PE_DIREITO_MAXIMO_DO_REVIT_MM: f64 = 6000.0;
/// Tempo máximo padrão da conversão, o mesmo da leitura.
pub const TEMPO_MAXIMO_CONVERSAO: Duration = crate::opcoes::TEMPO_MAXIMO;

/// Regras que só valem para o IFC tirado de um arquivo do Revit (`.rvt`) pelo `leitor_rvt`, que a
/// biblioteca `rvt` escreve de um jeito próprio. Todas vêm **desligadas**: assim a importação de um
/// IFC comum é a de sempre (`tests/conversao_congelada.rs`). Quem abre o `.rvt` liga com
/// [`OpcoesDoRevit::ligadas`].
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct OpcoesDoRevit {
    /// Acha o eixo da parede pelo lado que é a espessura, em vez de supor que o X do placement é o
    /// comprimento. A `rvt` grava parte das paredes com a espessura no X. O lado vem de
    /// `IfcMaterialLayerSetUsage.LayerSetDirection`; sem ele, o lado maior é o comprimento, com o
    /// aviso `IR029` (regra em `docs/leitor-ifc-conversao.md`, "Opções do Revit").
    pub eixo_pela_espessura: bool,
    /// Aceita como parede nativa o contorno de faces paralelas com degrau só nas pontas: no Revit cada
    /// camada termina num ponto diferente do canto. A parede entra reta até o ponto mais distante da
    /// ponta, com o aviso `IR030` e uma [`ParedeSimplificada`] (regra em
    /// `docs/leitor-ifc-conversao.md`, "Opções do Revit"). O corte oblíquo simples continua com a regra
    /// de `OpcoesConversao::aceitar_pontas_em_angulo`.
    pub aceitar_pontas_em_degrau: bool,
    /// Lê o furo de porta, janela ou vão que vem como malha, também com o fundo inclinado para fora: o
    /// peitoril vale pela altura do trecho plano, com o aviso `IR031` e um [`PeitorilSimplificado`]. E
    /// ignora, com o aviso `IR032`, o vão sem porta nem janela que só encosta na parede e não a corta.
    /// Na porta, a marca do giro da folha no pé do vão (até 1 mm de altura, que passa das laterais) não barra
    /// a leitura: o vão entra editável, com o aviso `IR035` e uma [`MarcaDoGiro`] (regra em
    /// `docs/leitor-ifc-conversao.md`, "Opções do Revit").
    pub aceitar_furos_do_revit: bool,
    /// Marca o que entra: "Veio do Revit" em todo objeto que a aplicação cria, e "A CONFERIR: <motivo>" no
    /// que tem suspeita, que são as pontas e os peitoris simplificados de risco e as
    /// `OpcoesConversao::suspeitas_do_revit` (regra em `docs/leitor-ifc-conversao.md`, "Opções do Revit").
    pub marcar: bool,
    /// O pé-direito é a distância até o próximo pavimento só de 2 a 6 m. No Revit há nível que não é piso
    /// (fundação, topo de laje, respaldo), e a distância até ele não é pé-direito. Fora da faixa, e no último
    /// pavimento, entram 2.800 mm com a marca "A DEFINIR: pé-direito" (`IR036` e `IR003`).
    pub pe_direito_na_faixa: bool,
    /// Arquivo sem pavimento ganha um só, na base mais baixa das paredes, com o aviso `IR037`. Sem ele, nada do
    /// arquivo vira nativo.
    pub criar_pavimento_que_falta: bool,
}

impl OpcoesDoRevit {
    /// Todas as regras do Revit ligadas.
    pub fn ligadas() -> Self {
        Self {
            eixo_pela_espessura: true,
            aceitar_pontas_em_degrau: true,
            aceitar_furos_do_revit: true,
            marcar: true,
            pe_direito_na_faixa: true,
            criar_pavimento_que_falta: true,
        }
    }
}

/// Um elemento que a leitura do `.rvt` diz que precisa de conferência. O `leitor_ifc` não conhece o
/// `leitor_rvt`: quem chama os dois traduz o relatório de um para esta lista (tabela em
/// `docs/leitor-ifc-conversao.md`, "Opções do Revit"):
///
/// | `leitor_rvt::Relatorio` | `motivo` | `diferenca_mm` |
/// |---|---|---|
/// | `aproximados` | `FormaEmCaixa` | `None` |
/// | `paredes_a_conferir`, `AlturaOuEspessura` | `AlturaOuEspessura` | a do relatório |
/// | `paredes_a_conferir`, `Comprimento` | `Comprimento` | a do relatório |
/// | `paredes_a_conferir`, `SemMalha` | `SemDesenhoSalvo` | `None` |
/// | `paredes_a_conferir`, `JaEmMalha` | não entra: já é o desenho do Revit, em referência (o comprimento não é garantido) | |
/// | `paredes_com_malha_divergente` | `AlturaOuEspessura` | `None` |
///
/// Repetir o par (GlobalId, motivo) não faz mal: vira uma marca só, com a maior diferença.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SuspeitaDoRevit {
    /// GlobalId do elemento no IFC. O do vão marca a porta ou a janela dele. Vazio, ou de um elemento que não entrou, só conta no aviso `IR034`.
    pub global_id: String,
    /// O que conferir: é a etiqueta que o objeto ganha.
    pub motivo: MotivoAConferir,
    /// Tamanho da diferença, em mm, para o aviso `IR033`. Não vai para o nome da etiqueta.
    pub diferenca_mm: Option<u32>,
}

/// Um objeto da conversão que a aplicação marca "A CONFERIR".
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct ObjetoAConferir {
    /// O objeto, com o Id que ele tem na conversão.
    pub objeto: IdQualquer,
    /// O motivo. Um objeto com dois motivos aparece duas vezes.
    pub motivo: MotivoAConferir,
}

/// Opções da conversão. O padrão traz os limites do produto.
///
/// Os limites de entidades e de tamanho já foram conferidos pela leitura (`ler_arquivo`); a
/// conversão só mede o que é dela (placements, polilinhas, aberturas por parede).
#[derive(Debug, Clone, PartialEq)]
pub struct OpcoesConversao {
    /// Tempo máximo da conversão, depois que o texto está na memória. Passado disso, a
    /// conversão para no próximo elemento e devolve `Erro::TempoEsgotado`.
    pub tempo_maximo: Duration,
    /// Quantas leituras e conversões podem estar ativas ao mesmo tempo (a mesma vaga da leitura).
    pub leituras_simultaneas_maximas: usize,
    /// Níveis de referência encadeada de placements (`IfcLocalPlacement` dentro de outro).
    /// Passado disso, o elemento vai para referência com motivo `PlacementProfundo`.
    pub profundidade_maxima_placement: u32,
    /// Pontos de uma polilinha de perfil ou de contorno. Passado disso, o elemento vai para
    /// referência.
    pub pontos_maximos_polilinha: usize,
    /// Aberturas de uma parede. Passado disso, a parede inteira vai para referência (aviso
    /// IR014), porque as aberturas não cabem no conjunto nativo sem conferência.
    pub aberturas_maximas_por_parede: usize,
    /// Aceita como parede nativa o perfil de quatro pontos com duas faces horizontais (paralelas
    /// ao X do placement) e pontas em ângulo: trapézio ou paralelogramo, como o ArchiCAD grava as
    /// paredes em meia-esquadria. O eixo vai do ponto médio de uma ponta ao da outra, na linha do
    /// meio. Desligado, esses perfis vão para referência (`PerfilNaoRetangular`). Padrão: ligado
    /// (decisão em `docs/leitor-ifc-conversao.md`).
    pub aceitar_pontas_em_angulo: bool,
    /// Regras só do arquivo do Revit. Padrão: desligadas.
    pub revit: OpcoesDoRevit,
    /// O que a leitura do `.rvt` mandou conferir. Só vale com `OpcoesDoRevit::marcar`: sem ela a lista é
    /// ignorada. Padrão: vazia.
    pub suspeitas_do_revit: Vec<SuspeitaDoRevit>,
    /// Limites da geração das malhas de referência (padrão: os da leitura, `Opcoes::default()`).
    /// Teto de memória do modelo (`bytes_maximos_malhas`, 800 MB), de triângulos e de trabalho por
    /// objeto. `gerar_geometria` não vale aqui: a conversão gera malha só para os pendentes.
    pub geometria: Opcoes,
}

impl Default for OpcoesConversao {
    fn default() -> Self {
        Self {
            tempo_maximo: TEMPO_MAXIMO_CONVERSAO,
            leituras_simultaneas_maximas: crate::opcoes::LEITURAS_SIMULTANEAS_MAXIMAS,
            profundidade_maxima_placement: PROFUNDIDADE_MAXIMA_REFERENCIAS,
            pontos_maximos_polilinha: PONTOS_MAXIMOS_POLILINHA,
            aberturas_maximas_por_parede: ABERTURAS_MAXIMAS_POR_PAREDE,
            aceitar_pontas_em_angulo: true,
            revit: OpcoesDoRevit::default(),
            suspeitas_do_revit: Vec::new(),
            geometria: Opcoes::default(),
        }
    }
}

/// Um aviso da conversão: código (`IR001`...), o objeto (GlobalId e nome, quando há) e o texto em
/// português. Avisos nunca bloqueiam: só o arquivo inválido bloqueia (via `Erro`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AvisoIfc {
    /// Código do aviso (tabela em `docs/leitor-ifc-conversao.md`).
    pub codigo: &'static str,
    /// GlobalId do objeto do arquivo, quando o aviso é sobre um objeto.
    pub global_id: Option<String>,
    /// Nome do objeto, quando há.
    pub nome: Option<String>,
    /// Texto em português, para o log e para a tela.
    pub texto: String,
}

/// Por que um elemento não virou objeto nativo. Ele segue para `pendentes_de_referencia`, e no
/// PR 3 vira malha. Nada some calado: cada motivo tem texto.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MotivoReferencia {
    /// A representação de corpo tem mais de um item.
    VariosItensNoCorpo,
    /// O elemento tem representação, mas nenhuma de corpo (`Body`).
    SemRepresentacaoDeCorpo,
    /// O corpo é um resultado booleano (corte, vazio) que o conversor não desfaz.
    ItemBooleano,
    /// O corpo é um item mapeado (`IfcMappedItem`, um tipo reutilizado).
    ItemMapeado,
    /// Item do corpo que não é extrusão (o tipo dele está no motivo).
    GeometriaNaoSuportada(String),
    /// Perfil de tipo que o conversor não lê (o tipo dele está no motivo).
    PerfilNaoSuportado(String),
    /// A direção de extrusão não é vertical no mundo.
    ExtrusaoInclinada,
    /// O plano do perfil não é horizontal no mundo.
    PlanoDoPerfilInclinado,
    /// O perfil não é um retângulo (em L, triângulo, arco...).
    PerfilNaoRetangular,
    /// Só com `OpcoesDoRevit::aceitar_pontas_em_degrau`, como os dois seguintes: o contorno da parede não
    /// tem duas faces paralelas ao comprimento.
    FacesNaoParalelas,
    /// A ponta em degrau é mais comprida que a espessura da parede.
    DegrauMaiorQueAEspessura,
    /// O contorno da parede tem reentrância ou ressalto que não é um degrau da ponta.
    RecorteForaDasPontas,
    /// O retângulo existe, mas gira em relação ao placement do elemento (a parede não tem um eixo
    /// alinhado ao X do placement).
    RetanguloGiradoNoPlacement,
    /// O placement do elemento tem eixo X ou Z fora da horizontal ou da vertical.
    PlacementInclinado,
    /// O elemento não tem placement.
    PlacementAusente,
    /// A cadeia de placements passa de `profundidade_maxima_placement` níveis.
    PlacementProfundo,
    /// A cadeia de placements volta sobre si mesma.
    PlacementCiclico,
    /// A base da parede não está no piso do pavimento (mais de 1 mm).
    BaseForaDoPisoDoNivel,
    /// Comprimento, espessura, altura ou profundidade não positivos.
    DimensaoNula,
    /// A polilinha tem mais pontos que o limite.
    PolilinhaComPontosDemais,
    /// O contorno não é um polígono simples (o texto do motivo diz qual defeito).
    ContornoNaoSimples(String),
    /// Uma coordenada ou medida passa de 1.000 km (`COORDENADA_MAXIMA`, depois do deslocamento;
    /// antes dele, a origem do placement passa do limite de sanidade de 1e12 mm).
    CoordenadaForaDoLimite,
    MedidaAcimaDoTeto,
    /// Um número do arquivo não é finito (NaN ou infinito).
    ValorNaoFinito,
    /// O elemento não está em nenhum pavimento do arquivo.
    SemPavimento,
    /// O tipo do elemento (lajes, pilares, vigas, escadas, móveis...) não é convertido para objeto
    /// nativo: ele vai para referência com malha (o tipo IFC dele está no motivo).
    TipoNaoConvertido(String),
    /// A parede tem mais aberturas que `aberturas_maximas_por_parede`.
    AberturasDemaisNaParede,
    /// A laje tem mais vãos que `MAX_ABERTURAS_POR_LAJE`, ou pontos demais nos vãos (a validação
    /// compara todos os pares de vãos, então o teto limita o custo).
    AberturasDemaisNaLaje,
    /// A abertura está numa parede que não virou nativa.
    ParedeHospedeiraNaoNativa,
    /// A abertura sai da parede (posição, largura, altura ou peitoril fora do vão).
    AberturaSaiDaParede,
    /// A abertura não atravessa a espessura inteira da parede (um recesso, um nicho): não é um
    /// furo passante, então não vira abertura nativa.
    VaoNaoAtravessa,
    /// Só com `OpcoesDoRevit::aceitar_furos_do_revit`, como os sete seguintes: a malha do vão tem faces demais
    /// para ser analisada.
    MalhaDoVaoComFacesDemais,
    /// A malha do vão não é fechada, ou se cruza ou se dobra.
    MalhaDoVaoAberta,
    /// A malha do vão são dois ou mais corpos separados.
    MalhaDoVaoComVariosFuros,
    /// As laterais do vão não são duas, planas e perpendiculares ao comprimento da parede (arco, lateral
    /// inclinada, vão girado).
    LateraisDoVaoNaoRetas,
    /// O topo do vão é inclinado ou em degrau dentro da parede.
    TopoDoVaoNaoHorizontal,
    /// O perfil do vão tem um recorte: numa mesma linha da espessura, há mais de um trecho aberto.
    PerfilDoVaoComRecorte,
    /// O fundo do vão é todo inclinado dentro da parede: não há trecho plano que dê o peitoril.
    FundoDoVaoSemTrechoPlano,
    /// O fundo do vão tem trecho plano, mas não é plano de um lado e uma rampa que desce até o outro
    /// (degrau, dois trechos planos, rampa que sobe), ou o trecho plano tem menos de 20 mm
    /// de largura: não dá para saber o peitoril.
    FundoDoVaoIrregular,
    /// A abertura não tem a direção da parede (não é um retângulo alinhado ao eixo).
    AberturaNaoAlinhada,
    /// O elemento que preenche o vão não é porta nem janela (o tipo dele está no motivo).
    PreenchimentoDeOutroTipo(String),
    /// O vão tem mais de um preenchimento: só o primeiro vira porta ou janela.
    PreenchimentoExtra,
    /// O vão (ou a porta) fica para referência porque o vão dele não virou nativo.
    VaoNaoNativo,
    /// Porta ou janela sem `IfcRelFillsElement` para um vão: não há furo a que ela pertença, mas
    /// ela tem corpo e vai para referência com a própria malha.
    PortaOuJanelaSemVao,
    /// A parede tem um vão que não virou nativo: a parede inteira vai para referência (sem furo
    /// nativo, a malha dela é que tem os furos).
    VaoNaoNativoNaParede,
    /// O vão é citado por mais de uma parede (`IfcRelVoidsElement` 1:1 violado): não é de nenhuma
    /// delas só, então vai para referência, com as paredes que o citam.
    VaoCitadoPorMaisDeUmaParede,
    /// O revestimento não é de piso nem de forro (`PredefinedType` diferente).
    TipoDeRevestimentoNaoConvertido(String),
    /// O revestimento não está ligado a um cômodo nativo.
    SemComodoNativo,
    /// A altura do forro mais a espessura passam do pé-direito efetivo do cômodo.
    AlturaDoForroNaoCabe,
    /// A altura do forro não é positiva (a face de baixo está no piso do pavimento ou abaixo).
    AlturaNaoPositiva,
    /// Os lados de referência não casam com o eixo lido (caso que não deveria acontecer).
    EixoNaoIdentificado,
}

impl fmt::Display for MotivoReferencia {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        use MotivoReferencia::*;
        match self {
            VariosItensNoCorpo => f.write_str("a representação de corpo tem mais de um item"),
            SemRepresentacaoDeCorpo => f.write_str("não tem representação de corpo"),
            ItemBooleano => f.write_str("corpo com corte ou vazio booleano"),
            ItemMapeado => f.write_str("corpo com item mapeado (tipo reutilizado)"),
            GeometriaNaoSuportada(tipo) => write!(f, "geometria {tipo} não é extrusão"),
            PerfilNaoSuportado(tipo) => write!(f, "perfil {tipo} não é lido pelo conversor"),
            ExtrusaoInclinada => f.write_str("extrusão inclinada (não vertical)"),
            PlanoDoPerfilInclinado => f.write_str("perfil em plano inclinado"),
            PerfilNaoRetangular => f.write_str("perfil não retangular"),
            FacesNaoParalelas => f.write_str("parede sem duas faces paralelas"),
            DegrauMaiorQueAEspessura => {
                f.write_str("ponta em degrau maior que a espessura da parede")
            }
            RecorteForaDasPontas => {
                f.write_str("contorno da parede com reentrância ou ressalto fora das pontas")
            }
            RetanguloGiradoNoPlacement => {
                f.write_str("retângulo girado em relação ao placement do elemento")
            }
            PlacementInclinado => {
                f.write_str("placement com eixo fora da horizontal ou da vertical")
            }
            PlacementAusente => f.write_str("sem placement"),
            PlacementProfundo => f.write_str("cadeia de placements longa demais"),
            PlacementCiclico => f.write_str("cadeia de placements circular"),
            BaseForaDoPisoDoNivel => f.write_str("base fora do piso do pavimento"),
            DimensaoNula => f.write_str("comprimento, espessura, altura ou profundidade nula"),
            PolilinhaComPontosDemais => f.write_str("polilinha com pontos demais"),
            ContornoNaoSimples(defeito) => write!(f, "contorno não é polígono simples ({defeito})"),
            CoordenadaForaDoLimite => f.write_str("coordenada ou medida acima de 1.000 km"),
            MedidaAcimaDoTeto => f.write_str("espessura acima de 10 m ou altura acima de 100 m"),
            ValorNaoFinito => f.write_str("valor numérico não finito"),
            SemPavimento => f.write_str("fora de qualquer pavimento do arquivo"),
            TipoNaoConvertido(tipo) => write!(f, "tipo {tipo} não é convertido para objeto nativo"),
            AberturasDemaisNaParede => f.write_str("parede com aberturas demais"),
            AberturasDemaisNaLaje => f.write_str("laje com aberturas demais"),
            ParedeHospedeiraNaoNativa => f.write_str("abertura de parede que não é nativa"),
            AberturaSaiDaParede => f.write_str("abertura sai da parede"),
            VaoNaoAtravessa => {
                f.write_str("abertura não atravessa a espessura da parede (recesso)")
            }
            MalhaDoVaoComFacesDemais => f.write_str("malha do vão com faces demais"),
            MalhaDoVaoAberta => f.write_str("malha do vão aberta ou que se cruza"),
            MalhaDoVaoComVariosFuros => f.write_str("mais de um furo na mesma malha do vão"),
            LateraisDoVaoNaoRetas => {
                f.write_str("vão em arco ou com lateral que não é reta e perpendicular à parede")
            }
            TopoDoVaoNaoHorizontal => f.write_str("topo do vão inclinado ou em degrau"),
            PerfilDoVaoComRecorte => f.write_str("vão com recorte no meio da espessura"),
            FundoDoVaoSemTrechoPlano => f.write_str("fundo do vão todo inclinado"),
            FundoDoVaoIrregular => {
                f.write_str("fundo do vão sem um trecho plano que dê o peitoril com certeza")
            }
            VaoNaoNativoNaParede => f.write_str("parede com abertura que não virou nativa"),
            VaoCitadoPorMaisDeUmaParede => f.write_str("vão citado por mais de uma parede"),
            AberturaNaoAlinhada => f.write_str("abertura não alinhada à parede"),
            PreenchimentoDeOutroTipo(tipo) => write!(f, "vão preenchido por {tipo}"),
            PreenchimentoExtra => f.write_str("vão com mais de um preenchimento"),
            VaoNaoNativo => f.write_str("vão que não é nativo"),
            PortaOuJanelaSemVao => f.write_str("porta ou janela sem vão"),
            TipoDeRevestimentoNaoConvertido(tipo) => {
                write!(f, "revestimento do tipo {tipo} não é piso nem forro")
            }
            SemComodoNativo => f.write_str("revestimento sem cômodo nativo"),
            AlturaDoForroNaoCabe => f.write_str("forro mais espessura passa do pé-direito"),
            AlturaNaoPositiva => f.write_str("altura do forro não positiva"),
            EixoNaoIdentificado => f.write_str("eixo da parede não identificado"),
        }
    }
}

/// O objeto nativo de que uma laje de cobertura ou de patamar é parte: o `IfcRoof` (cobertura) ou o
/// `IfcStair` (escada) agregador. O GlobalId dele é o Id da cobertura ou da escada que o exportador do
/// Axiordos escreveu. Se o projeto já tem esse objeto, a malha da laje não entra de novo (R2, ida e
/// volta do próprio Axiordos).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AgregadorNativo {
    /// `IfcRoof`: o UUID é o Id de uma `Cobertura`.
    Cobertura(Uuid),
    /// `IfcStair`: o UUID é o Id de uma `Escada`.
    Escada(Uuid),
}

/// Um elemento que não virou objeto nativo: vai para a malha de referência (PR 3).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PendenteDeReferencia {
    /// Número do registro no arquivo (`#n`).
    pub id_express: u32,
    /// GlobalId do elemento, como está no arquivo.
    pub global_id: String,
    /// Tipo IFC (ex.: `IFCWALL`).
    pub tipo_ifc: String,
    /// Nome do elemento (`Name`, ou vazio).
    pub nome: String,
    /// Por que não virou nativo.
    pub motivo: MotivoReferencia,
    /// Quando é laje de cobertura ou de patamar agregada a um `IfcRoof` ou `IfcStair`, o objeto
    /// agregador (ver [`AgregadorNativo`]).
    pub agregador_nativo: Option<AgregadorNativo>,
}

/// Contagem de um tipo IFC. `lidos = nativos + para_referencia + ignorados` (o invariante do
/// PR 2, testado em todos os casos).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Contagem {
    /// Elementos do tipo no arquivo.
    pub lidos: usize,
    /// Viraram objeto nativo.
    pub nativos: usize,
    /// Foram para `pendentes_de_referencia`.
    pub para_referencia: usize,
    /// Ficaram de fora (sem geometria, registro ilegível ou sem relação), com aviso.
    pub ignorados: usize,
}

/// O que a conversão fez: unidade, deslocamento, contagens por tipo e tempo.
#[derive(Debug, Clone, PartialEq)]
pub struct RelatorioConversao {
    /// Nome da unidade de comprimento, como está no arquivo (ou `METRE` quando não declarada).
    pub unidade: String,
    /// Milímetros por unidade do arquivo.
    pub mm_por_unidade: f64,
    /// Deslocamento horizontal (x, y), em mm, subtraído de todas as coordenadas nativas. `(0, 0)`
    /// quando a origem do arquivo está perto da origem (regra em `docs/leitor-ifc-conversao.md`).
    pub deslocamento_mm: (f64, f64),
    /// Cota, em mm do mundo do arquivo, do zero vertical: a altura do `IfcBuilding` (ou do site,
    /// ou do primeiro pavimento, na falta dele). Subtraída de todas as elevações, então o
    /// pavimento de referência do edifício fica em zero. `0` quando não há origem usável.
    pub zero_vertical_mm: f64,
    /// Altitude do `IfcSite` no mundo do arquivo, em mm (só informa; não entra nas medidas).
    pub altitude_do_site_mm: Option<f64>,
    /// De qual objeto veio a origem do deslocamento: `IfcBuilding`, `IfcSite`,
    /// `IfcBuildingStorey` ou `nenhuma`.
    pub origem_do_deslocamento: &'static str,
    /// Tempo da conversão (thread de conversão, sem a leitura do disco).
    pub tempo: Duration,
    /// Contagens por tipo IFC, em ordem alfabética.
    pub contagens: BTreeMap<String, Contagem>,
}

/// Um objeto de referência pronto para virar `ObjetoMalha`: o Id (do GlobalId), o nome, o ambiente,
/// a posição (translação em mm, cota do mundo do arquivo) e o .glb da malha. O .glb é compartilhado: dois
/// objetos com o mesmo conteúdo (mesma malha e mesmo nome) apontam para o mesmo `Arc`.
#[derive(Debug, Clone, PartialEq)]
pub struct ReferenciaLida {
    /// Id do objeto de malha: o UUID do GlobalId (ou determinístico, com aviso IR004).
    pub id: Id<ObjetoMalha>,
    /// Nome: o `Name` do elemento, ou "<Tipo> sem nome", com o tipo IFC entre parênteses.
    pub nome: String,
    /// Tipo IFC do elemento (ex.: `IFCSLAB`).
    pub tipo_ifc: String,
    /// GlobalId do elemento, como está no arquivo.
    pub global_id: String,
    /// Ambiente: o do cômodo que contém o elemento, senão o "Importado do IFC" do pavimento.
    pub ambiente: Id<Ambiente>,
    /// Posição: a translação da malha (a malha guarda as coordenadas locais), com o z na cota do mundo
    /// do arquivo. A aplicação a põe relativa ao piso do ambiente final (ver `Conversao::aplicar`).
    /// Rotação identidade.
    pub posicao: Transformacao,
    /// O .glb da malha, em coordenadas locais, compartilhado pelo conteúdo.
    pub glb: Arc<[u8]>,
    /// Objeto agregador nativo (cobertura ou escada), quando a laje é parte de um (ver
    /// [`AgregadorNativo`]): a malha não entra se o projeto já o tem.
    pub agregador_nativo: Option<AgregadorNativo>,
}

/// Degrau, em mm, acima do qual [`ParedeSimplificada::tem_degrau_grande`] responde que sim.
pub const DEGRAU_GRANDE_MM: f64 = 300.0;

/// A forma de uma ponta da parede no contorno do arquivo.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum PontaDaParede {
    /// Reta e perpendicular às faces: entrou como está.
    Reta,
    /// Em degrau, com o tamanho dele em mm: do ponto mais distante até onde a espessura é cheia. A parede
    /// entrou reta até o ponto mais distante, então é o máximo que uma camada pode ter ganhado ali.
    Degrau(f64),
    /// Uma linha só, inclinada: a parede entrou reta até o meio dela, como em
    /// `OpcoesConversao::aceitar_pontas_em_angulo`.
    CorteObliquo,
}

impl PontaDaParede {
    /// Tamanho do degrau, em mm. Zero na ponta reta e no corte oblíquo.
    pub fn degrau_mm(self) -> f64 {
        match self {
            Self::Degrau(tamanho) => tamanho,
            Self::Reta | Self::CorteObliquo => 0.0,
        }
    }
}

impl fmt::Display for PontaDaParede {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Reta => f.write_str("ponta reta"),
            Self::Degrau(tamanho) => write!(f, "degrau de {tamanho:.0} mm"),
            Self::CorteObliquo => f.write_str("corte oblíquo"),
        }
    }
}

/// Uma parede nativa em que ao menos uma ponta em degrau foi simplificada
/// (`OpcoesDoRevit::aceitar_pontas_em_degrau`). Com `OpcoesDoRevit::marcar`, a que responde sim a um dos três
/// métodos de condição entra em `Conversao::a_conferir` (números em `docs/leitor-ifc-conversao.md`, "O que
/// conferir").
#[derive(Debug, Clone, PartialEq)]
pub struct ParedeSimplificada {
    /// A parede, em `Conversao::paredes`.
    pub parede: Id<Parede>,
    /// GlobalId da parede, como está no arquivo.
    pub global_id: String,
    /// A ponta do início da parede.
    pub inicio: PontaDaParede,
    /// A ponta do fim da parede.
    pub fim: PontaDaParede,
    /// Comprimento, no arquivo, do trecho entre as duas pontas em que a parede tem a espessura cheia, em mm.
    pub trecho_cheio_mm: f64,
    /// Espessura da parede, em mm.
    pub espessura_mm: f64,
}

impl ParedeSimplificada {
    /// O maior dos dois degraus, em mm.
    pub fn maior_degrau_mm(&self) -> f64 {
        self.inicio.degrau_mm().max(self.fim.degrau_mm())
    }

    /// Uma ponta tem degrau e a outra é um corte oblíquo, que entrou só até o meio.
    pub fn tem_degrau_e_corte_obliquo(&self) -> bool {
        [self.inicio, self.fim].contains(&PontaDaParede::CorteObliquo)
    }

    /// O trecho de espessura cheia é mais curto que a espessura: quase toda a parede é ponta.
    pub fn trecho_cheio_menor_que_a_espessura(&self) -> bool {
        self.trecho_cheio_mm < self.espessura_mm - TOLERANCIA_MM
    }

    /// Algum degrau passa de [`DEGRAU_GRANDE_MM`].
    pub fn tem_degrau_grande(&self) -> bool {
        self.maior_degrau_mm() > DEGRAU_GRANDE_MM + TOLERANCIA_MM
    }
}

/// Queda do fundo do furo, em mm, acima da qual [`PeitorilSimplificado::tem_queda_grande`] responde que sim.
pub const QUEDA_GRANDE_MM: f64 = 50.0;

/// Uma abertura nativa cujo furo tinha o fundo inclinado (`OpcoesDoRevit::aceitar_furos_do_revit`): o
/// peitoril dela é o do trecho plano. Com `OpcoesDoRevit::marcar`, a de queda grande entra em
/// `Conversao::a_conferir`.
#[derive(Debug, Clone, PartialEq)]
pub struct PeitorilSimplificado {
    /// A abertura, em `Conversao::aberturas`.
    pub abertura: Id<Abertura>,
    /// A parede dela, em `Conversao::paredes`.
    pub parede: Id<Parede>,
    /// GlobalId da porta ou da janela, como está no arquivo (o do vão, se nada o preenche).
    pub global_id: String,
    /// Quanto o fundo do furo desce, em mm: do trecho plano ao ponto mais baixo **dentro da parede**.
    pub queda_mm: f64,
}

impl PeitorilSimplificado {
    /// A queda passa de [`QUEDA_GRANDE_MM`] (números em `docs/leitor-ifc-conversao.md`, "Opções do Revit").
    pub fn tem_queda_grande(&self) -> bool {
        self.queda_mm > QUEDA_GRANDE_MM + TOLERANCIA_MM
    }
}

/// Uma porta nativa com a marca do giro da folha no pé do vão (`OpcoesDoRevit::aceitar_furos_do_revit`): a
/// marca é uma faixa de até 1 mm de altura que passa das laterais, e o vão entrou reto, sem ela. A conversão não
/// marca nada.
#[derive(Debug, Clone, PartialEq)]
pub struct MarcaDoGiro {
    /// A abertura, em `Conversao::aberturas`.
    pub abertura: Id<Abertura>,
    /// A parede dela, em `Conversao::paredes`.
    pub parede: Id<Parede>,
    /// GlobalId da porta, como está no arquivo.
    pub global_id: String,
    /// Altura da marca, em mm.
    pub altura_mm: f64,
    /// Quanto a marca passa da lateral do vão, em mm (o maior dos dois lados).
    pub alem_da_lateral_mm: f64,
}

/// O resultado da conversão: os objetos prontos, com Id já escolhido, o que ficou para referência,
/// os avisos e o relatório. Não tem nada da `ifc-lite`.
#[derive(Debug, Clone, PartialEq)]
pub struct Conversao {
    /// Pavimentos, em ordem de elevação.
    pub niveis: Vec<(Id<Nivel>, Nivel)>,
    /// Ambientes criados para cômodos e para as paredes (ver `docs/leitor-ifc-conversao.md`).
    pub ambientes: Vec<(Id<Ambiente>, Ambiente)>,
    /// Cômodos (espaços do IFC).
    pub comodos: Vec<(Id<Comodo>, Comodo)>,
    /// Paredes retas com corpo retangular.
    pub paredes: Vec<(Id<Parede>, Parede)>,
    /// Portas, janelas e vãos.
    pub aberturas: Vec<(Id<Abertura>, Abertura)>,
    /// Materiais lidos de revestimentos (pisos e forros).
    pub materiais: Vec<(Id<Material>, Material)>,
    /// Pisos.
    pub pisos: Vec<(Id<Piso>, Piso)>,
    /// Forros.
    pub forros: Vec<(Id<Forro>, Forro)>,
    /// Pilares.
    pub pilares: Vec<(Id<Pilar>, Pilar)>,
    /// Vigas.
    pub vigas: Vec<(Id<Viga>, Viga)>,
    /// Lajes.
    pub lajes: Vec<(Id<Laje>, Laje)>,
    /// O que não virou nativo e não ficou sem malha: cada um tem uma `ReferenciaLida` (mesma ordem).
    pub pendentes_de_referencia: Vec<PendenteDeReferencia>,
    /// Objetos de malha de referência, com o .glb de cada um (ver `ReferenciaLida`).
    pub referencias: Vec<ReferenciaLida>,
    /// Avisos, em ordem de descoberta.
    pub avisos: Vec<AvisoIfc>,
    /// Contagens, deslocamento, unidade e tempo.
    pub relatorio: RelatorioConversao,
    /// As paredes nativas com a ponta em degrau simplificada, na ordem do arquivo (vazio sem
    /// `OpcoesDoRevit::aceitar_pontas_em_degrau`).
    pub paredes_simplificadas: Vec<ParedeSimplificada>,
    /// As aberturas nativas cujo furo tinha o fundo inclinado, na ordem do arquivo (vazio sem
    /// `OpcoesDoRevit::aceitar_furos_do_revit`).
    pub peitoris_simplificados: Vec<PeitorilSimplificado>,
    /// As portas nativas com a marca do giro da folha no pé do vão, na ordem do arquivo (vazio sem
    /// `OpcoesDoRevit::aceitar_furos_do_revit`). Cada uma tem o aviso `IR035`.
    pub marcas_do_giro: Vec<MarcaDoGiro>,
    /// A aplicação marca "Veio do Revit" no que ela cria (`OpcoesDoRevit::marcar`).
    pub veio_do_revit: bool,
    /// Os objetos que a aplicação marca "A CONFERIR", sem repetição e em ordem (vazio sem
    /// `OpcoesDoRevit::marcar`).
    pub a_conferir: Vec<ObjetoAConferir>,
    /// Os pavimentos e os ambientes com os 2.800 mm no lugar do pé-direito, que a aplicação marca "A DEFINIR:
    /// pé-direito", com a distância até o próximo pavimento, em mm, que não serviu (`None` se não há próximo).
    /// Vazio sem `OpcoesDoRevit::pe_direito_na_faixa`.
    pub pes_direitos_a_definir: BTreeMap<IdQualquer, Option<f64>>,
    /// O pavimento criado porque o arquivo não tem nenhum (`OpcoesDoRevit::criar_pavimento_que_falta`).
    pub pavimento_criado: Option<Id<Nivel>>,
    /// A conversão usou `OpcoesDoRevit::pe_direito_na_faixa`: ao trazer de novo, o pé-direito que a pessoa
    /// corrigiu ou confirmou fica.
    pub(crate) pe_direito_na_faixa: bool,
    /// Paredes cuja fase não veio do arquivo (`Axiordos.Fase` nem `Pset_*Common.Status`): na
    /// primeira importação entram como `Existente`, e na reimportação preservam a fase do projeto.
    pub(crate) paredes_sem_fase: HashSet<Id<Parede>>,
    /// Aberturas cuja fase não veio do arquivo.
    pub(crate) aberturas_sem_fase: HashSet<Id<Abertura>>,
    /// Pisos cuja fase não veio do arquivo.
    pub(crate) pisos_sem_fase: HashSet<Id<Piso>>,
    /// Forros cuja fase não veio do arquivo.
    pub(crate) forros_sem_fase: HashSet<Id<Forro>>,
    /// Pilares cuja fase não veio do arquivo.
    pub(crate) pilares_sem_fase: HashSet<Id<Pilar>>,
    /// Vigas cuja fase não veio do arquivo.
    pub(crate) vigas_sem_fase: HashSet<Id<Viga>>,
    /// Lajes cuja fase não veio do arquivo.
    pub(crate) lajes_sem_fase: HashSet<Id<Laje>>,
    /// O acabamento de reserva de cada piso e forro (chave: o `uuid` do Id): o nome do elemento, ou "Piso"/"Forro"
    /// sem nome. É o que o arquivo traz quando não diz o acabamento. Na reimportação, quem o tem no projeto igual a
    /// isto não digitou nada (ver `preservar_piso`). Numa conversão sem ele, só o acabamento vazio conta como não
    /// digitado.
    pub(crate) acabamentos_de_reserva: HashMap<Uuid, String>,
}

impl Conversao {
    /// Quantos .glb distintos as referências usam (a deduplicação: cópias iguais dividem o arquivo).
    pub fn glbs_distintos(&self) -> usize {
        let mut vistos = std::collections::HashSet::new();
        for r in &self.referencias {
            vistos.insert(r.glb.as_ptr() as usize);
        }
        vistos.len()
    }
}

/// O que `Conversao::aplicar` fez no projeto.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ResumoAplicacao {
    /// Objetos inseridos, por tipo.
    pub niveis: usize,
    pub ambientes: usize,
    pub comodos: usize,
    pub paredes: usize,
    pub aberturas: usize,
    pub materiais: usize,
    pub pisos: usize,
    pub forros: usize,
    pub pilares: usize,
    pub vigas: usize,
    pub lajes: usize,
    /// Objetos de malha de referência inseridos.
    pub referencias: usize,
    /// Recursos (.glb) inseridos: um por conteúdo distinto.
    pub recursos: usize,
    /// Objetos que já existiam no projeto e entraram com Id novo (aviso IR012).
    pub reatribuidos: usize,
    /// Só na reimportação: objetos que já existiam e foram trocados no lugar.
    pub atualizados: usize,
    /// Só na reimportação: objetos que já existiam e estavam iguais (não foram tocados).
    pub mantidos: usize,
    /// O que entrou, mudou e ficou como estava, por tipo: a mesma conta que `Conversao::comparar` dá antes.
    pub comparacao: Comparacao,
    /// Os avisos da aplicação (IR012, IR025, IR026, IR027, IR028, IR038 e IR039).
    pub avisos: Vec<AvisoIfc>,
}

/// Falha de `Conversao::aplicar`: o modelo recusou um objeto, ou o registrador de recurso (o
/// `E` de quem chamou) recusou um .glb.
#[derive(Debug)]
pub enum ErroAplicacao<E> {
    /// O projeto recusou a inserção (`modelo::Erro`).
    Modelo(modelo::Erro),
    /// O registrador de recurso recusou um .glb.
    Registro(E),
}

impl<E> From<modelo::Erro> for ErroAplicacao<E> {
    fn from(erro: modelo::Erro) -> Self {
        ErroAplicacao::Modelo(erro)
    }
}
