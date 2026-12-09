//! A elevação em primitivas do renderizador 2D (`vista3d::desenho2d`), sem GPU e sem janela: da
//! [`FrontalDeEdicao`], das chapas realçadas e da [`VisaoDaElevacao`] sai o par
//! `(Cena2D, Janela2D)` que o [`Renderizador2D`](vista3d::desenho2d::Renderizador2D) desenha.
//!
//! # O que sai
//!
//! - **Estáticas** (refeitas só quando muda a frontal, o nível de tolerância das curvas ou a
//!   escala da tela; a [`Cena2D::geracao`] muda então): o desenho da frontal ligado pelo mesmo
//!   caminho da planta (`Exibicao` -> `Desenho` -> [`camadas_do_desenho`]), e, **atrás** dele, as
//!   frentes (porta, frente de gaveta e fixa) com um preenchimento leve.
//! - **Dinâmicas** (refeitas a cada quadro, poucas primitivas): o realce das chapas escolhidas,
//!   na **mesma cor do contorno de seleção do 3D** ([`COR_DO_REALCE`], laranja; a Planta segue
//!   azul, porque nunca aparece ao lado da elevação): contorno mais grosso e preenchimento
//!   translúcido. **Sem chapa realçada, nenhuma camada dinâmica.** Pan, zoom e seleção não
//!   refazem as estáticas.
//! - A [`Janela2D`]: o centro e os mm por pixel da [`VisaoDaElevacao`], sobre o papel.
//! - Com uma ferramenta de inserir ativa ([`RealceDeInsercao`]), também dinâmicas: o vão sob o
//!   mouse ([`COR_DO_VAO`], azul-petróleo, translúcido e com contorno), os vãos escolhidos com
//!   Ctrl+clique (mais forte) e a peça-fantasma ([`COR_DO_FANTASMA`] se a posição vale,
//!   [`COR_DO_FANTASMA_RECUSADO`] se não), sempre **por cima** do realce das chapas. O vão
//!   **fixado como alvo** dos campos, quando não é o realçado, leva um contorno tracejado em
//!   [`COR_DO_ALVO_FIXADO`] (traços de uns 8 pixels).

use std::sync::Arc;

use cad2d::exibicao::{Desenho, Exibicao, OpcoesExibicao};
use cad2d::vistas::{FrontalDeEdicao, PecaNaFrontal};
use modelo::{Chapa, Id};
use vista3d::desenho2d::{Camada2D, Cena2D, FUNDO_PAPEL, Janela2D};

use super::insercao::{RealceDeInsercao, Retangulo};
use super::visao::VisaoDaElevacao;
use crate::planta::desenho2d::{
    LATAO, camadas_do_desenho, largura_em_pixels, nivel_de_tolerancia, proxima_geracao,
    tolerancia_do_nivel,
};

/// A cor do realce da chapa escolhida: a do contorno de seleção do 3D
/// ([`vista3d::COR_DO_CONTORNO_DE_SELECAO`]), opaca.
pub const COR_DO_REALCE: [u8; 4] = [
    vista3d::COR_DO_CONTORNO_DE_SELECAO[0],
    vista3d::COR_DO_CONTORNO_DE_SELECAO[1],
    vista3d::COR_DO_CONTORNO_DE_SELECAO[2],
    0xff,
];

/// A cor da marca de peça com ajuste manual (losango e contorno fino, laranja queimado: o
/// laranja do realce da seleção é mais claro, então a marca continua visível sob ele).
pub const COR_DA_MARCA: [u8; 4] = [0xd9, 0x5f, 0x0e, 0xff];
/// Raio do losango da marca, em pixels lógicos.
const RAIO_DA_MARCA_PX: f64 = 6.0;
/// Espessura do contorno fino da marca, em centésimos de mm de papel (0,25 mm).
const ESPESSURA_DA_MARCA: i32 = 25;

/// A cor do vão livre sob o mouse e dos vãos escolhidos (azul-petróleo, como a paleta do app).
pub const COR_DO_VAO: [u8; 4] = [0x2c, 0x6a, 0x77, 0xff];
/// O tubo de cabideiro: cinza de metal.
pub const COR_DO_TUBO: [u8; 4] = [0x8a, 0x8f, 0x96, 0xff];
/// A cor do contorno tracejado do vão fixado como alvo (violeta): onde o Enter vai agir quando
/// ele não é o vão realçado.
pub const COR_DO_ALVO_FIXADO: [u8; 4] = [0x6a, 0x3d, 0x9a, 0xff];
/// A cor da peça-fantasma quando a posição respeita os limites.
pub const COR_DO_FANTASMA: [u8; 4] = [0x1f, 0x8a, 0x4c, 0xff];
/// A cor da peça-fantasma quando a posição seria recusada (sem folga para a chapa).
pub const COR_DO_FANTASMA_RECUSADO: [u8; 4] = [0xc0, 0x39, 0x2b, 0xff];
/// Alfa do preenchimento do vão sob o mouse, dos vãos escolhidos e da peça-fantasma.
const ALFA_DO_VAO: u8 = 0x28;
const ALFA_DO_ESCOLHIDO: u8 = 0x50;
const ALFA_DO_FANTASMA: u8 = 0x90;
/// Alfa do preenchimento leve das frentes.
const ALFA_DA_FRENTE: u8 = 0x30;
/// Alfa do preenchimento do realce.
const ALFA_DO_REALCE: u8 = 0x58;
/// Espessura do contorno do realce, em centésimos de mm de papel (0,5 mm), mais 2 px.
const ESPESSURA_DO_REALCE: i32 = 50;

struct Chave {
    frontal: Arc<FrontalDeEdicao>,
    nivel: i32,
    escala_da_tela: u64,
}

/// Converte a elevação em cenas, guardando o que não precisa ser refeito.
#[derive(Default)]
pub struct ConversorDaElevacao {
    geracao: u64,
    chave: Option<Chave>,
    camadas: Arc<Vec<Camada2D>>,
    refeitas: u64,
}

impl ConversorDaElevacao {
    pub fn novo() -> Self {
        Self::default()
    }

    /// Quantas vezes as camadas estáticas foram refeitas.
    pub fn estaticas_refeitas(&self) -> u64 {
        self.refeitas
    }

    /// A geração das camadas estáticas de agora.
    pub fn geracao(&self) -> u64 {
        self.geracao
    }

    /// Converte a frontal, o realce de `realcadas` e a `visao` na cena e na janela do
    /// renderizador. `escala_da_tela` são os pixels físicos por pixel lógico (vale 1 se não é
    /// finita e positiva).
    pub fn converter(
        &mut self,
        frontal: &Arc<FrontalDeEdicao>,
        realcadas: &[Id<Chapa>],
        visao: &VisaoDaElevacao,
        escala_da_tela: f64,
    ) -> (Cena2D, Janela2D) {
        self.converter_com_insercao(
            frontal,
            realcadas,
            &RealceDeInsercao::default(),
            visao,
            escala_da_tela,
        )
    }

    /// Como [`converter`](Self::converter), com o que a inserção desenha por cima (o vão sob o
    /// mouse, os vãos escolhidos e a peça-fantasma). Sem nada para desenhar, a cena é a mesma.
    pub fn converter_com_insercao(
        &mut self,
        frontal: &Arc<FrontalDeEdicao>,
        realcadas: &[Id<Chapa>],
        insercao: &RealceDeInsercao,
        visao: &VisaoDaElevacao,
        escala_da_tela: f64,
    ) -> (Cena2D, Janela2D) {
        self.converter_com_marcas(frontal, realcadas, &[], insercao, visao, escala_da_tela)
    }

    /// Como [`converter_com_insercao`](Self::converter_com_insercao), com a **marca de ajuste**
    /// nas chapas `ajustadas` (as que têm ajuste manual do painel da peça): um losango e um
    /// contorno fino em [`COR_DA_MARCA`], por baixo do realce da seleção. Sem chapa ajustada na
    /// frontal, nenhuma camada a mais.
    pub fn converter_com_marcas(
        &mut self,
        frontal: &Arc<FrontalDeEdicao>,
        realcadas: &[Id<Chapa>],
        ajustadas: &[Id<Chapa>],
        insercao: &RealceDeInsercao,
        visao: &VisaoDaElevacao,
        escala_da_tela: f64,
    ) -> (Cena2D, Janela2D) {
        let k = if escala_da_tela.is_finite() && escala_da_tela > 0.0 {
            escala_da_tela
        } else {
            1.0
        };
        let u = visao.mm_por_pixel();
        let nivel = nivel_de_tolerancia(u);
        let igual = self.chave.as_ref().is_some_and(|c| {
            c.nivel == nivel
                && c.escala_da_tela == k.to_bits()
                // A mesma frontal guardada pela sessão (o caso comum) dispensa a comparação funda.
                && (Arc::ptr_eq(&c.frontal, frontal) || *c.frontal == **frontal)
        });
        if !igual {
            self.camadas = Arc::new(camadas_estaticas(frontal, nivel, k));
            self.geracao = proxima_geracao();
            self.refeitas += 1;
            self.chave = Some(Chave {
                frontal: Arc::clone(frontal),
                nivel,
                escala_da_tela: k.to_bits(),
            });
        }
        let mut dinamica = marca_de_ajuste(frontal, ajustadas, k, u);
        dinamica.extend(realce(frontal, realcadas, k));
        dinamica.push(realce_da_insercao(insercao, k, u));
        dinamica.retain(|c| !c.esta_vazia());
        let (h, v) = visao.centro();
        (
            Cena2D {
                geracao: self.geracao,
                estatica: Arc::clone(&self.camadas),
                dinamica,
            },
            Janela2D {
                centro: [h, v],
                unidades_por_pixel: u,
                fundo: FUNDO_PAPEL,
            },
        )
    }
}

fn camadas_estaticas(frontal: &FrontalDeEdicao, nivel: i32, k: f64) -> Vec<Camada2D> {
    let mut camadas = Vec::new();
    // As frentes, atrás do desenho, com o preenchimento leve.
    let mut frentes = Camada2D::nova();
    for p in frontal.pecas.iter().filter(|p| p.frente) {
        preencher(
            &mut frentes,
            p,
            [LATAO[0], LATAO[1], LATAO[2], ALFA_DA_FRENTE],
        );
    }
    if !frentes.esta_vazia() {
        camadas.push(frentes);
    }
    // Os tubos de cabideiro: barras sobre o vão, por baixo do contorno das peças.
    let mut tubos = Camada2D::nova();
    for t in &frontal.tubos {
        preencher_retangulo(&mut tubos, (t.min, t.max), COR_DO_TUBO);
    }
    if !tubos.esta_vazia() {
        camadas.push(tubos);
    }
    let exibicao = Exibicao::montar(&frontal.vista.documento, &OpcoesExibicao::default());
    let desenho = Desenho::montar(&exibicao, tolerancia_do_nivel(nivel));
    camadas.extend(camadas_do_desenho(&desenho, k, 1.0, &[]));
    camadas
}

/// O realce das chapas escolhidas: o preenchimento translúcido e o contorno grosso. Chapa que
/// não está na tabela da frontal (ou que a frontal oculta) não leva realce.
fn realce(frontal: &FrontalDeEdicao, realcadas: &[Id<Chapa>], k: f64) -> Vec<Camada2D> {
    let mut c = Camada2D::nova();
    let largura = largura_em_pixels(ESPESSURA_DO_REALCE, k) + (2.0 * k) as f32;
    for p in frontal
        .pecas
        .iter()
        .filter(|p| realcadas.contains(&p.chapa))
    {
        let cantos = [p.min.0, p.min.1, p.max.0, p.max.1];
        if !cantos.iter().all(|x| x.is_finite()) {
            continue;
        }
        preencher(
            &mut c,
            p,
            [
                COR_DO_REALCE[0],
                COR_DO_REALCE[1],
                COR_DO_REALCE[2],
                ALFA_DO_REALCE,
            ],
        );
        let cantos = cantos_do_retangulo(p);
        for i in 0..4 {
            c.segmento(cantos[i], cantos[(i + 1) % 4], COR_DO_REALCE, largura);
        }
    }
    vec![c]
}

/// A marca das chapas com ajuste manual: contorno fino e um losango no centro, em
/// [`COR_DA_MARCA`]. O losango tem tamanho fixo em pixels (`u` são os mm por pixel).
fn marca_de_ajuste(
    frontal: &FrontalDeEdicao,
    ajustadas: &[Id<Chapa>],
    k: f64,
    u: f64,
) -> Vec<Camada2D> {
    let mut c = Camada2D::nova();
    let fina = largura_em_pixels(ESPESSURA_DA_MARCA, k) + k as f32;
    let raio = if u.is_finite() && u > 0.0 {
        RAIO_DA_MARCA_PX * u
    } else {
        5.0
    };
    for p in frontal
        .pecas
        .iter()
        .filter(|p| ajustadas.contains(&p.chapa))
    {
        let cantos_p = [p.min.0, p.min.1, p.max.0, p.max.1];
        if !cantos_p.iter().all(|x| x.is_finite()) {
            continue;
        }
        let q = cantos_do_retangulo(p);
        for i in 0..4 {
            c.segmento(q[i], q[(i + 1) % 4], COR_DA_MARCA, fina);
        }
        let (cx, cy) = ((p.min.0 + p.max.0) / 2.0, (p.min.1 + p.max.1) / 2.0);
        let l = [
            [cx - raio, cy],
            [cx, cy - raio],
            [cx + raio, cy],
            [cx, cy + raio],
        ];
        c.triangulo([l[0], l[1], l[2]], COR_DA_MARCA);
        c.triangulo([l[0], l[2], l[3]], COR_DA_MARCA);
    }
    vec![c]
}

fn cantos_do_retangulo(p: &PecaNaFrontal) -> [[f64; 2]; 4] {
    cantos(p.min, p.max)
}

fn cantos(min: (f64, f64), max: (f64, f64)) -> [[f64; 2]; 4] {
    [
        [min.0, min.1],
        [max.0, min.1],
        [max.0, max.1],
        [min.0, max.1],
    ]
}

fn preencher(c: &mut Camada2D, p: &PecaNaFrontal, cor: [u8; 4]) {
    preencher_retangulo(c, (p.min, p.max), cor);
}

fn preencher_retangulo(c: &mut Camada2D, (min, max): Retangulo, cor: [u8; 4]) {
    if ![min.0, min.1, max.0, max.1].iter().all(|x| x.is_finite()) {
        return;
    }
    let q = cantos(min, max);
    c.triangulo([q[0], q[1], q[2]], cor);
    c.triangulo([q[0], q[2], q[3]], cor);
}

/// O retângulo com preenchimento translúcido e contorno de `largura` px (cor sem alfa no
/// contorno).
fn retangulo_realcado(c: &mut Camada2D, r: Retangulo, cor: [u8; 4], alfa: u8, largura: f32) {
    let (min, max) = r;
    if ![min.0, min.1, max.0, max.1].iter().all(|x| x.is_finite()) {
        return;
    }
    preencher_retangulo(c, r, [cor[0], cor[1], cor[2], alfa]);
    let q = cantos(min, max);
    for i in 0..4 {
        c.segmento(q[i], q[(i + 1) % 4], cor, largura);
    }
}

/// Um segmento tracejado de `a` a `b`: traços de `traco` e vãos de `vazio` (mesma unidade das
/// coordenadas, mm do desenho), começando e terminando em traço.
fn segmento_tracejado(
    c: &mut Camada2D,
    a: [f64; 2],
    b: [f64; 2],
    cor: [u8; 4],
    largura: f32,
    (traco, vazio): (f64, f64),
) {
    let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
    let comprimento = dx.hypot(dy);
    if !comprimento.is_finite() || comprimento <= 0.0 {
        return;
    }
    // No máximo uns 400 traços por lado, para um zoom absurdo não gerar milhares de primitivas.
    let passo = (traco + vazio).max(comprimento / 400.0);
    let (traco, ux, uy) = (traco.min(passo), dx / comprimento, dy / comprimento);
    let ponto = |t: f64| [a[0] + ux * t, a[1] + uy * t];
    let mut inicio = 0.0;
    while inicio < comprimento {
        let fim = (inicio + traco).min(comprimento);
        c.segmento(ponto(inicio), ponto(fim), cor, largura);
        inicio += passo;
    }
}

/// O contorno tracejado de um retângulo, com traços de `8 · u` mm (`u` são os mm por pixel).
fn retangulo_tracejado(
    c: &mut Camada2D,
    (min, max): Retangulo,
    cor: [u8; 4],
    largura: f32,
    u: f64,
) {
    if ![min.0, min.1, max.0, max.1].iter().all(|x| x.is_finite()) {
        return;
    }
    let traco = if u.is_finite() && u > 0.0 {
        8.0 * u
    } else {
        10.0
    };
    let q = cantos(min, max);
    for i in 0..4 {
        segmento_tracejado(c, q[i], q[(i + 1) % 4], cor, largura, (traco, traco * 0.6));
    }
}

/// O que a inserção desenha: o vão escolhido pelo clique (contorno grosso, sem preenchimento), o
/// vão sob o mouse (contorno fino), o vão fixado (tracejado), os escolhidos (contorno grosso) e a
/// peça-fantasma, nessa ordem (a última fica por cima). `u` são os mm por pixel da visão.
fn realce_da_insercao(insercao: &RealceDeInsercao, k: f64, u: f64) -> Camada2D {
    let mut c = Camada2D::nova();
    let fino = largura_em_pixels(ESPESSURA_DO_REALCE / 2, k);
    let grosso = largura_em_pixels(ESPESSURA_DO_REALCE, k) + (2.0 * k) as f32;
    if let Some(r) = insercao.vao_escolhido {
        retangulo_realcado(&mut c, r, COR_DO_VAO, 0, grosso);
    }
    if let Some(r) = insercao.sob_o_mouse {
        retangulo_realcado(&mut c, r, COR_DO_VAO, ALFA_DO_VAO, fino);
    }
    if let Some(r) = insercao.alvo_fixado {
        retangulo_tracejado(&mut c, r, COR_DO_ALVO_FIXADO, grosso, u);
    }
    for r in &insercao.escolhidos {
        retangulo_realcado(&mut c, *r, COR_DO_VAO, ALFA_DO_ESCOLHIDO, grosso);
    }
    if let Some(f) = &insercao.fantasma {
        let cor = if f.valido {
            COR_DO_FANTASMA
        } else {
            COR_DO_FANTASMA_RECUSADO
        };
        retangulo_realcado(&mut c, f.retangulo, cor, ALFA_DO_FANTASMA, fino);
    }
    c
}
