//! Vista nomeada (etapa 6A do CAD 2D): o que o seletor de vista da planta monta na hora passa
//! a ser um objeto do projeto, com nome e escala própria.
//!
//! A vista **gravada** é só a *definição*: de que parte do modelo se gera e em que escala. As
//! linhas da vista (paredes, móveis, cotas automáticas) são calculadas por `cad2d::vistas` e
//! **nunca entram no arquivo**. O que o usuário desenha por cima (anotações, cotas à mão) é um
//! [`Desenho2D`](crate::Desenho2D) cujo dono é a vista
//! ([`DonoDesenho::Vista`](crate::DonoDesenho::Vista)): guarda só isso e acompanha a vista em
//! toda prancha que a mostra.
//!
//! # Referências a objetos do modelo são soltas
//!
//! A definição cita a parede, o móvel, o ambiente ou o nível de que se gera a vista, mas o
//! modelo **não exige que eles existam**. Apagar uma parede (ou um ambiente, em cascata) não
//! apaga nem recusa a elevação dela: a vista passa a sair vazia, com o aviso
//! `ObjetoInexistente` de `cad2d::vistas`, e desfazer a remoção traz a vista de volta sem mais
//! nada. O contrário (cascata) apagaria sem querer as anotações que o usuário desenhou na
//! vista. É a mesma ideia da ligação de cota solta (rastreio, etapa 4B, D13). Ver o rastreio,
//! "Etapa 6A".

use serde::{Deserialize, Deserializer, Serialize, Serializer};

use crate::ambiente::{Ambiente, Parede};
use crate::chapa::Chapa;
use crate::construcao::{FamiliaDoPonto, Nivel, TipoDePonto};
use crate::geometria::PontoPlanta;
use crate::id::Id;
use crate::medida::Medida;
use crate::movel::Movel;

/// As escalas de impressão aceitas, em denominadores (1:1, 1:2, 1:5, 1:10, 1:20, 1:25, 1:50,
/// 1:75, 1:100, 1:200, 1:500). Qualquer outro valor é recusado ao criar e ao abrir o arquivo:
/// uma escala absurda (1:0, 1:4 bilhões) esticaria texto, setas e cotas da vista.
pub const ESCALAS_NORMALIZADAS: [u32; 11] = [1, 2, 5, 10, 20, 25, 50, 75, 100, 200, 500];

/// Escala de impressão de uma vista (`1:denominador`), uma das [`ESCALAS_NORMALIZADAS`].
///
/// Pertence à vista (estilo Revit): a altura de texto, o tamanho das setas e o afastamento das
/// cotas dependem dela. No JSON é o denominador, um número inteiro (`50` = 1:50); o que não é
/// uma escala normalizada não abre.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct EscalaDaVista(u32);

impl EscalaDaVista {
    /// 1:50, a escala padrão da planta (a de `ParametrosVista::default`).
    pub const PADRAO: EscalaDaVista = EscalaDaVista(50);

    /// A escala `1:denominador`, se for uma das [`ESCALAS_NORMALIZADAS`].
    pub fn nova(denominador: u32) -> Option<Self> {
        ESCALAS_NORMALIZADAS
            .contains(&denominador)
            .then_some(EscalaDaVista(denominador))
    }

    /// O denominador (`50` para 1:50).
    pub const fn denominador(self) -> u32 {
        self.0
    }

    /// O denominador como decimal, para os parâmetros de `cad2d::vistas`.
    pub fn como_f64(self) -> f64 {
        f64::from(self.0)
    }

    /// O texto `1:50`.
    pub fn rotulo(self) -> String {
        format!("1:{}", self.0)
    }
}

impl Default for EscalaDaVista {
    fn default() -> Self {
        Self::PADRAO
    }
}

impl Serialize for EscalaDaVista {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        s.serialize_u32(self.0)
    }
}

impl<'de> Deserialize<'de> for EscalaDaVista {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        let denominador = u32::deserialize(d)?;
        Self::nova(denominador).ok_or_else(|| {
            serde::de::Error::custom(format!(
                "escala 1:{denominador} não aceita (as escalas são 1:1, 1:2, 1:5, 1:10, 1:20, \
                 1:25, 1:50, 1:75, 1:100, 1:200 e 1:500)"
            ))
        })
    }
}

/// De que parte do modelo se gera uma planta ou um corte (espelha `cad2d::vistas::Escopo`, que
/// o `modelo` não pode importar).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "tipo", rename_all = "snake_case")]
pub enum EscopoDaVista {
    /// Um ambiente: as paredes, aberturas e móveis dele.
    Ambiente { ambiente: Id<Ambiente> },
    /// Um nível inteiro (`None` = o nível implícito, dos ambientes sem nível).
    Nivel { nivel: Option<Id<Nivel>> },
    /// O prédio inteiro (formato 22, corte do prédio do D7): paredes, lajes e móveis de todos os
    /// níveis, cada um na sua cota absoluta. Só o corte aceita este escopo.
    Predio,
}

/// Uma direção da bússola da planta (Norte = +Y do desenho). Espelha o `Cardinal` do seletor
/// de vista da aba Planta.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DirecaoCardeal {
    Norte,
    Sul,
    Leste,
    Oeste,
}

/// Para que lado da linha o observador olha (espelha `cad2d::vistas::Olhar`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LadoDoOlhar {
    /// Para a esquerda da linha (o lado `+n`).
    ParaEsquerda,
    /// Para a direita da linha (o lado `-n`).
    ParaDireita,
}

/// O que a vista mostra (os mesmos parâmetros do seletor de vista da planta e de
/// `cad2d::vistas`).
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "tipo", rename_all = "snake_case")]
pub enum TipoDaVista {
    /// A planta do escopo (`gerar_planta`).
    Planta { escopo: EscopoDaVista },
    /// A elevação de uma parede, **olhando para** `olhando_para` (Elevação Norte = o
    /// observador olha para o norte). O lado da parede sai da direção quando a vista é
    /// gerada, como no seletor.
    Elevacao {
        parede: Id<Parede>,
        olhando_para: DirecaoCardeal,
    },
    /// O corte pelo plano vertical que passa por `de` e `ate` (na planta), no escopo dado.
    Corte {
        escopo: EscopoDaVista,
        de: PontoPlanta,
        ate: PontoPlanta,
        olhar: LadoDoOlhar,
    },
    /// O detalhe de um móvel (frontal, superior e lateral).
    Detalhe { movel: Id<Movel> },
    /// Fachada externa do projeto olhando na direção cardeal informada (D7).
    Fachada { olhando_para: DirecaoCardeal },
    /// Planta de cobertura com águas, beirais e caimentos (D7).
    Cobertura,
    /// Planta de situação com terreno/lote e projeção da edificação (D7).
    Situacao,
    /// Planta de forro do escopo (B5): o contorno de cada cômodo e o forro dele, com a altura.
    PlantaDeForro { escopo: EscopoDaVista },
    /// Paginação de piso do escopo (B5): a grade de módulos `largura_mm` x `altura_mm`, alinhada
    /// à origem comum do escopo, recortada pelo contorno de cada piso (B5, formato 21).
    PaginacaoDePiso {
        escopo: EscopoDaVista,
        largura_mm: f64,
        altura_mm: f64,
    },
    /// Planta do caderno (D7): a planta do escopo sem os móveis, com o que `conteudo` pede (ver
    /// [`ConteudoDaPlanta`]). A planta da tela e a de layout seguem como [`TipoDaVista::Planta`].
    /// Formato 22 (ainda não lançado): a variante entra nele sem nova subida.
    PlantaDoCaderno {
        escopo: EscopoDaVista,
        conteudo: ConteudoDaPlanta,
    },
    /// Vista de detalhamento de marcenaria do móvel (D8, formato 26): o que `conteudo` pede (ver
    /// [`ConteudoDaMarcenaria`]). Vive ao lado do [`TipoDaVista::Detalhe`], que não muda. As
    /// referências a `movel` e a chapa são soltas, como no resto do módulo.
    DetalheDeMarcenaria {
        movel: Id<Movel>,
        conteudo: ConteudoDaMarcenaria,
    },
}

/// O que a planta do caderno leva além das paredes, aberturas, lajes e pontos (D7). Todas saem sem
/// os móveis; a planta de layout é a [`TipoDaVista::Planta`] comum, com eles.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ConteudoDaPlanta {
    /// Planta baixa do caderno: sem móveis.
    SemMoveis,
    /// Demolir e construir: cada objeto na cor e na pena da fase, com a legenda das fases.
    DemolirEConstruir,
    /// Pontos elétricos e hidráulicos: com a legenda dos tipos de ponto.
    Pontos,
    /// Pontos de luz e o quadro (QD), com a legenda dos tipos.
    Luz,
    /// Pontos de força (tomadas e ar-condicionado) e o quadro (QD), com a legenda dos tipos. Dados e TV
    /// entram aqui só quando não saem em folha própria.
    Forca,
    /// Pontos de dados e TV, e o quadro (QD), com a legenda dos tipos.
    #[serde(rename = "dados_e_tv")]
    DadosETv,
    /// Pontos hidráulicos e de gás (água, esgoto, ralo, gás e registros), com a legenda dos tipos.
    Hidraulica,
}

impl ConteudoDaPlanta {
    /// Se a planta deste conteúdo leva os eletrodutos e os textos de potência, circuito e letras (E2).
    /// Verdadeiro em luz, força e dados e TV.
    pub const fn mostra_eletrodutos(self) -> bool {
        matches!(
            self,
            ConteudoDaPlanta::Luz | ConteudoDaPlanta::Forca | ConteudoDaPlanta::DadosETv
        )
    }

    /// Se a planta deste conteúdo desenha um ponto do tipo `tipo`. `dados_em_folha_propria` é a opção
    /// do caderno ([`Meta::dados_e_tv_em_folha_propria`](crate::Meta::dados_e_tv_em_folha_propria)):
    /// ligada, dados e TV saem na folha deles, e a planta de força não os desenha.
    pub const fn mostra_ponto(self, tipo: TipoDePonto, dados_em_folha_propria: bool) -> bool {
        let familia = tipo.familia();
        match self {
            ConteudoDaPlanta::SemMoveis
            | ConteudoDaPlanta::DemolirEConstruir
            | ConteudoDaPlanta::Pontos => true,
            ConteudoDaPlanta::Luz => {
                matches!(familia, FamiliaDoPonto::Luz | FamiliaDoPonto::Quadro)
            }
            ConteudoDaPlanta::Forca => match familia {
                FamiliaDoPonto::Forca | FamiliaDoPonto::Quadro => true,
                FamiliaDoPonto::Dados => !dados_em_folha_propria,
                FamiliaDoPonto::Luz | FamiliaDoPonto::Hidraulica => false,
            },
            ConteudoDaPlanta::DadosETv => {
                matches!(familia, FamiliaDoPonto::Dados | FamiliaDoPonto::Quadro)
            }
            ConteudoDaPlanta::Hidraulica => matches!(familia, FamiliaDoPonto::Hidraulica),
        }
    }
}

/// O que a vista de detalhamento de marcenaria mostra (D8, formato 26). As referências a móvel,
/// trecho e chapa são soltas: se a coisa citada some, a vista sai vazia com aviso, como no
/// resto do módulo.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(tag = "tipo", rename_all = "snake_case")]
pub enum ConteudoDaMarcenaria {
    /// A vista externa do móvel (frontal, superior e lateral, com as chapas reais).
    Externa,
    /// A vista interna do móvel no trecho `trecho` da receita (0 = "A", 1 = "B"...). Sem receita
    /// só há o trecho 0.
    Interna { trecho: u8 },
    /// O corte do móvel no trecho `trecho`. `posicao` é a X do plano de corte no sistema reto do
    /// trecho ([`Receita::transformacao_do_trecho`](crate::Receita::transformacao_do_trecho));
    /// `None` = o programa escolhe (meio do primeiro vão, ou meio do móvel sem receita). Ausente
    /// no JSON quando `None`.
    ///
    /// Com ou sem receita, a posição pode ser negativa (o tamponamento da esquerda fica antes da
    /// origem). Sem receita, o X é o do sistema do próprio móvel. Um plano fora do móvel dá vista
    /// vazia com aviso. O corte olha sempre para +X (a convenção da lateral esquerda, com a frente
    /// à direita).
    Corte {
        trecho: u8,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        posicao: Option<Medida>,
    },
    /// O quadro de peças do móvel, na página `pagina` (começa em 0).
    QuadroDePecas { pagina: u16 },
    /// O quadro de ferragens aplicadas do móvel, na página `pagina` (começa em 0).
    QuadroDeFerragens { pagina: u16 },
    /// A ficha de uma peça (chapa) do móvel: a chapa dona da ficha. Tem de ser uma chapa do
    /// próprio móvel.
    FichaDePeca { chapa: Id<Chapa> },
}

impl ConteudoDaMarcenaria {
    /// Se é quadro (de peças ou de ferragens): 1:1, com o nome na primeira linha, sem título embaixo da
    /// janela na prancha nem no DXF. Quem decide isso usa esta função, para não repetir a lista.
    pub fn e_quadro(&self) -> bool {
        matches!(
            self,
            ConteudoDaMarcenaria::QuadroDePecas { .. }
                | ConteudoDaMarcenaria::QuadroDeFerragens { .. }
        )
    }
}

impl TipoDaVista {
    /// Se é um quadro de peças ou de ferragens da marcenaria (ver [`ConteudoDaMarcenaria::e_quadro`]).
    pub fn e_quadro_de_marcenaria(&self) -> bool {
        matches!(self, TipoDaVista::DetalheDeMarcenaria { conteudo, .. } if conteudo.e_quadro())
    }

    /// O nome do tipo, para listas e mensagens.
    pub fn rotulo(&self) -> &'static str {
        match self {
            TipoDaVista::Planta { .. } => "Planta",
            TipoDaVista::Elevacao { .. } => "Elevação",
            TipoDaVista::Corte { .. } => "Corte",
            TipoDaVista::Detalhe { .. } => "Detalhe de móvel",
            TipoDaVista::Fachada { .. } => "Fachada",
            TipoDaVista::Cobertura => "Cobertura",
            TipoDaVista::Situacao => "Situação",
            TipoDaVista::PlantaDeForro { .. } => "Planta de forro",
            TipoDaVista::PaginacaoDePiso { .. } => "Paginação de piso",
            TipoDaVista::PlantaDoCaderno { .. } => "Planta do caderno",
            TipoDaVista::DetalheDeMarcenaria { conteudo, .. } => match conteudo {
                ConteudoDaMarcenaria::Externa => "Externa do móvel",
                ConteudoDaMarcenaria::Interna { .. } => "Interna do móvel",
                ConteudoDaMarcenaria::Corte { .. } => "Corte do móvel",
                ConteudoDaMarcenaria::QuadroDePecas { .. } => "Quadro de peças",
                ConteudoDaMarcenaria::QuadroDeFerragens { .. } => "Quadro de ferragens",
                ConteudoDaMarcenaria::FichaDePeca { .. } => "Ficha de peça",
            },
        }
    }
}

/// Vista nomeada do projeto: "Planta baixa", "Elevação parede sul"...
///
/// Mora na tabela `vistas`. O desenho livre dela, se houver, é o
/// [`Desenho2D`](crate::Desenho2D) de dono [`DonoDesenho::Vista`](crate::DonoDesenho::Vista)
/// (no máximo um). Regras de validação: nome não vazio (até [`MAX_CARACTERES_DO_NOME`]
/// caracteres, sem caractere de controle), escala normalizada (garantida pelo tipo) e pontos do
/// corte finitos e dentro de [`COORDENADA_MAXIMA`](crate::COORDENADA_MAXIMA).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct DefinicaoDeVista {
    pub nome: String,
    pub escala: EscalaDaVista,
    pub tipo: TipoDaVista,
}

impl DefinicaoDeVista {
    pub fn nova(nome: impl Into<String>, escala: EscalaDaVista, tipo: TipoDaVista) -> Self {
        DefinicaoDeVista {
            nome: nome.into(),
            escala,
            tipo,
        }
    }
}

/// Menor e maior lado de um módulo de paginação, em mm (1 cm a 10 m). Fora disso a validação
/// recusa a vista.
pub const MODULO_MINIMO_MM: f64 = 10.0;
/// Ver [`MODULO_MINIMO_MM`].
pub const MODULO_MAXIMO_MM: f64 = 10_000.0;

/// Teto de caracteres do nome de uma vista, de uma prancha e de um campo do carimbo (o nome é
/// texto de usuário: sem teto, um arquivo hostil enchia a memória e o carimbo).
pub const MAX_CARACTERES_DO_NOME: usize = 200;

/// Quantas vistas um projeto aceita. Passando disso a validação recusa (arquivo hostil). Teto de
/// 20.000: o caderno da marcenaria pode ter uma ficha por peça (D8, formato 26). O teto faz parte do
/// formato 26: subir depois do lançamento faria o programa anterior recusar o arquivo que este grava.
pub const MAX_VISTAS: usize = 20_000;

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn so_as_escalas_normalizadas_existem() {
        for d in ESCALAS_NORMALIZADAS {
            assert_eq!(EscalaDaVista::nova(d).unwrap().denominador(), d);
        }
        for d in [0, 3, 4, 49, 51, 1000, u32::MAX] {
            assert!(EscalaDaVista::nova(d).is_none(), "{d}");
        }
        assert_eq!(EscalaDaVista::PADRAO.rotulo(), "1:50");
    }

    #[test]
    fn escala_grava_como_numero_e_recusa_o_que_nao_e_escala() {
        let e = EscalaDaVista::nova(25).unwrap();
        assert_eq!(serde_json::to_string(&e).unwrap(), "25");
        assert_eq!(serde_json::from_str::<EscalaDaVista>("25").unwrap(), e);
        for ruim in ["0", "3", "-50", "50.5", "\"50\"", "null", "4294967296"] {
            assert!(
                serde_json::from_str::<EscalaDaVista>(ruim).is_err(),
                "{ruim}"
            );
        }
    }
}
