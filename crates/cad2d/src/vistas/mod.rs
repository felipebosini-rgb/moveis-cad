//! Vistas geradas do modelo: planta, elevação de parede, corte simples e detalhe de móvel.
//!
//! **A vista é calculada, não gravada.** Cada função daqui lê o [`Projeto`] (paredes, aberturas,
//! móveis e chapas, o mesmo modelo que o 3D mostra: nada de conversão de ida e volta) e devolve
//! um [`Documento2D`] novo com camadas nomeadas (`AX-PAREDE`, `AX-ABERTURA`, `AX-MOVEL`,
//! `AX-COTA`, `AX-TEXTO`...). Mudar o modelo e gerar de novo dá a vista nova; as linhas geradas
//! nunca entram no `.axarq`. Desde o formato v4 o que se grava é só a *definição* da vista
//! (`modelo::DefinicaoDeVista`: tipo, escala, nome) e o que o usuário desenha por cima dela. Todas as medidas são em mm e o documento sai em
//! mm (`$INSUNITS` 4).
//!
//! # Garantias
//!
//! - **Determinismo.** Mesma entrada, mesmo documento, byte a byte (nenhum sorteio, nenhuma
//!   ordem de tabela hash na saída, nenhum relógio).
//! - **`Id` estáveis.** O `Id` de cada entidade deriva do `Id` do objeto do modelo, do tipo de
//!   vista e de um papel dentro do objeto ([`ids`](self)): regerar a vista mantém os `Id` (a
//!   seleção e as ligações de cota não se perdem). O contorno de uma parede é a exceção
//!   esperada: se uma abertura nova divide a parede em peças, os pedaços do contorno ganham
//!   `Id` novos.
//! - **Sem pânico.** Número que não é finito (NaN, infinito), objeto sem corpo, abertura fora da
//!   parede e referência que não existe viram [`AvisoDaVista`] e o objeto fica de fora.
//! - **Tetos** ([`LimitesDaVista`]), por contagem de objetos e de trabalho (nunca por relógio,
//!   que não existe no navegador): passando deles a vista sai parcial, com aviso.
//!
//! # Convenções de desenho
//!
//! Estão em `docs/cad2d-rastreio.md` ("Etapa 4B"). Em resumo: parede cortada com contorno
//! grosso e hachura diagonal; junção de canto em esquadria e em T por encosto, sem linha entre
//! as paredes; porta com folha aberta a 90 graus e arco de giro; janela com três linhas; móvel
//! em contorno, com a frente marcada.

mod arquitetura;
mod avaliador;
mod construtor;
mod cotagem;
mod dxf;
mod edicao;
mod eletroduto;
mod estilo;
mod forro_piso;
mod geo;
mod ids;
mod legenda;
mod ligar_cota;
pub(crate) mod marcenaria;
pub(crate) mod movel;
#[cfg(test)]
mod no_de_paredes_teste;
mod obra;
mod parede;
mod planta;
mod pontos;
mod religar;
pub mod rotulos;
mod svg;
mod vertical;

pub use avaliador::ProjecaoDaVista;
pub use construtor::{ESTILO_DE_COTA, ESTILO_DE_COTA_LIVRE, camadas};
// As camadas `AX-*` (nome, cor ACI, tipo de linha, espessura em centésimos de mm), para o teste da
// tabela de penas "Axiordos ABNT" conferir que elas já estão na série da NBR 8403.
#[cfg(test)]
pub(crate) use construtor::CAMADAS as CAMADAS_DAS_VISTAS;
pub(crate) use planta::{
    FalhaDaProjecao, area_da_projecao_das_paredes, nivel_de_planta_da_parede, nivel_mais_baixo,
    pontos_do_nivel,
};

use modelo::{Ambiente, Documento2D, Entidade2D, Id, IdQualquer, Nivel, PontoPlanta};

pub use arquitetura::{
    CAMADA_REF_TERRENO, gerar_cobertura, gerar_fachada, gerar_situacao, nome_da_fachada,
};
pub use dxf::para_dxf;
pub use edicao::{
    FrontalDeEdicao, PecaNaFrontal, TuboNaFrontal, gerar_frontal_de_edicao,
    gerar_frontal_de_edicao_do_trecho,
};
pub use estilo::{
    desenho_da_vista_preparado, papel_para_modelo, preparar_cota_livre, preparar_desenho_da_vista,
};
pub use forro_piso::{gerar_paginacao_de_piso, gerar_planta_de_forro, grade_no_poligono};
pub use ligar_cota::{desenho_livre_religado, ligacao_do_ponto_na_planta, soltar_cotas_arrastadas};
pub use marcenaria::{
    LINHAS_POR_PAGINA_DO_QUADRO, chapas_com_ficha, gerar_detalhe_de_marcenaria,
    paginas_do_quadro_de_ferragens, paginas_do_quadro_de_pecas,
};
pub use parede::TOLERANCIA_DE_JUNCAO;
pub use planta::{gerar_planta, gerar_planta_com_caixas_p99, gerar_planta_do_caderno};
pub use religar::religar_cotas;
pub use svg::para_svg;
pub use vertical::{Olhar, gerar_corte, gerar_detalhe_do_movel, gerar_elevacao};

/// De que parte do modelo se gera a planta.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Escopo {
    /// Um ambiente: as paredes, aberturas e móveis dele. As paredes dos outros ambientes do
    /// mesmo nível não são desenhadas, mas contam para a junção (a ponta de uma parede que
    /// encosta numa parede de outro ambiente se ajusta a ela).
    Ambiente(Id<Ambiente>),
    /// Um nível inteiro (`None` = o nível implícito, dos ambientes sem nível).
    Nivel(Option<Id<Nivel>>),
    /// O prédio inteiro (corte do prédio, D7): paredes, lajes e móveis de todos os níveis, cada um
    /// na sua cota absoluta. Só o corte aceita este escopo.
    Predio,
}

/// Como se hachura a parede cortada.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EstiloDeHachura {
    /// Linhas diagonais a 45 graus (a parede de fase `demolir` usa 135 graus; `construir`, sólida).
    Diagonal,
    /// Sólida (preenchimento cheio).
    Solida,
    /// Só o contorno.
    Nenhuma,
}

/// Tetos de uma vista. Passando de qualquer um, a vista sai parcial com um aviso
/// ([`CodigoDeAviso::LimiteDeObjetos`], [`LimiteDeEntidades`](CodigoDeAviso::LimiteDeEntidades)
/// ou [`LimiteDeTrabalho`](CodigoDeAviso::LimiteDeTrabalho)).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LimitesDaVista {
    /// Paredes por nível (as primeiras por `Id`).
    pub max_paredes: usize,
    /// Móveis por vista.
    pub max_moveis: usize,
    /// Entidades do documento gerado (incluídas as cotas; o bloco `*D` de cada cota não conta).
    pub max_entidades: usize,
    /// Cotas automáticas.
    pub max_cotas: usize,
    /// Comparações aresta x aresta do contorno da união das paredes.
    pub max_trabalho: u64,
}

impl Default for LimitesDaVista {
    fn default() -> Self {
        LimitesDaVista {
            max_paredes: 20_000,
            max_moveis: 20_000,
            max_entidades: 300_000,
            max_cotas: 20_000,
            max_trabalho: 50_000_000,
        }
    }
}

/// Como a planta escreve a etiqueta de cada cômodo (D7). A planta da tela e a de marcenaria usam
/// `Ambiente` (o de antes do caderno); só as pranchas do caderno (ver `prancha::vista`) usam as
/// etiquetas novas.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EtiquetasDeComodo {
    /// Padrão: o nome do ambiente (e a área do cômodo dele, se houver), sem nível nem piso.
    Ambiente,
    /// Nome do cômodo (ou do ambiente, quando não há cômodo), área, nível e piso.
    Caderno,
    /// Planta de piso do caderno: só o nome do cômodo e o acabamento do piso (ou A DEFINIR).
    PisoDoCaderno,
    /// Só o nome dos ambientes do nível que não têm cômodo nenhum nele. Os cômodos não levam
    /// etiqueta: quem os nomeia é a tela do croqui (nome e área de cada cômodo), e assim um
    /// ambiente dividido em dois cômodos não fica sem nome. Não há cotas, aberturas nem legenda
    /// nesse modo: o que a planta escreve fora daqui não muda.
    SoAmbienteSemComodo,
}

/// Ponto onde o rótulo de um cômodo (nome e área) vai: o mesmo `ponto_interno` que a planta usa,
/// para a tela do croqui escrever no mesmo lugar que o desenho. `folga_minima` é a altura do texto,
/// em mm.
pub fn ponto_da_etiqueta(contorno: &[PontoPlanta], folga_minima: f64) -> (f64, f64) {
    arquitetura::ponto_interno(contorno, folga_minima)
}

/// Parâmetros das vistas.
#[derive(Clone, Debug, PartialEq)]
pub struct ParametrosVista {
    /// Denominador da escala de impressão (50 = 1:50). Texto, setas, hachura e espaçamento das
    /// cotas valem em mm de papel e são multiplicados por ele. Valor que não é finito ou não é
    /// positivo vale 50.
    pub escala: f64,
    /// Altura do plano de corte da planta, em mm acima do piso do nível (NBR 6492, em termos
    /// gerais: 1,50 m). Móvel que começa acima dele é desenhado tracejado.
    pub altura_de_corte: f64,
    pub hachura: EstiloDeHachura,
    /// Desenha o eixo de cada parede (camada `AX-EIXO`).
    pub eixos: bool,
    /// Escreve o nome do móvel dentro do contorno dele.
    pub nomes_dos_moveis: bool,
    /// Desenha os móveis do escopo. Padrão: sim. A planta baixa do caderno sai sem eles (D7).
    pub moveis: bool,
    /// Legenda da planta do caderno (D7, itens 4 e 5): o que ela lista. `None` = sem legenda.
    pub legenda: Option<modelo::ConteudoDaPlanta>,
    /// O que a planta de instalações mostra: que pontos desenha, e se leva eletrodutos e textos (E2).
    /// `None` = todos os pontos, sem eletroduto nem texto extra. `gerar_planta_do_caderno` põe o conteúdo.
    pub instalacoes: Option<modelo::ConteudoDaPlanta>,
    /// Gera as cotas automáticas (camada `AX-COTA`, ligadas aos objetos do projeto).
    pub cotas: bool,
    /// Escreve o título ("ELEVAÇÃO" e "ESC. 1:n") dentro do desenho das vistas verticais. A
    /// prancha desliga: ela escreve o nome da vista e a escala embaixo de cada janela, para
    /// qualquer tipo de vista (a planta também), e o título do gerador duplicaria.
    pub titulo: bool,
    pub limites: LimitesDaVista,
    /// Etiqueta de cada cômodo (D7). Padrão: a de antes do caderno (`Ambiente`). O caderno liga as
    /// etiquetas novas nas pranchas dele.
    pub etiquetas: EtiquetasDeComodo,
    /// Balão com o número de cada peça nas vistas de marcenaria. A prancha liga (M4b).
    pub baloes: bool,
}

impl Default for ParametrosVista {
    fn default() -> Self {
        ParametrosVista {
            escala: 50.0,
            altura_de_corte: 1500.0,
            hachura: EstiloDeHachura::Diagonal,
            eixos: false,
            nomes_dos_moveis: true,
            moveis: true,
            legenda: None,
            instalacoes: None,
            cotas: true,
            titulo: true,
            limites: LimitesDaVista::default(),
            etiquetas: EtiquetasDeComodo::Ambiente,
            baloes: false,
        }
    }
}

impl ParametrosVista {
    /// A escala, ou 50 se o valor não serve.
    pub fn escala_valida(&self) -> f64 {
        if self.escala.is_finite() && self.escala > 0.0 {
            self.escala
        } else {
            50.0
        }
    }
}

/// O tipo de problema que um aviso conta.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum CodigoDeAviso {
    /// O ambiente, o nível, a parede ou o móvel pedido não existe.
    ObjetoInexistente,
    /// Número que não é finito (NaN ou infinito) ou fora do limite de 1.000 km.
    NumeroNaoFinito,
    /// Parede de comprimento ou espessura zero.
    ParedeSemCorpo,
    /// Abertura que não tem trecho dentro da parede.
    AberturaSemTrecho,
    /// Móvel sem nenhuma chapa com corpo.
    MovelSemChapas,
    /// Móvel inclinado (rotação que não é só em torno de Z): desenhado pela caixa envolvente.
    MovelInclinado,
    /// Junção de ângulo agudo demais, paralela, ou parede curta demais.
    JuncaoAguda,
    /// Mais objetos que o teto.
    LimiteDeObjetos,
    /// Mais entidades que o teto.
    LimiteDeEntidades,
    /// O trabalho do contorno das paredes passou do teto.
    LimiteDeTrabalho,
    /// Ligação de cota a um objeto que não existe mais (ou ponto que não se calcula): a ponta
    /// ficou solta.
    LigacaoSolta,
    /// Ligação de cota que não se pôde avaliar **agora** porque a projeção do desenho não vale
    /// (a parede da elevação não existe, o corte não tem comprimento, o desenho é de outro tipo
    /// de vista): o objeto pode estar lá, então a ligação **foi mantida** e a cota não mexeu.
    LigacaoNaoAvaliavel,
    /// Cota que não pôde ser gerada.
    CotaNaoGerada,
    /// Etiqueta que não coube a até 30 mm de papel da âncora: ficou no lugar, sobre o desenho (R11).
    EtiquetaSemLugar,
    /// Etiqueta de cômodo que não coube nem quebrada em linhas e saiu reduzida (T2 da 3ª revisão do
    /// PR 142): diz o que ficou de fora. O "A DEFINIR" nunca sai na redução.
    EtiquetaReduzida,
    /// A definição da vista não pode ser gerada (a elevação de uma parede paralela à direção
    /// pedida, por exemplo); a vista sai vazia.
    VistaInvalida,
    /// A vista do corte 3D saiu sem nenhuma linha (nada do lado que fica do plano).
    VistaVazia,
    /// Um objeto do corte 3D ficou de fora da vista (a malha dele não serve: número que não é finito, índice fora
    /// da lista). O aviso dá o nome do objeto; o resto da vista sai.
    MalhaIgnorada,
    /// O conteúdo de marcenaria pedido ainda não é desenhado nesta versão (D8, M1a): a vista sai
    /// vazia, e a prancha a mostra como indisponível, com este aviso como motivo. Some quando o
    /// conteúdo entrar (M1b a M7).
    AindaNaoDisponivel,
    /// Quadro da marcenaria com dado a definir: a célula sai com "A DEFINIR". Um aviso por vista; ele diz
    /// quantas linhas da folha estão nessa situação, quando há alguma. Sem número no móvel, sai sempre,
    /// mesmo sem linha pendente.
    DadoADefinir,
    /// Texto de Material ou de Fita que não coube na coluna do quadro de peças e saiu cortado com "…":
    /// o aviso lista as peças da folha.
    TextoCortado,
    /// Peça inclinada, ou com recorte que a regra de tapar não conhece, tem peça atrás com a caixa
    /// sobreposta: a linha que ela deveria esconder ficou visível (M1b). Um aviso por vista.
    LinhaNaoOcultada,
    /// Chapa com número inválido ou sem corpo, ou tubo de cabideiro sem suporte, que ficou fora do
    /// desenho (D8, M2 e M3).
    PecaNaoDesenhada,
    /// Alguma medida ficou fora das cadeias: peça inclinada, ponta sem chapa, ou cadeias diferentes
    /// demais (D8, M2 e M3).
    CotasIncompletas,
    /// Chapa cortada desenhada sem o rasgo ou o rebaixo (D8, M3).
    SecaoSimplificada,
}

/// Um aviso estruturado da geração de uma vista.
#[derive(Clone, Debug, PartialEq)]
pub struct AvisoDaVista {
    pub codigo: CodigoDeAviso,
    /// O objeto do modelo a que o aviso se refere, se houver.
    pub objeto: Option<IdQualquer>,
    /// A mensagem, em português.
    pub mensagem: String,
}

/// Uma vista gerada.
#[derive(Clone, Debug, PartialEq)]
pub struct Vista {
    pub documento: Documento2D,
    pub avisos: Vec<AvisoDaVista>,
    /// Quantas paredes, aberturas, móveis e cotas entraram.
    pub paredes: usize,
    pub aberturas: usize,
    pub moveis: usize,
    pub cotas: usize,
    /// De qual objeto do modelo veio cada entidade do documento (o `uuid` que deu o `Id` da
    /// entidade). Só a planta (`gerar_planta`) preenche; nas vistas de marcenaria, só o texto de cada
    /// balão que foi mesmo desenhado, com a chapa dele; nas outras fica vazio. A tela da planta usa isso
    /// para que um clique numa entidade gerada selecione o objeto do modelo. A tela ainda não usa isso
    /// nas vistas de marcenaria: o clique nelas não seleciona a peça.
    pub origens: std::collections::BTreeMap<Id<Entidade2D>, modelo::Uuid>,
}
