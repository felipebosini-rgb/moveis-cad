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
//! do aninhamento), um padrão de hachura de espaçamento minúsculo e um tipo de linha de
//! traços minúsculos não podem travar nem esgotar a memória: há um teto de primitivas por
//! montagem ([`OpcoesExibicao::teto_de_primitivas`]), de linhas por hachura
//! ([`TETO_LINHAS_HACHURA`]) e de traços por entidade ([`OpcoesExibicao::teto_de_tracos`]), e
//! cada um avisa quando corta. Número não finito (NaN, infinito) nunca vira primitiva.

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
pub use desenho::{Desenho, SegmentoDesenhado, TrianguloDesenhado, contornos_do_texto};
pub use geometria::{Matriz2D, mm_por_unidade, normalizar, ponto_no_poligono};
pub use hachura::TETO_LINHAS_HACHURA;
pub use janelas::{
    ajustar_janelas_do_contorno, caixa_do_contorno, dentro_do_recorte, poligono_do_contorno,
};
pub use mtexto::{TextoDesenhado, trocar_porcentos};

use modelo::{Entidade2D, Id, Ponto2D};

use crate::cotas::GanchosCotas;
use crate::documento::{Documento2D, Folha, Ganchos, atualizar_cotas};

/// Máximo de níveis de blocos aninhados (inserção dentro de inserção). Um nível a mais e a
/// inserção não é desenhada, com aviso.
pub const NIVEL_MAXIMO: usize = 16;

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
    /// Máximo de primitivas de uma montagem; passando disso a montagem para, com aviso.
    pub teto_de_primitivas: usize,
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
            teto_de_primitivas: 5_000_000,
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

/// A lista do que a tela desenha.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Exibicao {
    pub primitivas: Vec<Primitiva>,
    /// O que não foi desenhado ou foi cortado, sem repetição.
    pub avisos: Vec<String>,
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
    }

    pub fn quantidade(&self) -> usize {
        self.primitivas.len()
    }

    /// Quantas primitivas do tipo.
    pub fn quantos(&self, tipo: TipoPrimitiva) -> usize {
        self.primitivas.iter().filter(|p| p.tipo() == tipo).count()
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
