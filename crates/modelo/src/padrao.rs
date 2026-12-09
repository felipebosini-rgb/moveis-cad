//! Padrão construtivo: o jeito de montar da empresa, copiado para cada receita.

use serde::{Deserialize, Serialize};

use crate::catalogo::ItemFerragem;
use crate::id::Id;
use crate::medida::Medida;
use crate::receita::{Base, MontagemCorrer};

/// Padrão construtivo da empresa. A receita guarda uma cópia: mudar o padrão da empresa não
/// altera móvel antigo, e cada valor pode ser trocado num móvel só.
///
/// O [`Default`] traz os valores iniciais da tabela "Padrão construtivo" do documento do
/// núcleo de chapas. A maioria é proposta da direção (valores de fábrica do programa), não
/// decisão do dono do produto; a largura da travessa, a distância do puxador e as
/// profundidades usadas pelos itens são propostas do programador.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct PadraoConstrutivo {
    /// Junção da caixa (decisão do Felipe: minifix + cavilha).
    pub juncao: JuncaoCaixa,
    /// Itens do catálogo usados por padrão. `None` = o motor não coloca essa ferragem e a
    /// verificação avisa.
    pub itens: ItensPadrao,
    /// Fixação do fundo (decisão do Felipe: encaixado em rasgo).
    pub fundo: Fundo,
    pub montagem: Montagem,
    pub folgas: Folgas,
    /// Recuo da prateleira a partir da frente (proposta: 20 mm).
    pub recuo_prateleira: Medida,
    /// Base padrão (proposta: pés de 100 mm com rodapé de encaixe recuado 50 mm).
    pub base: Base,
    /// Largura das travessas do tampo (proposta do programador: 80 mm).
    pub largura_travessa: Medida,
    pub fita: RegraFita,
    pub limites: Limites,
    pub puxador: PosicaoPuxador,
    /// Folgas da prateleira regulável em relação à caixa.
    pub prateleira: FolgasPrateleira,
    /// Como a caixa da gaveta é construída dentro do vão.
    pub gaveta: ConstrucaoGaveta,
    /// Folga **total** que se desconta da medida entre duas paredes (a fita métrica) para
    /// chegar à largura do móvel que vai encaixado entre elas (decisão F9 do dono do produto:
    /// 5 mm no total). Um arquivo anterior a este campo não o tem e abre com o valor inicial.
    #[serde(default = "folga_de_encaixe_inicial")]
    pub folga_de_encaixe: Medida,
    /// Régua de ajuste dos cantos em L e U (F2b): a folga entre a frente do trecho que passa e o
    /// trecho que para. Os pontos de partida em L e U a põem em [`Canto::regua`](crate::Canto),
    /// e os cantos já gravados não mudam. Proposta de 50 mm, a conferir pelo Felipe. Um arquivo
    /// anterior a este campo abre com [`REGUA_DE_CANTO_SEM_CAMPO`], que é congelada e não é o
    /// valor de fábrica (esse muda sem mudar o que o arquivo antigo lê).
    ///
    /// Não se grava enquanto for [`REGUA_DE_CANTO_SEM_CAMPO`]: a impressão dos avisos aceitos
    /// serializa o padrão do móvel, e o arquivo de quem não usa L ou U tem de sair como antes.
    #[serde(
        default = "regua_de_canto_sem_campo",
        skip_serializing_if = "regua_de_canto_e_sem_campo"
    )]
    pub regua_de_canto: Medida,
    /// Largura do reforço de canto (F2c): a peça que substitui a lateral da ponta de canto do
    /// trecho que para, no canto aberto. Segue o mesmo padrão de [`regua_de_canto`](Self::regua_de_canto):
    /// um arquivo anterior a este campo abre com [`REFORCO_DE_CANTO_SEM_CAMPO`] (congelada, não é
    /// o valor de fábrica), e não se grava enquanto for esse valor. Valor de fábrica de 100 mm,
    /// proposta a conferir pelo Felipe. Zero = sem reforço.
    #[serde(
        default = "reforco_de_canto_sem_campo",
        skip_serializing_if = "reforco_de_canto_e_sem_campo"
    )]
    pub reforco_de_canto: Medida,
    /// Folgas das portas de correr (folhas e interior recuado). Ausente no JSON, ou igual aos
    /// valores iniciais, não é gravado: o arquivo de um móvel sem porta de correr é o de antes.
    #[serde(default, skip_serializing_if = "PadraoCorrer::e_inicial")]
    pub correr: PadraoCorrer,
}

/// O valor inicial da folga de encaixe: 5 mm no total.
fn folga_de_encaixe_inicial() -> Medida {
    Medida::de_decimos(50)
}

/// O valor de quem não gravou o campo `regua_de_canto` (arquivo anterior à régua): 50 mm.
/// **Congelado: nunca mudar.** Um arquivo sem o campo tem de continuar abrindo com 50 mm, mesmo
/// quando o valor de fábrica da empresa ([`regua_de_canto_inicial`]) mudar. Também é o valor
/// que não se grava.
const REGUA_DE_CANTO_SEM_CAMPO: Medida = Medida::de_decimos(500);

/// O valor de fábrica da régua de canto, o do `Default`: 50 mm (proposta, a conferir pelo
/// Felipe). Pode mudar; quem não gravou o campo continua com [`REGUA_DE_CANTO_SEM_CAMPO`].
fn regua_de_canto_inicial() -> Medida {
    Medida::de_decimos(500)
}

/// O valor lido quando o JSON não tem o campo.
fn regua_de_canto_sem_campo() -> Medida {
    REGUA_DE_CANTO_SEM_CAMPO
}

/// O valor de quem não gravou o campo `reforco_de_canto` (arquivo anterior ao F2c): 100 mm.
/// **Congelado: nunca mudar.** Também é o valor que não se grava.
const REFORCO_DE_CANTO_SEM_CAMPO: Medida = Medida::de_decimos(1000);

/// O valor de fábrica do reforço de canto: 100 mm (proposta, a conferir pelo Felipe). Pode mudar;
/// quem não gravou o campo continua com [`REFORCO_DE_CANTO_SEM_CAMPO`].
fn reforco_de_canto_inicial() -> Medida {
    Medida::de_decimos(1000)
}

/// O valor lido quando o JSON não tem o campo.
fn reforco_de_canto_sem_campo() -> Medida {
    REFORCO_DE_CANTO_SEM_CAMPO
}

// O serde pede `&T`.
#[allow(clippy::trivially_copy_pass_by_ref)]
fn reforco_de_canto_e_sem_campo(reforco: &Medida) -> bool {
    *reforco == REFORCO_DE_CANTO_SEM_CAMPO
}

// O serde pede `&T`.
#[allow(clippy::trivially_copy_pass_by_ref)]
fn regua_de_canto_e_sem_campo(regua: &Medida) -> bool {
    *regua == REGUA_DE_CANTO_SEM_CAMPO
}

impl Default for PadraoConstrutivo {
    fn default() -> Self {
        PadraoConstrutivo {
            juncao: JuncaoCaixa::MinifixCavilha,
            itens: ItensPadrao::default(),
            fundo: Fundo::Rasgo {
                recuo: Medida::de_decimos(180),
                profundidade: Medida::de_decimos(80),
                folga_largura: Medida::de_decimos(5),
                folga_profundidade: Medida::de_decimos(10),
            },
            montagem: Montagem::LateraisInteiras,
            folgas: Folgas::default(),
            recuo_prateleira: Medida::de_decimos(200),
            base: Base::Pes {
                altura: Medida::de_decimos(1000),
                recuo_rodape: Medida::de_decimos(500),
            },
            largura_travessa: Medida::de_decimos(800),
            fita: RegraFita::default(),
            limites: Limites::default(),
            puxador: PosicaoPuxador::default(),
            prateleira: FolgasPrateleira::default(),
            gaveta: ConstrucaoGaveta::default(),
            folga_de_encaixe: folga_de_encaixe_inicial(),
            regua_de_canto: regua_de_canto_inicial(),
            reforco_de_canto: reforco_de_canto_inicial(),
            correr: PadraoCorrer::default(),
        }
    }
}

/// Folgas da porta de correr, do **jeito de montar da empresa** (as medidas do fabricante
/// ficam no item de trilho do catálogo, em [`RegraTrilho`](crate::RegraTrilho)). Todas são
/// **proposta do programador, a conferir com a ficha técnica e com a marcenaria**.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct PadraoCorrer {
    /// Quanto uma folha passa sobre a vizinha (proposta: 20 mm).
    pub sobreposicao_folhas: Medida,
    /// Folga entre a folha e a face do vão, em cada lado (proposta: 2 mm).
    pub folga_lateral: Medida,
    /// Espaço entre o trilho e as peças internas recuadas (proposta: 5 mm).
    pub folga_interior: Medida,
    /// Quantas folhas a frente de correr nasce com (proposta: 2).
    pub folhas_padrao: u8,
    /// Como a frente de correr nasce: por dentro ou por fora da caixa (proposta: por dentro).
    /// Ausente no JSON vale por dentro, e por dentro não é gravado (o arquivo de antes continua
    /// igual).
    #[serde(default, skip_serializing_if = "MontagemCorrer::e_interna")]
    pub montagem_padrao: MontagemCorrer,
}

impl Default for PadraoCorrer {
    /// Proposta do programador, a conferir com a ficha técnica e com a marcenaria: folhas
    /// sobrepostas 20 mm, folga lateral de 2 mm, folga do interior de 5 mm e duas folhas.
    fn default() -> Self {
        PadraoCorrer {
            sobreposicao_folhas: Medida::de_decimos(200),
            folga_lateral: Medida::de_decimos(20),
            folga_interior: Medida::de_decimos(50),
            folhas_padrao: 2,
            montagem_padrao: MontagemCorrer::Interna,
        }
    }
}

impl PadraoCorrer {
    /// Se tem os valores iniciais (então não é gravado no arquivo).
    pub fn e_inicial(&self) -> bool {
        *self == PadraoCorrer::default()
    }
}

/// Como as peças da caixa se unem.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum JuncaoCaixa {
    MinifixCavilha,
    Cavilha,
    Parafuso,
}

/// Itens do catálogo do projeto usados por padrão pelo motor.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct ItensPadrao {
    pub minifix: Option<Id<ItemFerragem>>,
    pub cavilha: Option<Id<ItemFerragem>>,
    pub parafuso: Option<Id<ItemFerragem>>,
    pub suporte_prateleira: Option<Id<ItemFerragem>>,
    /// Tubo do cabideiro que o ponto de partida e a edição põem no vão. Fora do arquivo quando
    /// vazio (quem não usa cabideiro não muda nada).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tubo_cabideiro: Option<Id<ItemFerragem>>,
    /// Suporte do tubo do cabideiro (com o mesmo critério de [`ItensPadrao::tubo_cabideiro`]).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub suporte_cabideiro: Option<Id<ItemFerragem>>,
}

/// Fixação do fundo da caixa.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(tag = "tipo", rename_all = "snake_case")]
pub enum Fundo {
    /// Encaixado em rasgo nas laterais, base e tampo. O rasgo tem a largura (espessura) do
    /// fundo mais `folga_largura`, a `profundidade` dada, e fica a `recuo` da traseira.
    /// Contínuo, gerado pela receita, sem ferragem.
    Rasgo {
        recuo: Medida,
        profundidade: Medida,
        folga_largura: Medida,
        /// O fundo entra no rasgo a `profundidade` menos esta folga, para não bater no fundo
        /// do rasgo (proposta do programador: 1 mm).
        folga_profundidade: Medida,
    },
    /// Pregado ou parafusado por trás.
    Sobreposto,
    /// Sem fundo (decisão F4 do dono do produto): a caixa fica aberta atrás. O motor não gera a
    /// chapa de fundo nem o rasgo nas outras peças, e o vão interno vai até a traseira da caixa
    /// (balcão de pia, por exemplo, que fica aberto para a tubulação).
    SemFundo,
}

/// Como a caixa é montada.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Montagem {
    /// Laterais inteiras, base e tampo entre elas.
    LateraisInteiras,
}

/// Folgas das frentes (propostas: 3 mm entre portas, 1,5 mm em cada borda externa, 3 mm entre
/// frentes de gaveta).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Folgas {
    pub entre_portas: Medida,
    pub borda_externa: Medida,
    pub entre_gavetas: Medida,
}

impl Default for Folgas {
    fn default() -> Self {
        Folgas {
            entre_portas: Medida::de_decimos(30),
            borda_externa: Medida::de_decimos(15),
            entre_gavetas: Medida::de_decimos(30),
        }
    }
}

/// Quais bordas levam fita. A tradução de "frente" e "traseira" para C1, C2, L1 e L2 depende
/// de como o motor orienta cada peça e é feita pelo pacote `chapas`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BordasComFita {
    Nenhuma,
    /// Só a borda que fica para a frente do móvel.
    SoFrente,
    /// Todas menos a borda que fica para a traseira (três bordas).
    TodasMenosTraseira,
    /// As quatro bordas.
    Todas,
}

/// Quais bordas levam fita numa peça em pé que não tem borda de frente nem de traseira (o
/// rodapé, as peças da caixa da gaveta). "Cima" é a borda de cima da peça montada; as
/// "pontas" são as duas bordas verticais.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BordasDePainel {
    Nenhuma,
    /// Só a borda de cima.
    SoCima,
    /// A borda de cima e as duas pontas (todas menos a de baixo).
    CimaEPontas,
    /// As quatro bordas.
    Todas,
}

/// Regra de fita por papel (proposta: frentes nas 4 bordas, caixa só na borda da frente,
/// lateral à vista em 3 bordas; fita de 1 mm ou mais desconta da medida de corte).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct RegraFita {
    pub frentes: BordasComFita,
    pub caixa: BordasComFita,
    pub lateral_a_vista: BordasComFita,
    /// Rodapé (fita das frentes; proposta do programador: em cima e nas pontas).
    pub rodape: BordasDePainel,
    /// Laterais, contrafrente e traseira da gaveta (fita da caixa; proposta do programador:
    /// só em cima).
    pub pecas_gaveta: BordasDePainel,
    /// A espessura da fita é descontada da medida de corte quando for maior ou igual a este
    /// valor. `None` = nunca desconta.
    pub desconta_a_partir_de: Option<Medida>,
}

impl Default for RegraFita {
    fn default() -> Self {
        RegraFita {
            frentes: BordasComFita::Todas,
            caixa: BordasComFita::SoFrente,
            lateral_a_vista: BordasComFita::TodasMenosTraseira,
            rodape: BordasDePainel::CimaEPontas,
            pecas_gaveta: BordasDePainel::SoCima,
            desconta_a_partir_de: Some(Medida::de_decimos(10)),
        }
    }
}

/// Vão livre máximo de prateleira para uma espessura de chapa.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct VaoMaximoPrateleira {
    pub espessura: Medida,
    pub vao_maximo: Medida,
}

/// Limites das verificações de fabricação.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Limites {
    /// Furo mais perto da borda que isto é aviso (proposta: 8 mm).
    pub distancia_minima_furo_borda: Medida,
    /// Num furo de borda, o material que precisa sobrar de cada lado do furo, na espessura da
    /// chapa (proposta do programador: 3 mm).
    pub sobra_minima_furo_borda: Medida,
    /// Vão máximo de prateleira por espessura (proposta: 900 mm em 15 mm, 1000 mm em 18 mm).
    /// Para uma espessura fora da lista vale a maior espessura listada que não passa dela.
    pub vao_maximo_prateleira: Vec<VaoMaximoPrateleira>,
    /// Porta mais larga que isto é aviso (proposta: 600 mm).
    pub largura_maxima_porta: Medida,
    /// Menor medida que o fornecedor de corte corta. `None` enquanto o fornecedor não for
    /// consultado (pendência do Felipe).
    pub medida_minima_peca: Option<Medida>,
    /// Espessura mínima de uma peça que vira chapa na importação de um modelo 3D; o que for
    /// mais fino entra como decoração (proposta do programador: 3 mm). Maior que zero. Ausente
    /// no JSON (projeto antigo) vale o padrão.
    #[serde(default = "espessura_minima_chapa_padrao")]
    pub espessura_minima_chapa: Medida,
    /// Espessura máxima de uma peça que vira chapa na importação; o que for mais grosso (um
    /// cubo, um bloco) entra como decoração (proposta do programador: 40 mm). Não menor que a
    /// mínima. Ausente no JSON (projeto antigo) vale o padrão.
    #[serde(default = "espessura_maxima_chapa_padrao")]
    pub espessura_maxima_chapa: Medida,
}

fn espessura_minima_chapa_padrao() -> Medida {
    Medida::de_decimos(30)
}

fn espessura_maxima_chapa_padrao() -> Medida {
    Medida::de_decimos(400)
}

impl Default for Limites {
    fn default() -> Self {
        Limites {
            distancia_minima_furo_borda: Medida::de_decimos(80),
            sobra_minima_furo_borda: Medida::de_decimos(30),
            vao_maximo_prateleira: vec![
                VaoMaximoPrateleira {
                    espessura: Medida::de_decimos(150),
                    vao_maximo: Medida::de_decimos(9000),
                },
                VaoMaximoPrateleira {
                    espessura: Medida::de_decimos(180),
                    vao_maximo: Medida::de_decimos(10000),
                },
            ],
            largura_maxima_porta: Medida::de_decimos(6000),
            medida_minima_peca: None,
            espessura_minima_chapa: espessura_minima_chapa_padrao(),
            espessura_maxima_chapa: espessura_maxima_chapa_padrao(),
        }
    }
}

impl Limites {
    /// Vão máximo de prateleira para a espessura: o da maior espessura listada que não passa
    /// de `espessura`. `None` se a espessura for menor que todas as listadas.
    pub fn vao_maximo_para(&self, espessura: Medida) -> Option<Medida> {
        self.vao_maximo_prateleira
            .iter()
            .filter(|v| v.espessura <= espessura)
            .max_by_key(|v| v.espessura)
            .map(|v| v.vao_maximo)
    }
}

/// Posição do puxador na porta.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PuxadorPorta {
    /// No canto oposto ao das dobradiças.
    CantoOpostoADobradica,
}

/// Posição do puxador na frente de gaveta.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PuxadorGaveta {
    /// Centralizado na frente.
    Centralizado,
}

/// Posição padrão do puxador.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct PosicaoPuxador {
    pub porta: PuxadorPorta,
    pub gaveta: PuxadorGaveta,
    /// Na porta, distância do eixo do puxador às bordas do canto (proposta do programador:
    /// 50 mm).
    pub distancia_da_borda: Medida,
    /// Em porta alta, o centro do puxador não fica mais alto que isto, medido do chão
    /// (proposta: 1000 mm). `None` = sem limite (o puxador fica a `distancia_da_borda` da borda
    /// de cima, como numa porta baixa).
    pub altura_maxima_porta: Option<Medida>,
}

impl Default for PosicaoPuxador {
    fn default() -> Self {
        PosicaoPuxador {
            porta: PuxadorPorta::CantoOpostoADobradica,
            gaveta: PuxadorGaveta::Centralizado,
            distancia_da_borda: Medida::de_decimos(500),
            altura_maxima_porta: Some(Medida::de_decimos(10000)),
        }
    }
}

/// Folgas da prateleira regulável.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct FolgasPrateleira {
    /// Folga de cada lado entre a prateleira e a lateral ou divisória (proposta do
    /// programador: 1 mm).
    pub lateral: Medida,
    /// Folga entre a prateleira e a face da frente do fundo (proposta do programador: zero).
    pub fundo: Medida,
}

impl Default for FolgasPrateleira {
    fn default() -> Self {
        FolgasPrateleira {
            lateral: Medida::de_decimos(10),
            fundo: Medida::ZERO,
        }
    }
}

/// Como o fundo da gaveta é preso à caixa da gaveta.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FixacaoFundoGaveta {
    /// Pregado por baixo das laterais, da contrafrente e da traseira.
    PregadoPorBaixo,
}

/// Construção da caixa da gaveta dentro do vão (propostas do programador).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct ConstrucaoGaveta {
    /// A caixa da gaveta começa este tanto acima da borda de baixo da frente (20 mm).
    pub recuo_baixo: Medida,
    /// A caixa da gaveta termina este tanto abaixo da borda de cima da frente (25 mm).
    pub recuo_cima: Medida,
    /// Distância mínima entre a caixa da gaveta e o fundo ou o topo do vão (5 mm).
    pub folga_vao: Medida,
    /// Altura mínima da caixa da gaveta (60 mm: cabe a corrediça de 45 mm sobre o fundo).
    pub altura_minima: Medida,
    pub fundo: FixacaoFundoGaveta,
}

impl Default for ConstrucaoGaveta {
    fn default() -> Self {
        ConstrucaoGaveta {
            recuo_baixo: Medida::de_decimos(200),
            recuo_cima: Medida::de_decimos(250),
            folga_vao: Medida::de_decimos(50),
            altura_minima: Medida::de_decimos(600),
            fundo: FixacaoFundoGaveta::PregadoPorBaixo,
        }
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn regua_sem_campo_e_congelada_em_50_mm_e_separada_do_valor_de_fabrica() {
        assert_eq!(REGUA_DE_CANTO_SEM_CAMPO, Medida::de_mm(50.0).unwrap());
        assert_eq!(regua_de_canto_sem_campo(), Medida::de_mm(50.0).unwrap());
        // O `Default` usa o de fábrica (que pode mudar), e o campo ausente lê a constante.
        assert_eq!(
            PadraoConstrutivo::default().regua_de_canto,
            regua_de_canto_inicial()
        );
    }

    #[test]
    fn limites_de_espessura_tem_padrao_de_3_a_40_mm() {
        let l = Limites::default();
        assert_eq!(l.espessura_minima_chapa, Medida::de_decimos(30));
        assert_eq!(l.espessura_maxima_chapa, Medida::de_decimos(400));
    }

    #[test]
    fn limites_de_espessura_ida_e_volta_e_projeto_antigo() {
        let l = Limites {
            espessura_minima_chapa: Medida::de_decimos(60),
            espessura_maxima_chapa: Medida::de_decimos(300),
            ..Limites::default()
        };
        let texto = serde_json::to_string(&l).unwrap();
        assert!(texto.contains("\"espessura_minima_chapa\":6.0"), "{texto}");
        let volta: Limites = serde_json::from_str(&texto).unwrap();
        assert_eq!(volta, l);

        // Um projeto gravado antes dos campos existirem abre com os padrões.
        let mut v = serde_json::to_value(Limites::default()).unwrap();
        let objeto = v.as_object_mut().unwrap();
        objeto.remove("espessura_minima_chapa");
        objeto.remove("espessura_maxima_chapa");
        let antigo: Limites = serde_json::from_value(v).unwrap();
        assert_eq!(antigo, Limites::default());
    }

    #[test]
    fn vao_maximo_por_espessura() {
        let l = Limites::default();
        assert_eq!(
            l.vao_maximo_para(Medida::de_decimos(150)),
            Some(Medida::de_decimos(9000))
        );
        assert_eq!(
            l.vao_maximo_para(Medida::de_decimos(160)),
            Some(Medida::de_decimos(9000))
        );
        assert_eq!(
            l.vao_maximo_para(Medida::de_decimos(250)),
            Some(Medida::de_decimos(10000))
        );
        assert_eq!(l.vao_maximo_para(Medida::de_decimos(60)), None);
    }
}
