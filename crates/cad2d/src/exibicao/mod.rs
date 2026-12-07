//! A exibição: o documento transformado em **primitivas de desenho independentes de tela**.
//!
//! Este módulo faz o que a "lista do que a tela desenha" do programa original fazia: percorre o
//! modelo (ou uma folha do papel), resolve camada, cor, espessura e tipo de linha, entra nos
//! blocos com a matriz de cada inserção e devolve uma lista plana de [`Primitiva`]s em
//! coordenadas do desenho. Não usa Slint, wgpu nem o sistema operacional (compila para `wasm`).
//! Quem desenha na tela (ou gera PDF) só precisa de segmentos, arcos, polígonos cheios e linhas
//! de texto; para uma tela que só sabe desenhar segmentos e triângulos, [`Desenho`] liga as
//! curvas, as hachuras e as letras (contornos da [`fonte`](crate::fonte)) em segmentos e
//! triângulos.
//!
//! # O que é desenhado
//!
//! - **Cotas**: o bloco `*D` da cota (parte A) já está nas coordenadas do desenho; a exibição só o
//!   percorre. Cota sem bloco não aparece. Cota marcada como desatualizada não é refeita aqui
//!   (a exibição só lê o documento): use [`cotas::atualizar_cotas`](crate::cotas::atualizar_cotas)
//!   antes, ou [`Exibicao::montar_atualizando`].
//! - **Inserção de bloco**: base, escala, giro e posição; escala negativa espelha; aninhada até
//!   [`NIVEL_MAXIMO`] níveis; bloco que insere a si mesmo é cortado, com aviso. Os atributos
//!   visíveis (opção 1 = invisível) saem com a cor da inserção quando são "por bloco".
//! - **Camadas**: congelada some (também na inserção); desligada some, menos a inserção, a cota e
//!   a janela, cujo conteúdo na camada 0 do bloco some (herda a camada) e o de outra camada fica;
//!   o que está na camada `0` dentro do bloco assume a camada da inserção (caso C6 da
//!   especificação); camada congelada só numa janela do papel some só nela; `Defpoints` não
//!   desenha pontos.
//! - **Cor**: por camada, por bloco (a da inserção), ACI (paleta em [`rgb_do_aci`]) e cor
//!   verdadeira. **Espessura**: por camada, por bloco ou a padrão (0,25 mm).
//! - **Tipo de linha**: o da entidade, ou o da camada, ou o do bloco; os traços e espaços do
//!   [`TipoLinha`](crate::documento::TipoLinha) vêm do documento, multiplicados por `$LTSCALE`
//!   e pela escala da entidade (ver [`tracejado`]). Vale para linha, arco, círculo, polilinha,
//!   ponto e chamada.
//! - **Polilinha**: reta e arco pelo bojo, largura (constante ou por vértice) vira polígono
//!   cheio. **Sólido** de 3 ou 4 cantos, na ordem 1, 2, 4, 3. **Ponto**: um segmento de
//!   comprimento zero.
//! - **Texto simples** (alinhamentos, alinhado e ajustado) e **MTEXT** (códigos de formato, quebra
//!   de linha, anexos, empilhado) ficam em [`mtexto`]; os trechos de texto levam a largura e a
//!   altura medidas pela fonte.
//! - **Hachura**: sólida (polígono com anéis, regra par-ímpar) ou de padrão (linhas recortadas
//!   pelos contornos), com ilhas pelo estilo do grupo 75 (ver [`hachura`]).
//! - **Chamada (LEADER)**: os segmentos da chamada e uma seta cheia na primeira ponta.
//! - **Espaço do papel**: [`Exibicao::montar_folha`] mostra as entidades da folha e, em cada
//!   janela, o modelo na escala dela, girado e recortado pelo retângulo ou pelo contorno (ver
//!   [`janelas`]).
//! - **Não desenhado, com aviso**: entidade com extrusão diferente de (0, 0, 1); hachura sem
//!   contorno ou sem linhas; as entidades guardadas (ELLIPSE, SPLINE, 3DFACE, RAY, XLINE, TRACE).
//!
//! # Limites contra entrada ruim
//!
//! Um bloco que insere muitos blocos, que inserem muitos blocos (a conta cresce com a potência
//! do aninhamento), um contorno de poucos vértices com bojo grande, uma hachura de espaçamento
//! minúsculo ou um texto enorme não podem travar nem esgotar a memória. Cada um dos tetos abaixo
//! corta (ou simplifica) **com aviso** e nunca aborta; número não finito (NaN, infinito) nunca
//! vira primitiva. Os valores padrão e o que custam (medidos com `size_of`: uma [`Primitiva`] tem
//! 168 bytes, um ponto 16, um [`SegmentoDesenhado`] 128 e um [`TrianguloDesenhado`] 144):
//!
//! | Teto | Padrão | Memória no teto | Estourou |
//! |---|---|---|---|
//! | primitivas por montagem ([`OpcoesExibicao::teto_de_primitivas`]) | [`TETO_DE_PRIMITIVAS`] = 500 000 | 84 MB | para, avisa |
//! | pontos de polígono por montagem ([`OpcoesExibicao::teto_de_pontos`]) | [`TETO_DE_PONTOS`] = 2 000 000 | 32 MB | o polígono não é desenhado, avisa |
//! | pontos por entidade ([`OpcoesExibicao::teto_de_pontos_por_entidade`]): contorno de hachura, polilinha larga ou com bojo, contorno de janela | [`TETO_DE_PONTOS_POR_ENTIDADE`] = 500 000 | 8 MB | os arcos perdem lados (mínimo [`LADOS_MINIMOS_POR_VOLTA`] por volta); se nem isso cabe, corta, avisa |
//! | lados de um arco ou círculo | [`MAXIMO_DE_LADOS`] = 4096 | 64 KB | (flecha de 0,1 grau por lado no mínimo) |
//! | pedaços de contorno por hachura | 200 000 | 26 MB (passageiro) | corta o contorno, avisa |
//! | linhas de padrão por hachura ([`TETO_LINHAS_HACHURA`]) | 50 000 | | para, avisa |
//! | visitas do padrão de uma hachura ([`OpcoesExibicao::teto_de_trabalho_de_hachura`]) | [`TETO_DE_TRABALHO_DE_HACHURA`] = 20 000 000 visitas | | para, avisa |
//! | trabalho de **todas as hachuras da montagem** (preparo dos contornos, aninhamento das ilhas, preparo de cada família de linhas e visitas; [`OpcoesExibicao::teto_de_trabalho_da_montagem`]) | [`TETO_DE_TRABALHO_DA_MONTAGEM`] = 10 000 000 unidades (cerca de 0,3 s em release) | | a hachura que estourou e as seguintes não são desenhadas (o padrão, só em parte), avisa |
//! | hachuras já calculadas (cache da montagem: a mesma hachura inserida N vezes é calculada uma vez) | 1 000 000 pontos | 16 MB | não guarda mais (a hachura volta a ser calculada a cada inserção, dentro do teto de trabalho) |
//! | traços de um tipo de linha por entidade ([`OpcoesExibicao::teto_de_tracos`]) | 20 000 | | desenha contínua, avisa |
//! | letras de um texto | 10 000 letras e [`TETO_DE_PONTOS_DE_TEXTO`] = 200 000 pontos de contorno | 3 MB (passageiro) | as letras que faltam não são desenhadas, avisa |
//! | caracteres de texto por montagem ([`OpcoesExibicao::teto_de_caracteres`]) | [`TETO_DE_CARACTERES`] = 4 000 000 | 4 MB | o texto não é desenhado, avisa |
//! | segmentos e triângulos de um [`Desenho`] (parâmetro de [`Desenho::montar_com_teto`], não é campo de [`OpcoesExibicao`]) | [`TETO_DE_SAIDA`] = 1 000 000 | 144 MB | para, avisa |
//!
//! **Tempo.** O tempo da montagem também tem teto, e não só a saída: a mesma hachura (o mesmo objeto
//! do documento, na mesma tolerância) inserida por um leque de blocos é calculada **uma vez** por
//! montagem, o resultado do cálculo é reaproveitado e só a transformação se repete por cópia; o
//! trabalho de todas as hachuras juntas (contornos, ilhas, famílias de linhas) conta contra
//! [`TETO_DE_TRABALHO_DA_MONTAGEM`]; e a janela dentro de bloco (que não é desenhada) não monta o
//! polígono do contorno. Medido em release (`exibicao_tempo.rs`): 900 cópias de uma hachura de 100
//! mil lados, de 6,7 s para 0,02 s; um leque de três níveis, de cerca de uma hora (27 mil cópias:
//! 195 s em debug) para 0,2 s; 1000 famílias de linhas, de 2,6 s para 0,13 s (cortadas, com aviso);
//! 20 mil anéis concêntricos com ilhas, de 4,0 s para 0,28 s (cortados, com aviso).
//!
//! As letras do [`Desenho`] ligam cada curva em tantas retas quantas a tolerância pede (uma curva
//! quase reta fica com 1 reta, uma curva forte de letra de 2,5 mm com 0,01 mm de flecha, com 4 a
//! 6), e não 16 em todas. Assim os desenhos de referência do AutoCAD (`tests/dxf`, o maior com
//! 5 379 letras) saem com cerca de 500 mil triângulos, metade do teto, e nenhum é cortado
//! (`exibicao_desenho_referencias.rs`); antes, 2,7 milhões.
//!
//! No pior caso, então, a [`Exibicao`] passa pouco de 140 MB (primitivas, pontos, texto e o cache de
//! hachuras) e o
//! [`Desenho`] de 144 MB, **qualquer que seja a entrada**: antes, 4 000 vértices com bojo de um
//! contorno de hachura geravam 230 MB e 40 000 abortavam o processo. Uma entrada que só cresce
//! com o tamanho do arquivo (uma lista de vértices retos, por exemplo) custa uns poucos bytes por
//! vértice e não é multiplicada pelos tetos acima. Os testes `exibicao_robustez.rs` (valores,
//! avisos e tempo) e `exibicao_memoria.rs` (pico de memória, `VmHWM`) fixam tudo isto.

// Os `!(x > 0.0)` abaixo são de propósito: valem também para NaN (entrada ruim não desenha).
#![allow(clippy::neg_cmp_op_on_partial_ord)]

mod desenho;
mod geometria;
mod montador;

pub mod cores;
pub mod hachura;
pub mod janelas;
pub mod mtexto;
pub mod tracejado;

use std::sync::Arc;

pub use cores::{CorExibicao, rgb_do_aci};
pub use desenho::{
    Desenho, SegmentoDesenhado, TETO_DE_PONTOS_DE_TEXTO, TETO_DE_SAIDA, TrianguloDesenhado,
    contornos_do_texto,
};
pub(crate) use desenho::{MAXIMO_DE_LETRAS, disposicao_do_texto};
pub use geometria::{LADOS_MINIMOS_POR_VOLTA, MAXIMO_DE_LADOS};
pub use geometria::{Matriz2D, mm_por_unidade, normalizar, ponto_no_poligono};
pub use hachura::{
    LimitesHachura, TETO_DE_TRABALHO_DA_MONTAGEM, TETO_DE_TRABALHO_DE_HACHURA, TETO_LINHAS_HACHURA,
};
pub use janelas::{
    ajustar_janelas_do_contorno, caixa_do_contorno, contornos_de_janelas_travadas,
    dentro_do_recorte, matriz_da_janela_com_escala, poligono_do_contorno,
};
pub use mtexto::{TextoDesenhado, trocar_porcentos};

use modelo::{DefinicaoDeVista, Entidade2D, Id, Ponto2D};

use crate::cotas::GanchosCotas;
use crate::documento::{Documento2D, Folha, Ganchos, atualizar_cotas};

/// Máximo de níveis de blocos aninhados (inserção dentro de inserção). Um nível a mais e a
/// inserção não é desenhada, com aviso.
pub const NIVEL_MAXIMO: usize = 16;

/// Máximo de primitivas de uma montagem (84 MB no teto).
pub const TETO_DE_PRIMITIVAS: usize = 500_000;

/// Máximo de pontos de polígonos de uma montagem (hachura sólida, polilinha larga, sólido, seta;
/// 32 MB no teto).
pub const TETO_DE_PONTOS: usize = 2_000_000;

/// Máximo de pontos que uma só entidade (o contorno de uma hachura, uma polilinha com bojo ou
/// larga, o contorno de uma janela) gera ao ligar as curvas em retas (8 MB no teto). Passando
/// disso, os arcos perdem lados; ver [`LADOS_MINIMOS_POR_VOLTA`].
pub const TETO_DE_PONTOS_POR_ENTIDADE: usize = 500_000;

/// Máximo de caracteres de texto de uma montagem (4 MB no teto).
pub const TETO_DE_CARACTERES: usize = 4_000_000;

/// Máximo de caracteres de um trecho de texto: os que passam disso nunca eram desenhados.
pub const CARACTERES_POR_TRECHO: usize = 10_000;

/// Espessura de linha padrão (centésimos de mm) quando nada diz outra: 0,25 mm.
pub const ESPESSURA_DE_LINHA_PADRAO: i32 = 25;

/// O que a exibição desenha de uma entidade.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TipoPrimitiva {
    Segmento,
    Arco,
    Poligono,
    Texto,
}

/// Opções da montagem.
#[derive(Clone, Debug, PartialEq)]
pub struct OpcoesExibicao {
    /// Tolerância das curvas, em **mm**: quanto a corda de uma curva ligada em retas pode se
    /// afastar da curva (a flecha). Vale para o contorno de recorte das janelas (arco de
    /// polilinha e círculo), para os contornos de hachura (arcos, elipses) e para a polilinha
    /// larga com bojo. O programa original usava passos fixos de 5 graus no recorte e de 2 graus
    /// na hachura; aqui o passo vem do raio: `2 acos(1 - tol / r)`, entre 0,1 e 45 graus (ver
    /// [`geometria`]). A tolerância é convertida para a unidade do desenho (`$INSUNITS`).
    /// Padrão: 0,01 mm.
    pub tolerancia_mm: f64,
    /// Máximo de primitivas de uma montagem; passando disso a montagem para, com aviso
    /// (padrão: [`TETO_DE_PRIMITIVAS`]).
    pub teto_de_primitivas: usize,
    /// Máximo de pontos de polígonos de uma montagem (padrão: [`TETO_DE_PONTOS`]); passando
    /// disso o polígono não é desenhado, com aviso.
    pub teto_de_pontos: usize,
    /// Máximo de pontos de uma entidade (padrão: [`TETO_DE_PONTOS_POR_ENTIDADE`]); passando disso
    /// as curvas dela perdem lados, com aviso.
    pub teto_de_pontos_por_entidade: usize,
    /// Máximo de visitas do padrão de uma hachura (padrão: [`TETO_DE_TRABALHO_DE_HACHURA`]).
    pub teto_de_trabalho_de_hachura: usize,
    /// Máximo de trabalho de **todas as hachuras da montagem** juntas, com os contornos, as ilhas
    /// e as famílias de linhas (padrão: [`TETO_DE_TRABALHO_DA_MONTAGEM`]); a mesma hachura
    /// inserida muitas vezes é calculada uma vez. Passando disso as hachuras que faltam não são
    /// desenhadas, com aviso.
    pub teto_de_trabalho_da_montagem: usize,
    /// Máximo de caracteres de texto de uma montagem (padrão: [`TETO_DE_CARACTERES`]).
    pub teto_de_caracteres: usize,
    /// Máximo de traços (pedaços visíveis) de um tipo de linha numa entidade; passando disso a
    /// entidade é desenhada contínua, com aviso.
    pub teto_de_tracos: usize,
    /// Máximo de linhas de padrão por hachura (padrão: [`TETO_LINHAS_HACHURA`]).
    pub teto_de_linhas_de_hachura: usize,
}

impl Default for OpcoesExibicao {
    fn default() -> Self {
        OpcoesExibicao {
            tolerancia_mm: 0.01,
            teto_de_primitivas: TETO_DE_PRIMITIVAS,
            teto_de_pontos: TETO_DE_PONTOS,
            teto_de_pontos_por_entidade: TETO_DE_PONTOS_POR_ENTIDADE,
            teto_de_trabalho_de_hachura: TETO_DE_TRABALHO_DE_HACHURA,
            teto_de_trabalho_da_montagem: TETO_DE_TRABALHO_DA_MONTAGEM,
            teto_de_caracteres: TETO_DE_CARACTERES,
            teto_de_tracos: 20_000,
            teto_de_linhas_de_hachura: TETO_LINHAS_HACHURA,
        }
    }
}

/// O recorte de uma primitiva que é conteúdo de janela do papel: só aparece dentro do retângulo
/// `min..max` (coordenadas da folha) e, se há polígono, dentro dele também (regra par-ímpar). O
/// polígono é o mesmo (`Arc`) para todas as primitivas da janela.
#[derive(Clone, Debug, PartialEq)]
pub struct Recorte {
    pub min: Ponto2D,
    pub max: Ponto2D,
    pub poligono: Option<Arc<Vec<Ponto2D>>>,
}

/// A forma de uma primitiva, em coordenadas do desenho.
#[derive(Clone, Debug, PartialEq)]
pub enum FormaPrimitiva {
    Segmento {
        a: Ponto2D,
        b: Ponto2D,
    },
    /// Arco do `angulo_inicio` ao `angulo_fim`, em graus, no sentido anti-horário. `circulo`:
    /// círculo inteiro.
    Arco {
        centro: Ponto2D,
        raio: f64,
        angulo_inicio: f64,
        angulo_fim: f64,
        circulo: bool,
    },
    /// Polígono cheio. Com mais de um anel (hachura sólida com furos), `pontos` tem os anéis em
    /// seguida e `inicio_aneis` o índice do primeiro ponto de cada anel; vazio = um anel só.
    /// Preenchimento par-ímpar: o ponto dentro de um número ímpar de anéis é pintado.
    Poligono {
        pontos: Vec<Ponto2D>,
        inicio_aneis: Vec<usize>,
    },
    /// Um trecho de texto de uma linha, sem códigos.
    Texto(TextoDesenhado),
}

/// Uma primitiva de desenho com a camada e a cor já resolvidas.
#[derive(Clone, Debug, PartialEq)]
pub struct Primitiva {
    /// A camada (a da inserção, quando a entidade estava na camada `0` de um bloco).
    pub camada: Arc<str>,
    pub cor: CorExibicao,
    /// Espessura da linha em centésimos de mm, já resolvida (por camada, por bloco, padrão).
    pub espessura: i32,
    /// A entidade de topo da lista mostrada (a cota, a inserção, a linha) de onde a primitiva
    /// veio, para a seleção na tela. `None` no conteúdo de janela do papel (não selecionável).
    pub origem: Option<Id<Entidade2D>>,
    /// Conteúdo de janela do papel: só aparece dentro do recorte.
    pub recorte: Option<Recorte>,
    pub forma: FormaPrimitiva,
}

impl Primitiva {
    pub fn tipo(&self) -> TipoPrimitiva {
        match self.forma {
            FormaPrimitiva::Segmento { .. } => TipoPrimitiva::Segmento,
            FormaPrimitiva::Arco { .. } => TipoPrimitiva::Arco,
            FormaPrimitiva::Poligono { .. } => TipoPrimitiva::Poligono,
            FormaPrimitiva::Texto(_) => TipoPrimitiva::Texto,
        }
    }
}

/// O que uma janela de vista da prancha mostra (etapa 6A), por vista. Quem monta o mapa
/// ([`crate::prancha`]) gera as vistas, põe aqui o que cada uma é e a montagem só desenha.
#[derive(Clone, Debug)]
pub enum ConteudoDaVista<'a> {
    /// A vista está pronta: as primitivas dela em coordenadas dela (mm do modelo), na ordem de
    /// desenho (o gerado do modelo, depois o desenho livre do usuário), já com camada, cor e
    /// espessura resolvidas; e o denominador da escala (50 = 1:50). A montagem só **posiciona**
    /// essas primitivas na janela (escala, giro, deslocamento, recorte, camadas congeladas): não
    /// percorre o desenho de novo, e é por isso que a vista em cache custa pouco. O papel/modelo
    /// da janela é `1/denominador` mm de papel por mm do modelo, qualquer que seja a escala
    /// gravada na janela. As espessuras de linha são em mm de papel e não mudam.
    Pronto {
        exibicoes: Vec<&'a Exibicao>,
        denominador: u32,
    },
    /// A janela está fora da área visível: não foi gerada, só a borda aparece (sem aviso).
    Adiada,
    /// A vista não pôde ser gerada (apagada, ou o alvo sumiu): só a borda aparece. O motivo vai
    /// nos avisos de quem montou o mapa.
    Indisponivel(String),
}

/// O que cada vista mostra, para a montagem de uma folha de prancha.
pub type VistasDasJanelas<'a> =
    std::collections::HashMap<Id<DefinicaoDeVista>, ConteudoDaVista<'a>>;

/// A lista do que a tela desenha.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Exibicao {
    pub primitivas: Vec<Primitiva>,
    /// O que não foi desenhado ou foi cortado, sem repetição.
    pub avisos: Vec<String>,
    /// Pontos de polígonos já gastos do [`OpcoesExibicao::teto_de_pontos`].
    pub(crate) pontos: usize,
    /// Caracteres de texto já gastos do [`OpcoesExibicao::teto_de_caracteres`].
    pub(crate) caracteres: usize,
}

impl Exibicao {
    /// Lista vazia.
    pub fn nova() -> Self {
        Self::default()
    }

    /// Todo o modelo do documento.
    pub fn montar(doc: &Documento2D, opcoes: &OpcoesExibicao) -> Self {
        montador::montar_modelo(doc, opcoes)
    }

    /// Uma folha do papel: as entidades dela e, em cada janela ligada, o modelo na escala da
    /// janela, recortado pelo retângulo (ou pelo contorno) dela.
    pub fn montar_folha(doc: &Documento2D, folha: &Folha, opcoes: &OpcoesExibicao) -> Self {
        montador::montar_folha(doc, folha, opcoes)
    }

    /// Como [`Exibicao::montar_folha`], mas as janelas que apontam para uma vista
    /// ([`modelo::Janela::vista`]) mostram o que o mapa `vistas` diz, **na escala da vista** (ver
    /// [`ConteudoDaVista`]); as janelas sem vista mostram o modelo do `doc`, como sempre. Janela de
    /// vista que não está no mapa mostra só a borda, com aviso.
    pub fn montar_folha_com_vistas<'d>(
        doc: &'d Documento2D,
        folha: &'d Folha,
        vistas: &'d VistasDasJanelas<'d>,
        opcoes: &'d OpcoesExibicao,
    ) -> Self {
        montador::montar_folha_com_vistas(doc, folha, vistas, opcoes)
    }

    /// Como [`Exibicao::montar`], mas antes refaz as cotas marcadas como desatualizadas com os
    /// ganchos dados (por exemplo [`GanchosCotas`]). Os avisos do redesenho entram nos da
    /// exibição.
    pub fn montar_atualizando(
        doc: &mut Documento2D,
        ganchos: &dyn Ganchos,
        opcoes: &OpcoesExibicao,
    ) -> Self {
        let a = atualizar_cotas(doc, ganchos);
        let mut x = Self::montar(doc, opcoes);
        for aviso in a.avisos {
            x.avisar(aviso);
        }
        x
    }

    /// [`Exibicao::montar_atualizando`] com os ganchos reais das cotas.
    pub fn montar_com_cotas(doc: &mut Documento2D, opcoes: &OpcoesExibicao) -> Self {
        Self::montar_atualizando(doc, &GanchosCotas::novo(), opcoes)
    }

    /// Acrescenta uma entidade solta (do modelo, na posição de origem do desenho).
    pub fn acrescentar(
        &mut self,
        doc: &Documento2D,
        entidade: &Entidade2D,
        opcoes: &OpcoesExibicao,
    ) {
        montador::acrescentar(self, doc, entidade, opcoes);
    }

    /// Esvazia a lista e os avisos.
    pub fn limpar(&mut self) {
        self.primitivas.clear();
        self.avisos.clear();
        self.pontos = 0;
        self.caracteres = 0;
    }

    pub fn quantidade(&self) -> usize {
        self.primitivas.len()
    }

    /// Quantas primitivas do tipo.
    pub fn quantos(&self, tipo: TipoPrimitiva) -> usize {
        self.primitivas.iter().filter(|p| p.tipo() == tipo).count()
    }

    /// Estimativa, em bytes, da memória que a exibição ocupa: as primitivas (o tamanho de cada
    /// uma, mais os pontos dos polígonos e o texto dos trechos), as cadeias dos avisos e as
    /// folgas dos vetores. O que o alocador gasta a mais e o que as camadas (`Arc<str>`)
    /// compartilham ficam de fora, então o valor real é um pouco maior; serve para limitar o
    /// cache das vistas da prancha, não para medir.
    pub fn bytes_estimados(&self) -> usize {
        use std::mem::size_of;
        let mut total = size_of::<Self>() + self.primitivas.capacity() * size_of::<Primitiva>();
        for p in &self.primitivas {
            total += match &p.forma {
                FormaPrimitiva::Poligono {
                    pontos,
                    inicio_aneis,
                } => {
                    pontos.capacity() * size_of::<Ponto2D>()
                        + inicio_aneis.capacity() * size_of::<usize>()
                }
                FormaPrimitiva::Texto(t) => t.texto.capacity(),
                FormaPrimitiva::Segmento { .. } | FormaPrimitiva::Arco { .. } => 0,
            };
            if let Some(r) = &p.recorte
                && let Some(poligono) = &r.poligono
            {
                total += poligono.capacity() * size_of::<Ponto2D>();
            }
        }
        total
            + self.avisos.capacity() * size_of::<String>()
            + self.avisos.iter().map(String::capacity).sum::<usize>()
    }

    pub(crate) fn avisar(&mut self, texto: String) {
        if !self.avisos.contains(&texto) {
            self.avisos.push(texto);
        }
    }

    /// Caixa que envolve tudo o que é desenhado: segmentos, arcos (pontas e quadrantes dentro
    /// do arco), polígonos e a caixa girada de cada trecho de texto. O conteúdo de janela conta
    /// só o retângulo da janela. `None` se não há nada.
    pub fn limites(&self) -> Option<(Ponto2D, Ponto2D)> {
        let mut caixa: Option<(Ponto2D, Ponto2D)> = None;
        let mut somar = |x: f64, y: f64| {
            if !(x.is_finite() && y.is_finite()) {
                return;
            }
            match &mut caixa {
                None => caixa = Some((Ponto2D::novo(x, y), Ponto2D::novo(x, y))),
                Some((mn, mx)) => {
                    mn.x = mn.x.min(x);
                    mn.y = mn.y.min(y);
                    mx.x = mx.x.max(x);
                    mx.y = mx.y.max(y);
                }
            }
        };
        for p in &self.primitivas {
            if let Some(r) = &p.recorte {
                somar(r.min.x, r.min.y);
                somar(r.max.x, r.max.y);
                continue;
            }
            match &p.forma {
                FormaPrimitiva::Segmento { a, b } => {
                    somar(a.x, a.y);
                    somar(b.x, b.y);
                }
                FormaPrimitiva::Arco {
                    centro,
                    raio,
                    angulo_inicio,
                    angulo_fim,
                    circulo,
                } => {
                    if *circulo {
                        somar(centro.x - raio, centro.y - raio);
                        somar(centro.x + raio, centro.y + raio);
                    } else {
                        let mut varre = angulo_fim - angulo_inicio;
                        if varre <= 0.0 {
                            varre += 360.0;
                        }
                        for ang in [*angulo_inicio, angulo_inicio + varre] {
                            let (s, c) = ang.to_radians().sin_cos();
                            somar(centro.x + raio * c, centro.y + raio * s);
                        }
                        for k in 0..4 {
                            if normalizar(90.0 * f64::from(k) - angulo_inicio) < varre {
                                let (s, c) = (90.0 * f64::from(k)).to_radians().sin_cos();
                                somar(centro.x + raio * c, centro.y + raio * s);
                            }
                        }
                    }
                }
                FormaPrimitiva::Poligono { pontos, .. } => {
                    for q in pontos {
                        somar(q.x, q.y);
                    }
                }
                FormaPrimitiva::Texto(t) => {
                    for q in t.cantos() {
                        somar(q.x, q.y);
                    }
                }
            }
        }
        caixa
    }
}

/// Máximo de primitivas que o documento pode gerar antes do teto (só para o texto dos avisos).
pub(crate) fn aviso_de_teto(teto: usize) -> String {
    format!("Exibição cortada: mais de {teto} primitivas (bloco que insere muitos blocos?).")
}

pub(crate) fn aviso_de_teto_de_pontos(teto: usize) -> String {
    format!("Polígono não desenhado: a exibição já tem {teto} pontos de polígonos (teto).")
}

pub(crate) fn aviso_de_teto_de_caracteres(teto: usize) -> String {
    format!("Texto não desenhado: a exibição já tem {teto} caracteres de texto (teto).")
}

pub(crate) fn aviso_de_trabalho_da_montagem(teto: usize) -> String {
    format!(
        "Hachura não desenhada: as hachuras da exibição já gastaram o teto de trabalho \
         ({teto}), trabalho demais."
    )
}
