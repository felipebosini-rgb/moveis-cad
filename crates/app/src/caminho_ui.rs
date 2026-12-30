//! Janela "Caminho da fresa": a cola entre a cena do pacote (`fabricacao::caminho_da_fresa`) e o Slint
//! (`ui/caminho.slint`).
//!
//! As contas (contornos, ordem, comprimento, tempo, motivos) vêm prontas do pacote e são feitas **uma vez**, ao
//! abrir. Aqui: os textos, a vista (zoom e centro) e o desenho da chapa numa imagem. Andar na barra ou dar zoom
//! só refaz a imagem.
//!
//! O desenho é do projeto e do perfil do momento em que a janela abriu: se um dos dois muda, ela fecha
//! ([`conferir`]), em vez de mostrar o caminho velho.
//!
//! O desenho é uma imagem, e não `Path` do Slint, por causa do tracejado das viagens (que o `Path` não faz) e
//! dos milhares de trechos de uma chapa cheia, que ele refaria a cada quadro.

use std::cell::RefCell;
use std::rc::Rc;

use fabricacao::Perfil;
use fabricacao::caminho_da_fresa::{
    CenaDaChapa, CenaDoCaminho, OperacaoDaCena, Ponto, TipoDeTraco, cena_do_caminho,
};
use fabricacao::trajetoria::TipoDeOperacao;
use slint::{ComponentHandle, ModelRc, Rgba8Pixel, SharedPixelBuffer, VecModel};

use crate::arquivo_ui::Ctx;
use crate::exportacao_ui::plural;
use crate::maquina_ui::{aviso_do_gcode, linha_da_maquina};
use crate::{CaminhoUi, Estado, FerramentaCaminhoUi, Janela, MotivoCaminhoUi, PecaCaminhoUi};

/// Quanto o zoom muda em um passo da roda (60 px no Slint).
const ZOOM_POR_PASSO: f64 = 1.25;
/// Maior aproximação, em px por mm: uma fresa de 6 mm com 120 px.
const MAIOR_ESCALA: f64 = 20.0;

/// O que a janela aberta mostra.
pub struct Aberto {
    cena: CenaDoCaminho,
    selo: &'static str,
    /// De que projeto e perfil é a cena (ver [`conferir`]).
    trocas: u64,
    versao: u64,
    perfil: Perfil,
    chapa: usize,
    operacao: usize,
}

/// A janela aberta, dividida entre o estado do programa e quem desenha. `None` = fechada.
pub type Compartilhado = Rc<RefCell<Option<Aberto>>>;

// ------------------------------------------------------------------------------------------
// Textos (sem Slint de pé: testados abaixo).
// ------------------------------------------------------------------------------------------

fn decimal(v: f64, casas: usize) -> String {
    format!("{v:.casas$}").replace('.', ",")
}

/// "41,6 m"; abaixo de 1 m, com o centímetro: "0,05 m".
fn texto_de_metros(um: i64) -> String {
    let m = um as f64 / 1e6;
    format!("{} m", decimal(m, if m < 0.995 { 2 } else { 1 }))
}

/// "7:10" ou "1:02:03". O que não chega a um segundo aparece como um.
fn texto_de_tempo(ms: i64) -> String {
    let s = ((ms + 500) / 1000).max(i64::from(ms > 0));
    let (h, m, s) = (s / 3600, s / 60 % 60, s % 60);
    if h > 0 {
        format!("{h}:{m:02}:{s:02}")
    } else {
        format!("{m}:{s:02}")
    }
}

/// "18,5" para 18 500 µm.
fn texto_de_mm(um: i64) -> String {
    format!("{}", um as f64 / 1e3).replace('.', ",")
}

fn nome_da_operacao(op: &OperacaoDaCena) -> String {
    let nome = match op.tipo {
        TipoDeOperacao::Furo => "Furo",
        TipoDeOperacao::Rasgo => "Rasgo",
        TipoDeOperacao::Rebaixo => "Rebaixo",
        TipoDeOperacao::Recorte => "Recorte",
        TipoDeOperacao::Contorno => "Contorno",
        TipoDeOperacao::SoltarPele => "Soltar a pele",
    };
    if op.peca.is_empty() {
        nome.to_owned()
    } else {
        format!("{nome} da peça {}", op.peca)
    }
}

/// As duas últimas linhas do quadro da operação: a ferramenta, que pode ser cortada se o nome for comprido, e os
/// números, com o fundo na frente, que cabem sempre.
fn ferramenta_e_corte(op: &OperacaoDaCena, nome: &str) -> (String, String) {
    (
        format!("T{} {nome}", op.ferramenta),
        format!(
            "fundo {} mm · {} de corte · {}",
            texto_de_mm(op.fundo),
            texto_de_metros(op.comprimento),
            texto_de_tempo(op.tempo_ms)
        ),
    )
}

/// O que vai no lugar do desenho quando não há chapa a mostrar.
fn texto_sem_desenho(cena: &CenaDoCaminho) -> &'static str {
    if !cena.chapas.is_empty() {
        ""
    } else if cena.tem_plano {
        "O projeto não tem peça para cortar."
    } else {
        "O plano de corte não saiu, e sem ele não há o que desenhar. Os motivos estão ao lado."
    }
}

/// O que vai na faixa vermelha, depois de "Com erro: não grava G-code".
fn texto_da_faixa(cena: &CenaDoCaminho) -> String {
    let marcadas = cena
        .chapas
        .iter()
        .flat_map(|c| &c.pecas)
        .filter(|p| p.com_erro)
        .count();
    let motivos = plural(cena.motivos.len(), "motivo", "motivos");
    if marcadas == 0 {
        return format!("{motivos}, na lista ao lado.");
    }
    let nas_chapas: Vec<String> = cena
        .chapas
        .iter()
        .enumerate()
        .filter(|(_, c)| c.pecas.iter().any(|p| p.com_erro))
        .map(|(i, _)| (i + 1).to_string())
        .collect();
    let chapas = if nas_chapas.len() == 1 {
        "chapa"
    } else {
        "chapas"
    };
    format!(
        "{motivos}, na lista ao lado. Em vermelho: {} ({chapas} {}).",
        plural(marcadas, "peça", "peças"),
        nas_chapas.join(", ")
    )
}

// ------------------------------------------------------------------------------------------
// Cores.
// ------------------------------------------------------------------------------------------

type Cor = [u8; 3];

/// Uma cor por ferramenta, pela ordem no cadastro: a mesma em todas as chapas. Da 13ª em diante repetem, e o
/// T na tabela diz qual é. Sem vermelho (erro e posição da ferramenta) nem cinza (ainda não cortado).
const CORES: [Cor; 12] = [
    [0xd9, 0x74, 0x1a], // laranja
    [0x1b, 0x8a, 0x4b], // verde
    [0x1f, 0x6f, 0xb5], // azul
    [0xd0, 0x3f, 0x9a], // rosa
    [0x7a, 0x3d, 0xa3], // roxo
    [0x12, 0xa5, 0xa8], // turquesa
    [0x6b, 0x40, 0x1c], // marrom
    [0x8d, 0x8c, 0x0c], // oliva
    [0x1c, 0x2f, 0x7a], // marinho
    [0x67, 0xb0, 0x2a], // limão
    [0x5c, 0xbc, 0xf0], // celeste
    [0xa8, 0x8b, 0xe0], // lilás
];

const FUNDO: Cor = [0xf7, 0xf2, 0xe9];
const CHAPA: Cor = [0xff, 0xfd, 0xf8];
const BORDA_DA_CHAPA: Cor = [0x65, 0x83, 0x89];
const PECA: Cor = [0xf0, 0xe8, 0xd8];
const BORDA_DA_PECA: Cor = [0xd5, 0xcd, 0xbf];
const PECA_COM_ERRO: Cor = [0xf6, 0xd3, 0xca];
const BORDA_COM_ERRO: Cor = [0xb3, 0x32, 0x22];
const POR_CORTAR: Cor = [0xbf, 0xb8, 0xac];
/// As viagens já feitas ficam claras: numa chapa cheia são centenas. A da operação atual fica escura.
const VIAGEM: Cor = [0x93, 0xa6, 0xa8];
const VIAGEM_ATUAL: Cor = [0x3a, 0x54, 0x58];
const REALCE: Cor = [0x1d, 0x2a, 0x2d];
const POSICAO: Cor = [0x9b, 0x2c, 0x24];

fn cor_da_ferramenta(indice: usize) -> Cor {
    CORES[indice % CORES.len()]
}

// ------------------------------------------------------------------------------------------
// A vista.
// ------------------------------------------------------------------------------------------

/// O zoom (1 = a chapa inteira) e o ponto da chapa, em mm, no meio da área.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Vista {
    zoom: f64,
    centro: (f64, f64),
}

impl Vista {
    fn inteira(chapa: (f64, f64)) -> Vista {
        Vista {
            zoom: 1.0,
            centro: (chapa.0 / 2.0, chapa.1 / 2.0),
        }
    }

    /// `passos` da roda com o ponteiro a `(dx, dy)` px do meio da área: o ponto da chapa sob ele não sai do
    /// lugar. De volta à chapa inteira, ela fica no meio.
    fn aproximar(
        self,
        passos: f64,
        (dx, dy): (f64, f64),
        escala_base: f64,
        chapa: (f64, f64),
    ) -> Vista {
        let maior = (MAIOR_ESCALA / escala_base).max(1.0);
        let zoom = (self.zoom * ZOOM_POR_PASSO.powf(passos)).clamp(1.0, maior);
        if zoom <= 1.0 {
            return Vista::inteira(chapa);
        }
        let (antes, depois) = (self.zoom * escala_base, zoom * escala_base);
        Vista {
            zoom,
            centro: (
                self.centro.0 + dx / antes - dx / depois,
                self.centro.1 - dy / antes + dy / depois,
            ),
        }
        .na_chapa(chapa)
    }

    /// O desenho acompanha o ponteiro, que andou `(dx, dy)` px.
    fn arrastar(self, (dx, dy): (f64, f64), escala: f64, chapa: (f64, f64)) -> Vista {
        Vista {
            centro: (self.centro.0 - dx / escala, self.centro.1 + dy / escala),
            ..self
        }
        .na_chapa(chapa)
    }

    /// O meio da área fica sempre em cima da chapa: ela não se perde de vista.
    fn na_chapa(self, chapa: (f64, f64)) -> Vista {
        Vista {
            centro: (
                self.centro.0.clamp(0.0, chapa.0),
                self.centro.1.clamp(0.0, chapa.1),
            ),
            ..self
        }
    }
}

// ------------------------------------------------------------------------------------------
// O desenho, em pixels.
// ------------------------------------------------------------------------------------------

type Px = (f32, f32);

/// A imagem e uma máscara de cobertura: tudo o que tem a mesma cor entra na máscara e é pintado de uma vez,
/// para a borda suave não escurecer onde a ferramenta passa de novo (cada passada repete o caminho).
struct Quadro {
    largura: usize,
    altura: usize,
    pixels: SharedPixelBuffer<Rgba8Pixel>,
    mascara: Vec<u8>,
    /// As linhas e colunas mexidas da máscara: x0, y0, x1, y1 (fim exclusivo).
    mexido: (usize, usize, usize, usize),
}

impl Quadro {
    fn novo(largura: usize, altura: usize, [r, g, b]: Cor) -> Quadro {
        let mut pixels = SharedPixelBuffer::new(largura as u32, altura as u32);
        pixels.make_mut_slice().fill(Rgba8Pixel::new(r, g, b, 255));
        Quadro {
            largura,
            altura,
            pixels,
            mascara: vec![0; largura * altura],
            mexido: (usize::MAX, usize::MAX, 0, 0),
        }
    }

    /// Põe na máscara o trecho `de..ate` da linha `y`, com as pontas suaves. `peso` é a cobertura cheia; com
    /// `soma`, acumula com o que já está lá (faixas da mesma linha).
    fn vao(&mut self, y: usize, de: f32, ate: f32, peso: u8, soma: bool) {
        let (de, ate) = (de.max(0.0), ate.min(self.largura as f32));
        if ate <= de {
            return;
        }
        let (x0, x1) = (de as usize, (ate.ceil() as usize).min(self.largura));
        let linha = &mut self.mascara[y * self.largura..(y + 1) * self.largura];
        let mut por = |x: usize, cobertura: f32| {
            let v = (cobertura.clamp(0.0, 1.0) * f32::from(peso)).round() as u8;
            linha[x] = if soma {
                linha[x].saturating_add(v)
            } else {
                linha[x].max(v)
            };
        };
        if x1 - x0 <= 1 {
            por(x0, ate - de);
        } else {
            por(x0, x0 as f32 + 1.0 - de);
            por(x1 - 1, ate - (x1 - 1) as f32);
            if soma {
                (x0 + 1..x1 - 1).for_each(|x| por(x, 1.0));
            } else if x1 - x0 > 2 {
                linha[x0 + 1..x1 - 1].fill(peso);
            }
        }
        self.marcar(x0, y, x1, y + 1);
    }

    fn marcar(&mut self, x0: usize, y0: usize, x1: usize, y1: usize) {
        let m = &mut self.mexido;
        *m = (m.0.min(x0), m.1.min(y0), m.2.max(x1), m.3.max(y1));
    }

    /// Pinta o que está na máscara e a limpa.
    fn pintar(&mut self, [r, g, b]: Cor) {
        let (x0, y0, x1, y1) = self.mexido;
        let pixels = self.pixels.make_mut_slice();
        for y in y0..y1 {
            let faixa = y * self.largura + x0..y * self.largura + x1;
            for (p, m) in pixels[faixa.clone()]
                .iter_mut()
                .zip(&mut self.mascara[faixa])
            {
                match std::mem::take(m) {
                    0 => {}
                    255 => *p = Rgba8Pixel::new(r, g, b, 255),
                    c => {
                        let c = u32::from(c);
                        let mistura = |antes: u8, novo: u8| {
                            ((u32::from(antes) * (255 - c) + u32::from(novo) * c + 127) / 255) as u8
                        };
                        *p =
                            Rgba8Pixel::new(mistura(p.r, r), mistura(p.g, g), mistura(p.b, b), 255);
                    }
                }
            }
        }
        self.mexido = (usize::MAX, usize::MAX, 0, 0);
    }

    /// Preenche a área entre os contornos fechados (o de dentro de outro é furo).
    fn preencher(&mut self, contornos: &[Vec<Px>]) {
        /// Faixas por linha de pixels, para a borda inclinada sair suave.
        const FAIXAS: usize = 4;
        let lados: Vec<(Px, Px)> = contornos
            .iter()
            .flat_map(|c| (0..c.len()).map(|i| (c[i], c[(i + 1) % c.len()])))
            .collect();
        let ys = || contornos.iter().flatten().map(|p| p.1);
        let y0 = ys().fold(f32::MAX, f32::min).max(0.0) as usize;
        let y1 = ys().fold(f32::MIN, f32::max).ceil().max(0.0) as usize;
        let mut cruzam: Vec<f32> = Vec::new();
        for y in y0..y1.min(self.altura) {
            let (topo, base) = (y as f32, y as f32 + 1.0);
            // Linha só de lados verticais: um vão resolve.
            let simples = lados.iter().all(|(a, b)| {
                let (menor, maior) = (a.1.min(b.1), a.1.max(b.1));
                maior <= topo || menor >= base || (a.0 == b.0 && menor <= topo && maior >= base)
            });
            let faixas = if simples { 1 } else { FAIXAS };
            for k in 0..faixas {
                let yc = topo + (k as f32 + 0.5) / faixas as f32;
                cruzam.clear();
                cruzam.extend(
                    lados
                        .iter()
                        .filter(|(a, b)| (a.1 > yc) != (b.1 > yc))
                        .map(|(a, b)| a.0 + (yc - a.1) / (b.1 - a.1) * (b.0 - a.0)),
                );
                cruzam.sort_by(f32::total_cmp);
                for par in cruzam.as_chunks::<2>().0 {
                    let peso = if simples { 255 } else { 64 };
                    self.vao(y, par[0], par[1], peso, !simples);
                }
            }
        }
    }

    /// Uma linha de pontas redondas, de meia largura `raio`: por onde passou uma ferramenta. Com um ponto só, é
    /// um disco.
    fn riscar(&mut self, pontos: &[Px], raio: f32) {
        if let [p] = pontos {
            self.riscar_trecho(*p, *p, raio);
        }
        for par in pontos.windows(2) {
            self.riscar_trecho(par[0], par[1], raio);
        }
    }

    fn riscar_trecho(&mut self, a: Px, b: Px, raio: f32) {
        let fora = raio + 0.5;
        let y0 = (a.1.min(b.1) - fora).max(0.0) as usize;
        let y1 = (a.1.max(b.1) + fora).ceil().clamp(0.0, self.altura as f32) as usize;
        let (dx, dy) = (b.0 - a.0, b.1 - a.1);
        let l2 = dx * dx + dy * dy;
        for y in y0..y1 {
            let yc = y as f32 + 0.5;
            let Some((de, ate)) = corte_da_capsula(a, b, fora, yc) else {
                continue;
            };
            let x0 = de.max(0.0) as usize;
            let x1 = ate.ceil().clamp(0.0, self.largura as f32) as usize;
            if x0 >= x1 {
                continue;
            }
            // O miolo está coberto por inteiro; a conta da distância é só nas bordas.
            let (m0, m1) = corte_da_capsula(a, b, raio - 0.5, yc)
                .map(|(de, ate)| ((de + 0.5).ceil(), (ate - 0.5).floor()))
                .filter(|(de, ate)| ate > de)
                .map_or((x1, x1), |(de, ate)| {
                    let m0 = (de.max(0.0) as usize).clamp(x0, x1);
                    (m0, (ate.max(0.0) as usize).clamp(m0, x1))
                });
            let linha = &mut self.mascara[y * self.largura..(y + 1) * self.largura];
            for x in (x0..m0).chain(m1..x1) {
                let (px, py) = (x as f32 + 0.5 - a.0, yc - a.1);
                let t = if l2 > 0.0 {
                    ((px * dx + py * dy) / l2).clamp(0.0, 1.0)
                } else {
                    0.0
                };
                let distancia = (px - t * dx).hypot(py - t * dy);
                let v = ((fora - distancia).clamp(0.0, 1.0) * 255.0).round() as u8;
                linha[x] = linha[x].max(v);
            }
            linha[m0..m1].fill(255);
            self.marcar(x0, y, x1, y + 1);
        }
    }

    /// Uma linha tracejada (só o que está à vista: com zoom, uma viagem pode ter dezenas de milhares de px).
    fn tracejar(&mut self, pontos: &[Px], raio: f32, traco: f32) {
        let passo = traco * 1.8;
        for par in pontos.windows(2) {
            let (a, b) = (par[0], par[1]);
            let comprimento = (b.0 - a.0).hypot(b.1 - a.1);
            let Some((t0, t1)) = self.parte_a_vista(a, b, raio + 1.0) else {
                continue;
            };
            let em = |s: f32| {
                let t = (s / comprimento).min(1.0);
                (a.0 + (b.0 - a.0) * t, a.1 + (b.1 - a.1) * t)
            };
            let mut s = (t0 * comprimento / passo).floor() * passo;
            while s < t1 * comprimento {
                self.riscar_trecho(em(s), em((s + traco).min(comprimento)), raio);
                s += passo;
            }
        }
    }

    /// De que parte a que parte do trecho (0 a 1) ele está à vista, com `folga` em volta.
    fn parte_a_vista(&self, a: Px, b: Px, folga: f32) -> Option<(f32, f32)> {
        let (mut t0, mut t1) = (0.0_f32, 1.0_f32);
        for (p, d, fim) in [
            (a.0, b.0 - a.0, self.largura as f32),
            (a.1, b.1 - a.1, self.altura as f32),
        ] {
            let (menor, maior) = (-folga - p, fim + folga - p);
            if d == 0.0 {
                if menor > 0.0 || maior < 0.0 {
                    return None;
                }
                continue;
            }
            let (e, s) = (menor / d, maior / d);
            t0 = t0.max(e.min(s));
            t1 = t1.min(e.max(s));
        }
        (t0 < t1).then_some((t0, t1))
    }
}

/// Onde a linha horizontal `y` corta a figura dos pontos a até `raio` do trecho: ela é convexa, então é um
/// intervalo só, do menor ao maior x entre os dois discos das pontas e os lados da faixa.
fn corte_da_capsula(a: Px, b: Px, raio: f32, y: f32) -> Option<(f32, f32)> {
    if raio <= 0.0 {
        return None;
    }
    let mut vao: Option<(f32, f32)> = None;
    let mut juntar = |x0: f32, x1: f32| {
        vao = Some(vao.map_or((x0, x1), |(v0, v1)| (v0.min(x0), v1.max(x1))));
    };
    for c in [a, b] {
        let d2 = raio * raio - (y - c.1) * (y - c.1);
        if d2 >= 0.0 {
            juntar(c.0 - d2.sqrt(), c.0 + d2.sqrt());
        }
    }
    let (dx, dy) = (b.0 - a.0, b.1 - a.1);
    let l = dx.hypot(dy);
    if l > 0.0 && dy != 0.0 {
        let (nx, ny) = (-dy / l * raio, dx / l * raio);
        for (nx, ny) in [(nx, ny), (-nx, -ny)] {
            let t = (y - a.1 - ny) / dy;
            if (0.0..=1.0).contains(&t) {
                let x = a.0 + nx + t * dx;
                juntar(x, x);
            }
        }
    }
    vao
}

/// O tamanho da imagem e a vista, em px físicos.
#[derive(Clone, Copy)]
struct Area {
    largura: usize,
    altura: usize,
    /// Px físicos por mm.
    escala: f64,
    centro: (f64, f64),
    /// Px físicos por px lógico.
    densidade: f32,
}

impl Area {
    /// Ponto da chapa na imagem. A chapa tem o Y para cima; a tela, para baixo.
    fn px(&self, (x, y): Ponto) -> Px {
        (
            (self.largura as f64 / 2.0 + (x as f64 / 1e3 - self.centro.0) * self.escala) as f32,
            (self.altura as f64 / 2.0 - (y as f64 / 1e3 - self.centro.1) * self.escala) as f32,
        )
    }

    fn todos(&self, pontos: &[Ponto]) -> Vec<Px> {
        pontos.iter().map(|&p| self.px(p)).collect()
    }
}

/// Desenha a chapa com a operação `atual`: antes dela, a cor da ferramenta; ela, realçada, com a posição da
/// ferramenta; depois, cinza. A linha tem a largura da ferramenta, com um mínimo que se vê.
fn desenhar(chapa: &CenaDaChapa, atual: usize, area: &Area) -> SharedPixelBuffer<Rgba8Pixel> {
    let mut q = Quadro::novo(area.largura, area.altura, FUNDO);
    let fio = 0.5 * area.densidade;
    let fechado = |pontos: &[Ponto]| {
        let mut p = area.todos(pontos);
        p.extend(p.first().copied());
        p
    };
    let borda = [
        (0, 0),
        (chapa.comprimento, 0),
        (chapa.comprimento, chapa.largura),
        (0, chapa.largura),
    ];
    q.preencher(&[area.todos(&borda)]);
    q.pintar(CHAPA);
    q.riscar(&fechado(&borda), fio);
    q.pintar(BORDA_DA_CHAPA);
    // As com erro por último: a borda vermelha não fica por baixo da vizinha.
    for com_erro in [false, true] {
        let (cor, cor_da_borda, meia) = if com_erro {
            (PECA_COM_ERRO, BORDA_COM_ERRO, 2.0 * fio)
        } else {
            (PECA, BORDA_DA_PECA, fio)
        };
        let pecas = || chapa.pecas.iter().filter(|p| p.com_erro == com_erro);
        for p in pecas() {
            let linhas: Vec<Vec<Px>> = std::iter::once(&p.contorno)
                .chain(&p.recortes)
                .map(|c| area.todos(c))
                .collect();
            q.preencher(&linhas);
            q.pintar(cor);
        }
        for linha in pecas().flat_map(|p| std::iter::once(&p.contorno).chain(&p.recortes)) {
            q.riscar(&fechado(linha), meia);
        }
        q.pintar(cor_da_borda);
    }

    let ferramenta = |op: &OperacaoDaCena| {
        chapa
            .ferramentas
            .iter()
            .find(|f| f.posicao == op.ferramenta)
    };
    let raio = |op: &OperacaoDaCena| {
        let d = ferramenta(op).map_or(0, |f| f.diametro) as f64 / 1e3;
        (d * area.escala / 2.0) as f32
    };
    let cor = |op: &OperacaoDaCena| ferramenta(op).map_or(REALCE, |f| cor_da_ferramenta(f.indice));
    let cortes = |q: &mut Quadro, op: &OperacaoDaCena, a_mais: f32| {
        for t in op.tracos.iter().filter(|t| t.tipo == TipoDeTraco::Corte) {
            // Um furo de broca é um ponto só: com a chapa inteira na tela, o mínimo de uma linha o esconderia.
            let menor = if t.pontos.len() == 1 { 2.5 } else { 0.9 } * area.densidade;
            q.riscar(&area.todos(&t.pontos), raio(op).max(menor) + a_mais);
        }
    };
    let viagens = |q: &mut Quadro, op: &OperacaoDaCena| {
        for t in op.tracos.iter().filter(|t| t.tipo == TipoDeTraco::Viagem) {
            q.tracejar(&area.todos(&t.pontos), fio, 5.0 * area.densidade);
        }
    };
    let (feitas, resto) = chapa.operacoes.split_at(atual.min(chapa.operacoes.len()));
    for op in resto.iter().skip(1) {
        cortes(&mut q, op, 0.0);
    }
    q.pintar(POR_CORTAR);
    for op in feitas {
        viagens(&mut q, op);
    }
    q.pintar(VIAGEM);
    // Seguidas da mesma ferramenta são pintadas juntas.
    for grupo in feitas.chunk_by(|a, b| a.ferramenta == b.ferramenta) {
        for op in grupo {
            cortes(&mut q, op, 0.0);
        }
        q.pintar(cor(&grupo[0]));
    }
    if let Some(op) = resto.first() {
        viagens(&mut q, op);
        q.pintar(VIAGEM_ATUAL);
        cortes(&mut q, op, 2.0 * area.densidade);
        q.pintar(REALCE);
        cortes(&mut q, op, 0.0);
        q.pintar(cor(op));
        let fim = [area.px(op.fim)];
        q.riscar(&fim, 7.0 * area.densidade);
        q.pintar(CHAPA);
        q.riscar(&fim, 5.0 * area.densidade);
        q.pintar(POSICAO);
    }
    q.pixels
}

// ------------------------------------------------------------------------------------------
// Ligação com a janela.
// ------------------------------------------------------------------------------------------

fn em_mm(um: i64) -> f64 {
    um as f64 / 1e3
}

fn tamanho_da_chapa(a: &Aberto) -> (f64, f64) {
    a.cena
        .chapas
        .get(a.chapa)
        .map_or((1.0, 1.0), |c| (em_mm(c.comprimento), em_mm(c.largura)))
}

fn escrever_vista(app: &Janela, v: Vista) {
    let g = app.global::<CaminhoUi>();
    g.set_zoom(v.zoom as f32);
    g.set_centro_x(v.centro.0 as f32);
    g.set_centro_y(v.centro.1 as f32);
}

fn ler_vista(app: &Janela) -> Vista {
    let g = app.global::<CaminhoUi>();
    Vista {
        zoom: f64::from(g.get_zoom()),
        centro: (f64::from(g.get_centro_x()), f64::from(g.get_centro_y())),
    }
}

/// O número da peça e a caixa dela (centro e tamanho, em mm).
fn peca_para_ui(p: &fabricacao::caminho_da_fresa::PecaDaCena) -> PecaCaminhoUi {
    let faixa = |v: fn(&Ponto) -> i64| {
        let menor = p.contorno.iter().map(v).min().unwrap_or(0);
        let maior = p.contorno.iter().map(v).max().unwrap_or(0);
        (em_mm(menor), em_mm(maior))
    };
    let ((x0, x1), (y0, y1)) = (faixa(|q| q.0), faixa(|q| q.1));
    PecaCaminhoUi {
        numero: p.numero.as_str().into(),
        x: ((x0 + x1) / 2.0) as f32,
        y: ((y0 + y1) / 2.0) as f32,
        largura: (x1 - x0) as f32,
        altura: (y1 - y0) as f32,
        com_erro: p.com_erro,
    }
}

/// Escreve tudo o que depende da chapa, com a vista inteira e a operação `a.operacao`.
fn mostrar_chapa(app: &Janela, a: &Aberto) {
    let g = app.global::<CaminhoUi>();
    let total = a.cena.chapas.len();
    g.set_chapas_total(i32::try_from(total).unwrap_or(i32::MAX));
    g.set_chapa_indice(i32::try_from(a.chapa).unwrap_or(0));
    let chapa = a.cena.chapas.get(a.chapa);
    g.set_chapa_titulo(
        chapa
            .map_or_else(
                || "Nenhuma chapa".to_owned(),
                |c| format!("Chapa {} de {total} · {}", a.chapa + 1, c.material),
            )
            .into(),
    );
    let pecas: Vec<PecaCaminhoUi> = chapa
        .iter()
        .flat_map(|c| &c.pecas)
        .map(peca_para_ui)
        .collect();
    g.set_pecas(ModelRc::new(VecModel::from(pecas)));
    let (comprimento, largura) = tamanho_da_chapa(a);
    g.set_chapa_comprimento(comprimento as f32);
    g.set_chapa_largura(largura as f32);
    escrever_vista(app, Vista::inteira((comprimento, largura)));
    mostrar_operacao(app, a);
}

/// Escreve o que depende da operação e pede a imagem nova.
fn mostrar_operacao(app: &Janela, a: &Aberto) {
    let g = app.global::<CaminhoUi>();
    let chapa = a.cena.chapas.get(a.chapa);
    let op = chapa.and_then(|c| c.operacoes.get(a.operacao));
    let total = chapa.map_or(0, |c| c.operacoes.len());
    let da_op = chapa
        .zip(op)
        .and_then(|(c, op)| c.ferramentas.iter().find(|f| f.posicao == op.ferramenta));
    let ferramentas: Vec<FerramentaCaminhoUi> = chapa
        .iter()
        .flat_map(|c| &c.ferramentas)
        .map(|f| {
            let [r, g, b] = cor_da_ferramenta(f.indice);
            FerramentaCaminhoUi {
                cor: slint::Color::from_rgb_u8(r, g, b),
                nome: format!("T{} {}", f.posicao, f.nome).into(),
                corte: texto_de_metros(f.comprimento).into(),
                tempo: texto_de_tempo(f.tempo_ms).into(),
                atual: op.is_some_and(|op| op.ferramenta == f.posicao),
            }
        })
        .collect();
    let atual = ferramentas.iter().position(|f| f.atual).unwrap_or(0);
    g.set_ferramenta_atual(i32::try_from(atual).unwrap_or(0));
    // Só troca as linhas que mudaram: a lista continua rolada onde estava, e a tela a rola até a atual.
    atualizar_linhas(&g, ferramentas);
    g.set_operacoes_total(i32::try_from(total).unwrap_or(i32::MAX));
    g.set_operacao_indice(i32::try_from(a.operacao).unwrap_or(0));
    let (titulo, peca, ferramenta, corte) = match op {
        Some(op) => {
            let (ferramenta, corte) = ferramenta_e_corte(op, da_op.map_or("", |f| f.nome.as_str()));
            (
                format!("Operação {} de {total}", a.operacao + 1),
                nome_da_operacao(op),
                ferramenta,
                corte,
            )
        }
        None => (
            "Nenhuma operação".to_owned(),
            "O caminho desta chapa não foi montado.".to_owned(),
            String::new(),
            String::new(),
        ),
    };
    g.set_operacao_titulo(titulo.into());
    g.set_operacao_peca(peca.into());
    g.set_operacao_ferramenta(ferramenta.into());
    g.set_operacao_corte(corte.into());
    g.set_versao(g.get_versao().wrapping_add(1));
}

fn atualizar_linhas(g: &CaminhoUi<'_>, novas: Vec<FerramentaCaminhoUi>) {
    use slint::Model;
    let modelo = g.get_ferramentas();
    if modelo.row_count() != novas.len() {
        g.set_ferramentas(ModelRc::new(VecModel::from(novas)));
        return;
    }
    for (i, linha) in novas.into_iter().enumerate() {
        if modelo.row_data(i).as_ref() != Some(&linha) {
            modelo.set_row_data(i, linha);
        }
    }
}

/// Monta a cena do projeto e do perfil de agora e abre a janela na última operação da primeira chapa.
pub fn abrir(app: &Janela, e: &mut Estado, perfil: &Perfil) {
    let projeto = e.projeto.sessao.projeto();
    let cena = cena_do_caminho(projeto, perfil);
    let operacao = ultima_operacao(&cena, 0);
    let aberto = Aberto {
        cena,
        selo: linha_da_maquina(perfil).0,
        trocas: e.trocas_de_projeto,
        versao: e.projeto.sessao.versao_do_projeto(),
        perfil: perfil.clone(),
        chapa: 0,
        operacao,
    };
    let g = app.global::<CaminhoUi>();
    g.set_selo(aberto.selo.into());
    g.set_gcode_desligado(aviso_do_gcode(perfil).into());
    g.set_sem_desenho(texto_sem_desenho(&aberto.cena).into());
    g.set_faixa(texto_da_faixa(&aberto.cena).into());
    let motivos: Vec<MotivoCaminhoUi> = aberto
        .cena
        .motivos
        .iter()
        .map(|v| MotivoCaminhoUi {
            codigo: v.codigo.into(),
            texto: v.mensagem.as_str().into(),
        })
        .collect();
    g.set_motivos(ModelRc::new(VecModel::from(motivos)));
    // A janela pode estar aberta de novo com outra máquina: a tabela começa do zero.
    g.set_ferramentas(ModelRc::default());
    *e.caminho.borrow_mut() = Some(aberto);
    if let Some(a) = e.caminho.borrow().as_ref() {
        mostrar_chapa(app, a);
    }
    g.set_aberta(true);
}

fn ultima_operacao(cena: &CenaDoCaminho, chapa: usize) -> usize {
    cena.chapas
        .get(chapa)
        .map_or(0, |c| c.operacoes.len().saturating_sub(1))
}

fn fechar(app: &Janela, caminho: &Compartilhado) {
    app.global::<CaminhoUi>().set_aberta(false);
    *caminho.borrow_mut() = None;
}

/// Fecha a janela se o projeto mudou desde que ela abriu, ou se o perfil escolhido (`Some`, quando quem chama o
/// conhece) não é mais o dela.
pub fn conferir(app: &Janela, e: &Estado, perfil: Option<&Perfil>) {
    let agora = (e.trocas_de_projeto, e.projeto.sessao.versao_do_projeto());
    let velha = e
        .caminho
        .borrow()
        .as_ref()
        .is_some_and(|a| a.e_velha(agora, perfil));
    if velha {
        fechar(app, &e.caminho);
    }
}

impl Aberto {
    fn e_velha(&self, projeto: (u64, u64), perfil: Option<&Perfil>) -> bool {
        (self.trocas, self.versao) != projeto || perfil.is_some_and(|p| *p != self.perfil)
    }
}

/// Liga os callbacks da janela, menos o de abrir (é da tela de exportação, que sabe o perfil).
pub fn ligar(ctx: &Ctx) {
    let Some(app) = ctx.app.upgrade() else { return };
    let Some(caminho) = ctx.com_estado(|e| e.caminho.clone()) else {
        return;
    };
    let g = app.global::<CaminhoUi>();
    // Roda `f` com a janela aberta e em dia com o projeto.
    let com = {
        let (ctx, caminho) = (ctx.clone(), caminho.clone());
        move |f: &dyn Fn(&Janela, &mut Aberto)| {
            let Some(app) = ctx.app.upgrade() else { return };
            if let Ok(e) = ctx.estado.try_borrow() {
                conferir(&app, &e, None);
            }
            if let Some(a) = caminho.borrow_mut().as_mut() {
                f(&app, a);
            }
        }
    };
    {
        let com = com.clone();
        g.on_ir_para_chapa(move |i| {
            com(&|app, a| {
                let Ok(i) = usize::try_from(i) else { return };
                if i < a.cena.chapas.len() {
                    a.chapa = i;
                    a.operacao = ultima_operacao(&a.cena, i);
                    mostrar_chapa(app, a);
                }
            });
        });
    }
    {
        let com = com.clone();
        g.on_ir_para_operacao(move |i| {
            com(&|app, a| {
                let Ok(i) = usize::try_from(i) else { return };
                let total = a.cena.chapas.get(a.chapa).map_or(0, |c| c.operacoes.len());
                if i < total && i != a.operacao {
                    a.operacao = i;
                    mostrar_operacao(app, a);
                }
            });
        });
    }
    {
        let com = com.clone();
        g.on_enquadrar(move || {
            com(&|app, a| escrever_vista(app, Vista::inteira(tamanho_da_chapa(a))));
        });
    }
    {
        let com = com.clone();
        g.on_roda(move |delta, dx, dy, escala_base| {
            com(&|app, a| {
                let vista = ler_vista(app).aproximar(
                    f64::from(delta) / crate::PIXELS_POR_PASSO,
                    (f64::from(dx), f64::from(dy)),
                    f64::from(escala_base),
                    tamanho_da_chapa(a),
                );
                escrever_vista(app, vista);
            });
        });
    }
    g.on_arrastar(move |dx, dy, escala| {
        com(&|app, a| {
            let vista = ler_vista(app).arrastar(
                (f64::from(dx), f64::from(dy)),
                f64::from(escala),
                tamanho_da_chapa(a),
            );
            escrever_vista(app, vista);
        });
    });
    {
        let (fraco, caminho) = (ctx.app.clone(), caminho.clone());
        g.on_fechar(move || {
            if let Some(app) = fraco.upgrade() {
                fechar(&app, &caminho);
            }
        });
    }
    g.on_imagem(move |largura, altura, escala, x, y, densidade, _versao| {
        let Ok(aberto) = caminho.try_borrow() else {
            return slint::Image::default();
        };
        let chapa = aberto
            .as_ref()
            .and_then(|a| a.cena.chapas.get(a.chapa).map(|c| (c, a.operacao)));
        // Antes do primeiro layout a área ainda não tem tamanho.
        let (Some((chapa, operacao)), true) = (chapa, largura >= 1.0 && altura >= 1.0) else {
            return slint::Image::default();
        };
        let area = Area {
            largura: largura.round() as usize,
            altura: altura.round() as usize,
            escala: f64::from(escala),
            centro: (f64::from(x), f64::from(y)),
            densidade,
        };
        slint::Image::from_rgba8(desenhar(chapa, operacao, &area))
    });
}

/// Só nas compilações de teste, para as capturas sob Xvfb: `AXIORDOS_TESTE_CAMINHO=fim` abre a janela com o
/// perfil escolhido; `=meio` anda até o meio das operações; `=zoom` também aproxima do centro da chapa.
pub fn preparar_captura(app: &Janela, e: &mut Estado, perfil: &Perfil) {
    let Ok(modo) = std::env::var("AXIORDOS_TESTE_CAMINHO") else {
        return;
    };
    abrir(app, e, perfil);
    if let Some(a) = e.caminho.borrow_mut().as_mut()
        && matches!(modo.as_str(), "meio" | "zoom")
    {
        a.operacao /= 2;
        mostrar_operacao(app, a);
        if modo == "zoom" {
            escrever_vista(
                app,
                Vista {
                    zoom: 6.0,
                    ..Vista::inteira(tamanho_da_chapa(a))
                },
            );
        }
    }
}

#[cfg(test)]
mod testes {
    use super::*;
    use fabricacao::caminho_da_fresa::{FerramentaDaCena, PecaDaCena, Traco};

    #[test]
    fn textos_de_medida_e_tempo() {
        assert_eq!(texto_de_metros(41_600_000), "41,6 m");
        assert_eq!(texto_de_metros(54_000), "0,05 m");
        assert_eq!(texto_de_metros(996_000), "1,0 m");
        assert_eq!(texto_de_mm(18_500), "18,5");
        assert_eq!(texto_de_mm(12_000), "12");
        for (ms, texto) in [
            (0, "0:00"),
            (40, "0:01"),
            (18_400, "0:18"),
            (59_600, "1:00"),
            (430_000, "7:10"),
            (3_723_000, "1:02:03"),
        ] {
            assert_eq!(texto_de_tempo(ms), texto);
        }
    }

    /// Diferença de cor como o olho a vê (CIE76, em L*a*b*).
    fn lab([r, g, b]: Cor) -> [f64; 3] {
        let l = |v: u8| {
            let v = f64::from(v) / 255.0;
            if v <= 0.04045 {
                v / 12.92
            } else {
                ((v + 0.055) / 1.055).powf(2.4)
            }
        };
        let (r, g, b) = (l(r), l(g), l(b));
        let f = |t: f64| {
            if t > 0.008856 {
                t.cbrt()
            } else {
                7.787 * t + 16.0 / 116.0
            }
        };
        let x = f((0.4124 * r + 0.3576 * g + 0.1805 * b) / 0.9505);
        let y = f(0.2126 * r + 0.7152 * g + 0.0722 * b);
        let z = f((0.0193 * r + 0.1192 * g + 0.9505 * b) / 1.089);
        [116.0 * y - 16.0, 500.0 * (x - y), 200.0 * (y - z)]
    }

    #[test]
    fn as_cores_se_distinguem_entre_si_e_do_fundo() {
        let distancia = |a: Cor, b: Cor| {
            let (a, b) = (lab(a), lab(b));
            (0..3).map(|i| (a[i] - b[i]).powi(2)).sum::<f64>().sqrt()
        };
        for (i, a) in CORES.iter().enumerate() {
            for b in &CORES[i + 1..] {
                assert!(
                    distancia(*a, *b) > 25.0,
                    "{a:?} e {b:?}: {}",
                    distancia(*a, *b)
                );
            }
            for b in [CHAPA, PECA, PECA_COM_ERRO, POR_CORTAR, POSICAO] {
                assert!(
                    distancia(*a, b) > 25.0,
                    "{a:?} e {b:?}: {}",
                    distancia(*a, b)
                );
            }
        }
        assert_eq!(cor_da_ferramenta(1), cor_da_ferramenta(13));
    }

    #[test]
    fn a_roda_nao_tira_do_lugar_o_ponto_sob_o_ponteiro() {
        let chapa = (2_750.0, 1_850.0);
        let base = 0.3;
        // O ponto da chapa a (dx, dy) px do meio.
        let sob = |v: Vista, (dx, dy): (f64, f64)| {
            let e = v.zoom * base;
            (v.centro.0 + dx / e, v.centro.1 - dy / e)
        };
        let ponteiro = (120.0, -80.0);
        let v0 = Vista::inteira(chapa);
        let v1 = v0.aproximar(3.0, ponteiro, base, chapa);
        assert!((v1.zoom - 1.25_f64.powi(3)).abs() < 1e-9);
        let (a, b) = (sob(v0, ponteiro), sob(v1, ponteiro));
        assert!((a.0 - b.0).hypot(a.1 - b.1) < 1e-9, "{a:?} {b:?}");
        // Arrastar 30 px para a direita e 12 para baixo leva o ponto junto com o ponteiro.
        let v2 = v1.arrastar((30.0, 12.0), v1.zoom * base, chapa);
        let c = sob(v2, (ponteiro.0 + 30.0, ponteiro.1 + 12.0));
        assert!((a.0 - c.0).hypot(a.1 - c.1) < 1e-9, "{a:?} {c:?}");
        // Afastar tudo volta à chapa inteira no meio; aproximar tem limite; a chapa não some.
        assert_eq!(v2.aproximar(-50.0, ponteiro, base, chapa), v0);
        assert_eq!(
            v2.aproximar(500.0, ponteiro, base, chapa).zoom,
            MAIOR_ESCALA / base
        );
        let longe = v1.arrastar((1e6, 1e6), 1.0, chapa);
        assert_eq!(longe.centro, (0.0, 1_850.0));
    }

    fn op(ferramenta: u32, peca: &str, tracos: Vec<Traco>) -> OperacaoDaCena {
        let fim = *tracos
            .last()
            .and_then(|t| t.pontos.last())
            .expect("tem ponto");
        OperacaoDaCena {
            tipo: TipoDeOperacao::Rasgo,
            peca: peca.to_owned(),
            ferramenta,
            fundo: 5_000,
            comprimento: 1,
            tempo_ms: 1,
            tracos,
            fim,
        }
    }

    fn corte(pontos: Vec<Ponto>) -> Traco {
        Traco {
            tipo: TipoDeTraco::Corte,
            pontos,
        }
    }

    /// Chapa de 200 x 100 mm com uma peça e três cortes retos de 40 mm: em x = 40, 100 e 160, da T1, T2 e T1.
    fn chapa_de_teste() -> CenaDaChapa {
        let ferramenta = |posicao, indice, diametro| FerramentaDaCena {
            posicao,
            indice,
            nome: format!("Fresa {posicao}"),
            diametro,
            comprimento: 1,
            tempo_ms: 1,
        };
        CenaDaChapa {
            material: "MDF".into(),
            comprimento: 200_000,
            largura: 100_000,
            espessura: 18_000,
            pecas: vec![PecaDaCena {
                numero: "A-01-01".into(),
                contorno: vec![
                    (10_000, 10_000),
                    (190_000, 10_000),
                    (190_000, 90_000),
                    (10_000, 90_000),
                ],
                recortes: vec![vec![
                    (60_000, 40_000),
                    (80_000, 40_000),
                    (80_000, 60_000),
                    (60_000, 60_000),
                ]],
                com_erro: false,
            }],
            operacoes: [(1, 40_000), (2, 100_000), (1, 160_000)]
                .into_iter()
                .map(|(t, x)| op(t, "A-01-01", vec![corte(vec![(x, 20_000), (x, 60_000)])]))
                .collect(),
            ferramentas: vec![ferramenta(1, 0, 6_000), ferramenta(2, 1, 10_000)],
        }
    }

    const AREA: Area = Area {
        largura: 440,
        altura: 240,
        escala: 2.0,
        centro: (100.0, 50.0),
        densidade: 1.0,
    };

    /// A cor no ponto da chapa, em mm.
    fn cor_em(p: &SharedPixelBuffer<Rgba8Pixel>, area: &Area, x: f64, y: f64) -> Cor {
        let (px, py) = area.px(((x * 1e3) as i64, (y * 1e3) as i64));
        let c = p.as_slice()[py as usize * area.largura + px as usize];
        [c.r, c.g, c.b]
    }

    #[test]
    fn antes_colorida_atual_realcada_depois_cinza() {
        let d = desenhar(&chapa_de_teste(), 1, &AREA);
        let em = |x, y| cor_em(&d, &AREA, x, y);
        assert_eq!(em(40.0, 30.0), CORES[0]);
        assert_eq!(em(100.0, 30.0), CORES[1]);
        assert_eq!(em(160.0, 30.0), POR_CORTAR);
        // A largura é a da ferramenta (6 mm a 2 px/mm): 2,5 mm para o lado ainda é corte; 4, não.
        assert_eq!((em(42.5, 30.0), em(44.0, 30.0)), (CORES[0], PECA));
        // Só a atual tem o contorno escuro, fora dos 5 mm do raio dela.
        assert_eq!(em(105.8, 30.0), REALCE);
        // A ferramenta está no fim da atual, que é o Y maior: em cima na tela.
        assert_eq!(em(100.0, 60.0), POSICAO);
        assert_eq!(em(100.0, 22.0), CORES[1]);
        // Peça, recorte de dentro, chapa e fora dela.
        assert_eq!((em(20.0, 80.0), em(70.0, 50.0)), (PECA, CHAPA));
        assert_eq!((em(5.0, 5.0), em(-5.0, 50.0)), (CHAPA, FUNDO));
        // Na última operação não sobra cinza.
        let fim = desenhar(&chapa_de_teste(), 2, &AREA);
        assert_eq!(cor_em(&fim, &AREA, 100.0, 30.0), CORES[1]);
        assert_eq!(cor_em(&fim, &AREA, 160.0, 30.0), CORES[0]);
    }

    #[test]
    fn o_corte_fino_continua_a_vista_e_o_erro_marca_a_peca() {
        let mut chapa = chapa_de_teste();
        chapa.pecas[0].com_erro = true;
        chapa.ferramentas[0].diametro = 10;
        let d = desenhar(&chapa, 2, &AREA);
        assert_eq!(cor_em(&d, &AREA, 20.0, 80.0), PECA_COM_ERRO);
        let fina = AREA.px((40_000, 30_000));
        let linha = &d.as_slice()[fina.1 as usize * AREA.largura..];
        let mais_forte = (fina.0 as usize - 2..fina.0 as usize + 2)
            .map(|x| linha[x].b)
            .min();
        assert!(mais_forte < Some(0x60), "{mais_forte:?}");
    }

    #[test]
    fn o_furo_pequeno_aparece_com_a_chapa_inteira_na_tela() {
        // Uma broca de 5 mm numa chapa de 2750 mm: menos de 1 px de raio. Fica com 2,5 px, por cima da viagem
        // que chega nele.
        let mut chapa = chapa_de_teste();
        chapa.ferramentas[0].diametro = 5_000;
        let viagem = Traco {
            tipo: TipoDeTraco::Viagem,
            pontos: vec![(20_000, 30_000), (40_000, 30_000)],
        };
        chapa.operacoes[0].tracos = vec![viagem, corte(vec![(40_000, 30_000)])];
        let longe = Area {
            escala: 0.3,
            ..AREA
        };
        let d = desenhar(&chapa, 2, &longe);
        assert_eq!(cor_em(&d, &longe, 40.0, 30.0), CORES[0]);
        assert_eq!(cor_em(&d, &longe, 44.0, 30.0), CORES[0]);
        // De perto, vale o raio de verdade.
        let d = desenhar(&chapa, 2, &AREA);
        assert_eq!(cor_em(&d, &AREA, 41.5, 30.0), CORES[0]);
        assert_eq!(cor_em(&d, &AREA, 44.0, 30.0), PECA);
    }

    #[test]
    fn a_viagem_e_tracejada_e_so_aparece_quando_ja_foi_feita() {
        let mut chapa = chapa_de_teste();
        chapa.operacoes[1].tracos.insert(
            0,
            Traco {
                tipo: TipoDeTraco::Viagem,
                pontos: vec![(20_000, 75_000), (180_000, 75_000)],
            },
        );
        // Uma linha de pixels em cima da viagem: 150 = 240/2 - (75 - 50) * 2 = 70.
        let na_viagem = |atual| {
            let d = desenhar(&chapa, atual, &AREA);
            let linha = &d.as_slice()[70 * AREA.largura..71 * AREA.largura];
            linha[60..380].iter().filter(|p| p.r < 0xc0).count()
        };
        assert_eq!(na_viagem(0), 0);
        let pintados = na_viagem(1);
        assert!((100..260).contains(&pintados), "{pintados} de 320");
    }

    #[test]
    fn o_risco_cobre_o_que_a_distancia_manda() {
        // Contra a conta direta, ponto a ponto, em trechos de todas as direções, inclusive meio fora da tela.
        for (a, b, raio) in [
            ((10.0, 10.0), (90.0, 70.0), 6.0),
            ((50.3, 5.0), (50.3, 95.0), 0.9),
            ((5.0, 40.2), (95.0, 40.2), 3.5),
            ((60.0, 60.0), (60.0, 60.0), 12.5),
            ((-40.0, 120.0), (130.0, -30.0), 20.0),
            ((80.0, 20.0), (20.0, 24.0), 9.0),
        ] {
            let mut q = Quadro::novo(100, 100, CHAPA);
            q.riscar(&[a, b], raio);
            for y in 0..100 {
                for x in 0..100 {
                    let p = (x as f32 + 0.5, y as f32 + 0.5);
                    let (dx, dy) = (b.0 - a.0, b.1 - a.1);
                    let l2: f32 = dx * dx + dy * dy;
                    let t = if l2 > 0.0 {
                        (((p.0 - a.0) * dx + (p.1 - a.1) * dy) / l2).clamp(0.0, 1.0)
                    } else {
                        0.0
                    };
                    let d = (p.0 - a.0 - t * dx).hypot(p.1 - a.1 - t * dy);
                    let esperado = (raio + 0.5 - d).clamp(0.0, 1.0) * 255.0;
                    let lido = f32::from(q.mascara[y * 100 + x]);
                    assert!(
                        (lido - esperado).abs() <= 2.0,
                        "{a:?} {b:?} {raio}: em {x},{y} {lido} e não {esperado}"
                    );
                }
            }
        }
    }

    #[test]
    fn preencher_da_a_area_do_poligono_menos_o_furo() {
        let mut q = Quadro::novo(100, 100, CHAPA);
        // Triângulo de área 2450 menos um quadrado de 100.
        q.preencher(&[
            vec![(10.0, 10.0), (80.0, 10.0), (10.0, 80.0)],
            vec![(20.0, 20.0), (30.0, 20.0), (30.0, 30.0), (20.0, 30.0)],
        ]);
        let area: f64 = q.mascara.iter().map(|m| f64::from(*m) / 255.0).sum();
        assert!((area - 2_350.0).abs() < 15.0, "{area}");
        assert_eq!(q.mascara[25 * 100 + 25], 0);
    }

    #[test]
    fn muda_o_projeto_ou_o_perfil_e_a_janela_e_velha() {
        let perfis = fabricacao::perfis_de_fabrica();
        let aberto = Aberto {
            cena: CenaDoCaminho {
                tem_plano: true,
                chapas: vec![],
                motivos: vec![],
            },
            selo: "",
            trocas: 1,
            versao: 5,
            perfil: perfis[3].clone(),
            chapa: 0,
            operacao: 0,
        };
        assert!(!aberto.e_velha((1, 5), None));
        assert!(!aberto.e_velha((1, 5), Some(&perfis[3])));
        assert!(aberto.e_velha((2, 5), None), "outro projeto");
        assert!(aberto.e_velha((1, 6), None), "o projeto mudou");
        assert!(aberto.e_velha((1, 5), Some(&perfis[2])), "outro perfil");
    }

    #[test]
    fn faixa_e_texto_sem_desenho() {
        let mut chapa = chapa_de_teste();
        chapa.pecas[0].com_erro = true;
        let mut cena = CenaDoCaminho {
            tem_plano: true,
            chapas: vec![chapa_de_teste(), chapa],
            motivos: vec![],
        };
        assert!(texto_da_faixa(&cena).ends_with("Em vermelho: 1 peça (chapa 2)."));
        assert_eq!(texto_sem_desenho(&cena), "");
        cena.chapas.clear();
        assert!(texto_sem_desenho(&cena).contains("não tem peça"));
        cena.tem_plano = false;
        assert!(texto_sem_desenho(&cena).contains("não saiu"));
        assert_eq!(texto_da_faixa(&cena), "0 motivos, na lista ao lado.");
    }

    #[test]
    fn o_nome_comprido_nao_leva_o_fundo_do_corte() {
        let mut o = op(1, "A-01-01", vec![corte(vec![(0, 0)])]);
        (o.fundo, o.comprimento, o.tempo_ms) = (18_500, 8_300_000, 84_000);
        let nome = "Fresa compressão 6 mm contorno e recorte";
        assert_eq!(
            ferramenta_e_corte(&o, nome),
            (
                "T1 Fresa compressão 6 mm contorno e recorte".to_owned(),
                "fundo 18,5 mm · 8,3 m de corte · 1:24".to_owned()
            )
        );
    }

    #[test]
    fn o_gcode_desligado_e_avisado_fora_do_texto_que_a_exportacao_corta() {
        let mut perfil = fabricacao::perfis_de_fabrica()
            .into_iter()
            .find(|p| p.identificacao.nome == fabricacao::perfil::NOME_DO_EXEMPLO_DE_CNC)
            .expect("o de exemplo de CNC");
        perfil.identificacao.saidas.gcode = true;
        assert_eq!(aviso_do_gcode(&perfil), "");
        perfil.identificacao.saidas.gcode = false;
        assert_eq!(aviso_do_gcode(&perfil), "G-code desligado");
        // Com o nome comprido o fim do texto some: o aviso não pode estar nele.
        assert!(!linha_da_maquina(&perfil).1.contains("desligado"));
        perfil.maquina = None;
        assert_eq!(
            aviso_do_gcode(&perfil),
            "",
            "sem máquina não há o que avisar"
        );
    }

    // --------------------------------------------------------------------------------------
    // O teclado e a roda, na janela principal de verdade, sem desenhar.
    // --------------------------------------------------------------------------------------

    struct Plataforma(std::time::Instant);

    impl slint::platform::Platform for Plataforma {
        fn create_window_adapter(
            &self,
        ) -> Result<Rc<dyn slint::platform::WindowAdapter>, slint::PlatformError> {
            use slint::platform::software_renderer::{MinimalSoftwareWindow, RepaintBufferType};
            Ok(MinimalSoftwareWindow::new(RepaintBufferType::NewBuffer))
        }

        fn duration_since_start(&self) -> std::time::Duration {
            self.0.elapsed()
        }
    }

    /// Cria o que os `if` da tela pedem e roda os `changed` e os `init`.
    fn assentar(app: &Janela) {
        for _ in 0..3 {
            slint::platform::update_timers_and_animations();
            // Um evento sem efeito: antes de entregá-lo o Slint monta o que falta na tela.
            app.window()
                .dispatch_event(slint::platform::WindowEvent::PointerMoved {
                    position: slint::LogicalPosition::new(1.0, 1.0),
                });
        }
    }

    fn tecla(app: &Janela, texto: impl Into<slint::SharedString>) {
        use slint::platform::WindowEvent;
        let text = texto.into();
        app.window()
            .dispatch_event(WindowEvent::KeyPressed { text: text.clone() });
        app.window()
            .dispatch_event(WindowEvent::KeyReleased { text });
        assentar(app);
    }

    fn roda(app: &Janela, x: f32, y: f32) {
        use slint::platform::WindowEvent;
        app.window().dispatch_event(WindowEvent::PointerScrolled {
            position: slint::LogicalPosition::new(x, y),
            delta_x: 0.0,
            delta_y: -60.0,
        });
        assentar(app);
    }

    fn clique(app: &Janela, x: f32, y: f32) {
        use slint::platform::{PointerEventButton, WindowEvent};
        let position = slint::LogicalPosition::new(x, y);
        let button = PointerEventButton::Left;
        app.window()
            .dispatch_event(WindowEvent::PointerPressed { position, button });
        app.window()
            .dispatch_event(WindowEvent::PointerReleased { position, button });
        assentar(app);
    }

    /// 2D-5, passo 14: o Ctrl chega à vista como tecla apertada e como tecla solta, nessa ordem, e a janela
    /// que perde o foco avisa a vista (a máquina do Ctrl trata a perda de foco como soltura).
    #[test]
    fn o_ctrl_chega_a_vista_e_a_perda_de_foco_avisa() {
        use slint::platform::{Key, WindowEvent};
        use std::cell::RefCell;

        slint::platform::set_platform(Box::new(Plataforma(std::time::Instant::now())))
            .expect("plataforma de teste");
        let app = Janela::new().expect("janela de teste");
        app.window()
            .set_size(slint::LogicalSize::new(1366.0, 768.0));
        app.show().expect("mostra");
        // A aba 3D (1) leva o foco à vista; a planta (0) o levaria à linha de comando.
        app.set_aba_ativa(1);
        app.invoke_focar_vista();
        assentar(&app);
        assert!(app.get_foco_na_vista(), "a vista não ganhou o foco");

        let eventos: Rc<RefCell<Vec<String>>> = Rc::new(RefCell::new(Vec::new()));
        {
            let eventos = eventos.clone();
            app.on_tecla(move |texto, _, _| eventos.borrow_mut().push(format!("aperta {texto}")));
        }
        {
            let eventos = eventos.clone();
            app.on_tecla_solta(move |texto| eventos.borrow_mut().push(format!("solta {texto}")));
        }
        let perdeu = Rc::new(std::cell::Cell::new(0));
        {
            let perdeu = perdeu.clone();
            app.on_vista_perdeu_o_foco(move || perdeu.set(perdeu.get() + 1));
        }

        let ctrl = char::from(Key::Control).to_string();
        assert_eq!(ctrl, "\u{11}");
        app.window().dispatch_event(WindowEvent::KeyPressed {
            text: ctrl.clone().into(),
        });
        app.window().dispatch_event(WindowEvent::KeyReleased {
            text: ctrl.clone().into(),
        });
        assentar(&app);
        assert_eq!(
            *eventos.borrow(),
            vec![format!("aperta {ctrl}"), format!("solta {ctrl}")]
        );
        assert_eq!(perdeu.get(), 0, "sem perder o foco, nada avisa");

        app.window()
            .dispatch_event(WindowEvent::WindowActiveChanged(true));
        app.window()
            .dispatch_event(WindowEvent::WindowActiveChanged(false));
        assentar(&app);
        assert!(!app.get_foco_na_vista(), "a janela perdeu o foco");
        assert_eq!(perdeu.get(), 1, "a perda de foco avisa a vista uma vez");
    }

    #[test]
    fn com_a_janela_aberta_o_teclado_e_a_roda_sao_so_dela() {
        use crate::Exportacao;
        use slint::platform::Key;
        use std::cell::Cell;

        slint::platform::set_platform(Box::new(Plataforma(std::time::Instant::now())))
            .expect("plataforma de teste");
        let app = Janela::new().expect("janela de teste");
        app.window()
            .set_size(slint::LogicalSize::new(1366.0, 768.0));
        app.show().expect("mostra");
        let (exportacao, g) = (app.global::<Exportacao>(), app.global::<CaminhoUi>());
        let perfis: Vec<slint::SharedString> = (0..9).map(|i| format!("P{i}").into()).collect();
        exportacao.set_perfis(ModelRc::new(VecModel::from(perfis)));
        exportacao.set_perfil_indice(4);
        exportacao.set_maquina_detalhe("Máquina".into());
        exportacao.set_visivel(true);
        assentar(&app);
        let perfil = || exportacao.get_perfil_indice();

        // O seletor de perfil ganha o foco pelo Tab, e a seta para baixo o troca. Com o foco nele, a roda
        // sobre a caixa não troca o perfil (a caixa não trata a roda): toda a coluna, de cima a baixo.
        let mut voltas = 0;
        while perfil() == 4 {
            tecla(&app, Key::Tab);
            tecla(&app, Key::DownArrow);
            voltas += 1;
            assert!(voltas < 200, "o Tab não chega ao seletor de perfil");
        }
        assert_eq!(perfil(), 5);
        let onde: f32 = 112.0;
        // Confere o lugar de `onde` antes do resto: um clique ali abre a lista (a seta para baixo só
        // move o realce, sem trocar o perfil); Esc fecha, e a seta para baixo troca de 1 em 1. Depois
        // a seta para cima volta ao perfil 5, e os números seguintes continuam valendo.
        clique(&app, 400.0, onde);
        tecla(&app, Key::DownArrow);
        assert_eq!(perfil(), 5, "o clique em (400, onde) não abriu a lista");
        tecla(&app, Key::Escape);
        tecla(&app, Key::DownArrow);
        assert_eq!(perfil(), 6, "Esc e seta para baixo não trocaram de 1 em 1");
        tecla(&app, Key::UpArrow);
        assert_eq!(perfil(), 5);
        for y in (0..768).step_by(8) {
            roda(&app, 400.0, y as f32);
        }
        assert_eq!(
            perfil(),
            5,
            "a roda sobre o seletor com o foco trocou o perfil"
        );
        // A vista atrás da exportação também ouve a roda, e sem precisar de foco.
        let na_vista = Rc::new(Cell::new(0));
        {
            let na_vista = na_vista.clone();
            let conta = move |_, _, _| na_vista.set(na_vista.get() + 1);
            app.on_roda(conta.clone());
            app.on_planta_roda(conta);
        }
        for y in (0..768).step_by(24) {
            roda(&app, 1_000.0, y as f32);
        }
        assert!(na_vista.take() > 0, "a roda chega à vista");
        let antes = perfil();

        let operacao = Rc::new(Cell::new(-1));
        {
            let operacao = operacao.clone();
            g.on_ir_para_operacao(move |i| operacao.set(i));
        }
        {
            let fraco = app.as_weak();
            g.on_fechar(move || {
                if let Some(app) = fraco.upgrade() {
                    app.global::<CaminhoUi>().set_aberta(false);
                }
            });
        }
        g.set_operacoes_total(9);
        g.set_operacao_indice(4);
        g.set_aberta(true);
        assentar(&app);

        for t in [
            Key::DownArrow,
            Key::UpArrow,
            Key::Tab,
            Key::DownArrow,
            Key::Backtab,
            Key::UpArrow,
            Key::Return,
            Key::DownArrow,
        ] {
            tecla(&app, t);
            assert_eq!(perfil(), antes, "{t:?}");
        }
        // Em todo lugar da tela, inclusive no título, na margem e na tabela.
        for y in (0..768).step_by(24).map(|y| y as f32).chain([onde]) {
            for x in [5.0, 400.0, 1_000.0, 1_200.0] {
                roda(&app, x, y);
                assert_eq!((perfil(), na_vista.get()), (antes, 0), "roda em {x},{y}");
            }
        }
        assert_eq!(operacao.get(), -1);
        tecla(&app, Key::LeftArrow);
        assert_eq!(operacao.get(), 3);
        tecla(&app, Key::RightArrow);
        assert_eq!(operacao.get(), 5);
        assert!(g.get_aberta());
        tecla(&app, Key::Escape);
        assert!(!g.get_aberta() && exportacao.get_visivel());

        // De volta à exportação: a seta não troca nada sem querer, e um Tab chega ao perfil.
        tecla(&app, Key::DownArrow);
        assert_eq!(perfil(), antes);
        tecla(&app, Key::Tab);
        tecla(&app, Key::UpArrow);
        assert_eq!(perfil(), antes - 1);

        // O foco para no rótulo "Perfil" só quando a janela fecha: um clique ali não o tira do seletor.
        // A beira esquerda do seletor fica em x = 270; o rótulo "Perfil" está à esquerda dela.
        let seletor: f32 = 270.0;
        clique(&app, seletor - 20.0, onde);
        let agora = perfil();
        tecla(&app, Key::UpArrow);
        assert_eq!(perfil(), agora - 1, "o seletor continua com o foco");
    }
}
