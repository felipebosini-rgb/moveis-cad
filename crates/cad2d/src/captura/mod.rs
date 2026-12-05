//! Captura de pontos (seção 6 da especificação de comportamento; casos P1 a P6): dado o cursor,
//! qual ponto notável do desenho ele "gruda".
//!
//! É **pura e sem tela**: recebe o cursor em unidades do desenho e a **escala** (unidades do
//! desenho por pixel de tela), porque o raio de captura é em **pixels** (padrão 25, de 4 a 40) e
//! a regra de empate é em pixels. Não lê teclado nem muda o documento; compila para
//! `wasm32-unknown-unknown`.
//!
//! # As peças
//!
//! - [`FonteDeCaptura`]: o documento percorrido **uma vez** (blocos e inserções expandidos,
//!   camadas aplicadas) e indexado por uma R-tree; responde [`FonteDeCaptura::capturar`]. Monte
//!   uma por espaço (o modelo, uma folha) e **refaça** quando o documento mudar (o custo, com 100
//!   mil entidades, está no rastreio, "Etapa 5A").
//! - [`TipoCaptura`] e [`TiposLigados`]: os 15 tipos e quais estão ligados (de fábrica: ponta,
//!   meio, centro, nó, quadrante e interseção).
//! - [`Consulta`] e [`Captura`]: o pedido (cursor, escala, tipos, raio, ponto base, grade) e o
//!   resultado (**tipo + ponto + `Id` da entidade de origem**, para o marcador na tela e para a
//!   cota ligada a ponto de entidade; a interseção traz as duas).
//! - [`EntradaDePontos`] e [`ModosDeEntrada`] (`modos`): o estado que a tela guarda entre os
//!   cliques, como dados testáveis: F3 (captura permanente), ortogonal e polar (um desliga o
//!   outro, caso P6), grade, salto em passos, e o passe-substituto digitado (`END`, `MID`...:
//!   vale só para o próximo clique; `NON` desliga para um clique, caso P5).
//! - [`Rastreio`] (`rastreio`): os pontos "adquiridos" do rastreamento de captura (F11), só como
//!   regra pura (tempo e movimento) e o alinhamento horizontal e vertical que dão.
//!
//! # A regra de escolha (seção 6)
//!
//! Cada tipo ligado gera candidatos dentro do raio de captura. Escolhe-se um:
//!
//! 1. **Grupo.** Os tipos *discretos* (ponta, perpendicular, interseção, interseção aparente,
//!    meio, centro, centro geométrico, nó, quadrante, inserção) têm prioridade máxima; os
//!    *contínuos* (tangente, paralelo, extensão, mais próximo, grade) só ganham sem nenhum
//!    discreto no raio. Ligar "mais próximo" nunca esconde uma ponta (caso P3).
//! 2. **Distância.** No grupo, ganha o candidato mais perto do cursor (em pixels).
//! 3. **Empate.** Os candidatos cujo **ponto capturado está a menos de 2 pixels do ponto do
//!    melhor** ([`TOLERANCIA_DE_EMPATE_PX`], medida entre os pontos, não entre as distâncias ao
//!    cursor: decisão da revisão do PR 38, M13) estão "no mesmo lugar", e entre eles vale
//!    a ordem clássica: ponta, interseção, interseção aparente, meio, centro, centro geométrico,
//!    nó, quadrante, inserção, perpendicular, tangente, paralelo, extensão, mais próximo, grade.
//!    Ponta de linha em cima de uma interseção resulta em "ponta" (caso P1).
//! 4. **Centro x quadrante.** O centro de um círculo não esconde os quadrantes da mesma entidade
//!    por prioridade: entre os dois vale a distância (caso P2).
//!
//! Número não finito no cursor, na escala (que precisa ser positiva) ou na consulta não captura
//! nada; documento vazio, também.
//!
//! # Camadas e blocos
//!
//! Camada **travada** captura (caso S4: não seleciona, mas os pontos continuam; a seleção usa
//! `selecao::Cenario`, que tira a entidade travada, e a captura nem olha o travamento). Camada
//! **desligada** ou **congelada** não captura. A inserção de bloco entra **expandida** (matriz,
//! base, espelho), em qualquer nível de aninhamento, e todo ponto dela aponta para a entidade de
//! topo (a inserção). Detalhes em [`pecas`](self).
//!
//! # Decisões e limites
//!
//! - **Centro**: do arco, do círculo e dos trechos em arco de polilinha; **centro geométrico**: o
//!   centroide da área da polilinha fechada, com os trechos em arco.
//! - **Perpendicular e tangente** pedem o ponto base ([`Consulta::ponto_base`]); a distância
//!   usada na escolha é a do cursor **à curva** (o pé pode estar longe do cursor, como no
//!   AutoCAD).
//! - **Extensão, paralelo e interseção aparente** são **sem estado**: olham as peças a até
//!   [`ALCANCE_DE_PROLONGAMENTO_PX`] do cursor (e no máximo as [`MAXIMO_DE_PECAS_PROXIMAS`] mais
//!   perto), e não exigem "pairar" antes (o AutoCAD adquire o ponto pairando; aqui isso é do
//!   [`Rastreio`]). A interseção aparente é a das **retas e círculos inteiros**, inclusive quando
//!   as duas peças se cruzam de verdade.
//! - **Perto demais de muita coisa**: só as [`MAXIMO_DE_PECAS_NO_RAIO`] peças mais perto dão
//!   pontos, e só as [`MAXIMO_DE_PECAS_PROXIMAS`] mais perto entram nas contas de par
//!   (interseção). O cursor sobre dezenas de milhares de linhas sobrepostas continua
//!   respondendo (medido no rastreio).
//! - **Grade** só existe quando a consulta traz uma [`Grade`] (o salto em passos ligado).
//! - **Não fazem parte**: `FROM` e `M2P` (são sequências de dois cliques), o Z do ponto (o
//!   desenho é 2D), hachura (sem pontos), texto além do ponto de inserção.

// Os `!(x > 0.0)` do módulo são de propósito: valem também para NaN (entrada ruim não captura).
#![allow(clippy::neg_cmp_op_on_partial_ord)]

mod arvore;
mod consulta;
mod geometria;
mod modos;
mod pecas;
mod rastreio;

use std::fmt;

use modelo::{Documento2D, Entidade2D, Id, Ponto2D};

pub use modos::{
    EntradaDePontos, ErroDePasse, ModosDeEntrada, Passe, PontoClicado, TOLERANCIA_POLAR_GRAUS,
};
pub use pecas::TETO_DE_PECAS;
pub use rastreio::{
    ATRASO_DE_AQUISICAO_MS, Alinhamento, MAXIMO_DE_ADQUIRIDOS, RAIO_PARADO_PX, Rastreio,
};

use arvore::Arvore;
use geometria::{Caixa, finito};
use pecas::{Peca, percorrer};

/// Raio de captura padrão, em pixels de tela.
pub const RAIO_PADRAO_PX: f64 = 25.0;
/// Menor raio de captura configurável, em pixels.
pub const RAIO_MINIMO_PX: f64 = 4.0;
/// Maior raio de captura configurável, em pixels.
pub const RAIO_MAXIMO_PX: f64 = 40.0;
/// Dois candidatos cujos **pontos** estão a menos que isto um do outro, em pixels, estão "no
/// mesmo lugar": vale a ordem clássica entre eles. Pontos em lugares diferentes não empatam, nem
/// a distâncias parecidas do cursor: ganha o mais perto.
pub const TOLERANCIA_DE_EMPATE_PX: f64 = 2.0;
/// Até onde (em pixels) extensão, paralelo e interseção aparente olham as peças em volta do
/// cursor.
pub const ALCANCE_DE_PROLONGAMENTO_PX: f64 = 150.0;
/// Quantas peças (as mais perto do cursor) entram nas contas de par e de prolongamento.
pub const MAXIMO_DE_PECAS_PROXIMAS: usize = 256;
/// Quantas peças (as mais perto do cursor) dão os pontos de uma consulta (defesa contra o cursor
/// em cima de dezenas de milhares de peças sobrepostas).
pub const MAXIMO_DE_PECAS_NO_RAIO: usize = 20_000;

/// Leva um raio pedido ao intervalo permitido: de [`RAIO_MINIMO_PX`] a [`RAIO_MAXIMO_PX`]; número
/// que não é finito vale o padrão.
pub fn raio_valido(raio_px: f64) -> f64 {
    if raio_px.is_finite() {
        raio_px.clamp(RAIO_MINIMO_PX, RAIO_MAXIMO_PX)
    } else {
        RAIO_PADRAO_PX
    }
}

/// Os tipos de captura da especificação (seção 6).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum TipoCaptura {
    /// `END`: ponta de linha, de arco e de polilinha; canto de sólido.
    Ponta,
    /// `MID`: meio de linha, de arco e de cada trecho de polilinha.
    Meio,
    /// `CEN`: centro de círculo e de arco (inclusive o trecho em arco de polilinha).
    Centro,
    /// `GCE`: centro geométrico (centroide) de polilinha fechada.
    CentroGeometrico,
    /// `NOD`: ponto e pontos de definição de cota.
    No,
    /// `QUA`: os pontos a 0, 90, 180 e 270 graus de círculo e de arco (os que o arco tem).
    Quadrante,
    /// `INT`: onde duas peças se cruzam de verdade.
    Intersecao,
    /// `EXT`: o prolongamento de uma ponta livre de linha ou de arco.
    Extensao,
    /// `INS`: ponto de inserção de bloco, de texto e de MTEXT.
    Insercao,
    /// `PER`: o pé da perpendicular desde o ponto base.
    Perpendicular,
    /// `TAN`: a tangência desde o ponto base.
    Tangente,
    /// `NEA`: o ponto da peça mais perto do cursor.
    MaisProximo,
    /// `APP`: onde as retas e os círculos (inteiros) de duas peças se cruzam.
    IntersecaoAparente,
    /// `PAR`: o ponto da paralela a uma peça, pelo ponto base.
    Paralelo,
    /// O ponto da grade do salto em passos (F9).
    Grade,
}

impl TipoCaptura {
    /// Os 15 tipos.
    pub const TODOS: [TipoCaptura; 15] = [
        TipoCaptura::Ponta,
        TipoCaptura::Meio,
        TipoCaptura::Centro,
        TipoCaptura::CentroGeometrico,
        TipoCaptura::No,
        TipoCaptura::Quadrante,
        TipoCaptura::Intersecao,
        TipoCaptura::Extensao,
        TipoCaptura::Insercao,
        TipoCaptura::Perpendicular,
        TipoCaptura::Tangente,
        TipoCaptura::MaisProximo,
        TipoCaptura::IntersecaoAparente,
        TipoCaptura::Paralelo,
        TipoCaptura::Grade,
    ];

    fn bit(self) -> u16 {
        1 << (self as u16)
    }

    /// Faz parte do grupo dos pontos "discretos" (prioridade máxima)? Os outros (tangente,
    /// paralelo, extensão, mais próximo, grade) são "contínuos".
    pub fn e_discreto(self) -> bool {
        !matches!(
            self,
            TipoCaptura::Tangente
                | TipoCaptura::Paralelo
                | TipoCaptura::Extensao
                | TipoCaptura::MaisProximo
                | TipoCaptura::Grade
        )
    }

    /// A posição na ordem clássica dos empates (0 vence): ponta, interseção, interseção
    /// aparente, meio, centro, centro geométrico, nó, quadrante, inserção, perpendicular,
    /// tangente, paralelo, extensão, mais próximo, grade.
    pub fn ordem_classica(self) -> u8 {
        match self {
            TipoCaptura::Ponta => 0,
            TipoCaptura::Intersecao => 1,
            TipoCaptura::IntersecaoAparente => 2,
            TipoCaptura::Meio => 3,
            TipoCaptura::Centro => 4,
            TipoCaptura::CentroGeometrico => 5,
            TipoCaptura::No => 6,
            TipoCaptura::Quadrante => 7,
            TipoCaptura::Insercao => 8,
            TipoCaptura::Perpendicular => 9,
            TipoCaptura::Tangente => 10,
            TipoCaptura::Paralelo => 11,
            TipoCaptura::Extensao => 12,
            TipoCaptura::MaisProximo => 13,
            TipoCaptura::Grade => 14,
        }
    }

    /// As três letras que se digitam (`END`, `MID`...). A grade não tem (é o salto em passos).
    pub fn sigla(self) -> Option<&'static str> {
        Some(match self {
            TipoCaptura::Ponta => "END",
            TipoCaptura::Meio => "MID",
            TipoCaptura::Centro => "CEN",
            TipoCaptura::CentroGeometrico => "GCE",
            TipoCaptura::No => "NOD",
            TipoCaptura::Quadrante => "QUA",
            TipoCaptura::Intersecao => "INT",
            TipoCaptura::Extensao => "EXT",
            TipoCaptura::Insercao => "INS",
            TipoCaptura::Perpendicular => "PER",
            TipoCaptura::Tangente => "TAN",
            TipoCaptura::MaisProximo => "NEA",
            TipoCaptura::IntersecaoAparente => "APP",
            TipoCaptura::Paralelo => "PAR",
            TipoCaptura::Grade => return None,
        })
    }

    /// O tipo de uma sigla (sem diferença de maiúsculas): `END`, `MID`, `CEN`, `INT`, `PER`,
    /// `TAN`, `NEA`, `QUA`, `NOD`, `INS`, `EXT`, `PAR`, `APP` (da especificação) e `GCE` (centro
    /// geométrico).
    pub fn de_sigla(sigla: &str) -> Option<TipoCaptura> {
        let s = sigla.trim();
        TipoCaptura::TODOS
            .into_iter()
            .find(|t| t.sigla().is_some_and(|x| x.eq_ignore_ascii_case(s)))
    }

    /// O nome em português, para a tela.
    pub fn nome(self) -> &'static str {
        match self {
            TipoCaptura::Ponta => "Ponta",
            TipoCaptura::Meio => "Meio",
            TipoCaptura::Centro => "Centro",
            TipoCaptura::CentroGeometrico => "Centro geométrico",
            TipoCaptura::No => "Nó",
            TipoCaptura::Quadrante => "Quadrante",
            TipoCaptura::Intersecao => "Interseção",
            TipoCaptura::Extensao => "Extensão",
            TipoCaptura::Insercao => "Inserção",
            TipoCaptura::Perpendicular => "Perpendicular",
            TipoCaptura::Tangente => "Tangente",
            TipoCaptura::MaisProximo => "Mais próximo",
            TipoCaptura::IntersecaoAparente => "Interseção aparente",
            TipoCaptura::Paralelo => "Paralelo",
            TipoCaptura::Grade => "Grade",
        }
    }
}

impl fmt::Display for TipoCaptura {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.nome())
    }
}

/// Um conjunto de tipos de captura (quais estão ligados).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Default)]
pub struct TiposLigados(u16);

impl TiposLigados {
    /// Nenhum tipo.
    pub const NENHUM: TiposLigados = TiposLigados(0);

    /// Os ligados de fábrica: ponta, meio, centro, nó, quadrante e interseção.
    pub fn padrao() -> Self {
        Self::de(&[
            TipoCaptura::Ponta,
            TipoCaptura::Meio,
            TipoCaptura::Centro,
            TipoCaptura::No,
            TipoCaptura::Quadrante,
            TipoCaptura::Intersecao,
        ])
    }

    /// Todos os 15 tipos.
    pub fn todos() -> Self {
        Self::de(&TipoCaptura::TODOS)
    }

    pub fn de(tipos: &[TipoCaptura]) -> Self {
        tipos.iter().fold(Self::NENHUM, |c, t| c.com(*t))
    }

    pub fn contem(self, t: TipoCaptura) -> bool {
        self.0 & t.bit() != 0
    }

    /// O conjunto com o tipo a mais.
    #[must_use]
    pub fn com(self, t: TipoCaptura) -> Self {
        TiposLigados(self.0 | t.bit())
    }

    /// O conjunto sem o tipo.
    #[must_use]
    pub fn sem(self, t: TipoCaptura) -> Self {
        TiposLigados(self.0 & !t.bit())
    }

    pub fn e_vazio(self) -> bool {
        self.0 == 0
    }

    /// Os tipos do conjunto, na ordem de [`TipoCaptura::TODOS`].
    pub fn iter(self) -> impl Iterator<Item = TipoCaptura> {
        TipoCaptura::TODOS
            .into_iter()
            .filter(move |t| self.contem(*t))
    }

    pub fn quantidade(self) -> usize {
        self.0.count_ones() as usize
    }
}

impl FromIterator<TipoCaptura> for TiposLigados {
    fn from_iter<I: IntoIterator<Item = TipoCaptura>>(iter: I) -> Self {
        iter.into_iter().fold(Self::NENHUM, TiposLigados::com)
    }
}

/// A grade do salto em passos (F9): pontos a cada `passo` unidades a partir da `origem`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Grade {
    pub origem: Ponto2D,
    pub passo: f64,
}

/// O pedido de captura.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Consulta {
    /// O cursor, em unidades do desenho.
    pub cursor: Ponto2D,
    /// Unidades do desenho por pixel de tela (positivo): `1 / zoom`.
    pub escala: f64,
    /// Os tipos que valem para esta consulta.
    pub tipos: TiposLigados,
    /// O raio de captura em pixels (vai ao intervalo de [`raio_valido`]).
    pub raio_px: f64,
    /// O último ponto marcado: perpendicular, tangente e paralelo partem dele.
    pub ponto_base: Option<Ponto2D>,
    /// A grade, quando o salto em passos está ligado.
    pub grade: Option<Grade>,
}

impl Consulta {
    /// Consulta com os tipos de fábrica, o raio padrão, sem ponto base e sem grade.
    pub fn nova(cursor: Ponto2D, escala: f64) -> Self {
        Consulta {
            cursor,
            escala,
            tipos: TiposLigados::padrao(),
            raio_px: RAIO_PADRAO_PX,
            ponto_base: None,
            grade: None,
        }
    }

    #[must_use]
    pub fn com_tipos(mut self, tipos: TiposLigados) -> Self {
        self.tipos = tipos;
        self
    }

    #[must_use]
    pub fn com_raio_px(mut self, raio_px: f64) -> Self {
        self.raio_px = raio_px;
        self
    }

    #[must_use]
    pub fn com_ponto_base(mut self, base: Ponto2D) -> Self {
        self.ponto_base = Some(base);
        self
    }

    #[must_use]
    pub fn com_grade(mut self, grade: Grade) -> Self {
        self.grade = Some(grade);
        self
    }
}

/// O ponto capturado.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Captura {
    pub tipo: TipoCaptura,
    /// O ponto, em unidades do desenho.
    pub ponto: Ponto2D,
    /// A entidade de topo de onde o ponto veio (a inserção, no caso de um ponto de dentro de
    /// bloco). `None` na grade.
    pub entidade: Option<Id<Entidade2D>>,
    /// A segunda entidade da interseção (e da interseção aparente); `None` nos demais.
    pub outra_entidade: Option<Id<Entidade2D>>,
    /// A distância do cursor ao candidato (a usada na escolha), em pixels.
    pub distancia_px: f64,
}

/// O documento percorrido e indexado para a captura. Ver o módulo.
#[derive(Clone, Debug)]
pub struct FonteDeCaptura {
    pecas: Vec<Peca>,
    arvore: Arvore,
    avisos: Vec<String>,
}

impl FonteDeCaptura {
    /// A fonte do espaço do modelo.
    pub fn do_modelo(documento: &Documento2D) -> Self {
        Self::de_lista(documento, &documento.modelo)
    }

    /// A fonte do espaço do papel da folha `n`; `None` se a folha não existe. O conteúdo das
    /// janelas (o modelo mostrado na folha) não captura.
    pub fn da_folha(documento: &Documento2D, n: usize) -> Option<Self> {
        let folha = documento.folhas.get(n)?;
        Some(Self::de_lista(documento, &folha.entidades))
    }

    /// A fonte de uma lista de entidades do documento (as pedidas de blocos e inserções vêm do
    /// próprio documento).
    pub fn de_lista(documento: &Documento2D, lista: &[Entidade2D]) -> Self {
        Self::com_teto(documento, lista, TETO_DE_PECAS)
    }

    /// Como [`FonteDeCaptura::de_lista`], com o teto de peças dado (para os testes e para quem
    /// quer menos memória).
    pub fn com_teto(documento: &Documento2D, lista: &[Entidade2D], teto: usize) -> Self {
        let percurso = percorrer(documento, lista, teto);
        let caixas: Vec<Caixa> = percurso.pecas.iter().map(|p| p.forma.caixa()).collect();
        let arvore = Arvore::nova(&caixas);
        FonteDeCaptura {
            pecas: percurso.pecas,
            arvore,
            avisos: percurso.avisos,
        }
    }

    /// Quantas peças tem (uma linha é uma; um círculo, duas: o arco e o centro).
    pub fn quantidade_de_pecas(&self) -> usize {
        self.pecas.len()
    }

    /// Está vazia (documento vazio ou nada que capture)?
    pub fn e_vazia(&self) -> bool {
        self.pecas.is_empty()
    }

    /// O que não entrou na fonte e por quê, sem repetição.
    pub fn avisos(&self) -> &[String] {
        &self.avisos
    }

    /// Quantos nós tem o índice (para as medidas).
    pub fn quantidade_de_nos(&self) -> usize {
        self.arvore.quantidade_de_nos()
    }
}

/// O cursor e a escala servem para uma consulta?
fn consulta_valida(c: &Consulta) -> bool {
    finito(c.cursor) && c.escala.is_finite() && c.escala > 0.0
}
