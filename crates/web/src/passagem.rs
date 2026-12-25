//! A passagem do croqui da planta para a parede de frente, só a conta (sem tela e sem `web_sys`).
//!
//! Convenções: a planta está em mm, com Y para cima; a altura `z` é em mm a partir do piso do nível
//! (a cota do nível não entra); na janela, os pontos estão em px com Y para baixo; ângulos em radianos.
//! A camada (`tela/`) só desenha o que sai daqui, e o relógio entra de fora, por [`instante`].

use std::collections::BTreeSet;
use std::f64::consts::{FRAC_PI_2, PI};

use croqui::elevacao::{AlvoDaFace, Face};
use croqui::rede::{ParedeDaRede, Rede};
use modelo::{Id, Nivel, Parede, PontoPlanta, Projeto};

use crate::croqui_tela::{self as ct, Camera, Tela};
use crate::gesto::Ponto;

/// A ida: o movimento vai de 0 a 480 ms; a camada apaga de 480 a 600 ms.
const MOVIMENTO_IDA_MS: f64 = 480.0;
const IDA_MS: f64 = 600.0;
const APAGA_IDA_MS: f64 = IDA_MS - MOVIMENTO_IDA_MS;
/// A planta (o desenho embaixo das caixas) vai de 1 a 0 entre 0 e 100 ms da ida.
const PLANTA_SOME_MS: f64 = 100.0;
/// A volta: o movimento vai de 350 ms até 0; a camada apaga de 350 a 450 ms; a planta não aparece.
const MOVIMENTO_VOLTA_MS: f64 = 350.0;
const VOLTA_MS: f64 = 450.0;
const APAGA_VOLTA_MS: f64 = VOLTA_MS - MOVIMENTO_VOLTA_MS;
/// Em `u` (0 = planta, 1 = de frente), as outras paredes somem até aqui.
const FIM_DAS_OUTRAS: f64 = 0.7;
/// Paredes que não são da face e aparecem na tela da planta, no máximo.
const LIMITE_DE_PAREDES: usize = 60;
/// Folga, em graus, do empate de 180° (a parede de baixo de toda sala cai nele).
const FOLGA_DO_EMPATE_GRAUS: f64 = 0.5;
/// Quanto tempo, em ms, o toque de um clique ainda vale depois de soltar a palma.
const CLIQUE_ATE_MS: f64 = 700.0;
/// Teclas que, sozinhas, nunca são engolidas (o atalho do navegador passa).
const TECLAS_DE_MODIFICADOR: [&str; 5] = ["Shift", "Control", "Alt", "Meta", "CapsLock"];

/// Onde a caixa do desenho está na janela (px, já sem a borda) e o tamanho dela.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Moldura {
    pub esquerda: f64,
    pub topo: f64,
    pub tela: Tela,
}

/// Uma ponta da passagem: a câmera e a caixa em que ela desenha.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Ponta {
    pub camera: Camera,
    pub moldura: Moldura,
}

impl Ponta {
    /// Ponto do mundo da câmera (mm) na janela (px): `camera.para_tela` mais o canto da moldura.
    pub fn na_janela(&self, p: PontoPlanta) -> Ponto {
        let q = self.camera.para_tela(p, self.moldura.tela);
        Ponto {
            x: self.moldura.esquerda + q.x,
            y: self.moldura.topo + q.y,
        }
    }
}

/// Um ponto da obra: a planta (mm) e a altura (mm).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Ponto3 {
    pub planta: PontoPlanta,
    pub z: f64,
}

/// Uma parede (ou o trecho dela na face) como caixa: o retângulo da base e a altura.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Bloco {
    pub base: [PontoPlanta; 4],
    pub altura: f64,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Cena {
    /// Meio da base da face, na planta (mm): o ponto que a passagem segue.
    pub ancora: PontoPlanta,
    /// Largura da face (mm).
    pub largura: f64,
    /// Quanto a câmera gira do começo ao fim da ida (rad), já com o sentido escolhido.
    pub giro: f64,
    /// As paredes inteiras (a da face também): somem até `FIM_DAS_OUTRAS`.
    pub outras: Vec<Bloco>,
    /// O trecho de cada parede que está na face.
    pub blocos: Vec<Bloco>,
    /// O retângulo de frente de cada trecho (4 cantos: piso esquerdo, piso direito, topo direito, topo esquerdo).
    pub frentes: Vec<[Ponto3; 4]>,
    /// O retângulo de cada abertura da face, na mesma ordem de cantos.
    pub aberturas: Vec<[Ponto3; 4]>,
}

/// Quanto o giro vale: o caminho mais curto, com o empate (180° ± 0,5°) sempre anti-horário na tela.
fn girar_pelo_menor_caminho(giro: f64) -> f64 {
    if giro >= PI - FOLGA_DO_EMPATE_GRAUS.to_radians() {
        giro - 2.0 * PI
    } else {
        giro
    }
}

fn pontas_do_alvo(alvo: &AlvoDaFace) -> (PontoPlanta, PontoPlanta) {
    match *alvo {
        AlvoDaFace::Aresta { esquerdo, direito }
        | AlvoDaFace::Solta {
            esquerdo, direito, ..
        } => (esquerdo, direito),
    }
}

/// Altura válida (mm): não finita ou negativa vale 0.
fn altura_valida(altura: f64) -> f64 {
    if altura.is_finite() && altura >= 0.0 {
        altura
    } else {
        0.0
    }
}

fn altura_da_parede(projeto: &Projeto, parede: Id<Parede>) -> f64 {
    altura_valida(projeto.obter(parede).map_or(0.0, |p| p.altura))
}

fn deslocado(p: PontoPlanta, normal: (f64, f64), d: f64) -> PontoPlanta {
    PontoPlanta::novo(p.x + normal.0 * d, p.y + normal.1 * d)
}

/// A caixa de um trecho da parede, de `s0` a `s1` mm do início, com a faixa do corpo e a altura dada.
fn bloco_do_trecho(w: &ParedeDaRede, s0: f64, s1: f64, altura: f64) -> Bloco {
    let (lo, hi) = w.faixa_do_corpo();
    let normal = w.normal();
    let (a, b) = (w.ponto_em(s0), w.ponto_em(s1));
    Bloco {
        base: [
            deslocado(a, normal, lo),
            deslocado(b, normal, lo),
            deslocado(b, normal, hi),
            deslocado(a, normal, hi),
        ],
        altura: altura_valida(altura),
    }
}

/// Distância (mm) de `p` ao segmento de `a` a `b`.
fn distancia_ao_segmento(p: PontoPlanta, a: PontoPlanta, b: PontoPlanta) -> f64 {
    let (vx, vy) = (b.x - a.x, b.y - a.y);
    let quadrado = vx * vx + vy * vy;
    let t = if quadrado > 0.0 {
        (((p.x - a.x) * vx + (p.y - a.y) * vy) / quadrado).clamp(0.0, 1.0)
    } else {
        0.0
    };
    (p.x - (a.x + vx * t)).hypot(p.y - (a.y + vy * t))
}

/// Se a caixa inteira da parede cruza a tela da planta (`0..=largura` x `0..=altura`, em px).
fn aparece_na_planta(planta: &Ponta, w: &ParedeDaRede) -> bool {
    let tela = planta.moldura.tela;
    let bloco = bloco_do_trecho(w, 0.0, w.comprimento, 0.0);
    let (mut x0, mut x1, mut y0, mut y1) = (
        f64::INFINITY,
        f64::NEG_INFINITY,
        f64::INFINITY,
        f64::NEG_INFINITY,
    );
    for canto in bloco.base {
        let q = planta.camera.para_tela(canto, tela);
        x0 = x0.min(q.x);
        x1 = x1.max(q.x);
        y0 = y0.min(q.y);
        y1 = y1.max(q.y);
    }
    x1 >= 0.0 && x0 <= tela.largura && y1 >= 0.0 && y0 <= tela.altura
}

/// Ponto de um quadro da face: `x` mm ao longo da face, a partir de `e` (na direção `r`), e altura `z`.
fn ponto_da_face(e: PontoPlanta, r: (f64, f64), x: f64, z: f64) -> Ponto3 {
    Ponto3 {
        planta: PontoPlanta::novo(e.x + r.0 * x, e.y + r.1 * x),
        z,
    }
}

/// A cena da passagem para o alvo (a face de frente). `None` se o alvo tem valor não finito, se a
/// distância entre os cantos é menor que 1 mm, ou se a face não existe no nível.
pub fn montar_cena(
    projeto: &Projeto,
    nivel: Id<Nivel>,
    alvo: &AlvoDaFace,
    planta: &Ponta,
) -> Option<Cena> {
    let (esquerdo, direito) = pontas_do_alvo(alvo);
    let finitos = [esquerdo.x, esquerdo.y, direito.x, direito.y]
        .iter()
        .all(|v| v.is_finite());
    if !finitos {
        return None;
    }
    let (ux, uy) = (direito.x - esquerdo.x, direito.y - esquerdo.y);
    let comprimento = ux.hypot(uy);
    if comprimento < 1.0 {
        return None;
    }
    let face: Face = croqui::elevacao::face(projeto, nivel, alvo).ok()?;
    let ancora = PontoPlanta::novo(
        (esquerdo.x + direito.x) / 2.0,
        (esquerdo.y + direito.y) / 2.0,
    );
    let r = (ux / comprimento, uy / comprimento);
    let giro = girar_pelo_menor_caminho(uy.atan2(ux));

    let rede = Rede::do_nivel_com_mais_baixo(
        projeto,
        nivel,
        projeto.vista().nivel_mais_baixo().or(Some(nivel)),
    );

    let mut outras = Vec::new();
    let mut blocos = Vec::new();
    let mut frentes = Vec::new();
    let mut ids_da_face = BTreeSet::new();
    for pf in &face.paredes {
        let Some(w) = rede.parede(pf.parede) else {
            continue;
        };
        ids_da_face.insert(w.id);
        outras.push(bloco_do_trecho(
            w,
            0.0,
            w.comprimento,
            altura_da_parede(projeto, pf.parede),
        ));
        blocos.push(bloco_do_trecho(
            w,
            pf.eixo_do_x(pf.x0),
            pf.eixo_do_x(pf.x1),
            pf.altura,
        ));
        let altura = altura_valida(pf.altura);
        frentes.push([
            ponto_da_face(esquerdo, r, pf.x0, 0.0),
            ponto_da_face(esquerdo, r, pf.x1, 0.0),
            ponto_da_face(esquerdo, r, pf.x1, altura),
            ponto_da_face(esquerdo, r, pf.x0, altura),
        ]);
    }

    let mut demais: Vec<(f64, Id<Parede>, &ParedeDaRede)> = rede
        .paredes()
        .iter()
        .filter(|w| !ids_da_face.contains(&w.id) && aparece_na_planta(planta, w))
        .map(|w| (distancia_ao_segmento(ancora, w.inicio, w.fim), w.id, w))
        .collect();
    demais.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)));
    outras.extend(
        demais.into_iter().take(LIMITE_DE_PAREDES).map(|(_, _, w)| {
            bloco_do_trecho(w, 0.0, w.comprimento, altura_da_parede(projeto, w.id))
        }),
    );

    let aberturas = face
        .aberturas
        .iter()
        .map(|ab| {
            let (x0, x1) = (ab.distancia, ab.distancia + ab.largura);
            let (z0, z1) = (ab.peitoril, ab.peitoril + ab.altura);
            [
                ponto_da_face(esquerdo, r, x0, z0),
                ponto_da_face(esquerdo, r, x1, z0),
                ponto_da_face(esquerdo, r, x1, z1),
                ponto_da_face(esquerdo, r, x0, z1),
            ]
        })
        .collect();

    Some(Cena {
        ancora,
        largura: face.largura,
        giro,
        outras,
        blocos,
        frentes,
        aberturas,
    })
}

/// Sentido da passagem: a ida (da planta até a parede de frente) e a volta.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Sentido {
    Ida,
    Volta,
}

/// O que vale num instante. `u` é a posição no caminho da IDA (0 = planta, 1 = de frente), também na volta.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Instante {
    pub u: f64,
    pub camada: f64,
    pub planta: f64,
    pub acabou: bool,
}

/// O que vale no instante `ms` (ms desde o começo do sentido). `ms` negativo ou `NaN` vale 0.
pub fn instante(sentido: Sentido, ms: f64) -> Instante {
    let ms = if ms.is_nan() || ms < 0.0 { 0.0 } else { ms };
    match sentido {
        Sentido::Ida => Instante {
            u: (ms / MOVIMENTO_IDA_MS).min(1.0),
            camada: if ms <= MOVIMENTO_IDA_MS {
                1.0
            } else {
                (1.0 - (ms - MOVIMENTO_IDA_MS) / APAGA_IDA_MS).clamp(0.0, 1.0)
            },
            planta: (1.0 - ms / PLANTA_SOME_MS).clamp(0.0, 1.0),
            acabou: ms >= IDA_MS,
        },
        Sentido::Volta => Instante {
            u: (1.0 - ms / MOVIMENTO_VOLTA_MS).clamp(0.0, 1.0),
            camada: if ms <= MOVIMENTO_VOLTA_MS {
                1.0
            } else {
                (1.0 - (ms - MOVIMENTO_VOLTA_MS) / APAGA_VOLTA_MS).clamp(0.0, 1.0)
            },
            planta: 0.0,
            acabou: ms >= VOLTA_MS,
        },
    }
}

/// Opacidade das outras paredes: 1 em u = 0, 0 a partir de u = 0,7, em linha reta. `NaN` vale u = 0.
pub fn opacidade_das_outras(u: f64) -> f64 {
    let u = if u.is_nan() { 0.0 } else { u.clamp(0.0, 1.0) };
    (1.0 - u / FIM_DAS_OUTRAS).clamp(0.0, 1.0)
}

/// Curva do movimento: 3u² − 2u³, com `u` limitado a 0..=1 (`NaN` vale 0).
fn curva(u: f64) -> f64 {
    let u = if u.is_nan() { 0.0 } else { u.clamp(0.0, 1.0) };
    3.0 * u * u - 2.0 * u * u * u
}

/// A projeção de um instante.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Pose {
    /// Âncora da planta (mm).
    pub planta: PontoPlanta,
    /// Âncora na janela (px).
    pub ancora: Ponto,
    /// Escala da face (px por mm).
    pub escala: f64,
    /// Giro da planta (rad).
    pub giro: f64,
    /// Inclinação: 0 é a planta vista de cima; π/2 é a parede de frente (rad).
    pub inclinacao: f64,
}

/// A pose no instante `u` (0 = planta, 1 = de frente). A volta usa o mesmo `u`.
pub fn pose(cena: &Cena, planta: &Ponta, vista: &Ponta, u: f64) -> Pose {
    let e = curva(u);
    let s0 = ct::limitar_escala(planta.camera.px_por_mm);
    let s1 = ct::limitar_escala(vista.camera.px_por_mm);
    let a = planta.na_janela(cena.ancora);
    let b = vista.na_janela(PontoPlanta::novo(cena.largura / 2.0, 0.0));
    Pose {
        planta: cena.ancora,
        ancora: Ponto {
            x: a.x + (b.x - a.x) * e,
            y: a.y + (b.y - a.y) * e,
        },
        escala: (s0.ln() + (s1.ln() - s0.ln()) * e).exp(),
        giro: cena.giro * e,
        inclinacao: FRAC_PI_2 * e,
    }
}

impl Pose {
    /// Põe na janela (px) um ponto da obra: `(planta, altura)`.
    pub fn projetar(&self, p: Ponto3) -> Ponto {
        let (seno, cosseno) = self.giro.sin_cos();
        let (seno_q, cosseno_q) = self.inclinacao.sin_cos();
        let (dx, dy) = (p.planta.x - self.planta.x, p.planta.y - self.planta.y);
        let lado = dx * cosseno + dy * seno;
        let fundo = -dx * seno + dy * cosseno;
        Ponto {
            x: self.ancora.x + self.escala * lado,
            y: self.ancora.y - self.escala * (fundo * cosseno_q + p.z * seno_q),
        }
    }

    /// `matrix(a b c d e f)` do SVG que põe na janela o desenho da planta (X para a direita, Y = −y do
    /// mundo), no piso.
    pub fn matriz_do_piso(&self) -> [f64; 6] {
        let (seno, cosseno) = self.giro.sin_cos();
        let s = self.escala;
        let k = s * self.inclinacao.cos();
        [
            s * cosseno,
            k * seno,
            -s * seno,
            k * cosseno,
            self.ancora.x - s * (cosseno * self.planta.x + seno * self.planta.y),
            self.ancora.y - k * (seno * self.planta.x - cosseno * self.planta.y),
        ]
    }
}

/// O `transform` (`matrix(a b c d e f)`) de uma matriz do piso. `a` a `d` vão com 8 casas: a escala multiplica
/// milímetros, e 4 casas davam 2,5 px de erro a 50 m da origem. `e` e `f` (px) vão com 3 casas.
pub fn texto_da_matriz(m: [f64; 6]) -> String {
    format!(
        "matrix({:.8} {:.8} {:.8} {:.8} {:.3} {:.3})",
        m[0], m[1], m[2], m[3], m[4], m[5]
    )
}

/// Os `d` dos `<path>` da camada, em px a partir de `origem` (o canto da caixa em que a camada desenha).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Tracos {
    pub outras: String,
    pub blocos: String,
    pub frentes: String,
    pub aberturas: String,
}

/// Os `d` de cada grupo: um `d` por bloco (ou quadro), separados por espaço.
pub fn tracos(cena: &Cena, pose: &Pose, origem: Ponto) -> Tracos {
    Tracos {
        outras: grupo_de_blocos(&cena.outras, pose, origem),
        blocos: grupo_de_blocos(&cena.blocos, pose, origem),
        frentes: grupo_de_quadros(&cena.frentes, pose, origem),
        aberturas: grupo_de_quadros(&cena.aberturas, pose, origem),
    }
}

fn finito(p: Ponto) -> bool {
    p.x.is_finite() && p.y.is_finite()
}

/// Um polígono fechado: `M` no primeiro ponto, `L` nos outros, `Z` no fim. Números com 1 casa.
fn poligono(pontos: &[Ponto]) -> String {
    let mut partes: Vec<String> = pontos
        .iter()
        .enumerate()
        .map(|(i, p)| {
            let letra = if i == 0 { "M" } else { "L" };
            format!("{letra} {:.1} {:.1}", p.x, p.y)
        })
        .collect();
    partes.push("Z".to_string());
    partes.join(" ")
}

/// Um segmento aberto, de `a` a `b`.
fn segmento(a: Ponto, b: Ponto) -> String {
    format!("M {:.1} {:.1} L {:.1} {:.1}", a.x, a.y, b.x, b.y)
}

/// A caixa de um bloco: o quadrado da base, o do topo e as 4 arestas em pé. Ponto não finito: pula o bloco.
fn bloco_em_d(bloco: &Bloco, pose: &Pose, origem: Ponto) -> Option<String> {
    let ponto = |c: PontoPlanta, z: f64| {
        let p = pose.projetar(Ponto3 { planta: c, z });
        Ponto {
            x: p.x - origem.x,
            y: p.y - origem.y,
        }
    };
    let base: Vec<Ponto> = bloco.base.iter().map(|c| ponto(*c, 0.0)).collect();
    let topo: Vec<Ponto> = bloco.base.iter().map(|c| ponto(*c, bloco.altura)).collect();
    if !base.iter().chain(&topo).all(|p| finito(*p)) {
        return None;
    }
    let mut partes = vec![poligono(&base), poligono(&topo)];
    partes.extend(base.iter().zip(&topo).map(|(b, t)| segmento(*b, *t)));
    Some(partes.join(" "))
}

fn grupo_de_blocos(blocos: &[Bloco], pose: &Pose, origem: Ponto) -> String {
    blocos
        .iter()
        .filter_map(|b| bloco_em_d(b, pose, origem))
        .collect::<Vec<_>>()
        .join(" ")
}

/// Um quadro (frente ou abertura): `M L L L Z`. Ponto não finito: pula o quadro.
fn grupo_de_quadros(quadros: &[[Ponto3; 4]], pose: &Pose, origem: Ponto) -> String {
    quadros
        .iter()
        .filter_map(|quadro| {
            let pontos: Vec<Ponto> = quadro
                .iter()
                .map(|p| {
                    let q = pose.projetar(*p);
                    Ponto {
                        x: q.x - origem.x,
                        y: q.y - origem.y,
                    }
                })
                .collect();
            pontos.iter().all(|p| finito(*p)).then(|| poligono(&pontos))
        })
        .collect::<Vec<_>>()
        .join(" ")
}

/// O que engolir de toque (também puro, no mesmo arquivo).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Resposta {
    Passa,
    Engole,
    EngoleETermina,
    PassaECancela,
}

/// Onde o evento caiu, e se há passagem em curso.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Momento {
    pub em_passagem: bool,
    pub no_croqui: bool,
}

/// Quem engole os toques durante a passagem: os ponteiros, o clique que o navegador inventa e as teclas.
#[derive(Debug, Default)]
pub struct Engolidor {
    ponteiros: BTreeSet<i32>,
    /// Até quando (ms) o próximo `click` ainda é do toque que acabou de soltar.
    clique_ate: Option<f64>,
    teclas: BTreeSet<String>,
}

impl Engolidor {
    pub fn pressionar(&mut self, ponteiro: i32, m: Momento) -> Resposta {
        if !m.em_passagem {
            // Sem passagem, nenhum ponteiro apoiado vale: um `pointerup` que nunca chegou não pode engolir o resto.
            self.clique_ate = None;
            self.ponteiros.clear();
            return Resposta::Passa;
        }
        if !m.no_croqui {
            return Resposta::PassaECancela;
        }
        self.ponteiros.insert(ponteiro);
        Resposta::EngoleETermina
    }

    pub fn mover(&self, ponteiro: i32, m: Momento) -> Resposta {
        if self.ponteiros.contains(&ponteiro) || (m.em_passagem && m.no_croqui) {
            Resposta::Engole
        } else {
            Resposta::Passa
        }
    }

    pub fn soltar(&mut self, ponteiro: i32, agora: f64, m: Momento) -> Resposta {
        if self.ponteiros.remove(&ponteiro) {
            self.clique_ate = Some(agora + CLIQUE_ATE_MS);
            return Resposta::Engole;
        }
        // A palma que já estava apoiada ao começar a passagem: não termina a passagem.
        if m.em_passagem && m.no_croqui {
            Resposta::Engole
        } else {
            Resposta::Passa
        }
    }

    pub fn cancelar(&mut self, ponteiro: i32, m: Momento) -> Resposta {
        let guardado = self.ponteiros.remove(&ponteiro);
        if guardado || (m.em_passagem && m.no_croqui) {
            Resposta::Engole
        } else {
            Resposta::Passa
        }
    }

    /// `mousedown` e `mouseup`, que o navegador inventa junto do toque.
    pub fn mouse(&self, agora: f64, m: Momento) -> Resposta {
        let clique = self.clique_ate.is_some_and(|ate| agora <= ate);
        if !self.ponteiros.is_empty() || clique || (m.em_passagem && m.no_croqui) {
            Resposta::Engole
        } else {
            Resposta::Passa
        }
    }

    pub fn clicar(&mut self, agora: f64, m: Momento) -> Resposta {
        // O clique que vence some sempre; só o que ainda vale é engolido.
        if self.clique_ate.take().is_some_and(|ate| agora <= ate) {
            return Resposta::Engole;
        }
        if !m.em_passagem {
            return Resposta::Passa;
        }
        if m.no_croqui {
            Resposta::EngoleETermina
        } else {
            Resposta::PassaECancela
        }
    }

    pub fn tecla_desce(
        &mut self,
        tecla: &str,
        repetida: bool,
        com_modificador: bool,
        m: Momento,
    ) -> Resposta {
        if com_modificador || TECLAS_DE_MODIFICADOR.contains(&tecla) {
            return Resposta::Passa;
        }
        if m.em_passagem {
            if !m.no_croqui {
                return Resposta::PassaECancela;
            }
            if repetida {
                return Resposta::Engole;
            }
            self.teclas.insert(tecla.to_string());
            return Resposta::EngoleETermina;
        }
        if repetida && self.teclas.contains(tecla) {
            return Resposta::Engole;
        }
        self.teclas.remove(tecla);
        Resposta::Passa
    }

    pub fn tecla_sobe(&mut self, tecla: &str) -> Resposta {
        if self.teclas.remove(tecla) {
            Resposta::Engole
        } else {
            Resposta::Passa
        }
    }
}

#[cfg(test)]
mod testes {
    use super::*;
    use croqui::elevacao::face_no_toque;
    use modelo::{Abertura, Ambiente, Comodo, Fase, LadoReferencia, TipoAbertura};

    use crate::elevacao_tela::enquadrar_face;

    fn p(x: f64, y: f64) -> PontoPlanta {
        PontoPlanta::novo(x, y)
    }

    fn perto(a: f64, b: f64, tol: f64, onde: &str) {
        assert!((a - b).abs() <= tol, "{onde}: {a} != {b}");
    }

    fn perto_ponto(a: Ponto, b: Ponto, tol: f64, onde: &str) {
        perto(a.x, b.x, tol, onde);
        perto(a.y, b.y, tol, onde);
    }

    fn poses_perto(a: Pose, b: Pose) {
        perto(a.escala, b.escala, 1e-9, "escala");
        perto(a.giro, b.giro, 1e-9, "giro");
        perto(a.inclinacao, b.inclinacao, 1e-9, "inclinação");
        perto_ponto(a.ancora, b.ancora, 1e-6, "âncora");
    }

    /// A planta do exemplo: câmera no centro, 0,2 px/mm, moldura de 1000 x 600 em (10, 120).
    fn planta_padrao() -> Ponta {
        Ponta {
            camera: Camera {
                centro: p(0.0, 0.0),
                px_por_mm: 0.2,
            },
            moldura: Moldura {
                esquerda: 10.0,
                topo: 120.0,
                tela: Tela {
                    largura: 1000.0,
                    altura: 600.0,
                },
            },
        }
    }

    /// A vista do exemplo: câmera em (1925, 1350), 0,15 px/mm, moldura de 1000 x 540 em (10, 180).
    fn vista_padrao() -> Ponta {
        Ponta {
            camera: Camera {
                centro: p(1925.0, 1350.0),
                px_por_mm: 0.15,
            },
            moldura: Moldura {
                esquerda: 10.0,
                topo: 180.0,
                tela: Tela {
                    largura: 1000.0,
                    altura: 540.0,
                },
            },
        }
    }

    /// Um projeto de teste: um nível (com a `elevacao`, se `com_nivel`), um ambiente e as paredes
    /// `(início, fim, altura)`, de espessura 150 e lado Centro. Cada espaço fechado vira cômodo.
    /// `aberturas`: (índice da parede, tipo, posição, largura, altura, peitoril).
    struct Cenario {
        projeto: Projeto,
        nivel: Id<Nivel>,
        paredes: Vec<Id<Parede>>,
    }

    fn cenario(
        trechos: &[(PontoPlanta, PontoPlanta, f64)],
        elevacao: f64,
        com_nivel: bool,
        aberturas: &[(usize, TipoAbertura, f64, f64, f64, f64)],
    ) -> Cenario {
        let mut projeto = Projeto::novo("teste");
        let nivel = Id::novo();
        let ambiente = Id::novo();
        let mut paredes = Vec::new();
        projeto
            .transacao("montar", |tx| {
                if com_nivel {
                    tx.inserir_com_id(
                        nivel,
                        Nivel {
                            nome: "Térreo".into(),
                            elevacao,
                            pe_direito: 2700.0,
                            ordem: 0,
                            etiquetas: vec![],
                        },
                    )?;
                }
                tx.inserir_com_id(
                    ambiente,
                    Ambiente {
                        nome: "Ambiente".into(),
                        pe_direito: 2700.0,
                        ordem: 0,
                        nivel: com_nivel.then_some(nivel),
                        etiquetas: vec![],
                        codigo: 0,
                    },
                )?;
                for (inicio, fim, altura) in trechos {
                    paredes.push(tx.inserir(Parede {
                        ambiente,
                        nivel: None,
                        inicio: *inicio,
                        fim: *fim,
                        espessura: 150.0,
                        altura: *altura,
                        lado_referencia: LadoReferencia::Centro,
                        fase: Fase::Existente,
                        etiquetas: vec![],
                        material_face_esquerda: None,
                        material_face_direita: None,
                    }));
                }
                for (indice, tipo, posicao, largura, altura, peitoril) in aberturas {
                    tx.inserir(Abertura {
                        parede: paredes[*indice],
                        tipo: *tipo,
                        posicao: *posicao,
                        largura: *largura,
                        altura: *altura,
                        peitoril: *peitoril,
                        sentido: None,
                        detalhe: None,
                        fase: Fase::Existente,
                        etiquetas: vec![],
                    });
                }
                Ok(())
            })
            .expect("paredes de teste");
        let contornos = if com_nivel {
            projeto.detectar_contornos_de_ambiente(ambiente)
        } else {
            Vec::new()
        };
        projeto
            .transacao("comodos", |tx| {
                for contorno in &contornos {
                    tx.inserir(Comodo {
                        nome: "Sala".to_owned(),
                        nivel,
                        ambiente: Some(ambiente),
                        contorno: contorno.clone(),
                        pe_direito: None,
                        etiquetas: vec![],
                        medidas_travadas: vec![],
                    });
                }
                Ok(())
            })
            .expect("cômodos de teste");
        Cenario {
            projeto,
            nivel,
            paredes,
        }
    }

    /// A sala: eixo de 4000 x 3000 em volta da origem. Parede 0 é a de baixo.
    fn trechos_da_sala(altura: f64) -> Vec<(PontoPlanta, PontoPlanta, f64)> {
        vec![
            (p(-2000.0, -1500.0), p(2000.0, -1500.0), altura),
            (p(2000.0, -1500.0), p(2000.0, 1500.0), altura),
            (p(2000.0, 1500.0), p(-2000.0, 1500.0), altura),
            (p(-2000.0, 1500.0), p(-2000.0, -1500.0), altura),
        ]
    }

    /// Lado de dentro da parede de baixo da sala, visto de dentro (esquerdo a leste).
    fn alvo_da_sala_de_baixo() -> AlvoDaFace {
        AlvoDaFace::Aresta {
            esquerdo: p(1925.0, -1425.0),
            direito: p(-1925.0, -1425.0),
        }
    }

    fn girar_planta(q: PontoPlanta, graus: f64) -> PontoPlanta {
        let (seno, cosseno) = graus.to_radians().sin_cos();
        p(q.x * cosseno - q.y * seno, q.x * seno + q.y * cosseno)
    }

    /// Ordena as paredes de fora pelo canto, para comparar cenas de projetos diferentes (os `Id` mudam).
    fn ordenada(mut cena: Cena) -> Cena {
        cena.outras.sort_by(|a, b| {
            a.base[0]
                .x
                .total_cmp(&b.base[0].x)
                .then(a.base[0].y.total_cmp(&b.base[0].y))
        });
        cena
    }

    /// Confere, em u = 0, os cantos da base de cada bloco; em u = 1, os cantos de cada frente.
    /// `e` e `r` são o canto esquerdo e a direção de quem olha a face.
    fn conferir_pontas(cena: &Cena, planta: &Ponta, vista: &Ponta, e: PontoPlanta, r: (f64, f64)) {
        let inicio = pose(cena, planta, vista, 0.0);
        for bloco in cena.outras.iter().chain(&cena.blocos) {
            for canto in bloco.base {
                perto_ponto(
                    inicio.projetar(Ponto3 {
                        planta: canto,
                        z: 0.0,
                    }),
                    planta.na_janela(canto),
                    0.5,
                    "canto da base",
                );
            }
        }
        let fim = pose(cena, planta, vista, 1.0);
        for quadro in &cena.frentes {
            for ponto in quadro {
                let x = (ponto.planta.x - e.x) * r.0 + (ponto.planta.y - e.y) * r.1;
                perto_ponto(
                    fim.projetar(*ponto),
                    vista.na_janela(p(x, ponto.z)),
                    0.5,
                    "canto da frente",
                );
            }
        }
    }

    /// Confere as pontas da face de cada lado da parede (`m` é o meio da base, `n` a normal).
    fn conferir_os_dois_lados(c: &Cenario, parede: Id<Parede>, m: PontoPlanta, n: (f64, f64)) {
        let planta = planta_padrao();
        for lado in [1.0, -1.0] {
            let toque = p(m.x + lado * 300.0 * n.0, m.y + lado * 300.0 * n.1);
            let alvo = face_no_toque(&c.projeto, c.nivel, parede, toque).expect("alvo da face");
            let (e, d) = pontas_do_alvo(&alvo);
            let comprimento = (d.x - e.x).hypot(d.y - e.y);
            let r = ((d.x - e.x) / comprimento, (d.y - e.y) / comprimento);
            let face = croqui::elevacao::face(&c.projeto, c.nivel, &alvo).expect("face");
            let tela = Tela {
                largura: 1000.0,
                altura: 540.0,
            };
            let vista = Ponta {
                camera: enquadrar_face(&face, 1, tela),
                moldura: Moldura {
                    esquerda: 10.0,
                    topo: 180.0,
                    tela,
                },
            };
            let cena = montar_cena(&c.projeto, c.nivel, &alvo, &planta).expect("cena");
            conferir_pontas(&cena, &planta, &vista, e, r);
        }
    }

    #[test]
    fn exemplo_da_sala_a_meio_caminho() {
        let c = cenario(&trechos_da_sala(2700.0), 0.0, true, &[]);
        let planta = planta_padrao();
        let vista = vista_padrao();
        let cena = montar_cena(&c.projeto, c.nivel, &alvo_da_sala_de_baixo(), &planta)
            .expect("cena da sala");
        perto(cena.giro, -PI, 1e-9, "giro do empate");

        let inicio = pose(&cena, &planta, &vista, 0.0);
        perto_ponto(
            inicio.ancora,
            Ponto { x: 510.0, y: 705.0 },
            0.01,
            "âncora em u = 0",
        );
        let canto_esquerdo = planta.na_janela(p(1925.0, -1425.0));
        perto_ponto(
            canto_esquerdo,
            Ponto { x: 895.0, y: 705.0 },
            0.01,
            "canto em u = 0",
        );

        let fim = pose(&cena, &planta, &vista, 1.0);
        perto_ponto(
            fim.ancora,
            Ponto { x: 510.0, y: 652.5 },
            0.01,
            "âncora em u = 1",
        );

        let meio = pose(&cena, &planta, &vista, 0.5);
        perto_ponto(
            meio.ancora,
            Ponto {
                x: 510.0,
                y: 678.75,
            },
            0.01,
            "âncora em u = 0,5",
        );
        perto(meio.giro, -PI / 2.0, 1e-9, "giro em u = 0,5");
        perto(meio.inclinacao, PI / 4.0, 1e-9, "inclinação em u = 0,5");
        perto(meio.escala, 0.173205, 1e-6, "escala em u = 0,5");
        let canto = meio.projetar(Ponto3 {
            planta: p(1925.0, -1425.0),
            z: 0.0,
        });
        perto_ponto(
            canto,
            Ponto {
                x: 510.0,
                y: 442.99,
            },
            0.01,
            "canto esquerdo em u = 0,5",
        );
        assert!(
            canto.y < 678.75,
            "o canto sobe, rumo à esquerda do anti-horário"
        );
    }

    #[test]
    fn pontas_da_face_da_sala_em_varios_angulos_sentidos_e_niveis() {
        for elevacao in [0.0, 3000.0] {
            for graus in [0.0, 90.0, 180.0, 270.0, 37.0] {
                for trocada in [false, true] {
                    let mut trechos: Vec<_> = trechos_da_sala(2700.0)
                        .into_iter()
                        .map(|(a, b, h)| (girar_planta(a, graus), girar_planta(b, graus), h))
                        .collect();
                    if trocada {
                        let (a, b, h) = trechos[0];
                        trechos[0] = (b, a, h);
                    }
                    let c = cenario(&trechos, elevacao, true, &[]);
                    let m = girar_planta(p(0.0, -1500.0), graus);
                    let n = girar_planta(p(0.0, 1.0), graus);
                    conferir_os_dois_lados(&c, c.paredes[0], m, (n.x, n.y));
                }
            }
        }
    }

    #[test]
    fn pontas_de_parede_solta_com_inicio_e_fim_trocados() {
        for trocada in [false, true] {
            for graus in [0.0, 37.0] {
                let (a, b) = if trocada {
                    (p(3000.0, 0.0), p(0.0, 0.0))
                } else {
                    (p(0.0, 0.0), p(3000.0, 0.0))
                };
                let c = cenario(
                    &[(girar_planta(a, graus), girar_planta(b, graus), 2700.0)],
                    0.0,
                    true,
                    &[],
                );
                let m = girar_planta(p(1500.0, 0.0), graus);
                let n = girar_planta(p(0.0, 1.0), graus);
                conferir_os_dois_lados(&c, c.paredes[0], m, (n.x, n.y));
            }
        }
    }

    #[test]
    fn nivel_com_cota_nao_muda_a_cena() {
        let cena_com = |elevacao: f64| {
            let c = cenario(&trechos_da_sala(2700.0), elevacao, true, &[]);
            ordenada(
                montar_cena(
                    &c.projeto,
                    c.nivel,
                    &alvo_da_sala_de_baixo(),
                    &planta_padrao(),
                )
                .expect("cena"),
            )
        };
        assert_eq!(cena_com(0.0), cena_com(3000.0));
    }

    #[test]
    fn canto_esquerdo_fica_a_esquerda_e_o_empate_e_anti_horario() {
        for graus in [0.0, 37.0, 90.0, 180.0, 270.0, -0.4, 0.4] {
            let trechos: Vec<_> = trechos_da_sala(2700.0)
                .into_iter()
                .map(|(a, b, h)| (girar_planta(a, graus), girar_planta(b, graus), h))
                .collect();
            let c = cenario(&trechos, 0.0, true, &[]);
            let planta = planta_padrao();
            let vista = vista_padrao();
            let m = girar_planta(p(0.0, -1500.0), graus);
            for lado in [1.0, -1.0] {
                let n = girar_planta(p(0.0, 1.0), graus);
                let toque = p(m.x + lado * 300.0 * n.x, m.y + lado * 300.0 * n.y);
                let alvo = face_no_toque(&c.projeto, c.nivel, c.paredes[0], toque).expect("alvo");
                let cena = montar_cena(&c.projeto, c.nivel, &alvo, &planta).expect("cena");
                let (e, d) = pontas_do_alvo(&alvo);
                let fim = pose(&cena, &planta, &vista, 1.0);
                let x_esquerdo = fim.projetar(Ponto3 { planta: e, z: 0.0 }).x;
                let x_direito = fim.projetar(Ponto3 { planta: d, z: 0.0 }).x;
                assert!(x_esquerdo < x_direito, "graus {graus}, lado {lado}");
                assert!(
                    cena.giro.abs() <= (180.5f64).to_radians() + 1e-12,
                    "graus {graus}"
                );
                // Lado de dentro, no empate (±0,4°): o giro é negativo.
                if lado > 0.0 && (graus == -0.4 || graus == 0.4) {
                    assert!(cena.giro < 0.0, "empate no graus {graus} deve ser negativo");
                }
            }
        }
    }

    #[test]
    fn volta_desfaz_a_ida() {
        let c = cenario(&trechos_da_sala(2700.0), 0.0, true, &[]);
        let planta = planta_padrao();
        let vista = vista_padrao();
        let cena =
            montar_cena(&c.projeto, c.nivel, &alvo_da_sala_de_baixo(), &planta).expect("cena");
        perto(instante(Sentido::Volta, 0.0).u, 1.0, 1e-12, "volta em 0");
        perto(
            instante(Sentido::Volta, 350.0).u,
            0.0,
            1e-12,
            "volta em 350",
        );
        let mut anterior = 1.0;
        for ms in 0..=350 {
            let u = instante(Sentido::Volta, f64::from(ms)).u;
            assert!(u <= anterior + 1e-12, "a volta não sobe em {ms} ms");
            anterior = u;
        }
        for k in 0..=10 {
            let u = f64::from(k) / 10.0;
            let ms = (1.0 - u) * 350.0;
            let voltou = instante(Sentido::Volta, ms).u;
            perto(voltou, u, 1e-9, "u da volta");
            poses_perto(
                pose(&cena, &planta, &vista, voltou),
                pose(&cena, &planta, &vista, u),
            );
        }
    }

    #[test]
    fn sem_pulo_entre_quadros() {
        let c = cenario(&trechos_da_sala(2700.0), 0.0, true, &[]);
        let alvo = alvo_da_sala_de_baixo();
        let cena = montar_cena(&c.projeto, c.nivel, &alvo, &planta_padrao()).expect("cena");
        for escala in [0.02, 2.0] {
            let planta = Ponta {
                camera: Camera {
                    centro: p(0.0, 0.0),
                    px_por_mm: escala,
                },
                ..planta_padrao()
            };
            let vista = vista_padrao();
            let mut antes = pose(&cena, &planta, &vista, 0.0);
            for k in 1..=60 {
                let depois = pose(&cena, &planta, &vista, f64::from(k) / 60.0);
                assert!(
                    (depois.giro - antes.giro).abs() <= 5f64.to_radians() + 1e-12,
                    "giro salta no passo {k}, escala {escala}"
                );
                assert!(
                    (depois.inclinacao - antes.inclinacao).abs() <= 5f64.to_radians() + 1e-12,
                    "inclinação salta no passo {k}, escala {escala}"
                );
                antes = depois;
            }
        }

        let tela = Tela {
            largura: 1180.0,
            altura: 820.0,
        };
        let planta = Ponta {
            camera: Camera::enquadrar(Some((p(-2000.0, -1500.0), p(2000.0, 1500.0))), tela),
            moldura: Moldura {
                esquerda: 0.0,
                topo: 0.0,
                tela,
            },
        };
        let face = croqui::elevacao::face(&c.projeto, c.nivel, &alvo).expect("face");
        let vista = Ponta {
            camera: enquadrar_face(&face, 1, tela),
            moldura: Moldura {
                esquerda: 0.0,
                topo: 0.0,
                tela,
            },
        };
        let limite = 1180f64.hypot(820.0) / 10.0;
        let cantos = |u: f64| -> Vec<Ponto> {
            let q = pose(&cena, &planta, &vista, u);
            cena.frentes
                .iter()
                .flat_map(|f| f.iter())
                .map(|canto| q.projetar(*canto))
                .collect()
        };
        let mut antes = cantos(0.0);
        for k in 1..=60 {
            let depois = cantos(f64::from(k) / 60.0);
            for (a, b) in antes.iter().zip(&depois) {
                let passo = (b.x - a.x).hypot(b.y - a.y);
                assert!(passo <= limite, "canto anda {passo} px no passo {k}");
            }
            antes = depois;
        }
    }

    #[test]
    fn matriz_do_piso_bate_com_a_projecao() {
        let c = cenario(&trechos_da_sala(2700.0), 0.0, true, &[]);
        let planta = planta_padrao();
        let vista = vista_padrao();
        let cena =
            montar_cena(&c.projeto, c.nivel, &alvo_da_sala_de_baixo(), &planta).expect("cena");
        for u in [0.0, 0.3, 1.0] {
            let q = pose(&cena, &planta, &vista, u);
            let m = q.matriz_do_piso();
            for ponto in [p(0.0, 0.0), p(1234.5, -678.9), p(-1925.0, 1425.0)] {
                let x = m[0] * ponto.x + m[2] * (-ponto.y) + m[4];
                let y = m[1] * ponto.x + m[3] * (-ponto.y) + m[5];
                let esperado = q.projetar(Ponto3 {
                    planta: ponto,
                    z: 0.0,
                });
                perto(x, esperado.x, 1e-6, "X da matriz");
                perto(y, esperado.y, 1e-6, "Y da matriz");
            }
        }
    }

    #[test]
    fn tempo_da_ida_e_da_volta() {
        let ida = [
            (0.0, 0.0, 1.0, 1.0, false),
            (50.0, 50.0 / 480.0, 1.0, 0.5, false),
            (100.0, 100.0 / 480.0, 1.0, 0.0, false),
            (240.0, 0.5, 1.0, 0.0, false),
            (480.0, 1.0, 1.0, 0.0, false),
            (540.0, 1.0, 0.5, 0.0, false),
            (600.0, 1.0, 0.0, 0.0, true),
            (-5.0, 0.0, 1.0, 1.0, false),
            (f64::NAN, 0.0, 1.0, 1.0, false),
        ];
        for (ms, u, camada, planta, acabou) in ida {
            let i = instante(Sentido::Ida, ms);
            perto(i.u, u, 1e-9, "u da ida");
            perto(i.camada, camada, 1e-9, "camada da ida");
            perto(i.planta, planta, 1e-9, "planta da ida");
            assert_eq!(i.acabou, acabou, "acabou da ida em {ms}");
        }
        let volta = [
            (0.0, 1.0, 1.0, 0.0, false),
            (175.0, 0.5, 1.0, 0.0, false),
            (350.0, 0.0, 1.0, 0.0, false),
            (400.0, 0.0, 0.5, 0.0, false),
            (450.0, 0.0, 0.0, 0.0, true),
        ];
        for (ms, u, camada, planta, acabou) in volta {
            let i = instante(Sentido::Volta, ms);
            perto(i.u, u, 1e-9, "u da volta");
            perto(i.camada, camada, 1e-9, "camada da volta");
            perto(i.planta, planta, 1e-9, "planta da volta");
            assert_eq!(i.acabou, acabou, "acabou da volta em {ms}");
        }
    }

    #[test]
    fn opacidade_das_outras_some_ate_setenta_por_cento() {
        perto(opacidade_das_outras(0.0), 1.0, 1e-12, "opacidade em 0");
        perto(opacidade_das_outras(0.35), 0.5, 1e-12, "opacidade em 0,35");
        perto(opacidade_das_outras(0.7), 0.0, 1e-12, "opacidade em 0,7");
        perto(opacidade_das_outras(1.0), 0.0, 1e-12, "opacidade em 1");
        perto(
            opacidade_das_outras(f64::NAN),
            1.0,
            1e-12,
            "opacidade com NaN",
        );
    }

    #[test]
    fn limite_de_sessenta_paredes_e_so_as_visiveis() {
        let mut trechos = trechos_da_sala(2700.0);
        for i in 0..200 {
            let (coluna, linha) = ((i % 20) as f64, (i / 20) as f64);
            let x = -2400.0 + coluna * 200.0;
            let y = -1200.0 + linha * 200.0;
            trechos.push((p(x, y), p(x + 100.0, y), 2700.0));
        }
        let c = cenario(&trechos, 0.0, true, &[]);
        let cena = montar_cena(
            &c.projeto,
            c.nivel,
            &alvo_da_sala_de_baixo(),
            &planta_padrao(),
        )
        .expect("cena");
        assert_eq!(cena.outras.len(), 1 + LIMITE_DE_PAREDES);
        assert_eq!(cena.blocos.len(), 1);
    }

    #[test]
    fn parede_fora_da_tela_nao_entra_e_a_da_face_entra_mesmo_assim() {
        let mut trechos = trechos_da_sala(2700.0);
        trechos.push((p(50_000.0, 50_000.0), p(50_100.0, 50_000.0), 2700.0));
        let c = cenario(&trechos, 0.0, true, &[]);
        let alvo = alvo_da_sala_de_baixo();
        let cena = montar_cena(&c.projeto, c.nivel, &alvo, &planta_padrao()).expect("cena");
        assert_eq!(cena.outras.len(), 4, "a face mais as três visíveis");

        let longe = Ponta {
            camera: Camera {
                centro: p(50_000.0, 0.0),
                px_por_mm: 0.2,
            },
            ..planta_padrao()
        };
        let cena_longe = montar_cena(&c.projeto, c.nivel, &alvo, &longe).expect("cena");
        assert_eq!(cena_longe.outras.len(), 1, "só a da face");
        assert_eq!(cena_longe.blocos.len(), 1);
    }

    #[test]
    fn altura_da_parede_nao_e_o_pe_direito_e_abertura_tem_peitoril() {
        let c = cenario(
            &trechos_da_sala(2400.0),
            0.0,
            true,
            &[(0, TipoAbertura::Janela, 500.0, 800.0, 1200.0, 1000.0)],
        );
        let cena = montar_cena(
            &c.projeto,
            c.nivel,
            &alvo_da_sala_de_baixo(),
            &planta_padrao(),
        )
        .expect("cena");
        let frente = cena.frentes[0];
        perto(frente[0].z, 0.0, 1e-9, "piso");
        perto(frente[2].z, 2400.0, 1e-9, "topo da parede de 2400");
        perto(frente[3].z, 2400.0, 1e-9, "topo da parede de 2400");
        let abertura = cena.aberturas[0];
        perto(abertura[0].z, 1000.0, 1e-9, "peitoril");
        perto(abertura[2].z, 2200.0, 1e-9, "topo da abertura");
        let largura = (abertura[1].planta.x - abertura[0].planta.x)
            .hypot(abertura[1].planta.y - abertura[0].planta.y);
        perto(largura, 800.0, 1e-6, "largura da abertura");
    }

    #[test]
    fn alvo_que_nao_existe_ou_e_degenerado_da_none() {
        let c = cenario(&trechos_da_sala(2700.0), 0.0, true, &[]);
        let planta = planta_padrao();
        let inexistente = AlvoDaFace::Aresta {
            esquerdo: p(9999.0, 9999.0),
            direito: p(-9999.0, 9999.0),
        };
        assert!(montar_cena(&c.projeto, c.nivel, &inexistente, &planta).is_none());
        let iguais = AlvoDaFace::Aresta {
            esquerdo: p(5.0, 5.0),
            direito: p(5.0, 5.0),
        };
        assert!(montar_cena(&c.projeto, c.nivel, &iguais, &planta).is_none());
        let nan = AlvoDaFace::Aresta {
            esquerdo: p(f64::NAN, 0.0),
            direito: p(-1925.0, -1425.0),
        };
        assert!(montar_cena(&c.projeto, c.nivel, &nan, &planta).is_none());
        let vazio = Projeto::novo("vazio");
        assert!(montar_cena(&vazio, Id::novo(), &alvo_da_sala_de_baixo(), &planta).is_none());
    }

    #[test]
    fn projeto_sem_nivel_ainda_monta_a_cena() {
        let c = cenario(&trechos_da_sala(2700.0), 0.0, false, &[]);
        let alvo = face_no_toque(&c.projeto, c.nivel, c.paredes[0], p(0.0, -1400.0))
            .expect("alvo sem nível");
        assert!(montar_cena(&c.projeto, c.nivel, &alvo, &planta_padrao()).is_some());
    }

    #[test]
    fn engolidor_toque_inteiro_e_o_clique_seguinte_passa() {
        const DENTRO: Momento = Momento {
            em_passagem: true,
            no_croqui: true,
        };
        const SEM: Momento = Momento {
            em_passagem: false,
            no_croqui: true,
        };
        let mut e = Engolidor::default();
        assert_eq!(e.pressionar(1, DENTRO), Resposta::EngoleETermina);
        assert_eq!(e.mover(1, SEM), Resposta::Engole);
        assert_eq!(e.soltar(1, 100.0, SEM), Resposta::Engole);
        assert_eq!(e.mouse(150.0, SEM), Resposta::Engole);
        assert_eq!(e.clicar(160.0, SEM), Resposta::Engole);
        assert_eq!(e.clicar(170.0, SEM), Resposta::Passa);
    }

    #[test]
    fn engolidor_palma_ja_apoiada_solta_sem_terminar_e_clique_vencido_passa() {
        const DENTRO: Momento = Momento {
            em_passagem: true,
            no_croqui: true,
        };
        const SEM: Momento = Momento {
            em_passagem: false,
            no_croqui: false,
        };
        let mut e = Engolidor::default();
        assert_eq!(e.soltar(2, 0.0, DENTRO), Resposta::Engole);
        assert_eq!(
            e.mouse(0.0, SEM),
            Resposta::Passa,
            "soltar não deixa clique"
        );

        let mut e = Engolidor::default();
        e.pressionar(1, DENTRO);
        e.soltar(1, 0.0, SEM);
        assert_eq!(e.clicar(701.0, SEM), Resposta::Passa);
    }

    #[test]
    fn engolidor_fora_do_croqui_cancela_a_passagem() {
        const FORA: Momento = Momento {
            em_passagem: true,
            no_croqui: false,
        };
        let mut e = Engolidor::default();
        assert_eq!(e.pressionar(3, FORA), Resposta::PassaECancela);
        assert_eq!(e.clicar(0.0, FORA), Resposta::PassaECancela);
    }

    #[test]
    fn engolidor_teclas_enter_repetido_e_ctrl() {
        const DENTRO: Momento = Momento {
            em_passagem: true,
            no_croqui: true,
        };
        const SEM: Momento = Momento {
            em_passagem: false,
            no_croqui: true,
        };
        let mut e = Engolidor::default();
        assert_eq!(
            e.tecla_desce("Enter", false, false, DENTRO),
            Resposta::EngoleETermina
        );
        assert_eq!(
            e.tecla_desce("Enter", true, false, SEM),
            Resposta::Engole,
            "segurada depois do fim"
        );
        assert_eq!(e.tecla_sobe("Enter"), Resposta::Engole);
        assert_eq!(e.tecla_sobe("Enter"), Resposta::Passa);
        assert_eq!(
            e.tecla_desce("a", true, false, DENTRO),
            Resposta::Engole,
            "repetida não termina"
        );
        assert_eq!(
            e.tecla_desce("Shift", false, false, DENTRO),
            Resposta::Passa
        );
        assert_eq!(
            e.tecla_desce("r", false, true, DENTRO),
            Resposta::Passa,
            "Ctrl+R passa"
        );
    }

    #[test]
    fn tracos_de_um_bloco_e_lista_vazia() {
        let cena = Cena {
            ancora: p(0.0, 0.0),
            largura: 0.0,
            giro: 0.0,
            outras: vec![],
            blocos: vec![Bloco {
                base: [p(0.0, 0.0), p(10.0, 0.0), p(10.0, 5.0), p(0.0, 5.0)],
                altura: 4.0,
            }],
            frentes: vec![],
            aberturas: vec![],
        };
        let origem = Ponto { x: 100.0, y: 190.0 };

        // Pose de u = 0 (planta, inclinação 0): a base e o topo caem no mesmo lugar, e as arestas têm
        // comprimento zero. A origem (100, 190) é descontada.
        let no_piso = Pose {
            planta: p(0.0, 0.0),
            ancora: Ponto { x: 100.0, y: 200.0 },
            escala: 1.0,
            giro: 0.0,
            inclinacao: 0.0,
        };
        let t = tracos(&cena, &no_piso, origem);
        assert_eq!(
            t.blocos,
            "M 0.0 10.0 L 10.0 10.0 L 10.0 5.0 L 0.0 5.0 Z \
             M 0.0 10.0 L 10.0 10.0 L 10.0 5.0 L 0.0 5.0 Z \
             M 0.0 10.0 L 0.0 10.0 M 10.0 10.0 L 10.0 10.0 M 10.0 5.0 L 10.0 5.0 M 0.0 5.0 L 0.0 5.0"
        );

        // De frente (inclinação 90°): o piso vira uma linha em y = 10 e o topo sobe 4 mm (y = 6).
        let de_frente = Pose {
            inclinacao: FRAC_PI_2,
            ..no_piso
        };
        let t = tracos(&cena, &de_frente, origem);
        assert_eq!(
            t.blocos,
            "M 0.0 10.0 L 10.0 10.0 L 10.0 10.0 L 0.0 10.0 Z \
             M 0.0 6.0 L 10.0 6.0 L 10.0 6.0 L 0.0 6.0 Z \
             M 0.0 10.0 L 0.0 6.0 M 10.0 10.0 L 10.0 6.0 M 10.0 10.0 L 10.0 6.0 M 0.0 10.0 L 0.0 6.0"
        );
        assert_eq!(t.outras, "");
        assert_eq!(t.frentes, "");
        assert_eq!(t.aberturas, "");
    }

    #[test]
    fn texto_da_matriz_mantem_a_precisao_a_50_metros() {
        let pose = Pose {
            planta: p(0.0, 0.0),
            ancora: Ponto { x: 510.0, y: 705.0 },
            escala: 0.2,
            giro: 37f64.to_radians(),
            inclinacao: 0.5,
        };
        let texto = texto_da_matriz(pose.matriz_do_piso());
        let numeros: Vec<f64> = texto
            .strip_prefix("matrix(")
            .and_then(|resto| resto.strip_suffix(')'))
            .expect("o texto é matrix(...)")
            .split_whitespace()
            .map(|pedaco| pedaco.parse().expect("um número"))
            .collect();
        assert_eq!(numeros.len(), 6, "{texto}");

        // O `matrix` põe (X, Y) = (x, -y) do mundo: o ponto (50 000, -50 000) mm vai a (50 000, 50 000).
        let (x, y) = (50_000.0, 50_000.0);
        let lido = Ponto {
            x: numeros[0] * x + numeros[2] * y + numeros[4],
            y: numeros[1] * x + numeros[3] * y + numeros[5],
        };
        let projetado = pose.projetar(Ponto3 {
            planta: p(50_000.0, -50_000.0),
            z: 0.0,
        });
        perto_ponto(lido, projetado, 0.01, "o ponto a 50 m");
    }

    #[test]
    fn engolidor_sem_passagem_esquece_todos_os_ponteiros() {
        const DENTRO: Momento = Momento {
            em_passagem: true,
            no_croqui: true,
        };
        const SEM: Momento = Momento {
            em_passagem: false,
            no_croqui: true,
        };
        let mut e = Engolidor::default();
        // O ponteiro 1 engole e termina a passagem; o `pointerup` dele nunca chega.
        assert_eq!(e.pressionar(1, DENTRO), Resposta::EngoleETermina);
        assert_eq!(e.pressionar(2, SEM), Resposta::Passa);
        assert_eq!(
            e.mouse(0.0, SEM),
            Resposta::Passa,
            "o ponteiro 1, que nunca subiu, não pode engolir o mouse"
        );
        // Aceito: se o ponteiro 1 ainda estiver apoiado e subir depois, passa.
        assert_eq!(e.soltar(1, 0.0, SEM), Resposta::Passa);
    }
}
