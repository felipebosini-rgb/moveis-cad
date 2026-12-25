//! **Inserir pela elevação**, lado do editor (PR B): a peça-fantasma na posição do cursor, os
//! realces que a elevação desenha por cima da frontal e os campos Abaixo/Acima (Esquerda/Direita).
//! **Sem tela e sem janela**: o pacote `app` só traduz mouse, teclado e texto digitado em chamadas
//! da [`Sessao`](crate::Sessao).
//!
//! A conta (vãos, posição, limites) é do pacote `chapas`, em `chapas::insercao`, que o Windows e o
//! iPad compartilham. Este módulo a reexporta, para os caminhos antigos continuarem valendo.

pub use chapas::insercao::{
    Entrada, FOLGA_MINIMA, FerramentaDaElevacao, ItensDoVao, Lado, PrateleiraNoVao, Retangulo,
    VaoNaElevacao, conferir_posicao, texto_da_medida, vao_sob,
};

/// A peça-fantasma: onde a chapa nova ficaria.
#[derive(Clone, Debug, PartialEq)]
pub struct Fantasma {
    /// O vão em que ela entraria.
    pub no: u32,
    pub ferramenta: FerramentaDaElevacao,
    /// O retângulo dela no desenho.
    pub retangulo: Retangulo,
    /// A posição respeita os limites? (A tela desenha de outra cor se não.)
    pub valido: bool,
}

/// O que a elevação desenha por cima da frontal para a inserção: o vão sob o mouse, os vãos
/// escolhidos com Ctrl+clique, o vão fixado como alvo e a peça-fantasma.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct RealceDeInsercao {
    pub sob_o_mouse: Option<Retangulo>,
    pub escolhidos: Vec<Retangulo>,
    /// O vão fixado como alvo dos campos, quando não é o realçado nem há vãos escolhidos: o
    /// desenho o contorna tracejado, para a pessoa ver onde o Enter vai agir.
    pub alvo_fixado: Option<Retangulo>,
    pub fantasma: Option<Fantasma>,
    /// O vão escolhido pelo último clique na elevação (o do botão do cabideiro): contorno sem
    /// preenchimento. Vale com Selecionar também.
    pub vao_escolhido: Option<Retangulo>,
}

impl RealceDeInsercao {
    /// Não há nada a desenhar.
    pub fn esta_vazio(&self) -> bool {
        self.sob_o_mouse.is_none()
            && self.escolhidos.is_empty()
            && self.alvo_fixado.is_none()
            && self.fantasma.is_none()
            && self.vao_escolhido.is_none()
    }
}

/// O que os campos da faixa mostram.
#[derive(Clone, Debug, PartialEq)]
pub struct CamposDaElevacao {
    pub ferramenta: FerramentaDaElevacao,
    /// Os rótulos dos campos; `None` na ferramenta sem medida.
    pub rotulos: Option<(&'static str, &'static str)>,
    /// O que cada campo mostra (vazio sem vão alvo).
    pub textos: (String, String),
    /// O campo que a pessoa digitou (o outro foi calculado). `None`: os dois vêm do cursor.
    pub digitando: Option<Lado>,
    /// A posição mostrada respeita os limites?
    pub valido: bool,
    /// O que dizer embaixo: a dica da ferramenta ou o porquê de a posição estar recusada.
    pub dica: String,
    /// Quantos vãos estão escolhidos com Ctrl+clique (o botão "Aplicar às selecionadas").
    pub escolhidos: usize,
}
