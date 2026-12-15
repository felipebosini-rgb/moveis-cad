//! O que a tela desenha a cada quadro, **por valor** e sem tocar no projeto: as primitivas do
//! `cad2d::exibicao` (do desenho livre e da vista gerada) e as camadas de retorno visual (marcador
//! da captura, elástico, prévia do comando, caixa de seleção, alças, campos da entrada dinâmica).
//!
//! As [`Exibicao`]s vêm em `Arc`: são as do cache, refeitas só quando o modelo muda. A tela as
//! desenha e **não as modifica**. Tudo o mais é cópia barata (poucas dezenas de itens).

use std::sync::Arc;

use cad2d::captura::TipoCaptura;
use cad2d::edicao::TipoAlca;
use cad2d::exibicao::Exibicao;
use modelo::{Entidade2D, Id, Ponto2D};

use super::maquina::Segmento;
use super::modos::CampoDinamico;
use super::visao::Visao;

/// O marcador da captura de pontos: onde, de que tipo (a tela desenha a forma e o rótulo).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct MarcadorDeCaptura {
    pub tipo: TipoCaptura,
    pub ponto: Ponto2D,
}

impl MarcadorDeCaptura {
    /// O nome do tipo em português ("Ponta", "Ponto médio"...), para o rótulo junto do marcador.
    pub fn rotulo(&self) -> &'static str {
        self.tipo.nome()
    }
}

/// A caixa de seleção por arrasto: janela (contorno cheio, azul) ou cruzamento (tracejado, verde).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CaixaDeSelecao {
    pub a: Ponto2D,
    pub b: Ponto2D,
    pub cruzada: bool,
}

/// Uma alça (grip) visível.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct AlcaVisivel {
    pub ponto: Ponto2D,
    pub tipo: TipoAlca,
    /// É a alça sob o cursor (a tela a pinta "quente").
    pub quente: bool,
}

/// A grade visível (F7): pontos a cada `passo` unidades a partir da origem.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct GradeVisivel {
    pub origem: Ponto2D,
    pub passo: f64,
}

/// Tudo o que a tela precisa para um quadro.
#[derive(Clone, Debug)]
pub struct Quadro {
    pub visao: Visao,
    /// A vista gerada do modelo (somente leitura), atrás do desenho livre. `None` se o seletor está
    /// em "Desenho livre".
    pub fundo: Option<Arc<Exibicao>>,
    /// O desenho de referência (DWG importado, terreno) por trás do `fundo`, esmaecido. `None`
    /// com `REF OFF` ou fora da vista gerada. Não é pego pela seleção nem pela captura.
    pub referencia: Option<Arc<Exibicao>>,
    /// O desenho livre (o que se edita).
    pub desenho: Arc<Exibicao>,
    pub selecionadas: Vec<Id<Entidade2D>>,
    /// As entidades da vista gerada que são de objetos do modelo selecionados (a seleção da sessão,
    /// a mesma da vista 3D): a tela as destaca no fundo.
    pub destacadas_do_modelo: Vec<Id<Entidade2D>>,
    /// A entidade sob a mira (o destaque antes de clicar).
    pub destaque: Option<Id<Entidade2D>>,
    /// Com o ciclo de seleção ligado (Ctrl+W), os objetos sob a mira, de cima para baixo (a tela
    /// mostra a lista). O clique repetido no mesmo ponto os percorre.
    pub sob_a_mira: Vec<Id<Entidade2D>>,
    pub marcador: Option<MarcadorDeCaptura>,
    /// A linha elástica do último ponto ao cursor.
    pub elastico: Option<Segmento>,
    /// A prévia do que o comando vai fazer até o cursor.
    pub previa: Vec<Segmento>,
    pub caixa: Option<CaixaDeSelecao>,
    pub alcas: Vec<AlcaVisivel>,
    pub campos: Vec<CampoDinamico>,
    pub grade: Option<GradeVisivel>,
    /// O pedido de agora (`Próximo ponto ou [Desfazer]:`).
    pub prompt: String,
    pub cursor: Option<Ponto2D>,
    /// O que a geração da vista avisou (limites, ligações soltas...).
    pub avisos: Vec<String>,
}
