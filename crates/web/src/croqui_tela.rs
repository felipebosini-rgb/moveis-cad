//! A folha do croqui no iPad (T1, PR 5a): a câmera, as tolerâncias pelo zoom, a grade, a máquina de
//! entrada (caneta, dedo e mouse) e os níveis. Sem `web_sys`: a folha (`tela/folha.rs`) só traduz os
//! eventos do navegador para estas funções e desenha o que elas devolvem; por isso tudo aqui roda e
//! testa no Linux.
//!
//! Convenções: o mundo está em mm, com Y para cima (como o `modelo`); a tela, em pixels da folha, com Y
//! para baixo. A câmera guarda o centro (mm do mundo, no centro da folha) e a escala em pixels por mm.

use std::collections::BTreeSet;

use cad2d::vistas::{Escopo, EtiquetasDeComodo, ParametrosVista, gerar_planta, para_svg};
use croqui::itens::VaiJunto;
use croqui::medidas::{Alvo, Cota, Mudanca, Previa, Situacao, Trava};
use modelo::{
    Abertura, ETIQUETA_A_DEFINIR_ALTURA, ETIQUETA_A_DEFINIR_PEITORIL, Id, Nivel, Parede,
    PontoPlanta, Projeto, TipoAbertura,
};

use crate::gesto::Ponto;
use crate::planta::contar_formas;

/// Menor escala: 0,005 px por mm (200 m cabem em 1000 px). Limite de afastar.
pub const ESCALA_MINIMA: f64 = 0.005;
/// Maior escala: 2 px por mm (um detalhe de 1 cm vira 20 px).
pub const ESCALA_MAXIMA: f64 = 2.0;
/// Área de 8 x 6 m em volta da origem, quando não há parede para enquadrar.
const CAIXA_PADRAO: (f64, f64) = (8_000.0, 6_000.0);
/// Folga do enquadramento: a caixa das paredes ocupa 1/1,1 da largura e da altura (10%).
const FOLGA_DO_ENQUADRAR: f64 = 1.1;

/// Tamanho da folha, em pixels.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Tela {
    pub largura: f64,
    pub altura: f64,
}

/// Onde a folha olha: o centro (mm do mundo) e a escala (px por mm).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Camera {
    pub centro: PontoPlanta,
    pub px_por_mm: f64,
}

pub(crate) fn limitar_escala(escala: f64) -> f64 {
    if escala.is_finite() {
        escala.clamp(ESCALA_MINIMA, ESCALA_MAXIMA)
    } else {
        ESCALA_MINIMA
    }
}

fn distancia(a: Ponto, b: Ponto) -> f64 {
    (a.x - b.x).hypot(a.y - b.y)
}

fn meio(a: Ponto, b: Ponto) -> Ponto {
    Ponto {
        x: (a.x + b.x) / 2.0,
        y: (a.y + b.y) / 2.0,
    }
}

impl Camera {
    /// A câmera que enquadra a caixa (mín e máx, em mm) na folha, com 10% de folga. Sem caixa, enquadra
    /// 8 x 6 m em volta da origem.
    pub fn enquadrar(caixa: Option<(PontoPlanta, PontoPlanta)>, tela: Tela) -> Camera {
        let (minimo, maximo) = caixa.unwrap_or((
            PontoPlanta {
                x: -CAIXA_PADRAO.0 / 2.0,
                y: -CAIXA_PADRAO.1 / 2.0,
            },
            PontoPlanta {
                x: CAIXA_PADRAO.0 / 2.0,
                y: CAIXA_PADRAO.1 / 2.0,
            },
        ));
        let largura = ((maximo.x - minimo.x) * FOLGA_DO_ENQUADRAR).max(1.0);
        let altura = ((maximo.y - minimo.y) * FOLGA_DO_ENQUADRAR).max(1.0);
        let escala = if tela.largura > 0.0 && tela.altura > 0.0 {
            (tela.largura / largura).min(tela.altura / altura)
        } else {
            ESCALA_MINIMA
        };
        Camera {
            centro: PontoPlanta {
                x: (minimo.x + maximo.x) / 2.0,
                y: (minimo.y + maximo.y) / 2.0,
            },
            px_por_mm: limitar_escala(escala),
        }
    }

    /// Como `enquadrar`, com `alto_px` px tirados do alto da folha (o contador de medidas fica ali): a caixa cabe no
    /// que sobra e o desenho desce `alto_px / 2` px, para ficar no meio da faixa de baixo. Com `alto_px` zero,
    /// negativo ou não finito, ou se sobrarem menos de 100 px, é `enquadrar`.
    pub fn enquadrar_abaixo(
        caixa: Option<(PontoPlanta, PontoPlanta)>,
        tela: Tela,
        alto_px: f64,
    ) -> Camera {
        let sobra = tela.altura - alto_px;
        if !alto_px.is_finite() || alto_px <= 0.0 || sobra < 100.0 {
            return Camera::enquadrar(caixa, tela);
        }
        let mut camera = Camera::enquadrar(
            caixa,
            Tela {
                altura: sobra,
                ..tela
            },
        );
        // O centro do mundo sobe: o desenho desce. São `alto_px / 2` px até o meio da faixa de baixo.
        camera.centro.y += alto_px / 2.0 / camera.px_por_mm;
        camera
    }

    /// Ponto do mundo (mm) na folha, em pixels.
    pub fn para_tela(&self, p: PontoPlanta, tela: Tela) -> Ponto {
        let s = limitar_escala(self.px_por_mm);
        Ponto {
            x: tela.largura / 2.0 + (p.x - self.centro.x) * s,
            y: tela.altura / 2.0 - (p.y - self.centro.y) * s,
        }
    }

    /// Ponto da folha (pixels) no mundo (mm): a conta inversa de [`Camera::para_tela`].
    pub fn para_mundo(&self, q: Ponto, tela: Tela) -> PontoPlanta {
        let s = limitar_escala(self.px_por_mm);
        PontoPlanta {
            x: self.centro.x + (q.x - tela.largura / 2.0) / s,
            y: self.centro.y - (q.y - tela.altura / 2.0) / s,
        }
    }

    /// A mesma câmera com o conteúdo andando `dx` e `dy` pixels (o dedo arrasta a folha). O mundo vai
    /// junto com o dedo: o centro anda no sentido contrário, e o Y do mundo é o contrário do da tela.
    pub fn deslocar(&self, dx: f64, dy: f64) -> Camera {
        let s = limitar_escala(self.px_por_mm);
        Camera {
            centro: PontoPlanta {
                x: self.centro.x - dx / s,
                y: self.centro.y + dy / s,
            },
            px_por_mm: s,
        }
    }

    /// A câmera com a escala multiplicada por `fator`, de modo que o ponto do mundo que estava sob
    /// `ponto` (pixels) continue sob ele. A escala respeita os limites; o fator efetivo é o que sobrou.
    pub fn ampliar_em(&self, ponto: Ponto, fator: f64, tela: Tela) -> Camera {
        let sob = self.para_mundo(ponto, tela);
        let escala = limitar_escala(self.px_por_mm * fator);
        Camera {
            centro: PontoPlanta {
                x: sob.x - (ponto.x - tela.largura / 2.0) / escala,
                y: sob.y + (ponto.y - tela.altura / 2.0) / escala,
            },
            px_por_mm: escala,
        }
    }

    /// Transformação SVG que leva o desenho em coordenadas do `cad2d` (X para a direita, Y para baixo,
    /// como o SVG gerado) para a folha: `(escala, deslocamento x, deslocamento y)` de `matrix(e,0,0,e,x,y)`.
    pub fn transformacao_do_svg(&self, tela: Tela) -> (f64, f64, f64) {
        let s = limitar_escala(self.px_por_mm);
        (
            s,
            tela.largura / 2.0 - self.centro.x * s,
            tela.altura / 2.0 + self.centro.y * s,
        )
    }
}

/// A tolerância do traço (mm), pelo zoom. A mão erra em pixels, não em milímetros: 4 px na tela, limitados
/// a 5 e 100 mm. Assim, de longe, um traço quase reto não vira uma escada; de perto, não se perde o detalhe.
pub fn tolerancia_mm(px_por_mm: f64) -> f64 {
    (4.0 / limitar_escala(px_por_mm)).clamp(5.0, 100.0)
}

/// A distância de encaixe (mm), pelo zoom: 18 px na tela, limitados a 15 e 300 mm. Pelo mesmo motivo
/// da tolerância: o dedo ou a caneta erram em pixels, e um encaixe que fosse fixo em mm ficaria pequeno
/// de longe e grande de perto.
pub fn encaixe_mm(px_por_mm: f64) -> f64 {
    (18.0 / limitar_escala(px_por_mm)).clamp(15.0, 300.0)
}

/// Os passos da grade, em mm, do mais fino ao mais grosso.
pub const PASSOS_DA_GRADE_MM: [f64; 6] = [10.0, 50.0, 100.0, 500.0, 1000.0, 5000.0];
/// Espaço mínimo entre duas linhas finas da grade, em pixels.
pub const ESPACO_MINIMO_DA_GRADE_PX: f64 = 16.0;
/// Limite de linhas por direção, por segurança (a folha nunca passa disso).
const LINHAS_MAXIMAS: usize = 1000;

/// Uma linha da grade: a posição na tela (pixels) e se é forte.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LinhaDaGrade {
    pub posicao: f64,
    pub forte: bool,
}

/// As linhas da grade que caem na folha.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Grade {
    /// Passo, em mm, escolhido pelo zoom.
    pub passo_mm: f64,
    pub verticais: Vec<LinhaDaGrade>,
    pub horizontais: Vec<LinhaDaGrade>,
}

/// O passo da grade: o primeiro da lista em que as linhas ficam a 16 px ou mais. Se nenhum serve (zoom
/// muito afastado), o último.
pub fn passo_da_grade(px_por_mm: f64) -> (f64, usize) {
    let s = limitar_escala(px_por_mm);
    PASSOS_DA_GRADE_MM
        .iter()
        .enumerate()
        .find(|(_, passo)| **passo * s >= ESPACO_MINIMO_DA_GRADE_PX)
        .map(|(i, passo)| (*passo, i))
        .unwrap_or((
            PASSOS_DA_GRADE_MM[PASSOS_DA_GRADE_MM.len() - 1],
            PASSOS_DA_GRADE_MM.len() - 1,
        ))
}

/// As linhas da grade que caem na folha, pela câmera. Linha forte a cada 5 passos nos passos 10, 100 e 1000
/// mm (50, 500 e 5000 mm), e a cada 10 nos passos 50, 500 e 5000 mm (500, 5000 e 50000 mm).
pub fn grade(camera: Camera, tela: Tela) -> Grade {
    let (passo, indice) = passo_da_grade(camera.px_por_mm);
    let forte_a_cada: i64 = if indice % 2 == 0 { 5 } else { 10 };
    let canto_esquerdo = camera.para_mundo(Ponto { x: 0.0, y: 0.0 }, tela);
    let canto_direito = camera.para_mundo(
        Ponto {
            x: tela.largura,
            y: tela.altura,
        },
        tela,
    );
    let (x_min, x_max) = (
        canto_esquerdo.x.min(canto_direito.x),
        canto_esquerdo.x.max(canto_direito.x),
    );
    let (y_min, y_max) = (
        canto_esquerdo.y.min(canto_direito.y),
        canto_esquerdo.y.max(canto_direito.y),
    );
    let linhas = |minimo: f64, maximo: f64, vertical: bool| -> Vec<LinhaDaGrade> {
        let primeiro = (minimo / passo).ceil() as i64;
        let ultimo = (maximo / passo).floor() as i64;
        (primeiro..=ultimo)
            .take(LINHAS_MAXIMAS)
            .map(|k| {
                let mm = k as f64 * passo;
                let ponto = if vertical {
                    camera.para_tela(PontoPlanta { x: mm, y: 0.0 }, tela).x
                } else {
                    camera.para_tela(PontoPlanta { x: 0.0, y: mm }, tela).y
                };
                LinhaDaGrade {
                    posicao: ponto,
                    forte: k.rem_euclid(forte_a_cada) == 0,
                }
            })
            .collect()
    };
    Grade {
        passo_mm: passo,
        verticais: linhas(x_min, x_max, true),
        horizontais: linhas(y_min, y_max, false),
    }
}

/// Tipo de ponteiro que chegou à folha.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tipo {
    Caneta,
    Dedo,
    Mouse,
}

/// O que a folha deve fazer depois de um evento de ponteiro.
#[derive(Clone, Debug, PartialEq)]
pub enum Acao {
    /// Um traço começou neste ponto (pixels).
    Comecar(Ponto),
    /// Pontos novos do traço (pixels).
    Tinta(Vec<Ponto>),
    /// O traço acabou e vira parede (a folha converte a tinta).
    Terminar,
    /// O traço foi desfeito: a tinta some e nada é criado.
    Desistir,
    /// A câmera passa a ser esta.
    Camera(Camera),
    /// Um toque curto, sem traço (a ferramenta decide o que faz).
    Toque(Ponto),
}

/// O que a máquina precisa a cada evento: a câmera e o tamanho da folha agora, e o instante do evento (ms).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Quadro {
    pub camera: Camera,
    pub tela: Tela,
    pub agora: f64,
}

/// Até quando um segundo dedo ainda vira pinça, mesmo que o traço já tenha começado (ms).
pub const JANELA_DA_PINCA_MS: f64 = 150.0;
/// Quanto o traço do dedo precisa ter andado (px) para um segundo dedo tardio ser ignorado.
pub const TRACO_DA_PINCA_PX: f64 = 12.0;
/// Um dedo que tocou a folha até este tempo antes da caneta não mexe mais na câmera (ms).
pub const JANELA_DA_CANETA_MS: f64 = 100.0;
/// Um contato com menos deste afastamento (px) e menos deste tempo (ms) é toque, não traço.
pub const TOQUE_PX: f64 = 8.0;
pub const TOQUE_MS: f64 = 300.0;
/// Com Selecionar não há traço parado a distinguir, e o toque demorado também conta, até este tempo (ms). Mais que
/// isso é a mão apoiada, que não pode fechar o painel com uma medida digitada.
pub const TOQUE_DE_SELECIONAR_MS: f64 = 1000.0;

#[derive(Clone, Copy, Debug)]
struct Contato {
    id: i32,
    tipo: Tipo,
    inicio: Ponto,
    t0: f64,
    atual: Ponto,
    /// A câmera quando o contato encostou (para desfazer o que ele fez, ver `palma`).
    camera_inicial: Camera,
    /// Quanto o contato já se afastou do início (px).
    maximo: f64,
    /// O contato entrou num gesto de câmera ou de traço cancelado: não é toque.
    em_gesto: bool,
}

#[derive(Clone, Copy, Debug)]
struct Traco {
    id: i32,
    tipo: Tipo,
    t0: f64,
    comprimento: f64,
    ultimo: Ponto,
}

/// Um gesto de câmera: um dedo arrasta (`ids` com um) ou dois pinçam. `base` e `iniciais` são a câmera e
/// a posição de cada dedo no momento em que o conjunto mudou; cada movimento parte deles, sem acumular erro.
#[derive(Clone, Debug)]
struct Navegacao {
    base: Camera,
    ids: Vec<i32>,
    iniciais: Vec<Ponto>,
}

/// A máquina de entrada da folha: que contato desenha, que contato navega, qual é ignorado.
///
/// Regras (ver também os testes):
/// - a caneta desenha sempre, e com a caneta na folha todo dedo é ignorado (a palma), inclusive os que já
///   estavam; um dedo que encostou até 100 ms antes da caneta devolve a câmera ao que era;
/// - o mouse desenha (a folha só manda o botão esquerdo);
/// - o dedo navega (um arrasta, dois pinçam), a não ser que "desenhar com o dedo" esteja ligado: aí um dedo
///   desenha, e o segundo que chega em até 150 ms, ou antes de o traço ter 12 px, desiste do traço e vira
///   pinça; depois disso é ignorado até soltar;
/// - contato de menos de 8 px e 300 ms é toque, não traço;
/// - cancelar (`pointercancel`) desiste do traço;
/// - com Selecionar (`definir_so_move`), nenhum contato desenha: caneta, dedo e mouse movem a câmera, a partir de
///   8 px; menos que isso é toque, até 1 s. O mouse só entra se não há outro gesto em curso.
#[derive(Debug)]
pub struct Entrada {
    contatos: Vec<Contato>,
    ignorados: BTreeSet<i32>,
    traco: Option<Traco>,
    navegacao: Option<Navegacao>,
    caneta: Option<i32>,
    dedo_desenha: bool,
    so_move: bool,
}

fn quadro_do_toque(c: &Contato) -> bool {
    c.tipo == Tipo::Dedo
}

impl Entrada {
    pub fn nova(dedo_desenha: bool) -> Self {
        Entrada {
            contatos: Vec::new(),
            ignorados: BTreeSet::new(),
            traco: None,
            navegacao: None,
            caneta: None,
            dedo_desenha,
            so_move: false,
        }
    }

    /// Liga ou desliga "Desenhar com o dedo". Vale para os próximos contatos.
    pub fn definir_dedo_desenha(&mut self, ligado: bool) {
        self.dedo_desenha = ligado;
    }

    /// Com a ferramenta Selecionar, nenhum contato desenha: caneta, dedo e mouse movem a câmera. Vale para os próximos contatos.
    pub fn definir_so_move(&mut self, ligado: bool) {
        self.so_move = ligado;
    }

    /// Há um traço em curso?
    pub fn desenhando(&self) -> bool {
        self.traco.is_some()
    }

    /// Há um gesto em curso: um traço ou uma navegação (um dedo que arrasta, ou a pinça)? Enquanto há, a folha
    /// guarda a medida do começo do gesto e não a troca. Uma palma apoiada é navegação até a caneta chegar.
    pub fn em_gesto(&self) -> bool {
        self.traco.is_some() || self.navegacao.is_some()
    }

    /// Um ponteiro encostou na folha.
    pub fn pressionar(&mut self, id: i32, tipo: Tipo, ponto: Ponto, quadro: Quadro) -> Vec<Acao> {
        // Um pointerdown é sempre um contato novo: se o id estava ignorado (a palma), o pointerup dele se
        // perdeu e o navegador reusou o id. Não se fica preso nele.
        self.ignorados.remove(&id);
        self.contatos.retain(|c| c.id != id);
        self.sair_do_gesto(id, quadro);
        match tipo {
            Tipo::Caneta => self.pressionar_caneta(id, ponto, quadro),
            Tipo::Mouse => self.pressionar_mouse(id, ponto, quadro),
            Tipo::Dedo => self.pressionar_dedo(id, ponto, quadro),
        }
    }

    fn contato(id: i32, tipo: Tipo, ponto: Ponto, quadro: Quadro) -> Contato {
        Contato {
            id,
            tipo,
            inicio: ponto,
            t0: quadro.agora,
            atual: ponto,
            camera_inicial: quadro.camera,
            maximo: 0.0,
            em_gesto: false,
        }
    }

    fn comecar_traco(&mut self, id: i32, tipo: Tipo, ponto: Ponto, agora: f64) -> Vec<Acao> {
        self.traco = Some(Traco {
            id,
            tipo,
            t0: agora,
            comprimento: 0.0,
            ultimo: ponto,
        });
        vec![Acao::Comecar(ponto)]
    }

    /// Um traço que estava em curso vai embora (outro ponteiro tomou a folha).
    fn desistir_do_traco(&mut self, acoes: &mut Vec<Acao>) {
        if let Some(traco) = self.traco.take() {
            self.contatos.retain(|c| c.id != traco.id);
            acoes.push(Acao::Desistir);
        }
    }

    /// A palma: todo dedo na folha para de contar. Se algum encostou até 100 ms atrás, a câmera volta ao
    /// que era quando o mais antigo deles encostou (desfaz o que os dedos fizeram, se mexeram). Com o mais
    /// antigo, a câmera não fica no meio do gesto de um dedo que chegou depois.
    fn palma(&mut self, quadro: Quadro) -> Vec<Acao> {
        let mut acoes = Vec::new();
        let recente = self
            .contatos
            .iter()
            .filter(|c| quadro_do_toque(c) && c.t0 >= quadro.agora - JANELA_DA_CANETA_MS)
            .min_by(|a, b| a.t0.total_cmp(&b.t0));
        if let Some(recente) = recente {
            acoes.push(Acao::Camera(recente.camera_inicial));
        }
        self.desistir_do_traco(&mut acoes);
        for contato in self.contatos.iter().filter(|c| quadro_do_toque(c)) {
            self.ignorados.insert(contato.id);
        }
        self.contatos.retain(|c| !quadro_do_toque(c));
        self.navegacao = None;
        acoes
    }

    fn pressionar_caneta(&mut self, id: i32, ponto: Ponto, quadro: Quadro) -> Vec<Acao> {
        // Outra caneta ainda marcada (o pointerup dela se perdeu): ela é cancelada, sem toque nem parede.
        if let Some(antiga) = self.caneta.filter(|antiga| *antiga != id) {
            self.contatos.retain(|c| c.id != antiga);
            self.ignorados.remove(&antiga);
        }
        let mut acoes = self.palma(quadro);
        self.contatos
            .push(Self::contato(id, Tipo::Caneta, ponto, quadro));
        self.caneta = Some(id);
        if self.so_move {
            // A base é a câmera que a palma deixou (se ela desfez um gesto de dedo), senão a de agora.
            let base = acoes
                .iter()
                .find_map(|acao| match acao {
                    Acao::Camera(camera) => Some(*camera),
                    _ => None,
                })
                .unwrap_or(quadro.camera);
            self.navegacao = Some(Navegacao {
                base,
                ids: vec![id],
                iniciais: vec![ponto],
            });
        } else {
            acoes.extend(self.comecar_traco(id, Tipo::Caneta, ponto, quadro.agora));
        }
        acoes
    }

    fn pressionar_mouse(&mut self, id: i32, ponto: Ponto, quadro: Quadro) -> Vec<Acao> {
        let mut acoes = Vec::new();
        self.desistir_do_traco(&mut acoes);
        if self.so_move {
            // Com Selecionar, o mouse só arrasta a câmera; se um contato ainda na folha já navega, ele é ignorado.
            let ocupada = self
                .navegacao
                .as_ref()
                .is_some_and(|nav| self.contatos.iter().any(|c| nav.ids.contains(&c.id)));
            if ocupada {
                self.ignorados.insert(id);
                return acoes;
            }
            self.contatos
                .push(Self::contato(id, Tipo::Mouse, ponto, quadro));
            self.navegacao = Some(Navegacao {
                base: quadro.camera,
                ids: vec![id],
                iniciais: vec![ponto],
            });
            return acoes;
        }
        self.contatos
            .push(Self::contato(id, Tipo::Mouse, ponto, quadro));
        acoes.extend(self.comecar_traco(id, Tipo::Mouse, ponto, quadro.agora));
        acoes
    }

    fn pressionar_dedo(&mut self, id: i32, ponto: Ponto, quadro: Quadro) -> Vec<Acao> {
        if self.caneta.is_some() {
            self.ignorados.insert(id);
            return Vec::new();
        }
        if let Some(traco) = self.traco.filter(|t| t.tipo == Tipo::Dedo) {
            // Segundo dedo com um traço de dedo em curso: pinça, se chegou a tempo ou o traço é curto.
            let a_tempo = quadro.agora - traco.t0 <= JANELA_DA_PINCA_MS;
            if !(a_tempo || traco.comprimento < TRACO_DA_PINCA_PX) {
                self.ignorados.insert(id);
                return Vec::new();
            }
            // O traço some, mas o primeiro dedo continua na folha: ele vira o primeiro da pinça.
            let primeiro = self.contatos.iter().find(|c| c.id == traco.id).copied();
            self.traco = None;
            let acoes = vec![Acao::Desistir];
            let Some(primeiro) = primeiro else {
                return acoes;
            };
            self.contatos
                .push(Self::contato(id, Tipo::Dedo, ponto, quadro));
            self.marcar_gesto(&[primeiro.id, id]);
            self.navegacao = Some(Navegacao {
                base: quadro.camera,
                ids: vec![primeiro.id, id],
                iniciais: vec![primeiro.atual, ponto],
            });
            return acoes;
        }
        match self.navegacao.clone() {
            Some(nav) if nav.ids.len() == 1 => {
                // Um dedo já arrastava (o outro soltou ou nunca veio): este faz a pinça com ele.
                self.contatos
                    .push(Self::contato(id, Tipo::Dedo, ponto, quadro));
                self.marcar_gesto(&[nav.ids[0], id]);
                let atual = self
                    .contatos
                    .iter()
                    .find(|c| c.id == nav.ids[0])
                    .map(|c| c.atual)
                    .unwrap_or(nav.iniciais[0]);
                self.navegacao = Some(Navegacao {
                    base: quadro.camera,
                    ids: vec![nav.ids[0], id],
                    iniciais: vec![atual, ponto],
                });
                Vec::new()
            }
            Some(_) => {
                // Terceiro dedo: não entra no gesto dos dois primeiros, e fica ignorado até soltar.
                self.ignorados.insert(id);
                Vec::new()
            }
            None if self.dedo_desenha && !self.so_move => {
                if !self.contatos.iter().any(quadro_do_toque) {
                    self.contatos
                        .push(Self::contato(id, Tipo::Dedo, ponto, quadro));
                    self.comecar_traco(id, Tipo::Dedo, ponto, quadro.agora)
                } else {
                    self.ignorados.insert(id);
                    Vec::new()
                }
            }
            None => {
                self.contatos
                    .push(Self::contato(id, Tipo::Dedo, ponto, quadro));
                self.navegacao = Some(Navegacao {
                    base: quadro.camera,
                    ids: vec![id],
                    iniciais: vec![ponto],
                });
                Vec::new()
            }
        }
    }

    fn marcar_gesto(&mut self, ids: &[i32]) {
        for contato in self.contatos.iter_mut().filter(|c| ids.contains(&c.id)) {
            contato.em_gesto = true;
        }
    }

    /// Um ponteiro se moveu (um evento; a folha manda os eventos coalescidos um a um).
    pub fn mover(&mut self, id: i32, ponto: Ponto, quadro: Quadro) -> Vec<Acao> {
        let Some(contato) = self.contatos.iter_mut().find(|c| c.id == id) else {
            return Vec::new();
        };
        contato.atual = ponto;
        contato.maximo = contato.maximo.max(distancia(contato.inicio, ponto));
        let toque_ate_agora = !contato.em_gesto && contato.maximo < TOQUE_PX;
        if let Some(traco) = self.traco.as_mut().filter(|t| t.id == id) {
            traco.comprimento += distancia(traco.ultimo, ponto);
            traco.ultimo = ponto;
            return vec![Acao::Tinta(vec![ponto])];
        }
        let Some(nav) = self.navegacao.as_ref() else {
            return Vec::new();
        };
        if !nav.ids.contains(&id) {
            return Vec::new();
        }
        // Com Selecionar, o tremor de um toque não arrasta a vista: ela só anda quando o contato deixa de ser toque.
        if self.so_move && toque_ate_agora {
            return Vec::new();
        }
        let atuais: Vec<Ponto> = nav
            .ids
            .iter()
            .map(|i| {
                self.contatos
                    .iter()
                    .find(|c| c.id == *i)
                    .map(|c| c.atual)
                    .unwrap_or(ponto)
            })
            .collect();
        let camera = match (nav.iniciais.as_slice(), atuais.as_slice()) {
            ([a0, b0], [a1, b1]) => pinca(nav.base, *a0, *b0, *a1, *b1, quadro.tela),
            ([p0], [p1]) => nav.base.deslocar(p1.x - p0.x, p1.y - p0.y),
            _ => return Vec::new(),
        };
        vec![Acao::Camera(camera)]
    }

    /// O ponteiro saiu da folha (levantou).
    pub fn soltar(&mut self, id: i32, quadro: Quadro) -> Vec<Acao> {
        if self.ignorados.remove(&id) {
            return Vec::new();
        }
        let Some(contato) = self.contatos.iter().find(|c| c.id == id).copied() else {
            return Vec::new();
        };
        self.contatos.retain(|c| c.id != id);
        if self.caneta == Some(id) {
            self.caneta = None;
        }
        let limite = if self.so_move {
            TOQUE_DE_SELECIONAR_MS
        } else {
            TOQUE_MS
        };
        let toque =
            !contato.em_gesto && contato.maximo < TOQUE_PX && quadro.agora - contato.t0 < limite;
        if self.traco.is_some_and(|t| t.id == id) {
            self.traco = None;
            return if toque {
                vec![Acao::Desistir, Acao::Toque(contato.inicio)]
            } else {
                vec![Acao::Terminar]
            };
        }
        self.sair_do_gesto(id, quadro);
        if toque {
            vec![Acao::Toque(contato.inicio)]
        } else {
            Vec::new()
        }
    }

    /// Tira `id` do gesto de câmera. Quem fica continua dali, como um arrasto da posição atual.
    fn sair_do_gesto(&mut self, id: i32, quadro: Quadro) {
        let Some(nav) = self.navegacao.clone() else {
            return;
        };
        if !nav.ids.contains(&id) {
            return;
        }
        let restantes: Vec<i32> = nav.ids.iter().copied().filter(|i| *i != id).collect();
        self.navegacao = match restantes.as_slice() {
            [unico] => {
                let atual = self
                    .contatos
                    .iter()
                    .find(|c| c.id == *unico)
                    .map(|c| c.atual)
                    .unwrap_or(
                        quadro
                            .camera
                            .para_tela(PontoPlanta { x: 0.0, y: 0.0 }, quadro.tela),
                    );
                Some(Navegacao {
                    base: quadro.camera,
                    ids: vec![*unico],
                    iniciais: vec![atual],
                })
            }
            _ => None,
        };
    }

    /// O sistema cancelou o ponteiro (`pointercancel`): desiste do traço dele, sem toque.
    pub fn cancelar(&mut self, id: i32, quadro: Quadro) -> Vec<Acao> {
        self.ignorados.remove(&id);
        if self.caneta == Some(id) {
            self.caneta = None;
        }
        let mut acoes = Vec::new();
        if self.traco.is_some_and(|t| t.id == id) {
            self.traco = None;
            acoes.push(Acao::Desistir);
        }
        self.contatos.retain(|c| c.id != id);
        self.sair_do_gesto(id, quadro);
        acoes
    }
}

/// A câmera do pinça: a escala segue a distância entre os dois dedos, e o ponto da planta que estava entre
/// eles continua entre eles. Dedos sobrepostos (distância zero) só deslocam pelo meio.
fn pinca(base: Camera, a0: Ponto, b0: Ponto, a1: Ponto, b1: Ponto, tela: Tela) -> Camera {
    let (d0, d1) = (distancia(a0, b0), distancia(a1, b1));
    let (c0, c1) = (meio(a0, b0), meio(a1, b1));
    let com_zoom = if d0 > 1e-6 && d1 > 1e-6 {
        base.ampliar_em(c0, d1 / d0, tela)
    } else {
        base
    };
    com_zoom.deslocar(c1.x - c0.x, c1.y - c0.y)
}

/// Um nível na lista da folha. `None` é "Sem nível" (paredes sem nível efetivo).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OpcaoDeNivel {
    pub nivel: Option<Id<Nivel>>,
    pub nome: String,
}

/// O nível de uma parede para a folha: o efetivo (o próprio, ou o do ambiente); sem nível, o mais baixo do
/// projeto (regra S3: a planta, o forro e a cota fazem o mesmo). `None` só se o projeto não tem nível nenhum.
pub fn nivel_da_parede_na_folha(projeto: &Projeto, parede: Id<Parede>) -> Option<Id<Nivel>> {
    projeto
        .nivel_efetivo_parede(parede)
        .or_else(|| projeto.vista().nivel_mais_baixo())
}

/// Os níveis em ordem (`ordem`, depois a cota). "Sem nível" só aparece quando o projeto não tem nível nenhum
/// e há paredes: com nível, toda parede está num nível (as sem nível são do mais baixo).
pub fn opcoes_de_nivel(projeto: &Projeto) -> Vec<OpcaoDeNivel> {
    let mut niveis: Vec<(Id<Nivel>, &Nivel)> = projeto.niveis().iter().collect();
    niveis.sort_by(|(_, a), (_, b)| {
        a.ordem
            .cmp(&b.ordem)
            .then(a.elevacao.total_cmp(&b.elevacao))
    });
    let mut opcoes: Vec<OpcaoDeNivel> = niveis
        .into_iter()
        .map(|(id, nivel)| OpcaoDeNivel {
            nivel: Some(id),
            nome: nivel.nome.clone(),
        })
        .collect();
    if opcoes.is_empty() && tem_paredes(projeto, None) {
        opcoes.push(OpcaoDeNivel {
            nivel: None,
            nome: "Sem nível".to_owned(),
        });
    }
    opcoes
}

/// Há parede no nível (`None`: a lista "Sem nível", sem nível nenhum no projeto)?
fn tem_paredes(projeto: &Projeto, nivel: Option<Id<Nivel>>) -> bool {
    projeto
        .paredes()
        .ids()
        .any(|id| nivel_da_parede_na_folha(projeto, id) == nivel)
}

/// O nível que a folha mostra ao abrir: o primeiro da lista com paredes; senão o primeiro; senão nenhum
/// (o croqui cria o "Térreo" no primeiro traço).
pub fn nivel_inicial(projeto: &Projeto) -> Option<Id<Nivel>> {
    let opcoes = opcoes_de_nivel(projeto);
    opcoes
        .iter()
        .find(|o| tem_paredes(projeto, o.nivel))
        .or(opcoes.first())
        .and_then(|o| o.nivel)
}

/// O texto da dica do projeto vazio: com "Desenhar com o dedo" ligado, a dica diz que o dedo também desenha.
/// Com Selecionar, a dica diz como desenhar (tocar em Parede), seja qual for o dedo.
pub fn texto_da_dica(dedo_desenha: bool, ferramenta: Ferramenta) -> &'static str {
    if ferramenta == Ferramenta::Selecionar {
        "Para desenhar, toque em Parede."
    } else if dedo_desenha {
        "Desenhe as paredes com a caneta ou o dedo. Elas saem retas."
    } else {
        "Desenhe as paredes com a caneta. Elas saem retas."
    }
}

/// A segunda linha da dica do projeto vazio: os gestos da caneta (ver `croqui::gestos`).
pub const TEXTO_DOS_GESTOS: &str =
    "Arco na parede vira porta, retângulo vira janela, rabisco apaga.";

/// A frase de um apagar feito pelo gesto ou pela ferramenta: "Parede apagada.", "Porta apagada.", "Janela
/// apagada." ou "Vão apagado.". `None` é parede.
pub fn frase_do_apagado(tipo: Option<TipoAbertura>) -> &'static str {
    match tipo {
        None => "Parede apagada.",
        Some(TipoAbertura::Porta) => "Porta apagada.",
        Some(TipoAbertura::Janela) => "Janela apagada.",
        Some(TipoAbertura::Vao) => "Vão apagado.",
    }
}

/// O desenho de uma linha da ajuda "Como desenhar".
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Desenho {
    Traco,
    Arco,
    Retangulo,
    Rabisco,
}

/// Uma linha da ajuda: o desenho e a frase do que o gesto vira.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LinhaDaAjuda {
    pub desenho: Desenho,
    pub texto: &'static str,
}

/// As quatro linhas da ajuda, na ordem da tela: traço, arco, retângulo, rabisco.
pub const LINHAS_DA_AJUDA: [LinhaDaAjuda; 4] = [
    LinhaDaAjuda {
        desenho: Desenho::Traco,
        texto: "Traço: vira parede.",
    },
    LinhaDaAjuda {
        desenho: Desenho::Arco,
        texto: "Arco na parede: vira porta.",
    },
    LinhaDaAjuda {
        desenho: Desenho::Retangulo,
        texto: "Retângulo na parede: vira janela.",
    },
    LinhaDaAjuda {
        desenho: Desenho::Rabisco,
        texto: "Rabisco (vaivém, 5 passadas ou mais) sobre a parede ou a abertura: apaga.",
    },
];

/// Os caminhos SVG do desenho da ajuda, num quadro de 64 x 40: a guia (a parede, em cinza) e o gesto
/// (em tinta). A guia do traço é vazia: o traço é o próprio desenho.
pub fn caminhos_do_desenho(desenho: Desenho) -> (&'static str, &'static str) {
    match desenho {
        Desenho::Traco => ("", "M6 26 C 20 14, 40 30, 58 14"),
        Desenho::Arco => ("M4 34 H60", "M12 34 A 24 24 0 0 1 60 34"),
        Desenho::Retangulo => ("M4 20 H60", "M14 8 H50 V32 H14 Z"),
        Desenho::Rabisco => ("M4 20 H60", "M8 6 L18 34 L28 6 L38 34 L48 6 L56 34"),
    }
}

/// O "Era parede" da faixa e do painel vale só enquanto o projeto ainda está na revisão em que o gesto o deixou
/// (outra mudança, como desfazer, outro traço ou recuperação, tira o botão) e a folha ainda está no nível dele
/// (trocar de nível tira o botão).
pub fn era_parede_vale(
    rev_do_gesto: u64,
    rev_atual: u64,
    nivel_do_gesto: Option<Id<Nivel>>,
    nivel_atual: Option<Id<Nivel>>,
) -> bool {
    rev_do_gesto == rev_atual && nivel_do_gesto == nivel_atual
}

/// A frase que vem antes do motivo no "Era parede", conforme o que o gesto tirou: no apagar, "Era parede: nada foi
/// apagado."; em porta ou janela com passo, "Era parede: a abertura saiu." (o passo se desfez); na recusa, nada saiu
/// e não há frase.
pub fn frase_do_era_parede(apagou: bool, passo: bool) -> &'static str {
    if apagou {
        "Era parede: nada foi apagado. "
    } else if passo {
        "Era parede: a abertura saiu. "
    } else {
        ""
    }
}

/// O nível da folha depois de um passo do histórico (desfazer, refazer, recuperação): o atual se ainda está em
/// `opcoes_de_nivel`; senão, o inicial. Sem isso, um nível que o passo tirou deixava a folha vazia.
pub fn nivel_depois_do_passo(projeto: &Projeto, atual: Option<Id<Nivel>>) -> Option<Id<Nivel>> {
    if opcoes_de_nivel(projeto).iter().any(|o| o.nivel == atual) {
        atual
    } else {
        nivel_inicial(projeto)
    }
}

/// A caixa (mm) das paredes do nível, com a espessura, para enquadrar. `None` sem parede no nível.
pub fn caixa_do_nivel(
    projeto: &Projeto,
    nivel: Option<Id<Nivel>>,
) -> Option<(PontoPlanta, PontoPlanta)> {
    let mut caixa: Option<(PontoPlanta, PontoPlanta)> = None;
    let mut inclui = |p: PontoPlanta, meia: f64| {
        let (minimo, maximo) = caixa.get_or_insert((p, p));
        minimo.x = minimo.x.min(p.x - meia);
        minimo.y = minimo.y.min(p.y - meia);
        maximo.x = maximo.x.max(p.x + meia);
        maximo.y = maximo.y.max(p.y + meia);
    };
    for (id, parede) in projeto.paredes().iter() {
        if nivel_da_parede_na_folha(projeto, id) != nivel {
            continue;
        }
        // Os quatro cantos do corpo (a faixa do lado de referência), não um quadrado em torno do eixo.
        let comprimento = (parede.fim.x - parede.inicio.x).hypot(parede.fim.y - parede.inicio.y);
        let (lo, hi) = faixa_do_corpo(parede);
        for p in retangulo_do_trecho(parede.inicio, parede.fim, 0.0, comprimento, lo, hi) {
            inclui(p, 0.0);
        }
    }
    // O arco da porta (o giro da folha, com raio igual à largura) também entra no enquadramento.
    for (_, abertura) in projeto.aberturas().iter() {
        if abertura.tipo != modelo::TipoAbertura::Porta {
            continue;
        }
        let Some(parede) = projeto.paredes().obter(abertura.parede) else {
            continue;
        };
        if nivel_da_parede_na_folha(projeto, abertura.parede) != nivel {
            continue;
        }
        let centro = ponto_no_trecho(parede, abertura.posicao + abertura.largura / 2.0);
        inclui(centro, abertura.largura);
    }
    caixa
}

/// O ponto a `s` mm do início da parede, ao longo do eixo dela.
fn ponto_no_trecho(parede: &Parede, s: f64) -> PontoPlanta {
    let (dx, dy) = (
        parede.fim.x - parede.inicio.x,
        parede.fim.y - parede.inicio.y,
    );
    let comprimento = dx.hypot(dy);
    if comprimento <= 1e-9 {
        return parede.inicio;
    }
    PontoPlanta::novo(
        parede.inicio.x + dx / comprimento * s,
        parede.inicio.y + dy / comprimento * s,
    )
}

/// A faixa do corpo da parede (mm, a partir do eixo, pela normal de `inicio` para `fim`), pelo lado de
/// referência. É a mesma de `croqui::criar` (a face em que a parede foi desenhada): Esquerdo (-e, 0),
/// Direito (0, e), Centro (-e/2, e/2).
pub fn faixa_do_corpo(parede: &Parede) -> (f64, f64) {
    let e = parede.espessura;
    match parede.lado_referencia {
        modelo::LadoReferencia::Esquerdo => (-e, 0.0),
        modelo::LadoReferencia::Direito => (0.0, e),
        modelo::LadoReferencia::Centro => (-e / 2.0, e / 2.0),
    }
}

/// Os quatro cantos (mm) do trecho de uma parede entre `s0` e `s1` (a partir do início), na faixa `lo`..`hi`
/// do eixo (ver `faixa_do_corpo`). Serve para destacar a parede ou a abertura que a pessoa escolheu.
pub fn retangulo_do_trecho(
    inicio: PontoPlanta,
    fim: PontoPlanta,
    s0: f64,
    s1: f64,
    lo: f64,
    hi: f64,
) -> Vec<PontoPlanta> {
    let (dx, dy) = (fim.x - inicio.x, fim.y - inicio.y);
    let comprimento = dx.hypot(dy);
    let (ux, uy) = if comprimento > 1e-9 {
        (dx / comprimento, dy / comprimento)
    } else {
        (1.0, 0.0)
    };
    // A normal aponta para a esquerda do sentido início→fim, como em `croqui::criar::lados_da_sala`.
    let (nx, ny) = (-uy, ux);
    let no =
        |s: f64, k: f64| PontoPlanta::novo(inicio.x + ux * s + nx * k, inicio.y + uy * s + ny * k);
    vec![no(s0, lo), no(s1, lo), no(s1, hi), no(s0, hi)]
}

/// O contorno (mm) de uma parede ou de uma abertura do projeto, para destacar o item escolhido na folha.
pub fn contorno_do_item(projeto: &Projeto, item: croqui::itens::Item) -> Option<Vec<PontoPlanta>> {
    match item {
        croqui::itens::Item::Parede(id) => {
            let parede = projeto.paredes().obter(id)?;
            let comprimento =
                (parede.fim.x - parede.inicio.x).hypot(parede.fim.y - parede.inicio.y);
            let (lo, hi) = faixa_do_corpo(parede);
            Some(retangulo_do_trecho(
                parede.inicio,
                parede.fim,
                0.0,
                comprimento,
                lo,
                hi,
            ))
        }
        croqui::itens::Item::Abertura(id) => {
            let abertura = projeto.aberturas().obter(id)?;
            let parede = projeto.paredes().obter(abertura.parede)?;
            let (lo, hi) = faixa_do_corpo(parede);
            Some(retangulo_do_trecho(
                parede.inicio,
                parede.fim,
                abertura.posicao,
                abertura.posicao + abertura.largura,
                lo,
                hi,
            ))
        }
    }
}

/// Quanto a cota (a linha e o texto, que ficam por dentro do cômodo) se afasta da aresta, em mm, para o
/// enquadramento. Uma folga, não a medida exata: o texto sai a 18 px da aresta, e a escala muda com o zoom.
const FOLGA_DA_COTA_MM: f64 = 300.0;

/// O enquadramento do nível: as paredes, os arcos das portas e as cotas (com uma folga por dentro, onde ficam
/// o texto e a linha da cota). `None` sem paredes.
pub fn enquadramento_do_nivel(
    projeto: &Projeto,
    nivel: Option<Id<Nivel>>,
    cotas: &[Cota],
) -> Option<(PontoPlanta, PontoPlanta)> {
    let mut caixa = caixa_do_nivel(projeto, nivel)?;
    for cota in cotas {
        for p in [cota.de, cota.ate] {
            let deslocado = PontoPlanta::novo(
                p.x + cota.normal.0 * FOLGA_DA_COTA_MM,
                p.y + cota.normal.1 * FOLGA_DA_COTA_MM,
            );
            for q in [p, deslocado] {
                caixa.0.x = caixa.0.x.min(q.x);
                caixa.0.y = caixa.0.y.min(q.y);
                caixa.1.x = caixa.1.x.max(q.x);
                caixa.1.y = caixa.1.y.max(q.y);
            }
        }
    }
    Some(caixa)
}

/// A planta do nível para a folha: o SVG do `cad2d` sem o fundo branco (a grade tem de aparecer) e a
/// caixa dele, no sistema do SVG (X para a direita, Y para baixo). `None` sem paredes no nível.
#[derive(Clone, Debug, PartialEq)]
pub struct PlantaDoCroqui {
    pub url: String,
    pub x: f64,
    pub y: f64,
    pub largura: f64,
    pub altura: f64,
    pub formas: usize,
}

/// O SVG da planta do nível sem o fundo branco (`<rect`), com as cores do `cad2d`. `None` sem paredes no nível.
fn svg_da_planta_sem_fundo(projeto: &Projeto, nivel: Option<Id<Nivel>>) -> Option<String> {
    // Só os ambientes sem cômodo levam nome na planta: os cômodos são nomeados pela folha, com a área.
    let parametros = ParametrosVista {
        cotas: false,
        etiquetas: EtiquetasDeComodo::SoAmbienteSemComodo,
        ..ParametrosVista::default()
    };
    let mut vista = gerar_planta(projeto, Escopo::Nivel(nivel), &parametros);
    if vista.paredes == 0 {
        return None;
    }
    let svg = para_svg(&mut vista.documento, 50.0);
    Some(
        svg.lines()
            .filter(|linha| !linha.trim_start().starts_with("<rect "))
            .collect::<Vec<_>>()
            .join("\n"),
    )
}

pub fn planta_do_nivel(projeto: &Projeto, nivel: Option<Id<Nivel>>) -> Option<PlantaDoCroqui> {
    let sem_fundo = svg_da_planta_sem_fundo(projeto, nivel)?;
    let (x, y, largura, altura) = caixa_do_viewbox(&sem_fundo)?;
    // As cores do `cad2d` ficam mais sóbrias na folha (ver `cores_da_folha`); o `cad2d` não muda.
    let sem_fundo = cores_da_folha(&sem_fundo);
    Some(PlantaDoCroqui {
        url: crate::planta::url_do_svg(&sem_fundo),
        x,
        y,
        largura,
        altura,
        formas: contar_formas(&sem_fundo),
    })
}

/// As cores da planta na folha. A parede (preta, de 25 no `cad2d`) vira `#10292e` com 20; a hachura (cinza)
/// vira `#3f5357`; qualquer outra cor (porta, janela, vão, móvel) vira `#10292e`, e a linha de 25 que não
/// é parede cai para 12,5. Um `stroke` que não seja `#rrggbb` fica como está.
pub fn cores_da_folha(svg: &str) -> String {
    const ABRE: &str = "stroke=\"";
    const LARGURA_DA_PAREDE: &str = " stroke-width=\"25.00\"";
    let mut saida = String::with_capacity(svg.len());
    let mut resto = svg;
    while let Some(i) = resto.find(ABRE) {
        let depois = &resto[i + ABRE.len()..];
        saida.push_str(&resto[..i + ABRE.len()]);
        let cor = depois.get(..7).filter(|c| cor_hexadecimal(c));
        let fecha = depois.as_bytes().get(7) == Some(&b'"');
        match cor {
            Some(cor) if fecha => {
                let depois_da_cor = &depois[8..];
                if cor.eq_ignore_ascii_case("#000000")
                    && depois_da_cor.starts_with(LARGURA_DA_PAREDE)
                {
                    saida.push_str("#10292e\" stroke-width=\"20.00\"");
                    resto = &depois_da_cor[LARGURA_DA_PAREDE.len()..];
                } else {
                    saida.push_str(cor_da_folha(cor));
                    saida.push('"');
                    resto = depois_da_cor;
                    // Móvel, escada e o que mais o `cad2d` faz com a largura da parede: metade, para a parede mandar.
                    if let Some(fim) = resto.strip_prefix(LARGURA_DA_PAREDE) {
                        saida.push_str(" stroke-width=\"12.50\"");
                        resto = fim;
                    }
                }
            }
            _ => resto = depois,
        }
    }
    saida.push_str(resto);
    // Preenchimento (texto e polígono) nas cores vivas do `cad2d`, ciano e azul.
    saida
        .replace("fill=\"#00ffff\"", "fill=\"#10292e\"")
        .replace("fill=\"#0000ff\"", "fill=\"#10292e\"")
}

/// A cor da folha no lugar de `cor` (`#rrggbb`): cinza (r = g = b, sem ser preto) vira `#3f5357`; o resto, `#10292e`.
fn cor_da_folha(cor: &str) -> &'static str {
    let c = cor.to_ascii_lowercase();
    let cinza = c != "#000000" && c[1..3] == c[3..5] && c[3..5] == c[5..7];
    if cinza { "#3f5357" } else { "#10292e" }
}

/// `#` seguido de seis dígitos hexadecimais.
fn cor_hexadecimal(cor: &str) -> bool {
    cor.len() == 7 && cor.starts_with('#') && cor[1..].bytes().all(|b| b.is_ascii_hexdigit())
}

/// O `viewBox` de um SVG, como `(x, y, largura, altura)`.
fn caixa_do_viewbox(svg: &str) -> Option<(f64, f64, f64, f64)> {
    let inicio = svg.find("viewBox=\"")? + "viewBox=\"".len();
    let fim = inicio + svg[inicio..].find('"')?;
    let numeros: Vec<f64> = svg[inicio..fim]
        .split_whitespace()
        .map(|n| n.parse::<f64>())
        .collect::<Result<_, _>>()
        .ok()?;
    match numeros.as_slice() {
        [x, y, l, a] if l.is_finite() && a.is_finite() && *l > 0.0 && *a > 0.0 => {
            Some((*x, *y, *l, *a))
        }
        _ => None,
    }
}

// ---------------------------------------------------------------------------------------------
// Cotas, rótulos, medida e ferramentas (T1, PR 5b). Regras de tela: o que o `croqui` decide (medidas,
// encaixe, aberturas) não se calcula aqui; isto só escolhe o texto, o lugar e o que cabe.
// ---------------------------------------------------------------------------------------------

/// Lado da caixa de toque (px): o alvo mínimo do iPad é 44 px.
pub const LADO_DO_TOQUE_PX: f64 = 44.0;
/// Distância da linha da cota para dentro do cômodo, no croqui, em px.
pub const DESLOCAMENTO_DA_COTA_PX: f64 = 18.0;
/// Distância do centro da caixa de toque da cota para dentro do cômodo, no croqui, em px. A caixa tem 22 px para cada
/// lado: com 26 ela não chega à parede, e um toque na parede (ou na porta e na janela do meio dela) é da parede.
pub const DESLOCAMENTO_DO_TOQUE_PX: f64 = 26.0;
/// Distância da linha da cota para dentro, na parede de frente (e no móvel e na peça tocados nela), em px.
pub const DESLOCAMENTO_NA_PAREDE_PX: f64 = 26.0;
/// Altura do valor da cota (px).
pub const ALTURA_DO_VALOR_PX: f64 = 17.0;
/// Altura do nome do cômodo e da área (px). Tamanho fixo de tela, não de papel.
pub const ALTURA_DO_NOME_PX: f64 = 20.0;
pub const ALTURA_DA_AREA_PX: f64 = 16.0;
/// Centro do nome do cômodo, a partir do centro do rótulo, em px (para cima é negativo).
pub const DESLOCAMENTO_DO_NOME_PX: f64 = -11.0;
/// Centro da área do cômodo, a partir do centro do rótulo, em px.
pub const DESLOCAMENTO_DA_AREA_PX: f64 = 12.0;
/// Vão entre o nome e a área no rótulo do cômodo, em px.
pub const VAO_DO_ROTULO_PX: f64 = 5.0;
/// A parte decimal de um valor em mm só aparece quando passa disto (mm).
const LIMITE_DA_PARTE_DECIMAL_MM: f64 = 0.05;
/// Raio do toque para achar parede ou abertura, em px (vira mm pelo zoom).
const RAIO_DO_TOQUE_PX: f64 = 22.0;
/// Quantas medidas a faixa nomeia antes de "e mais N".
const MUDANCAS_NOMEADAS: usize = 3;

/// Retângulo na tela, em px (`x0 <= x1`, `y0 <= y1`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Caixa {
    pub x0: f64,
    pub y0: f64,
    pub x1: f64,
    pub y1: f64,
}

impl Caixa {
    /// O quadrado de `lado` px centrado em `centro`.
    pub fn quadrada(centro: Ponto, lado: f64) -> Caixa {
        let meia = lado / 2.0;
        Caixa {
            x0: centro.x - meia,
            y0: centro.y - meia,
            x1: centro.x + meia,
            y1: centro.y + meia,
        }
    }

    /// A menor caixa que cobre os dois pontos.
    pub fn envolve(a: Ponto, b: Ponto) -> Caixa {
        Caixa {
            x0: a.x.min(b.x),
            y0: a.y.min(b.y),
            x1: a.x.max(b.x),
            y1: a.y.max(b.y),
        }
    }

    /// A menor caixa que cobre as duas.
    pub fn uniao(&self, outra: &Caixa) -> Caixa {
        Caixa {
            x0: self.x0.min(outra.x0),
            y0: self.y0.min(outra.y0),
            x1: self.x1.max(outra.x1),
            y1: self.y1.max(outra.y1),
        }
    }

    /// A caixa crescida `margem` px para cada lado.
    pub fn expandida(&self, margem: f64) -> Caixa {
        Caixa {
            x0: self.x0 - margem,
            y0: self.y0 - margem,
            x1: self.x1 + margem,
            y1: self.y1 + margem,
        }
    }

    /// Os dois retângulos se cruzam. Só encostar não conta.
    pub fn colide(&self, outra: &Caixa) -> bool {
        self.x0 < outra.x1 && outra.x0 < self.x1 && self.y0 < outra.y1 && outra.y0 < self.y1
    }

    /// O ponto está dentro (bordas incluídas).
    pub fn contem(&self, p: Ponto) -> bool {
        p.x >= self.x0 && p.x <= self.x1 && p.y >= self.y0 && p.y <= self.y1
    }
}

/// A caixa de toque de 44 x 44 px em volta de um centro.
pub fn caixa_de_toque(centro: Ponto) -> Caixa {
    Caixa::quadrada(centro, LADO_DO_TOQUE_PX)
}

/// Largura aproximada de um texto de `ALTURA_DO_VALOR_PX`, em px (sem medir fonte: a folha só precisa de
/// uma estimativa para não sobrepor cotas e rótulos).
pub fn largura_do_texto_px(texto: &str, altura_px: f64) -> f64 {
    texto.chars().count() as f64 * altura_px * 0.6 + 6.0
}

/// O texto do valor de uma cota, em mm. Inteiro; com uma casa e vírgula só se a parte decimal passa de
/// 0,05 mm. Cota de eixo leva o sufixo " eixo".
pub fn texto_do_valor(valor_mm: f64, eixo: bool) -> String {
    if !valor_mm.is_finite() {
        return "?".to_owned();
    }
    let inteiro = valor_mm.round();
    let numero = if (valor_mm - inteiro).abs() > LIMITE_DA_PARTE_DECIMAL_MM {
        format!("{valor_mm:.1}").replace('.', ",")
    } else {
        format!("{inteiro:.0}")
    };
    if eixo {
        format!("{numero} eixo")
    } else {
        numero
    }
}

/// O ângulo de um texto, em graus, para ele sair legível: sempre em [-90, 90). O vertical sai em -90, de baixo
/// para cima, lido da direita (como na norma). Nunca de cabeça para baixo.
pub fn angulo_legivel(graus: f64) -> f64 {
    if !graus.is_finite() {
        return 0.0;
    }
    // Arredonda a 1e-6 grau antes de comparar: 89,9999999 é vertical, como 90 (S3).
    let graus = (graus * 1e6).round() / 1e6;
    let mut a = graus.rem_euclid(360.0);
    if a > 180.0 {
        a -= 360.0;
    }
    if a >= 90.0 {
        a -= 180.0;
    }
    if a < -90.0 {
        a += 180.0;
    }
    a
}

/// O ângulo legível de uma linha que vai de `de` a `ate` (coordenadas da tela, Y para baixo).
pub fn angulo_da_linha(de: Ponto, ate: Ponto) -> f64 {
    angulo_legivel((ate.y - de.y).atan2(ate.x - de.x).to_degrees())
}

/// Como uma cota fica na tela: a linha deslocada para dentro do cômodo, os dois traços das pontas, o centro
/// do valor e o ângulo do texto.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct GeometriaDaCota {
    pub linha: (Ponto, Ponto),
    pub tracos: [(Ponto, Ponto); 2],
    pub texto: Ponto,
    pub angulo: f64,
}

/// A geometria da cota de `de` a `ate` (px da tela), no croqui: a linha fica `DESLOCAMENTO_DA_COTA_PX` para
/// dentro. `normal`: a unitária, na tela, para dentro do cômodo.
pub fn geometria_da_cota(de: Ponto, ate: Ponto, normal: (f64, f64)) -> GeometriaDaCota {
    geometria_da_cota_a(de, ate, normal, DESLOCAMENTO_DA_COTA_PX)
}

/// A mesma geometria na parede de frente (e no móvel e na peça tocados nela): a linha fica
/// `DESLOCAMENTO_NA_PAREDE_PX` para dentro.
pub fn geometria_da_cota_na_parede(de: Ponto, ate: Ponto, normal: (f64, f64)) -> GeometriaDaCota {
    geometria_da_cota_a(de, ate, normal, DESLOCAMENTO_NA_PAREDE_PX)
}

fn geometria_da_cota_a(
    de: Ponto,
    ate: Ponto,
    normal: (f64, f64),
    desloca_px: f64,
) -> GeometriaDaCota {
    let (dx, dy) = (ate.x - de.x, ate.y - de.y);
    let comprimento = dx.hypot(dy);
    let (ux, uy) = if comprimento > 1e-9 {
        (dx / comprimento, dy / comprimento)
    } else {
        (1.0, 0.0)
    };
    let (nx, ny) = if normal.0.is_finite() && normal.1.is_finite() {
        normal
    } else {
        (0.0, -1.0)
    };
    let desloca = |p: Ponto| Ponto {
        x: p.x + nx * desloca_px,
        y: p.y + ny * desloca_px,
    };
    let a = desloca(de);
    let b = desloca(ate);
    // Traço da ponta: um risco de 45 graus em relação à linha, 4 px para cada lado.
    let raiz = std::f64::consts::FRAC_1_SQRT_2;
    let (sx, sy) = ((ux - uy) * raiz * 4.0, (ux + uy) * raiz * 4.0);
    let traco = |p: Ponto| {
        (
            Ponto {
                x: p.x - sx,
                y: p.y - sy,
            },
            Ponto {
                x: p.x + sx,
                y: p.y + sy,
            },
        )
    };
    GeometriaDaCota {
        linha: (a, b),
        tracos: [traco(a), traco(b)],
        texto: meio(a, b),
        angulo: angulo_da_linha(a, b),
    }
}

/// A caixa que o texto da cota ocupa na tela, girada pelo ângulo do texto (um valor de eixo lido de
/// baixo para cima fica em pé: a caixa sai com a largura e a altura trocadas). Duas cotas só se escondem
/// quando os textos se cruzam: a linha de uma cota pode cruzar a de outra (cotas por dentro, nos cantos).
pub fn caixa_do_texto_da_cota(g: &GeometriaDaCota, texto: &str) -> Caixa {
    let meia_w = largura_do_texto_px(texto, ALTURA_DO_VALOR_PX) / 2.0;
    let meia_h = ALTURA_DO_VALOR_PX / 2.0;
    let rad = g.angulo.to_radians();
    let (seno, cosseno) = (rad.sin().abs(), rad.cos().abs());
    let meia_x = meia_w * cosseno + meia_h * seno;
    let meia_y = meia_w * seno + meia_h * cosseno;
    Caixa {
        x0: g.texto.x - meia_x,
        y0: g.texto.y - meia_y,
        x1: g.texto.x + meia_x,
        y1: g.texto.y + meia_y,
    }
}

/// Retângulo girado na tela (ou um segmento, com `meia_v` zero): centro, eixo unitário e meias-medidas, ao
/// longo do eixo (`meia_u`) e na perpendicular (`meia_v`). Serve para o texto da cota, a linha da cota e a
/// caixa reta do nome do cômodo.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Retangulo {
    pub centro: Ponto,
    pub eixo: (f64, f64),
    pub meia_u: f64,
    pub meia_v: f64,
}

/// O eixo girado 90 graus.
fn perpendicular(e: (f64, f64)) -> (f64, f64) {
    (-e.1, e.0)
}

fn produto(a: (f64, f64), b: (f64, f64)) -> f64 {
    a.0 * b.0 + a.1 * b.1
}

impl Retangulo {
    /// O retângulo do texto de uma cota: centrado no texto, girado pelo ângulo legível dele.
    pub fn do_texto(centro: Ponto, angulo: f64, largura: f64, altura: f64) -> Retangulo {
        let rad = angulo.to_radians();
        Retangulo {
            centro,
            eixo: (rad.cos(), rad.sin()),
            meia_u: largura / 2.0,
            meia_v: altura / 2.0,
        }
    }

    /// O segmento de `de` a `ate`, como um retângulo de altura zero.
    pub fn do_segmento(de: Ponto, ate: Ponto) -> Retangulo {
        let (dx, dy) = (ate.x - de.x, ate.y - de.y);
        let comprimento = dx.hypot(dy);
        let eixo = if comprimento > 1e-9 {
            (dx / comprimento, dy / comprimento)
        } else {
            (1.0, 0.0)
        };
        Retangulo {
            centro: meio(de, ate),
            eixo,
            meia_u: comprimento / 2.0,
            meia_v: 0.0,
        }
    }

    /// O retângulo reto de uma caixa (o nome do cômodo).
    pub fn da_caixa(caixa: Caixa) -> Retangulo {
        Retangulo {
            centro: Ponto {
                x: (caixa.x0 + caixa.x1) / 2.0,
                y: (caixa.y0 + caixa.y1) / 2.0,
            },
            eixo: (1.0, 0.0),
            meia_u: (caixa.x1 - caixa.x0) / 2.0,
            meia_v: (caixa.y1 - caixa.y0) / 2.0,
        }
    }

    /// Os dois se cruzam (teste dos eixos separadores). Só encostar não conta.
    pub fn cruza(&self, outro: &Retangulo) -> bool {
        let d = (
            outro.centro.x - self.centro.x,
            outro.centro.y - self.centro.y,
        );
        let eixos = [
            self.eixo,
            perpendicular(self.eixo),
            outro.eixo,
            perpendicular(outro.eixo),
        ];
        eixos.into_iter().all(|e| {
            let raio_de_self = self.meia_u * produto(self.eixo, e).abs()
                + self.meia_v * produto(perpendicular(self.eixo), e).abs();
            let raio_de_outro = outro.meia_u * produto(outro.eixo, e).abs()
                + outro.meia_v * produto(perpendicular(outro.eixo), e).abs();
            produto(d, e).abs() < raio_de_self + raio_de_outro
        })
    }
}

/// Quão perto (px) duas linhas paralelas têm de estar para se esconderem uma à outra: quase no mesmo lugar.
const DISTANCIA_DE_PARALELAS_PX: f64 = ALTURA_DO_VALOR_PX;
/// Trecho comum mínimo (px) entre duas linhas paralelas para uma cobrir a outra.
const TRECHO_COMUM_MINIMO_PX: f64 = 0.5;

/// Uma cota na tela, para decidir quais aparecem: a linha (segmento), o retângulo do texto girado e o ângulo.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CotaNaTela {
    /// Ponta a ponta da linha da cota, na tela.
    pub linha: (Ponto, Ponto),
    /// O texto da cota, girado pelo ângulo legível.
    pub texto: Retangulo,
    /// Ângulo do texto (graus, legível).
    pub angulo: f64,
    /// Comprimento da medida (mm): a mais comprida ganha de uma que se cobre com ela.
    pub comprimento_mm: f64,
    /// A cota que a pessoa está editando sempre aparece.
    pub em_edicao: bool,
    /// Travada ou para conferir: ganha de uma livre que se cobre com ela, mesmo que a livre seja mais comprida
    /// (senão a medida que a pessoa precisa conferir fica escondida debaixo de outra).
    pub importante: bool,
}

/// Duas linhas paralelas se cobrem quando estão quase no mesmo lugar (a distância perpendicular) e têm um
/// trecho em comum. Só as caixas não bastam: uma cota num corredor a 45 graus fica longe da outra.
fn paralelas_se_cobrem(a: (Ponto, Ponto), b: (Ponto, Ponto)) -> bool {
    let u = Retangulo::do_segmento(a.0, a.1).eixo;
    let n = perpendicular(u);
    let meio_b = meio(b.0, b.1);
    let distancia = produto((meio_b.x - a.0.x, meio_b.y - a.0.y), n).abs();
    if distancia >= DISTANCIA_DE_PARALELAS_PX {
        return false;
    }
    // Os dois trechos projetados no eixo da linha `a`: o trecho comum é a sobreposição dos intervalos.
    let proj = |p: Ponto| produto((p.x - a.0.x, p.y - a.0.y), u);
    let (la, ha) = (0.0_f64.min(proj(a.1)), 0.0_f64.max(proj(a.1)));
    let (pb, qb) = (proj(b.0), proj(b.1));
    let (lb, hb) = (pb.min(qb), pb.max(qb));
    let comum = ha.min(hb) - la.max(lb);
    comum > TRECHO_COMUM_MINIMO_PX
}

/// Duas cotas se cobrem quando um texto cruza o texto ou a linha da outra. Linhas paralelas também se cobrem
/// quando estão quase no mesmo lugar (ver `paralelas_se_cobrem`). Linhas perpendiculares que se cruzam nos
/// cantos não se escondem, a menos que um texto caia sobre a outra linha.
pub fn cotas_se_cobrem(a: &CotaNaTela, b: &CotaNaTela) -> bool {
    let linha_a = Retangulo::do_segmento(a.linha.0, a.linha.1);
    let linha_b = Retangulo::do_segmento(b.linha.0, b.linha.1);
    if a.texto.cruza(&b.texto) || a.texto.cruza(&linha_b) || b.texto.cruza(&linha_a) {
        return true;
    }
    let d = (a.angulo - b.angulo).rem_euclid(180.0);
    let paralelas = !(1.0..=179.0).contains(&d);
    paralelas && paralelas_se_cobrem(a.linha, b.linha)
}

/// O nome do cômodo (a caixa reta dele) se esconde quando cruza o texto ou a linha de uma cota.
pub fn rotulo_colide_com_cota(caixa: Caixa, cota: &CotaNaTela) -> bool {
    let rotulo = Retangulo::da_caixa(caixa);
    rotulo.cruza(&cota.texto) || rotulo.cruza(&Retangulo::do_segmento(cota.linha.0, cota.linha.1))
}

/// Quais cotas aparecem (uma marca por cota, na mesma ordem). A que está em edição aparece sempre. As outras
/// entram as travadas ou para conferir primeiro, depois da mais comprida para a menor, e cada uma só aparece se
/// não se cobre com as que já apareceram. Ao
/// ampliar, as caixas se afastam e as escondidas voltam sozinhas.
pub fn quais_cotas_aparecem(cotas: &[CotaNaTela]) -> Vec<bool> {
    let mut mostra = vec![false; cotas.len()];
    let mut visiveis: Vec<&CotaNaTela> = Vec::new();
    for (i, cota) in cotas.iter().enumerate() {
        if cota.em_edicao {
            mostra[i] = true;
            visiveis.push(cota);
        }
    }
    let mut ordem: Vec<usize> = (0..cotas.len()).filter(|&i| !cotas[i].em_edicao).collect();
    ordem.sort_by(|&a, &b| {
        cotas[b]
            .importante
            .cmp(&cotas[a].importante)
            .then(cotas[b].comprimento_mm.total_cmp(&cotas[a].comprimento_mm))
            .then(a.cmp(&b))
    });
    for i in ordem {
        if visiveis.iter().all(|v| !cotas_se_cobrem(v, &cotas[i])) {
            mostra[i] = true;
            visiveis.push(&cotas[i]);
        }
    }
    mostra
}

/// A cota sob um toque: a de centro mais perto entre as cujo quadrado de 44 px contém o toque. `centros` tem
/// um item por cota; `None` é cota escondida (não recebe toque).
pub fn cota_sob_toque(toque: Ponto, centros: &[Option<Ponto>]) -> Option<usize> {
    centros
        .iter()
        .enumerate()
        .filter_map(|(i, centro)| centro.map(|c| (i, c)))
        .filter(|(_, c)| caixa_de_toque(*c).contem(toque))
        .min_by(|(_, a), (_, b)| distancia(toque, *a).total_cmp(&distancia(toque, *b)))
        .map(|(i, _)| i)
}

/// Uma cota pronta para a folha: a geometria na tela, o texto, a caixa que ocupa e se aparece.
#[derive(Clone, Debug, PartialEq)]
pub struct CotaDaTela {
    /// Posição da cota na lista de `medidas_da_planta`.
    pub indice: usize,
    pub geometria: GeometriaDaCota,
    pub texto: String,
    /// A cota na tela (linha e texto), para ver se ela se cobre com outra ou com um nome de cômodo.
    pub na_tela: CotaNaTela,
    pub visivel: bool,
    /// Centro da caixa de toque (ver `DESLOCAMENTO_DO_TOQUE_PX`).
    pub toque: Ponto,
}

/// As cotas na tela pela câmera de agora. `em_edicao`: a medida que o painel está corrigindo (sempre aparece).
/// A normal da cota vem em mm (Y para cima) e vira a da tela (Y para baixo).
pub fn cotas_na_tela(
    cotas: &[Cota],
    camera: Camera,
    tela: Tela,
    em_edicao: Option<&Alvo>,
) -> Vec<CotaDaTela> {
    let mut prontas: Vec<CotaDaTela> = cotas
        .iter()
        .enumerate()
        .map(|(indice, cota)| {
            let de = camera.para_tela(cota.de, tela);
            let ate = camera.para_tela(cota.ate, tela);
            let eixo = matches!(cota.alvo, Alvo::Eixo { .. });
            let texto = texto_do_valor(cota.valor, eixo);
            let normal = (cota.normal.0, -cota.normal.1);
            let geometria = geometria_da_cota(de, ate, normal);
            let toque = geometria_da_cota_a(de, ate, normal, DESLOCAMENTO_DO_TOQUE_PX).texto;
            let largura = largura_do_texto_px(&texto, ALTURA_DO_VALOR_PX);
            let na_tela = CotaNaTela {
                linha: geometria.linha,
                texto: Retangulo::do_texto(
                    geometria.texto,
                    geometria.angulo,
                    largura,
                    ALTURA_DO_VALOR_PX,
                ),
                angulo: geometria.angulo,
                comprimento_mm: cota.valor,
                em_edicao: em_edicao == Some(&cota.alvo),
                importante: cota.trava != Trava::Livre,
            };
            CotaDaTela {
                indice,
                geometria,
                texto,
                na_tela,
                visivel: false,
                toque,
            }
        })
        .collect();
    let entradas: Vec<CotaNaTela> = prontas.iter().map(|pronta| pronta.na_tela).collect();
    for (pronta, visivel) in prontas.iter_mut().zip(quais_cotas_aparecem(&entradas)) {
        pronta.visivel = visivel;
    }
    prontas
}

/// Pode ser travada: aresta de um cômodo que se pode corrigir (o `croqui` recusa a trava de eixo, de aresta
/// sem cômodo ou de cota que não se corrige). Sem isso, a caixa "Travar esta medida" nem aparece.
pub fn pode_travar(cota: &Cota) -> bool {
    matches!(cota.alvo, Alvo::Aresta { .. }) && cota.comodo.is_some() && cota.editavel
}

/// "Travar esta medida" começa marcado só quando a cota pode ser travada (ver `pode_travar`). Senão, começa
/// desmarcado: a medida de uma obra sem cômodo ainda pode ser corrigida.
pub fn trava_padrao(cota: &Cota) -> bool {
    pode_travar(cota)
}

/// Falta medir: a trava não casa mais (`Conferir`), ou é palpite do desenho que pode ser travada. É o que o
/// contador conta.
pub fn falta_conferir(cota: &Cota, situacao: Situacao) -> bool {
    situacao == Situacao::Conferir || (situacao == Situacao::Estimada && pode_travar(cota))
}

/// "Faltam 4 medidas", "Falta 1 medida". Com zero faltando: "Nada a confirmar" se sobra alguma estimada (parede
/// solta, que não pode ser travada), senão "Medidas conferidas". `None` se nenhuma cota pode ser travada e
/// nenhuma está para conferir.
pub fn texto_do_contador(cotas: &[(Cota, Situacao)]) -> Option<String> {
    let algo_a_conferir = cotas
        .iter()
        .any(|(cota, situacao)| pode_travar(cota) || *situacao == Situacao::Conferir);
    if !algo_a_conferir {
        return None;
    }
    let faltam = cotas
        .iter()
        .filter(|(cota, situacao)| falta_conferir(cota, *situacao))
        .count();
    Some(match faltam {
        0 if cotas.iter().any(|(_, s)| *s == Situacao::Estimada) => "Nada a confirmar".to_owned(),
        0 => "Medidas conferidas".to_owned(),
        1 => "Falta 1 medida".to_owned(),
        n => format!("Faltam {n} medidas"),
    })
}

/// A frase da faixa quando não sobra medida para confirmar. Com alguma estimada que não se trava, explica por que
/// ela fica cinza: a frase longa só quando todas são de parede solta (eixo); senão, a curta. Sem estimada, diz que
/// todas foram conferidas.
pub fn frase_do_fim(cotas: &[(Cota, Situacao)]) -> &'static str {
    let estimadas = || {
        cotas
            .iter()
            .filter(|(_, s)| *s == Situacao::Estimada)
            .map(|(cota, _)| cota)
    };
    if estimadas().any(|cota| !matches!(cota.alvo, Alvo::Eixo { .. })) {
        "Não falta nenhuma medida para confirmar. As que estão em cinza não podem ser travadas."
    } else if estimadas().next().is_some() {
        "Não falta nenhuma medida para confirmar. As que estão em cinza são de parede solta e não podem ser travadas."
    } else {
        "Todas as medidas foram conferidas."
    }
}

/// O ponto do meio da cota, em mm.
fn meio_da_cota(cota: &Cota) -> PontoPlanta {
    PontoPlanta::novo(
        (cota.de.x + cota.ate.x) / 2.0,
        (cota.de.y + cota.ate.y) / 2.0,
    )
}

/// A cota que acabou de ser confirmada, na lista nova (as pontas dela podem ter andado). Casa com a antiga pelo
/// cômodo e pela normal, tem situação `Conferida` e o valor `valor_mm` (com meio milímetro de folga). Entre
/// várias, a de meio mais perto do meio da antiga.
pub fn achar_confirmada(cotas: &[(Cota, Situacao)], antiga: &Cota, valor_mm: f64) -> Option<usize> {
    let centro_antigo = meio_da_cota(antiga);
    let mut escolhida: Option<(usize, f64)> = None;
    for (indice, (cota, situacao)) in cotas.iter().enumerate() {
        let mesma_parede = cota.comodo == antiga.comodo
            && cota.normal.0 * antiga.normal.0 + cota.normal.1 * antiga.normal.1 > 0.999;
        if *situacao != Situacao::Conferida || !mesma_parede || (cota.valor - valor_mm).abs() > 0.5
        {
            continue;
        }
        let meio = meio_da_cota(cota);
        let distancia = (meio.x - centro_antigo.x).powi(2) + (meio.y - centro_antigo.y).powi(2);
        if escolhida.is_none_or(|(_, melhor)| distancia < melhor) {
            escolhida = Some((indice, distancia));
        }
    }
    escolhida.map(|(indice, _)| indice)
}

/// A próxima que falta conferir. `depois_de`: o índice da que foi confirmada. Com índice, primeiro as cotas do
/// mesmo cômodo, na ordem da lista a partir de `i + 1` e dando a volta até `i`; se nenhuma falta ali, a primeira
/// que falta no resto da lista, na mesma ordem. Sem índice, a primeira da lista que falta.
pub fn proxima_a_conferir(cotas: &[(Cota, Situacao)], depois_de: Option<usize>) -> Option<usize> {
    let falta = |indice: usize| falta_conferir(&cotas[indice].0, cotas[indice].1);
    let Some(atual) = depois_de.filter(|&indice| indice < cotas.len()) else {
        return (0..cotas.len()).find(|&indice| falta(indice));
    };
    let volta: Vec<usize> = (1..=cotas.len())
        .map(|passo| (atual + passo) % cotas.len())
        .collect();
    let comodo = cotas[atual].0.comodo;
    volta
        .iter()
        .copied()
        .find(|&indice| falta(indice) && cotas[indice].0.comodo == comodo)
        .or_else(|| volta.iter().copied().find(|&indice| falta(indice)))
}

/// Largura e altura do painel de medida na folha, em pixels (o CSS `.painel-croqui`; a altura é a medida na tela,
/// com folga).
const PAINEL_PX: (f64, f64) = (440.0, 540.0);
/// Margem do painel até a borda da folha (o CSS), e folga em volta do centro do valor (metade do texto).
const MARGEM_DO_PAINEL_PX: f64 = 8.0;
const FOLGA_DO_VALOR_PX: f64 = 40.0;

/// O ponto do texto da cota na folha, em pixels (o mesmo ponto que `cotas_na_tela` usa).
pub fn texto_da_cota_na_folha(cota: &Cota, camera: Camera, tela: Tela) -> Ponto {
    geometria_da_cota(
        camera.para_tela(cota.de, tela),
        camera.para_tela(cota.ate, tela),
        (cota.normal.0, -cota.normal.1),
    )
    .texto
}

/// O painel, no lugar que `posicao_do_painel` escolhe para este valor, cobre o valor? Com a folha pequena, o
/// painel encolhe (fica 8 px da borda, dos dois lados).
pub fn painel_cobre(valor: Ponto, tela: Tela) -> bool {
    let p = posicao_do_painel(valor, tela);
    let largura = PAINEL_PX.0.min(tela.largura - 2.0 * MARGEM_DO_PAINEL_PX);
    let altura = PAINEL_PX.1.min(tela.altura - 2.0 * MARGEM_DO_PAINEL_PX);
    let x0 = if p.esquerda {
        MARGEM_DO_PAINEL_PX
    } else {
        tela.largura - MARGEM_DO_PAINEL_PX - largura
    };
    let y0 = if p.em_cima {
        MARGEM_DO_PAINEL_PX
    } else {
        tela.altura - MARGEM_DO_PAINEL_PX - altura
    };
    valor.x > x0 - FOLGA_DO_VALOR_PX
        && valor.x < x0 + largura + FOLGA_DO_VALOR_PX
        && valor.y > y0 - FOLGA_DO_VALOR_PX
        && valor.y < y0 + altura + FOLGA_DO_VALOR_PX
}

/// A câmera que mostra a cota e deixa o valor livre para o painel; `None` se a cota já cabe na folha e o painel
/// não cobre o valor. Centra o meio da cota no alvo da folha (no meio, ou num terço da borda, para a folha em pé,
/// onde o painel fica no outro terço), na escala de agora se ela couber; senão, na que faz caber. Nunca amplia.
pub fn camera_para_a_cota(cota: &Cota, camera: Camera, tela: Tela) -> Option<Camera> {
    if tela.largura <= 0.0 || tela.altura <= 0.0 {
        return None;
    }
    let texto = texto_da_cota_na_folha(cota, camera, tela);
    if caixa_cabe_na_tela(cota.de, cota.ate, camera, tela) && !painel_cobre(texto, tela) {
        return None;
    }
    let (w, h) = (tela.largura, tela.altura);
    let dx = (cota.ate.x - cota.de.x).abs();
    let dy = (cota.ate.y - cota.de.y).abs();
    let (tx, ty) = if h > w {
        if dx >= dy {
            (w / 2.0, h / 6.0)
        } else {
            (w / 6.0, h / 2.0)
        }
    } else {
        (w / 2.0, h / 2.0)
    };
    let atual = limitar_escala(camera.px_por_mm);
    let cabe = |s: f64| dx / 2.0 * s <= tx.min(w - tx) && dy / 2.0 * s <= ty.min(h - ty);
    let escala = if cabe(atual) {
        atual
    } else {
        // Eixo de tamanho zero não limita: a cota só tem o outro.
        let s_x = if dx > 0.0 {
            2.0 * tx.min(w - tx) / (dx * FOLGA_DO_ENQUADRAR)
        } else {
            f64::INFINITY
        };
        let s_y = if dy > 0.0 {
            2.0 * ty.min(h - ty) / (dy * FOLGA_DO_ENQUADRAR)
        } else {
            f64::INFINITY
        };
        limitar_escala(s_x.min(s_y).min(atual))
    };
    let meio = meio_da_cota(cota);
    Some(Camera {
        centro: PontoPlanta::novo(
            meio.x - (tx - w / 2.0) / escala,
            meio.y + (ty - h / 2.0) / escala,
        ),
        px_por_mm: escala,
    })
}

/// A linha do painel que diz de onde vem o valor. `None` para `Conferir`: o próprio painel já explica a trava.
pub fn frase_da_situacao(cota: &Cota, situacao: Situacao) -> Option<&'static str> {
    match situacao {
        Situacao::Estimada if pode_travar(cota) => Some("Ainda não conferida. Meça e confirme."),
        Situacao::Estimada if matches!(cota.alvo, Alvo::Eixo { .. }) => {
            Some("Parede solta: a medida vale, mas não pode ser travada.")
        }
        Situacao::Estimada => Some("Esta medida vale, mas não pode ser travada aqui."),
        Situacao::Calculada => Some("Calculada pelas medidas já conferidas."),
        Situacao::Conferida => Some("Medida conferida."),
        Situacao::Conferir => None,
    }
}

/// Tempo (ms) em que a medida que acabou de abrir sozinha (a próxima) não aceita "Aplicar": um segundo toque
/// rápido não pode confirmar um palpite do desenho.
pub const ESPERA_DA_PROXIMA_MS: f64 = 500.0;

/// `true` se a medida abriu sozinha há menos de `ESPERA_DA_PROXIMA_MS` (o toque duplo ou o Enter segurado).
/// `aberta_sozinha_ms`: o instante (ms) em que a próxima abriu, ou `None` se foi aberta pela pessoa. Relógio que
/// voltou (agora antes da abertura) não conta como espera: `false`.
pub fn aplicar_cedo_demais(aberta_sozinha_ms: Option<f64>, agora_ms: f64) -> bool {
    match aberta_sozinha_ms {
        Some(aberta) => {
            let passou = agora_ms - aberta;
            (0.0..ESPERA_DA_PROXIMA_MS).contains(&passou)
        }
        None => false,
    }
}

/// O que um toque numa cota faz. Corrigir: a cota se corrige aqui. Só explicar: a cota está travada ou
/// "conferir" (a trava não casa mais), e o painel mostra a explicação com "Destravar" e "Fechar". Sem edição:
/// a cota é livre e não se corrige aqui; a faixa diz o motivo.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ToqueNaCota {
    Corrigir,
    SoExplicar,
    SemEdicao,
}

/// Decide o que o toque numa cota faz (ver `ToqueNaCota`).
pub fn toque_na_cota(cota: &Cota) -> ToqueNaCota {
    if cota.editavel {
        ToqueNaCota::Corrigir
    } else if cota.trava != Trava::Livre {
        ToqueNaCota::SoExplicar
    } else {
        ToqueNaCota::SemEdicao
    }
}

/// A frase da primeira linha da confirmação: "Medida: 3000 → 3200 mm".
pub fn frase_da_medida(de_mm: f64, para_mm: f64) -> String {
    format!(
        "Medida: {} → {} mm",
        texto_do_valor(de_mm, false),
        texto_do_valor(para_mm, false)
    )
}

/// Em que lado da folha o painel fica. Ao lado do item editado: na metade direita da folha, o painel vai à
/// esquerda; na metade de baixo, em pé (a folha mais alta que larga), o painel vai em cima.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PosicaoDoPainel {
    /// `true`: à esquerda (`left: 8px`). `false`: à direita, o padrão.
    pub esquerda: bool,
    /// `true`: em cima (`top: 8px`). `false`: embaixo, o padrão.
    pub em_cima: bool,
}

/// A posição do painel para um toque em `toque` (px da folha), com a folha de `tela`.
pub fn posicao_do_painel(toque: Ponto, tela: Tela) -> PosicaoDoPainel {
    let em_pe = tela.altura > tela.largura;
    PosicaoDoPainel {
        esquerda: toque.x > tela.largura / 2.0,
        em_cima: em_pe && toque.y > tela.altura / 2.0,
    }
}

/// Uma tecla que chega com o foco num controle (botão, seletor, campo, área de texto ou link) não é um
/// comando da folha: o controle é que a recebe (o Enter clica nele).
pub fn tecla_e_do_controle(tecla: &str, elemento: &str) -> bool {
    tecla == "Enter"
        && matches!(
            elemento.to_ascii_uppercase().as_str(),
            "BUTTON" | "SELECT" | "INPUT" | "TEXTAREA" | "A"
        )
}

/// Depois de corrigir uma medida, a câmera só volta a enquadrar a planta se ela cabia antes e deixou de caber.
/// Quem ampliou a planta mantém a câmera (D3).
pub fn deve_reenquadrar(cabia_antes: bool, cabe_depois: bool) -> bool {
    cabia_antes && !cabe_depois
}

/// Uma cota fica destacada (S7) quando o meio dela está a menos de 1 mm de uma medida que a correção mudou.
pub fn cota_destacada(de: PontoPlanta, ate: PontoPlanta, mudadas: &[PontoPlanta]) -> bool {
    let meio = PontoPlanta::novo((de.x + ate.x) / 2.0, (de.y + ate.y) / 2.0);
    mudadas
        .iter()
        .any(|m| (m.x - meio.x).hypot(m.y - meio.y) < 1.0)
}

/// A caixa de um texto de cota ou de um nome (em mm, do projeto) cabe inteira na folha, na câmera dada.
pub fn caixa_cabe_na_tela(de: PontoPlanta, ate: PontoPlanta, camera: Camera, tela: Tela) -> bool {
    let a = camera.para_tela(de, tela);
    let b = camera.para_tela(ate, tela);
    let (x0, x1) = (a.x.min(b.x), a.x.max(b.x));
    let (y0, y1) = (a.y.min(b.y), a.y.max(b.y));
    x0 >= 0.0 && y0 >= 0.0 && x1 <= tela.largura && y1 <= tela.altura
}

/// A cota (índice em `medidas_da_planta`) que um toque pega: só entre as visíveis, pela de centro mais perto.
pub fn cota_no_toque(cotas: &[CotaDaTela], toque: Ponto) -> Option<usize> {
    let centros: Vec<Option<Ponto>> = cotas.iter().map(|c| c.visivel.then_some(c.toque)).collect();
    cota_sob_toque(toque, &centros).map(|i| cotas[i].indice)
}

/// A forma do nome e da área de um cômodo na tela.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RotuloDoComodo {
    /// Nome e área (empilhados, centrados).
    NomeEArea,
    /// Só o nome: a área não cabe.
    SoNome,
    /// Nem o nome cabe: nada.
    Nada,
}

/// Qual rótulo cabe na caixa do cômodo. O texto usa até 90% da largura; a altura precisa caber inteira.
pub fn rotulo_do_comodo(caixa: Caixa, nome: &str, area: &str) -> RotuloDoComodo {
    let largura = caixa.x1 - caixa.x0;
    let altura = caixa.y1 - caixa.y0;
    let larg_nome = largura_do_texto_px(nome, ALTURA_DO_NOME_PX);
    let larg_area = largura_do_texto_px(area, ALTURA_DA_AREA_PX);
    let cabe_largura = |w: f64| w <= largura * 0.9;
    if cabe_largura(larg_nome.max(larg_area))
        && ALTURA_DO_NOME_PX + ALTURA_DA_AREA_PX + VAO_DO_ROTULO_PX <= altura
    {
        RotuloDoComodo::NomeEArea
    } else if cabe_largura(larg_nome) && ALTURA_DO_NOME_PX <= altura {
        RotuloDoComodo::SoNome
    } else {
        RotuloDoComodo::Nada
    }
}

/// A caixa ocupada pelo rótulo de um cômodo: centrada em `centro` na horizontal; na vertical, do topo do nome
/// ao fundo da área (com nome e área), ou o nome sozinho centrado em `centro`. `None` se não há rótulo.
pub fn caixa_do_rotulo(
    centro: Ponto,
    nome: &str,
    area: &str,
    rotulo: RotuloDoComodo,
) -> Option<Caixa> {
    // O topo é relativo a `centro`: o texto do nome é centrado em `DESLOCAMENTO_DO_NOME_PX`.
    let (largura, altura, topo) = match rotulo {
        RotuloDoComodo::NomeEArea => (
            largura_do_texto_px(nome, ALTURA_DO_NOME_PX)
                .max(largura_do_texto_px(area, ALTURA_DA_AREA_PX)),
            ALTURA_DO_NOME_PX + ALTURA_DA_AREA_PX + VAO_DO_ROTULO_PX,
            DESLOCAMENTO_DO_NOME_PX - ALTURA_DO_NOME_PX / 2.0,
        ),
        RotuloDoComodo::SoNome => (
            largura_do_texto_px(nome, ALTURA_DO_NOME_PX),
            ALTURA_DO_NOME_PX,
            -ALTURA_DO_NOME_PX / 2.0,
        ),
        RotuloDoComodo::Nada => return None,
    };
    Some(Caixa {
        x0: centro.x - largura / 2.0,
        y0: centro.y + topo,
        x1: centro.x + largura / 2.0,
        y1: centro.y + topo + altura,
    })
}

/// Os meios dos dois lados curtos do contorno de uma parede (quatro pontos, como `retangulo_do_trecho`), onde
/// vão as marcas da parede escolhida. Compara a soma dos lados 0-1 e 2-3 com a dos lados 1-2 e 3-0 e devolve os
/// meios do par mais curto; empate, o primeiro par. Outro número de pontos, ou um valor não finito: `None`.
pub fn pontas_da_parede(contorno: &[PontoPlanta]) -> Option<(PontoPlanta, PontoPlanta)> {
    let [a, b, c, d] = contorno else {
        return None;
    };
    if !contorno.iter().all(|p| p.x.is_finite() && p.y.is_finite()) {
        return None;
    }
    let lado = |p: &PontoPlanta, q: &PontoPlanta| (q.x - p.x).hypot(q.y - p.y);
    let meio =
        |p: &PontoPlanta, q: &PontoPlanta| PontoPlanta::novo((p.x + q.x) / 2.0, (p.y + q.y) / 2.0);
    if lado(a, b) + lado(c, d) <= lado(b, c) + lado(d, a) {
        Some((meio(a, b), meio(c, d)))
    } else {
        Some((meio(b, c), meio(d, a)))
    }
}

/// O alto (px) que o contador de medidas tira do alto da folha: 46 no celular com a folha de até 600 px de largura (em
/// pé, e no aparelho pequeno deitado, em que o contador também chega ao desenho), senão 0.
pub fn alto_do_contador(celular: bool, tela: Tela) -> f64 {
    if celular && tela.largura <= 600.0 {
        46.0
    } else {
        0.0
    }
}

/// A área de um cômodo como a planta a escreve: m², 2 casas, vírgula.
pub fn texto_da_area(area_mm2: f64) -> String {
    format!("{:.2} m²", area_mm2 / 1_000_000.0).replace('.', ",")
}

/// Raio do toque para achar parede ou abertura, em mm: 22 px pelo zoom, entre 20 e 400 mm.
pub fn raio_do_toque_mm(px_por_mm: f64) -> f64 {
    (RAIO_DO_TOQUE_PX / limitar_escala(px_por_mm)).clamp(20.0, 400.0)
}

/// A diagonal da caixa dos pontos do traço, em px (`px_por_mm` é o zoom). Sem ponto, 0.
pub fn diagonal_do_traco_px(pontos: &[PontoPlanta], px_por_mm: f64) -> f64 {
    if pontos.is_empty() {
        return 0.0;
    }
    let (x0, x1, y0, y1) = pontos.iter().fold(
        (
            f64::INFINITY,
            f64::NEG_INFINITY,
            f64::INFINITY,
            f64::NEG_INFINITY,
        ),
        |(x0, x1, y0, y1), p| (x0.min(p.x), x1.max(p.x), y0.min(p.y), y1.max(p.y)),
    );
    (x1 - x0).hypot(y1 - y0) * px_por_mm
}

/// Um traço que cabe em menos de 8 px na tela é toque: é o dedo parado (ou um ponto), não um desenho.
pub fn traco_e_toque(pontos: &[PontoPlanta], px_por_mm: f64) -> bool {
    diagonal_do_traco_px(pontos, px_por_mm) < 8.0
}

/// A frase de um traço recusado na ferramenta Parede. Um "Traço curto demais" cuja caixa tem diagonal de 48 px
/// ou mais (em `px_por_mm`) é um desenho que não virou parede: a frase manda ligar o botão e arrastar sobre a
/// parede. Qualquer outro motivo, e lista vazia, ficam como estão.
pub fn frase_do_traco_recusado(motivo: String, pontos: &[PontoPlanta], px_por_mm: f64) -> String {
    const CURTO: &str = "Traço curto demais";
    const DIAGONAL_MINIMA_PX: f64 = 48.0;
    if !motivo.starts_with(CURTO) {
        return motivo;
    }
    if diagonal_do_traco_px(pontos, px_por_mm) >= DIAGONAL_MINIMA_PX {
        "Não entendi esse desenho. Para porta ou janela, ligue o botão e arraste sobre a parede."
            .to_owned()
    } else {
        motivo
    }
}

/// Como o botão de trava de uma cota se chama. Travada e "conferir" (a trava não casa mais) mostram
/// "Destravar"; livre mostra "Travar".
pub fn rotulo_da_trava(trava: Trava) -> &'static str {
    match trava {
        Trava::Livre => "Travar",
        Trava::Travada | Trava::Conferir => "Destravar",
    }
}

/// A frase que explica uma trava que não casa mais com o contorno.
pub const AVISO_DA_TRAVA_QUE_NAO_CASA: &str =
    "A parede mudou depois que esta medida foi travada. Meça de novo ou destrave.";

/// A frase do valor de uma cota, para o painel: o valor como ele é gravado (mm inteiros ou com uma casa).
pub fn valor_da_cota_no_painel(valor_mm: f64) -> String {
    texto_do_valor(valor_mm, false)
}

/// Quantos de cada coisa a correção mexe, em uma frase por coisa (singular e plural certos). Vazio se nada
/// precisa de confirmação.
pub fn frases_da_previa(previa: &Previa) -> Vec<String> {
    let mut frases = Vec::new();
    match previa.moveis_no_ambiente {
        0 => {}
        1 => frases.push("1 móvel fica onde está.".to_owned()),
        n => frases.push(format!("{n} móveis ficam onde estão.")),
    }
    match previa.paredes_de_fora {
        0 => {}
        1 => frases.push("1 parede que veio do projeto vai mudar.".to_owned()),
        n => frases.push(format!("{n} paredes que vieram do projeto vão mudar.")),
    }
    match previa.comodos_que_nao_acompanham {
        0 => {}
        1 => frases.push("1 cômodo não acompanha a mudança.".to_owned()),
        n => frases.push(format!("{n} cômodos não acompanham a mudança.")),
    }
    frases
}

/// A pergunta antes de aplicar: `true` se a prévia tem alguma coisa além da própria medida.
pub fn precisa_perguntar(previa: &Previa) -> bool {
    previa.moveis_no_ambiente > 0
        || previa.paredes_de_fora > 0
        || previa.comodos_que_nao_acompanham > 0
}

/// A faixa com as outras medidas que mudaram: até três, "e mais N" no resto. `None` se nenhuma mudou.
pub fn texto_das_outras_mudancas(mudancas: &[Mudanca]) -> Option<String> {
    if mudancas.is_empty() {
        return None;
    }
    let itens: Vec<String> = mudancas
        .iter()
        .take(MUDANCAS_NOMEADAS)
        .map(|m| {
            format!(
                "{} → {} mm",
                texto_do_valor(m.de, false),
                texto_do_valor(m.para, false)
            )
        })
        .collect();
    let mut corpo = match itens.as_slice() {
        [um] => um.clone(),
        [a, b] => format!("{a} e {b}"),
        [a, b, c] => format!("{a}, {b} e {c}"),
        _ => String::new(),
    };
    let mais = mudancas.len().saturating_sub(MUDANCAS_NOMEADAS);
    if mais > 0 {
        corpo = format!("{corpo} e mais {mais}");
    }
    Some(format!("Também mudou: {corpo}."))
}

/// Uma tecla do painel de valor (a do teclado numérico na tela ou a do teclado físico).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TeclaDoValor {
    Digito(u8),
    Virgula,
    Apagar,
    Limpar,
}

/// O que uma tecla física faz no painel: um valor, aplicar, ou cancelar.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AcaoDoTeclado {
    Valor(TeclaDoValor),
    Aplicar,
    Cancelar,
}

/// A tecla física que chega ao painel: dígitos, vírgula ou ponto, Backspace, Enter e Esc.
pub fn tecla_do_teclado(tecla: &str) -> Option<AcaoDoTeclado> {
    match tecla {
        "0" => Some(AcaoDoTeclado::Valor(TeclaDoValor::Digito(0))),
        "1" => Some(AcaoDoTeclado::Valor(TeclaDoValor::Digito(1))),
        "2" => Some(AcaoDoTeclado::Valor(TeclaDoValor::Digito(2))),
        "3" => Some(AcaoDoTeclado::Valor(TeclaDoValor::Digito(3))),
        "4" => Some(AcaoDoTeclado::Valor(TeclaDoValor::Digito(4))),
        "5" => Some(AcaoDoTeclado::Valor(TeclaDoValor::Digito(5))),
        "6" => Some(AcaoDoTeclado::Valor(TeclaDoValor::Digito(6))),
        "7" => Some(AcaoDoTeclado::Valor(TeclaDoValor::Digito(7))),
        "8" => Some(AcaoDoTeclado::Valor(TeclaDoValor::Digito(8))),
        "9" => Some(AcaoDoTeclado::Valor(TeclaDoValor::Digito(9))),
        "," | "." => Some(AcaoDoTeclado::Valor(TeclaDoValor::Virgula)),
        "Backspace" => Some(AcaoDoTeclado::Valor(TeclaDoValor::Apagar)),
        "Enter" => Some(AcaoDoTeclado::Aplicar),
        "Escape" => Some(AcaoDoTeclado::Cancelar),
        _ => None,
    }
}

/// Até quantos dígitos inteiros o campo aceita (mm: 100 000 tem 6).
const DIGITOS_INTEIROS: usize = 6;

/// O texto de um campo numérico em mm. O primeiro dígito digitado substitui o valor atual; depois, digita-se
/// normalmente. Uma casa decimal, no máximo.
#[derive(Clone, Debug, PartialEq)]
pub struct CampoDeValor {
    texto: String,
    primeiro: bool,
}

impl CampoDeValor {
    /// Um campo com o valor atual (mm). O primeiro dígito o substitui.
    pub fn com_valor(valor_mm: f64) -> Self {
        Self {
            texto: texto_do_valor(valor_mm, false),
            primeiro: true,
        }
    }

    /// O que está no campo, como a pessoa vê.
    pub fn texto(&self) -> &str {
        &self.texto
    }

    /// Como o campo aparece no painel (S6): o texto, e se sai em cinza. Vazio: "–" em cinza. Recém-aberto (o
    /// valor atual, até o primeiro dígito): o valor em cinza. Digitado: o texto em cor normal.
    pub fn aparencia(&self) -> (&str, bool) {
        if self.texto.is_empty() {
            ("–", true)
        } else {
            (&self.texto, self.primeiro)
        }
    }

    /// Aplica uma tecla ao campo.
    pub fn tecla(&mut self, tecla: TeclaDoValor) {
        match tecla {
            TeclaDoValor::Digito(d) => {
                if self.primeiro || self.texto == "0" {
                    self.texto = d.to_string();
                } else {
                    let cheio = match self.texto.split_once(',') {
                        // Uma casa decimal, no máximo.
                        Some((_, decimal)) => !decimal.is_empty(),
                        None => self.texto.len() >= DIGITOS_INTEIROS,
                    };
                    if !cheio {
                        self.texto.push(char::from(b'0' + d));
                    }
                }
                self.primeiro = false;
            }
            TeclaDoValor::Virgula => {
                if self.primeiro {
                    self.texto = "0,".to_owned();
                } else if !self.texto.contains(',') {
                    if self.texto.is_empty() {
                        self.texto.push('0');
                    }
                    self.texto.push(',');
                }
                self.primeiro = false;
            }
            TeclaDoValor::Apagar => {
                self.texto.pop();
                self.primeiro = false;
            }
            TeclaDoValor::Limpar => {
                self.texto.clear();
                self.primeiro = false;
            }
        }
    }

    /// O valor em mm, se o campo tem um número finito e não negativo (zero vale: peitoril de janela).
    pub fn valor(&self) -> Option<f64> {
        let limpo = self.texto.replace(',', ".");
        let limpo = limpo.strip_suffix('.').unwrap_or(&limpo);
        if limpo.is_empty() {
            return None;
        }
        limpo
            .parse::<f64>()
            .ok()
            .filter(|v| v.is_finite() && *v >= 0.0)
    }
}

/// As frases do que sai junto ao apagar: uma por coisa, com o singular ou o plural certos.
pub fn frases_do_apagar(vai: &VaiJunto) -> Vec<String> {
    let mut frases = Vec::new();
    match vai.aberturas {
        0 => {}
        1 => frases.push("1 abertura sai junto.".to_owned()),
        n => frases.push(format!("{n} aberturas saem junto.")),
    }
    match vai.pontos {
        0 => {}
        1 => frases.push("1 ponto de instalação sai junto.".to_owned()),
        n => frases.push(format!("{n} pontos de instalação saem junto.")),
    }
    match vai.moveis {
        0 => {}
        1 => frases.push("1 móvel encostado fica solto.".to_owned()),
        n => frases.push(format!("{n} móveis encostados ficam soltos.")),
    }
    match vai.vistas {
        0 => {}
        1 => frases.push("1 vista fica vazia.".to_owned()),
        n => frases.push(format!("{n} vistas ficam vazias.")),
    }
    if !vai.saem.is_empty() {
        let lista = nomes_em_frase(&vai.saem);
        frases.push(match vai.saem.len() {
            1 => format!("O {lista} deixa de existir."),
            _ => format!("Os {lista} deixam de existir."),
        });
    }
    if !vai.crescem.is_empty() {
        let lista = nomes_em_frase(&vai.crescem);
        frases.push(match vai.crescem.len() {
            1 => format!("O {lista} passa a ocupar o espaço."),
            _ => format!("Os {lista} passam a ocupar o espaço."),
        });
    }
    if !vai.ficam.is_empty() {
        let lista = nomes_em_frase(&vai.ficam);
        frases.push(match vai.ficam.len() {
            1 => format!("O {lista} fica como estava, sem acompanhar as paredes."),
            _ => format!("Os {lista} ficam como estavam, sem acompanhar as paredes."),
        });
    }
    frases
}

/// Os nomes numa frase só: "A", "A e B", "A, B e C".
fn nomes_em_frase(nomes: &[String]) -> String {
    match nomes {
        [] => String::new(),
        [um] => um.clone(),
        [antes @ .., ultimo] => format!("{} e {ultimo}", antes.join(", ")),
    }
}

/// Apaga na hora, sem perguntar: nada sai junto. Qualquer coisa que saia (aberturas, pontos, móveis, vistas
/// ou cômodos) pede confirmação.
pub fn apagar_sem_perguntar(vai: &VaiJunto) -> bool {
    vai.aberturas == 0
        && vai.pontos == 0
        && vai.moveis == 0
        && vai.vistas == 0
        && vai.saem.is_empty()
        && vai.crescem.is_empty()
        && vai.ficam.is_empty()
}

/// A frase da espessura, no painel da parede.
pub fn frase_da_espessura(espessura_mm: f64) -> String {
    format!("Espessura {} mm.", texto_do_valor(espessura_mm, false))
}

/// As alturas que a barra oferece para parede nova (mm). "A do nível" é `None`, o padrão.
pub const ALTURAS_DA_PAREDE_NOVA: [f64; 6] = [2400.0, 2500.0, 2600.0, 2700.0, 2800.0, 3000.0];

/// O nome do botão da espessura da parede nova: "Espessura 150".
pub fn rotulo_da_espessura_nova(espessura_mm: f64) -> String {
    format!("Espessura {}", texto_do_valor(espessura_mm, false))
}

/// O nome do botão da altura da parede nova: "Altura 2700", ou "Altura do nível" sem altura.
pub fn rotulo_da_altura_nova(altura_mm: Option<f64>) -> String {
    match altura_mm {
        Some(h) => format!("Altura {}", texto_do_valor(h, false)),
        None => "Altura do nível".to_owned(),
    }
}

/// A ferramenta da barra. Só uma fica ligada por vez.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Ferramenta {
    Selecionar,
    Parede,
    Porta,
    Janela,
    Vao,
    Apagar,
}

impl Ferramenta {
    /// Todas, na ordem da barra.
    pub const TODAS: [Ferramenta; 6] = [
        Ferramenta::Selecionar,
        Ferramenta::Parede,
        Ferramenta::Porta,
        Ferramenta::Janela,
        Ferramenta::Vao,
        Ferramenta::Apagar,
    ];

    pub fn rotulo(self) -> &'static str {
        match self {
            Ferramenta::Selecionar => "Selecionar",
            Ferramenta::Parede => "Parede",
            Ferramenta::Porta => "Porta",
            Ferramenta::Janela => "Janela",
            Ferramenta::Vao => "Vão",
            Ferramenta::Apagar => "Apagar",
        }
    }

    /// O modelo padrão da abertura que a ferramenta cria (porta, janela ou vão); `None` para as outras.
    pub fn modelo_de_abertura(self) -> Option<croqui::itens::ModeloDeAbertura> {
        match self {
            Ferramenta::Porta => Some(croqui::itens::ModeloDeAbertura::porta()),
            Ferramenta::Janela => Some(croqui::itens::ModeloDeAbertura::janela()),
            Ferramenta::Vao => Some(croqui::itens::ModeloDeAbertura::vao()),
            Ferramenta::Parede | Ferramenta::Apagar | Ferramenta::Selecionar => None,
        }
    }

    /// A frase do toque que cai longe de qualquer parede, conforme a ferramenta. Parede e apagar não criam
    /// abertura, então não têm frase própria.
    pub fn aviso_fora_da_parede(self) -> Option<&'static str> {
        match self {
            Ferramenta::Porta => Some("Toque ou arraste na parede em que a porta fica."),
            Ferramenta::Janela => Some("Toque ou arraste na parede em que a janela fica."),
            Ferramenta::Vao => Some("Toque ou arraste na parede em que o vão fica."),
            Ferramenta::Parede | Ferramenta::Apagar | Ferramenta::Selecionar => None,
        }
    }
}

/// A linha do painel da planta para a abertura que ainda tem medida "A DEFINIR" (ninguém a mediu).
pub const FRASE_A_CONFERIR: &str = "Medidas ainda não conferidas. Confira em Detalhar parede.";

/// Diz se a abertura `id` ainda leva a marca "A DEFINIR" da altura ou do peitoril (o valor veio do padrão
/// e a vista da parede ainda não o confirmou). Abertura que não existe: `false`.
pub fn abertura_a_conferir(projeto: &Projeto, id: Id<Abertura>) -> bool {
    let Some(ab) = projeto.aberturas().obter(id) else {
        return false;
    };
    projeto.campo_a_definir(&ab.etiquetas, ETIQUETA_A_DEFINIR_ALTURA)
        || projeto.campo_a_definir(&ab.etiquetas, ETIQUETA_A_DEFINIR_PEITORIL)
}

#[cfg(test)]
mod testes {
    use super::*;

    const TELA: Tela = Tela {
        largura: 1000.0,
        altura: 500.0,
    };

    fn p(x: f64, y: f64) -> Ponto {
        Ponto { x, y }
    }

    fn mm(x: f64, y: f64) -> PontoPlanta {
        PontoPlanta { x, y }
    }

    fn perto(a: f64, b: f64) -> bool {
        (a - b).abs() < 1e-6
    }

    fn cam(x: f64, y: f64, escala: f64) -> Camera {
        Camera {
            centro: mm(x, y),
            px_por_mm: escala,
        }
    }

    fn quadro(camera: Camera, agora: f64) -> Quadro {
        Quadro {
            camera,
            tela: TELA,
            agora,
        }
    }

    #[test]
    fn frase_do_era_parede_diz_o_que_saiu() {
        assert_eq!(
            frase_do_era_parede(true, true),
            "Era parede: nada foi apagado. "
        );
        assert_eq!(
            frase_do_era_parede(true, false),
            "Era parede: nada foi apagado. "
        );
        assert_eq!(
            frase_do_era_parede(false, true),
            "Era parede: a abertura saiu. "
        );
        assert_eq!(frase_do_era_parede(false, false), "");
    }

    #[test]
    fn ida_e_volta_entre_mundo_e_tela() {
        let c = cam(1234.0, -567.0, 0.25);
        let ponto = p(321.5, 98.25);
        let m = c.para_mundo(ponto, TELA);
        let volta = c.para_tela(m, TELA);
        assert!(perto(volta.x, ponto.x) && perto(volta.y, ponto.y));
        // O centro da câmera cai no centro da folha.
        let centro = c.para_tela(mm(1234.0, -567.0), TELA);
        assert!(perto(centro.x, 500.0) && perto(centro.y, 250.0));
        // Y para cima no mundo: mais Y é mais acima na tela (y menor).
        assert!(c.para_tela(mm(1234.0, -467.0), TELA).y < centro.y);
    }

    #[test]
    fn deslocar_faz_o_conteudo_andar_com_o_dedo() {
        let c = cam(0.0, 0.0, 0.5);
        let antes = c.para_tela(mm(100.0, 100.0), TELA);
        let andou = c.deslocar(30.0, -20.0);
        let depois = andou.para_tela(mm(100.0, 100.0), TELA);
        assert!(perto(depois.x - antes.x, 30.0));
        assert!(perto(depois.y - antes.y, -20.0));
    }

    #[test]
    fn ampliar_em_o_ponto_sob_o_dedo_nao_anda() {
        let c = cam(500.0, 300.0, 0.2);
        let dedo = p(700.0, 120.0);
        let sob = c.para_mundo(dedo, TELA);
        let nova = c.ampliar_em(dedo, 2.5, TELA);
        assert!(perto(nova.px_por_mm, 0.5));
        let agora = nova.para_tela(sob, TELA);
        assert!(perto(agora.x, dedo.x) && perto(agora.y, dedo.y));
    }

    #[test]
    fn escala_fica_entre_os_limites() {
        let c = cam(0.0, 0.0, 0.2);
        assert!(perto(
            c.ampliar_em(p(0.0, 0.0), 1e9, TELA).px_por_mm,
            ESCALA_MAXIMA
        ));
        assert!(perto(
            c.ampliar_em(p(0.0, 0.0), 1e-9, TELA).px_por_mm,
            ESCALA_MINIMA
        ));
        assert!(perto(
            cam(0.0, 0.0, f64::NAN).para_mundo(p(0.0, 0.0), TELA).x,
            -500.0 / ESCALA_MINIMA
        ));
    }

    #[test]
    fn enquadrar_com_folga_e_sem_paredes() {
        // Parede de 4000 mm: a folha de 1000 px enquadra com 10% de folga (4400 mm em 1000 px).
        let caixa = (mm(0.0, 0.0), mm(4000.0, 3000.0));
        let c = Camera::enquadrar(Some(caixa), TELA);
        assert!(perto(c.px_por_mm, (1000.0 / 4400.0f64).min(500.0 / 3300.0)));
        assert!(perto(c.centro.x, 2000.0) && perto(c.centro.y, 1500.0));
        // Sem paredes: 8 x 6 m em volta da origem.
        let padrao = Camera::enquadrar(None, TELA);
        assert!(perto(padrao.centro.x, 0.0) && perto(padrao.centro.y, 0.0));
        assert!(perto(
            padrao.px_por_mm,
            (1000.0 / 8800.0f64).min(500.0 / 6600.0)
        ));
    }

    #[test]
    fn tolerancias_pelo_zoom_com_os_limites() {
        // 4 px a 0,5 px/mm = 8 mm; a 0,1 px/mm daria 40 mm; a 0,01 px/mm daria 400, limitado a 100.
        assert!(perto(tolerancia_mm(0.5), 8.0));
        assert!(perto(tolerancia_mm(0.1), 40.0));
        assert!(perto(tolerancia_mm(0.01), 100.0));
        assert!(perto(tolerancia_mm(2.0), 5.0));
        // 18 px a 0,5 px/mm = 36 mm; a 2 px/mm daria 9 mm, limitado a 15.
        assert!(perto(encaixe_mm(0.5), 36.0));
        assert!(perto(encaixe_mm(2.0), 15.0));
        assert!(perto(encaixe_mm(0.005), 300.0));
    }

    #[test]
    fn passo_da_grade_e_linhas_fortes() {
        // 1 px/mm: o passo de 10 mm dá 10 px (menos de 16); o de 50 mm dá 50 px.
        assert!(perto(passo_da_grade(1.0).0, 50.0));
        // 2 px/mm: 10 mm dá 20 px, que já serve.
        assert!(perto(passo_da_grade(2.0).0, 10.0));
        // Afastado demais: o último passo.
        assert!(perto(passo_da_grade(0.001).0, 5000.0));

        let c = cam(0.0, 0.0, 2.0);
        let g = grade(c, TELA);
        assert!(perto(g.passo_mm, 10.0));
        // Forte a cada 5 passos (50 mm): o zero é forte, o 10 mm não.
        let zero = g
            .verticais
            .iter()
            .find(|l| perto(l.posicao, 500.0))
            .expect("linha do zero");
        assert!(zero.forte);
        let um = g
            .verticais
            .iter()
            .find(|l| perto(l.posicao, 520.0))
            .expect("linha de 10 mm");
        assert!(!um.forte);
        assert!(g.verticais.len() <= LINHAS_MAXIMAS && !g.horizontais.is_empty());
    }

    #[test]
    fn grade_a_meio_zoom_tem_passo_de_50_e_forte_a_cada_10() {
        // 0,2 px/mm: 10 mm dá 2 px, 50 mm dá 10 px, 100 mm dá 20 px.
        let (passo, indice) = passo_da_grade(0.2);
        assert!(perto(passo, 100.0) && indice == 2);
        let g = grade(cam(0.0, 0.0, 0.2), TELA);
        // Passo 100 mm: forte a cada 5 passos (500 mm). Com o centro em 0, o mundo x=500 cai em
        // 500 + 500 * 0,2 = 600 px; o x=100 cai em 520 px e não é forte.
        let quinhentos = g
            .verticais
            .iter()
            .find(|l| perto(l.posicao, 600.0))
            .expect("linha de 500 mm");
        assert!(quinhentos.forte);
        let cem = g
            .verticais
            .iter()
            .find(|l| perto(l.posicao, 520.0))
            .expect("linha de 100 mm");
        assert!(!cem.forte);
    }

    #[test]
    fn traco_de_caneta_desenha_e_vira_parede() {
        let mut e = Entrada::nova(false);
        let c = cam(0.0, 0.0, 0.5);
        let acoes = e.pressionar(1, Tipo::Caneta, p(10.0, 10.0), quadro(c, 0.0));
        assert_eq!(acoes, vec![Acao::Comecar(p(10.0, 10.0))]);
        let acoes = e.mover(1, p(200.0, 12.0), quadro(c, 16.0));
        assert_eq!(acoes, vec![Acao::Tinta(vec![p(200.0, 12.0)])]);
        assert_eq!(e.soltar(1, quadro(c, 500.0)), vec![Acao::Terminar]);
        assert!(!e.desenhando());
    }

    #[test]
    fn so_move_a_caneta_arrasta_e_nao_risca() {
        let mut e = Entrada::nova(false);
        e.definir_so_move(true);
        let c = cam(0.0, 0.0, 0.5);
        assert!(
            e.pressionar(1, Tipo::Caneta, p(10.0, 10.0), quadro(c, 0.0))
                .is_empty()
        );
        assert!(!e.desenhando());
        let acoes = e.mover(1, p(110.0, 10.0), quadro(c, 16.0));
        assert_eq!(acoes, vec![Acao::Camera(c.deslocar(100.0, 0.0))]);
        assert!(!e.desenhando());
        assert!(e.soltar(1, quadro(c, 500.0)).is_empty());
        assert!(!e.desenhando());
    }

    #[test]
    fn so_move_o_mouse_arrasta_e_nao_risca() {
        let mut e = Entrada::nova(false);
        e.definir_so_move(true);
        let c = cam(0.0, 0.0, 0.5);
        assert!(
            e.pressionar(1, Tipo::Mouse, p(10.0, 10.0), quadro(c, 0.0))
                .is_empty()
        );
        assert!(!e.desenhando());
        let acoes = e.mover(1, p(110.0, 10.0), quadro(c, 16.0));
        assert_eq!(acoes, vec![Acao::Camera(c.deslocar(100.0, 0.0))]);
        assert!(!e.desenhando());
        assert!(e.soltar(1, quadro(c, 500.0)).is_empty());
        assert!(!e.desenhando());
    }

    #[test]
    fn so_move_o_dedo_arrasta_mesmo_com_o_dedo_ligado() {
        let mut e = Entrada::nova(true);
        e.definir_so_move(true);
        let c = cam(0.0, 0.0, 0.5);
        assert!(
            e.pressionar(1, Tipo::Dedo, p(100.0, 100.0), quadro(c, 0.0))
                .is_empty()
        );
        assert!(!e.desenhando());
        let acoes = e.mover(1, p(200.0, 100.0), quadro(c, 16.0));
        assert_eq!(acoes, vec![Acao::Camera(c.deslocar(100.0, 0.0))]);
        assert!(!e.desenhando());
        assert!(e.soltar(1, quadro(c, 500.0)).is_empty());

        // Dois dedos pinçam: afastar os dois dobra a escala, como sem Selecionar.
        let mut e = Entrada::nova(true);
        e.definir_so_move(true);
        e.pressionar(1, Tipo::Dedo, p(100.0, 100.0), quadro(c, 0.0));
        e.pressionar(2, Tipo::Dedo, p(300.0, 100.0), quadro(c, 20.0));
        assert!(!e.desenhando());
        let acoes = e.mover(2, p(500.0, 100.0), quadro(c, 40.0));
        let Acao::Camera(zoom) = acoes[0] else {
            panic!("{acoes:?}")
        };
        assert!(perto(zoom.px_por_mm, 1.0));
    }

    #[test]
    fn so_move_o_toque_e_toque_nos_tres() {
        for tipo in [Tipo::Caneta, Tipo::Mouse, Tipo::Dedo] {
            let mut e = Entrada::nova(true);
            e.definir_so_move(true);
            let c = cam(0.0, 0.0, 0.5);
            e.pressionar(1, tipo, p(10.0, 10.0), quadro(c, 0.0));
            // O tremor de 3 px não arrasta a vista.
            assert!(
                e.mover(1, p(13.0, 10.0), quadro(c, 16.0)).is_empty(),
                "{tipo:?}"
            );
            assert_eq!(
                e.soltar(1, quadro(c, 120.0)),
                vec![Acao::Toque(p(10.0, 10.0))],
                "{tipo:?}"
            );
            // Segurar 0,9 s sem mover também é toque; 1 s é a mão apoiada.
            e.pressionar(2, tipo, p(10.0, 10.0), quadro(c, 1000.0));
            assert_eq!(
                e.soltar(2, quadro(c, 1900.0)),
                vec![Acao::Toque(p(10.0, 10.0))],
                "{tipo:?}"
            );
            e.pressionar(3, tipo, p(10.0, 10.0), quadro(c, 3000.0));
            assert!(e.soltar(3, quadro(c, 4000.0)).is_empty(), "{tipo:?}");
        }
    }

    #[test]
    fn so_move_a_caneta_desfaz_a_palma_recente() {
        let mut e = Entrada::nova(false);
        e.definir_so_move(true);
        let c = cam(0.0, 0.0, 0.5);
        e.pressionar(1, Tipo::Dedo, p(100.0, 100.0), quadro(c, 0.0));
        let acoes = e.mover(1, p(130.0, 100.0), quadro(c, 60.0));
        let Acao::Camera(movida) = acoes[0] else {
            panic!("{acoes:?}")
        };
        assert!(movida != c);
        // A caneta chega 100 ms depois do dedo: a palma devolve a câmera ao que era antes do dedo.
        let acoes = e.pressionar(2, Tipo::Caneta, p(10.0, 10.0), quadro(movida, 100.0));
        assert_eq!(acoes[0], Acao::Camera(c));
        assert!(!e.desenhando());
        // A caneta arrasta a partir dessa câmera, não da movida.
        let acoes = e.mover(2, p(110.0, 10.0), quadro(movida, 116.0));
        assert_eq!(acoes, vec![Acao::Camera(c.deslocar(100.0, 0.0))]);
        // O dedo (a palma) já não move a câmera.
        assert!(
            e.mover(1, p(200.0, 100.0), quadro(movida, 120.0))
                .is_empty()
        );
    }

    #[test]
    fn so_move_o_mouse_nao_toma_o_gesto_do_dedo() {
        let mut e = Entrada::nova(false);
        e.definir_so_move(true);
        let c = cam(0.0, 0.0, 0.5);
        e.pressionar(1, Tipo::Dedo, p(100.0, 100.0), quadro(c, 0.0));
        assert!(
            e.pressionar(2, Tipo::Mouse, p(300.0, 300.0), quadro(c, 10.0))
                .is_empty()
        );
        assert!(e.soltar(2, quadro(c, 20.0)).is_empty());
        let acoes = e.mover(1, p(130.0, 100.0), quadro(c, 30.0));
        assert_eq!(acoes, vec![Acao::Camera(c.deslocar(30.0, 0.0))]);
    }

    #[test]
    fn so_move_contato_perdido_nao_prende_o_mouse() {
        // O pointerup do mouse se perdeu: o próximo arraste com o mesmo id move a câmera.
        let mut e = Entrada::nova(false);
        e.definir_so_move(true);
        let c = cam(0.0, 0.0, 0.5);
        e.pressionar(1, Tipo::Mouse, p(10.0, 10.0), quadro(c, 0.0));
        e.pressionar(1, Tipo::Mouse, p(10.0, 10.0), quadro(c, 500.0));
        assert_eq!(
            e.mover(1, p(110.0, 10.0), quadro(c, 516.0)),
            vec![Acao::Camera(c.deslocar(100.0, 0.0))]
        );
        e.soltar(1, quadro(c, 600.0));
        assert!(!e.em_gesto());
    }

    #[test]
    fn so_move_desligado_volta_a_riscar() {
        let mut e = Entrada::nova(false);
        let c = cam(0.0, 0.0, 0.5);
        e.definir_so_move(true);
        e.pressionar(1, Tipo::Caneta, p(10.0, 10.0), quadro(c, 0.0));
        e.soltar(1, quadro(c, 500.0));
        e.definir_so_move(false);
        assert_eq!(
            e.pressionar(1, Tipo::Caneta, p(10.0, 10.0), quadro(c, 1000.0)),
            vec![Acao::Comecar(p(10.0, 10.0))]
        );
        assert!(e.desenhando());
    }

    #[test]
    fn caneta_toque_curto_nao_e_traco() {
        let mut e = Entrada::nova(false);
        let c = cam(0.0, 0.0, 0.5);
        e.pressionar(1, Tipo::Caneta, p(10.0, 10.0), quadro(c, 0.0));
        e.mover(1, p(13.0, 11.0), quadro(c, 10.0));
        assert_eq!(
            e.soltar(1, quadro(c, 120.0)),
            vec![Acao::Desistir, Acao::Toque(p(10.0, 10.0))]
        );
        // Com mais de 300 ms, o mesmo contato curto já é um traço parado (Terminar).
        e.pressionar(2, Tipo::Caneta, p(10.0, 10.0), quadro(c, 1000.0));
        assert_eq!(e.soltar(2, quadro(c, 1400.0)), vec![Acao::Terminar]);
    }

    #[test]
    fn mouse_desenha_como_a_caneta() {
        let mut e = Entrada::nova(true);
        let c = cam(0.0, 0.0, 0.5);
        assert_eq!(
            e.pressionar(7, Tipo::Mouse, p(0.0, 0.0), quadro(c, 0.0)),
            vec![Acao::Comecar(p(0.0, 0.0))]
        );
        assert_eq!(e.cancelar(7, quadro(c, 5.0)), vec![Acao::Desistir]);
    }

    #[test]
    fn dedo_navega_um_arrasta_dois_pinçam_sem_desenhar() {
        let mut e = Entrada::nova(false);
        let c = cam(0.0, 0.0, 0.5);
        assert!(
            e.pressionar(1, Tipo::Dedo, p(100.0, 100.0), quadro(c, 0.0))
                .is_empty()
        );
        assert!(!e.desenhando());
        let acoes = e.mover(1, p(130.0, 90.0), quadro(c, 16.0));
        let Acao::Camera(nova) = acoes[0] else {
            panic!("{acoes:?}")
        };
        // Dedo sobe 10 px na tela: a câmera desce 20 mm (Y do mundo é para cima).
        assert!(perto(nova.centro.x, -60.0) && perto(nova.centro.y, -20.0));
        // Segundo dedo: pinça. Afastar os dois dobra a escala.
        // O primeiro dedo está em (130, 90): o segundo começa 200 px à direita dele.
        e.pressionar(2, Tipo::Dedo, p(330.0, 90.0), quadro(nova, 40.0));
        let acoes = e.mover(2, p(530.0, 90.0), quadro(nova, 60.0));
        let Acao::Camera(zoom) = acoes[0] else {
            panic!("{acoes:?}")
        };
        // Distância 200 -> 400 px: a escala dobra (de 0,5 para 1).
        assert!(perto(zoom.px_por_mm, 1.0));
    }

    #[test]
    fn com_desenhar_com_o_dedo_um_dedo_desenha() {
        let mut e = Entrada::nova(true);
        let c = cam(0.0, 0.0, 0.5);
        assert_eq!(
            e.pressionar(1, Tipo::Dedo, p(0.0, 0.0), quadro(c, 0.0)),
            vec![Acao::Comecar(p(0.0, 0.0))]
        );
        assert!(matches!(
            e.mover(1, p(50.0, 0.0), quadro(c, 16.0))[0],
            Acao::Tinta(_)
        ));
        assert_eq!(e.soltar(1, quadro(c, 300.0)), vec![Acao::Terminar]);
    }

    #[test]
    fn segundo_dedo_cedo_desiste_do_traco_e_vira_pinca() {
        let mut e = Entrada::nova(true);
        let c = cam(0.0, 0.0, 0.5);
        e.pressionar(1, Tipo::Dedo, p(0.0, 0.0), quadro(c, 0.0));
        // Traço longo (60 px) mas o segundo dedo chega em 100 ms: ainda vale.
        e.mover(1, p(60.0, 0.0), quadro(c, 50.0));
        let acoes = e.pressionar(2, Tipo::Dedo, p(200.0, 0.0), quadro(c, 100.0));
        assert_eq!(acoes, vec![Acao::Desistir]);
        assert!(!e.desenhando());
        let acoes = e.mover(2, p(400.0, 0.0), quadro(c, 120.0));
        assert!(matches!(acoes[0], Acao::Camera(_)));
        // O traço cancelado não é toque nem parede: soltar o primeiro não cria nada.
        assert!(e.soltar(1, quadro(c, 300.0)).is_empty());
    }

    #[test]
    fn segundo_dedo_tarde_e_traco_longo_e_ignorado() {
        let mut e = Entrada::nova(true);
        let c = cam(0.0, 0.0, 0.5);
        e.pressionar(1, Tipo::Dedo, p(0.0, 0.0), quadro(c, 0.0));
        e.mover(1, p(60.0, 0.0), quadro(c, 400.0));
        // 400 ms depois e com 60 px de traço: o segundo dedo é ignorado, o traço segue.
        assert!(
            e.pressionar(2, Tipo::Dedo, p(200.0, 0.0), quadro(c, 400.0))
                .is_empty()
        );
        assert!(e.mover(2, p(400.0, 0.0), quadro(c, 420.0)).is_empty());
        assert!(matches!(
            e.mover(1, p(90.0, 0.0), quadro(c, 430.0))[0],
            Acao::Tinta(_)
        ));
        assert!(e.soltar(2, quadro(c, 440.0)).is_empty());
        assert_eq!(e.soltar(1, quadro(c, 450.0)), vec![Acao::Terminar]);
    }

    #[test]
    fn segundo_dedo_com_traco_curto_vira_pinca_mesmo_tarde() {
        let mut e = Entrada::nova(true);
        let c = cam(0.0, 0.0, 0.5);
        e.pressionar(1, Tipo::Dedo, p(0.0, 0.0), quadro(c, 0.0));
        e.mover(1, p(5.0, 0.0), quadro(c, 500.0));
        assert_eq!(
            e.pressionar(2, Tipo::Dedo, p(100.0, 0.0), quadro(c, 500.0)),
            vec![Acao::Desistir]
        );
    }

    #[test]
    fn com_a_caneta_na_folha_todo_dedo_e_palma() {
        let mut e = Entrada::nova(false);
        let c = cam(0.0, 0.0, 0.5);
        // Dedo que já navegava há mais de 100 ms: segue na câmera até a caneta chegar, depois é ignorado.
        e.pressionar(1, Tipo::Dedo, p(0.0, 0.0), quadro(c, 0.0));
        e.mover(1, p(20.0, 0.0), quadro(c, 50.0));
        // Caneta chega 500 ms depois do dedo: nada de volta, e o dedo some.
        let acoes = e.pressionar(9, Tipo::Caneta, p(300.0, 300.0), quadro(c, 500.0));
        assert_eq!(acoes, vec![Acao::Comecar(p(300.0, 300.0))]);
        assert!(e.mover(1, p(90.0, 0.0), quadro(c, 520.0)).is_empty());
        // Dedo novo com a caneta na folha: ignorado.
        assert!(
            e.pressionar(2, Tipo::Dedo, p(10.0, 10.0), quadro(c, 530.0))
                .is_empty()
        );
        assert!(e.mover(2, p(50.0, 10.0), quadro(c, 540.0)).is_empty());
        assert!(e.soltar(2, quadro(c, 550.0)).is_empty());
        assert_eq!(e.soltar(9, quadro(c, 900.0)), vec![Acao::Terminar]);
        // Com a caneta fora, o dedo volta a navegar.
        e.pressionar(3, Tipo::Dedo, p(0.0, 0.0), quadro(c, 1000.0));
        assert!(matches!(
            e.mover(3, p(10.0, 0.0), quadro(c, 1010.0))[0],
            Acao::Camera(_)
        ));
    }

    #[test]
    fn dedo_recente_volta_a_camera_quando_a_caneta_chega() {
        let mut e = Entrada::nova(false);
        let c = cam(0.0, 0.0, 0.5);
        e.pressionar(1, Tipo::Dedo, p(0.0, 0.0), quadro(c, 0.0));
        // O dedo mexeu a câmera (movimento de 30 px), mas há só 60 ms desde que encostou.
        let movida = match e.mover(1, p(30.0, 0.0), quadro(c, 60.0)).as_slice() {
            [Acao::Camera(nova)] => *nova,
            outra => panic!("{outra:?}"),
        };
        assert!(movida.centro.x < c.centro.x);
        // A caneta chega 100 ms depois do toque: a câmera volta ao que era antes do dedo.
        let acoes = e.pressionar(9, Tipo::Caneta, p(300.0, 300.0), quadro(movida, 100.0));
        assert_eq!(acoes[0], Acao::Camera(c));
    }

    #[test]
    fn em_gesto_so_com_traco_ou_navegacao() {
        let mut e = Entrada::nova(false);
        let c = cam(0.0, 0.0, 0.5);
        assert!(!e.em_gesto());
        // Um dedo que navega é gesto, e para de ser quando ele sai.
        e.pressionar(1, Tipo::Dedo, p(0.0, 0.0), quadro(c, 0.0));
        assert!(e.em_gesto());
        e.soltar(1, quadro(c, 50.0));
        assert!(!e.em_gesto());
        // O traço da caneta é gesto até ela sair.
        e.pressionar(2, Tipo::Caneta, p(10.0, 10.0), quadro(c, 100.0));
        assert!(e.em_gesto());
        e.soltar(2, quadro(c, 200.0));
        assert!(!e.em_gesto());
        // Palma apoiada (dedo 3) e caneta que chega e sai: a palma já não navega, então não é gesto.
        e.pressionar(3, Tipo::Dedo, p(0.0, 0.0), quadro(c, 300.0));
        assert!(e.em_gesto());
        e.pressionar(4, Tipo::Caneta, p(50.0, 50.0), quadro(c, 900.0));
        e.soltar(4, quadro(c, 950.0));
        assert!(!e.em_gesto());
        // Pointercancel de um dedo que navegava também encerra o gesto.
        let mut f = Entrada::nova(false);
        f.pressionar(5, Tipo::Dedo, p(0.0, 0.0), quadro(c, 0.0));
        f.cancelar(5, quadro(c, 10.0));
        assert!(!f.em_gesto());
    }

    #[test]
    fn pointercancel_desiste_do_traco() {
        let mut e = Entrada::nova(false);
        let c = cam(0.0, 0.0, 0.5);
        e.pressionar(4, Tipo::Caneta, p(0.0, 0.0), quadro(c, 0.0));
        e.mover(4, p(100.0, 0.0), quadro(c, 20.0));
        assert_eq!(e.cancelar(4, quadro(c, 30.0)), vec![Acao::Desistir]);
        assert!(!e.desenhando());
        assert!(e.soltar(4, quadro(c, 40.0)).is_empty());
    }

    #[test]
    fn toque_de_dedo_sem_gesto_e_toque() {
        let mut e = Entrada::nova(false);
        let c = cam(0.0, 0.0, 0.5);
        e.pressionar(1, Tipo::Dedo, p(0.0, 0.0), quadro(c, 0.0));
        assert_eq!(
            e.soltar(1, quadro(c, 100.0)),
            vec![Acao::Toque(p(0.0, 0.0))]
        );
        // Mais de 300 ms parado não é toque.
        e.pressionar(2, Tipo::Dedo, p(0.0, 0.0), quadro(c, 1000.0));
        assert!(e.soltar(2, quadro(c, 1400.0)).is_empty());
    }

    #[test]
    fn niveis_em_ordem_com_sem_nivel_e_inicial() {
        // Projeto sem nível nenhum: nada a listar e nenhum nível inicial (o primeiro traço cria o Térreo).
        let vazio = Projeto::novo("Vazio");
        assert!(opcoes_de_nivel(&vazio).is_empty());
        assert_eq!(nivel_inicial(&vazio), None);
        // Projeto novo do croqui: um nível (Térreo), sem paredes, então o inicial é o primeiro da lista.
        let (projeto, _ambiente, nivel) = croqui::criar::projeto_novo("Teste");
        let opcoes = opcoes_de_nivel(&projeto);
        assert_eq!(opcoes.len(), 1);
        assert_eq!(opcoes[0].nivel, Some(nivel));
        assert_eq!(nivel_inicial(&projeto), Some(nivel));
    }

    #[test]
    fn viewbox_do_svg_e_lido_e_recusado_quando_nao_existe() {
        assert_eq!(
            caixa_do_viewbox("<svg viewBox=\"-1.5 2 30 40.25\" width=\"10\">"),
            Some((-1.5, 2.0, 30.0, 40.25))
        );
        assert_eq!(caixa_do_viewbox("<svg width=\"10\">"), None);
        assert_eq!(caixa_do_viewbox("<svg viewBox=\"0 0 0 5\">"), None);
    }

    #[test]
    fn cores_da_folha_por_regra() {
        let entrada = "<line stroke=\"#000000\" stroke-width=\"25.00\"/><line stroke=\"#000000\" stroke-width=\"6.50\"/><line stroke=\"#414141\" stroke-width=\"6.50\"/><line stroke=\"#00ffff\" stroke-width=\"12.50\"/><line stroke=\"#ffff00\" stroke-width=\"25.00\"/><line stroke=\"none\"/>";
        let esperado = "<line stroke=\"#10292e\" stroke-width=\"20.00\"/><line stroke=\"#10292e\" stroke-width=\"6.50\"/><line stroke=\"#3f5357\" stroke-width=\"6.50\"/><line stroke=\"#10292e\" stroke-width=\"12.50\"/><line stroke=\"#10292e\" stroke-width=\"12.50\"/><line stroke=\"none\"/>";
        assert_eq!(cores_da_folha(entrada), esperado);
        assert_eq!(
            cores_da_folha(
                "<text fill=\"#00ffff\"/><polygon fill=\"#0000ff\"/><text fill=\"#414141\"/>"
            ),
            "<text fill=\"#10292e\"/><polygon fill=\"#10292e\"/><text fill=\"#414141\"/>"
        );
    }

    #[test]
    fn cores_da_folha_tira_as_cores_vivas_do_exemplo() {
        let bytes = include_bytes!("../../arquivo/tests/dados/exemplo-v22.axarq");
        let relogio = crate::relogio::RelogioFixo { ms: 1_000.0 };
        let aberto =
            crate::abrir::abrir_bytes(bytes, std::sync::Arc::new(relogio)).expect("o exemplo abre");
        let nivel = nivel_inicial(&aberto.projeto);
        let cru = svg_da_planta_sem_fundo(&aberto.projeto, nivel).expect("o exemplo tem paredes");
        let trocado = cores_da_folha(&cru);
        assert!(!trocado.contains("#00ffff") && !trocado.contains("#0000ff"));
        assert!(!trocado.contains("stroke=\"#000000\""));
        assert!(trocado.contains("stroke=\"#10292e\" stroke-width=\"20.00\""));
        assert!(trocado.contains("stroke=\"#3f5357\""));
        assert_eq!(contar_formas(&trocado), contar_formas(&cru));
    }

    #[test]
    fn pontas_da_parede_sao_os_meios_dos_lados_curtos() {
        let q = |x: f64, y: f64| PontoPlanta::novo(x, y);
        let perto =
            |a: PontoPlanta, b: PontoPlanta| (a.x - b.x).abs() < 1e-6 && (a.y - b.y).abs() < 1e-6;
        // Horizontal: de (0, 0) a (4000, 0), com 100 de espessura.
        let h = retangulo_do_trecho(q(0.0, 0.0), q(4000.0, 0.0), 0.0, 4000.0, -50.0, 50.0);
        let (a, b) = pontas_da_parede(&h).expect("quatro pontos");
        assert!(perto(a, q(4000.0, 0.0)) && perto(b, q(0.0, 0.0)));
        // Vertical: de (0, 0) a (0, 4000).
        let v = retangulo_do_trecho(q(0.0, 0.0), q(0.0, 4000.0), 0.0, 4000.0, -50.0, 50.0);
        let (a, b) = pontas_da_parede(&v).expect("quatro pontos");
        assert!(perto(a, q(0.0, 4000.0)) && perto(b, q(0.0, 0.0)));
        // Inclinada: de (0, 0) a (3000, 4000), comprimento 5000.
        let i = retangulo_do_trecho(q(0.0, 0.0), q(3000.0, 4000.0), 0.0, 5000.0, -100.0, 100.0);
        let (a, b) = pontas_da_parede(&i).expect("quatro pontos");
        assert!(perto(a, q(3000.0, 4000.0)) && perto(b, q(0.0, 0.0)));
        // Empate (quadrado de 10 mm): o primeiro par, lados 0-1 e 2-3.
        let quadrado = [q(0.0, 0.0), q(10.0, 0.0), q(10.0, 10.0), q(0.0, 10.0)];
        let (a, b) = pontas_da_parede(&quadrado).expect("quatro pontos");
        assert!(perto(a, q(5.0, 0.0)) && perto(b, q(5.0, 10.0)));
        // Três pontos e um NaN: sem marca.
        assert!(pontas_da_parede(&[q(0.0, 0.0), q(1.0, 0.0), q(1.0, 1.0)]).is_none());
        assert!(
            pontas_da_parede(&[q(f64::NAN, 0.0), q(1.0, 0.0), q(1.0, 1.0), q(0.0, 1.0)]).is_none()
        );
    }

    #[test]
    fn rotulo_com_nome_e_area_tem_caixa_que_cobre_os_dois_textos() {
        let centro = p(100.0, 200.0);
        let caixa = caixa_do_rotulo(centro, "Sala", "12,00 m²", RotuloDoComodo::NomeEArea)
            .expect("há rótulo");
        let topo_do_nome = centro.y + DESLOCAMENTO_DO_NOME_PX - ALTURA_DO_NOME_PX / 2.0;
        let fundo_da_area = centro.y + DESLOCAMENTO_DA_AREA_PX + ALTURA_DA_AREA_PX / 2.0;
        assert!(caixa.y0 <= topo_do_nome && caixa.y1 >= fundo_da_area);
        assert_eq!(caixa.y0, topo_do_nome);
        assert_eq!(caixa.y1 - caixa.y0, 41.0);
        // Com 40 px de altura o nome e a área não cabem juntos (faltam os 5 px do vão): só o nome.
        let baixa = Caixa {
            x0: 0.0,
            y0: 0.0,
            x1: 500.0,
            y1: 40.0,
        };
        assert_eq!(
            rotulo_do_comodo(baixa, "Sala", "12,00 m²"),
            RotuloDoComodo::SoNome
        );
        let alta = Caixa {
            x0: 0.0,
            y0: 0.0,
            x1: 500.0,
            y1: 41.0,
        };
        assert_eq!(
            rotulo_do_comodo(alta, "Sala", "12,00 m²"),
            RotuloDoComodo::NomeEArea
        );
    }

    #[test]
    fn enquadrar_abaixo_deixa_o_topo_livre_do_contador() {
        let caixa = Some((
            PontoPlanta::novo(-2000.0, -2500.0),
            PontoPlanta::novo(2000.0, 2500.0),
        ));
        let tela = Tela {
            largura: 402.0,
            altura: 560.0,
        };
        let c = Camera::enquadrar_abaixo(caixa, tela, 46.0);
        let topo = c.para_tela(PontoPlanta::novo(0.0, 2500.0), tela).y;
        let fundo = c.para_tela(PontoPlanta::novo(0.0, -2500.0), tela).y;
        let esquerda = c.para_tela(PontoPlanta::novo(-2000.0, 0.0), tela).x;
        let direita = c.para_tela(PontoPlanta::novo(2000.0, 0.0), tela).x;
        assert!(topo >= 46.0, "o topo fica a {topo} px");
        assert!(fundo <= 560.0 && esquerda >= 0.0 && direita <= 402.0);
        // Sem alto, é o enquadrar de sempre; alto negativo também.
        for alto in [0.0, -5.0, f64::NAN] {
            let igual = Camera::enquadrar_abaixo(caixa, tela, alto);
            let ref_ = Camera::enquadrar(caixa, tela);
            assert_eq!(igual.px_por_mm, ref_.px_por_mm);
            assert_eq!(igual.centro.y, ref_.centro.y);
        }
    }

    #[test]
    fn contador_so_tira_alto_no_celular_estreito() {
        assert_eq!(
            alto_do_contador(
                true,
                Tela {
                    largura: 402.0,
                    altura: 560.0
                }
            ),
            46.0
        );
        assert_eq!(
            alto_do_contador(
                true,
                Tela {
                    largura: 800.0,
                    altura: 560.0
                }
            ),
            0.0
        );
        assert_eq!(
            alto_do_contador(
                false,
                Tela {
                    largura: 402.0,
                    altura: 560.0
                }
            ),
            0.0
        );
    }

    #[test]
    fn planta_do_exemplo_tem_formas_e_sem_fundo_branco() {
        let bytes = include_bytes!("../../arquivo/tests/dados/exemplo-v22.axarq");
        let relogio = crate::relogio::RelogioFixo { ms: 1_000.0 };
        let aberto =
            crate::abrir::abrir_bytes(bytes, std::sync::Arc::new(relogio)).expect("o exemplo abre");
        let nivel = nivel_inicial(&aberto.projeto);
        let planta = planta_do_nivel(&aberto.projeto, nivel).expect("o exemplo tem paredes");
        assert!(planta.url.starts_with("data:image/svg+xml"));
        assert!(planta.formas > 0);
        assert!(planta.largura > 0.0 && planta.altura > 0.0);
        // Nenhum `<rect` sobrou no SVG (o fundo branco sai, a grade aparece por baixo).
        assert!(!planta.url.contains("%3Crect"));
    }

    #[test]
    fn lostpointercapture_depois_de_soltar_nao_tem_efeito() {
        // A folha manda `cancelar` quando o navegador tira a captura. Depois do `soltar`, o contato já saiu.
        let mut e = Entrada::nova(false);
        let c = cam(0.0, 0.0, 0.5);
        e.pressionar(1, Tipo::Caneta, p(0.0, 0.0), quadro(c, 0.0));
        e.mover(1, p(200.0, 0.0), quadro(c, 16.0));
        assert_eq!(e.soltar(1, quadro(c, 500.0)), vec![Acao::Terminar]);
        assert!(e.cancelar(1, quadro(c, 501.0)).is_empty());
    }

    #[test]
    fn pointerdown_com_id_ignorado_vira_contato_novo() {
        // A palma ignorou o dedo 2, e o pointerup dele se perdeu. O navegador reusa o id: o contato é novo.
        let mut e = Entrada::nova(false);
        let c = cam(0.0, 0.0, 0.5);
        e.pressionar(9, Tipo::Caneta, p(300.0, 300.0), quadro(c, 0.0));
        e.mover(9, p(500.0, 300.0), quadro(c, 5.0));
        assert!(
            e.pressionar(2, Tipo::Dedo, p(0.0, 0.0), quadro(c, 10.0))
                .is_empty()
        );
        assert_eq!(e.soltar(9, quadro(c, 20.0)), vec![Acao::Terminar]);
        assert!(
            e.pressionar(2, Tipo::Dedo, p(0.0, 0.0), quadro(c, 1000.0))
                .is_empty()
        );
        assert!(matches!(
            e.mover(2, p(30.0, 0.0), quadro(c, 1016.0)).as_slice(),
            [Acao::Camera(_)]
        ));
    }

    #[test]
    fn caneta_nova_cancela_a_antiga_sem_deixar_contato_preso() {
        // A caneta 1 perdeu o pointerup. Com a caneta 2 na folha, a 1 é cancelada: nem toque nem parede dela.
        let mut e = Entrada::nova(false);
        let c = cam(0.0, 0.0, 0.5);
        e.pressionar(1, Tipo::Caneta, p(0.0, 0.0), quadro(c, 300.0));
        assert_eq!(
            e.pressionar(2, Tipo::Caneta, p(200.0, 200.0), quadro(c, 320.0)),
            vec![Acao::Desistir, Acao::Comecar(p(200.0, 200.0))]
        );
        assert!(e.soltar(1, quadro(c, 330.0)).is_empty());
        assert_eq!(
            e.mover(2, p(300.0, 200.0), quadro(c, 340.0)),
            vec![Acao::Tinta(vec![p(300.0, 200.0)])]
        );
        assert_eq!(e.soltar(2, quadro(c, 600.0)), vec![Acao::Terminar]);
    }

    #[test]
    fn palma_volta_a_camera_do_contato_mais_antigo_da_janela() {
        // A (dedo) em 0 ms arrasta a câmera; B em 60 ms; a caneta em 90 ms. A palma devolve a câmera de
        // quando A encostou (a mais antiga ainda dentro da janela de 100 ms), não a de B.
        let mut e = Entrada::nova(false);
        let c = cam(0.0, 0.0, 0.5);
        e.pressionar(1, Tipo::Dedo, p(0.0, 0.0), quadro(c, 0.0));
        let andada = match e.mover(1, p(30.0, 0.0), quadro(c, 16.0)).as_slice() {
            [Acao::Camera(nova)] => *nova,
            outra => panic!("{outra:?}"),
        };
        e.pressionar(2, Tipo::Dedo, p(300.0, 0.0), quadro(andada, 60.0));
        let acoes = e.pressionar(9, Tipo::Caneta, p(500.0, 500.0), quadro(andada, 90.0));
        assert_eq!(acoes[0], Acao::Camera(c));
    }

    #[test]
    fn parede_sem_nivel_conta_como_do_nivel_mais_baixo() {
        // A obra do desktop não tem nível: a lista tem só "Sem nível", e é o inicial.
        let bytes = include_bytes!("../testes/dados/obra-com-moveis.axarq");
        let relogio = crate::relogio::RelogioFixo { ms: 1_000.0 };
        let mut projeto = crate::abrir::abrir_bytes(bytes, std::sync::Arc::new(relogio))
            .expect("a obra abre")
            .projeto;
        let sem_nivel = opcoes_de_nivel(&projeto);
        assert_eq!(sem_nivel.len(), 1);
        assert_eq!(sem_nivel[0].nivel, None);
        // Com um nível Térreo, as paredes sem nível são dele (S3): a lista não tem "Sem nível".
        let terreo = Id::novo();
        let criado = projeto.transacao("Térreo", |tx| {
            tx.inserir_com_id(
                terreo,
                Nivel {
                    nome: "Térreo".into(),
                    elevacao: 0.0,
                    pe_direito: 2700.0,
                    ordem: 0,
                    etiquetas: Vec::new(),
                },
            )?;
            Ok(())
        });
        assert!(criado.is_ok());
        let opcoes: Vec<Option<Id<Nivel>>> =
            opcoes_de_nivel(&projeto).iter().map(|o| o.nivel).collect();
        assert_eq!(opcoes, vec![Some(terreo)]);
        assert_eq!(nivel_inicial(&projeto), Some(terreo));
        // A caixa do Térreo enquadra as paredes sem nível.
        assert!(caixa_do_nivel(&projeto, Some(terreo)).is_some());
    }

    /// A obra do desktop com um nível Térreo criado (o do primeiro traço). Devolve o projeto e o id do Térreo.
    fn obra_com_terreo() -> (Projeto, Id<Nivel>) {
        let bytes = include_bytes!("../testes/dados/obra-com-moveis.axarq");
        let relogio = crate::relogio::RelogioFixo { ms: 1_000.0 };
        let mut projeto = crate::abrir::abrir_bytes(bytes, std::sync::Arc::new(relogio))
            .expect("a obra abre")
            .projeto;
        let terreo = Id::novo();
        let criado = projeto.transacao("Térreo", |tx| {
            tx.inserir_com_id(
                terreo,
                Nivel {
                    nome: "Térreo".into(),
                    elevacao: 0.0,
                    pe_direito: 2700.0,
                    ordem: 0,
                    etiquetas: Vec::new(),
                },
            )?;
            Ok(())
        });
        assert!(criado.is_ok());
        (projeto, terreo)
    }

    #[test]
    fn passo_do_historico_mantem_o_nivel_que_ainda_existe() {
        let (projeto, terreo) = obra_com_terreo();
        assert_eq!(nivel_depois_do_passo(&projeto, Some(terreo)), Some(terreo));
    }

    #[test]
    fn passo_que_tira_o_nivel_da_folha_vai_ao_inicial() {
        // Desfazer o primeiro traço: o Térreo sumiu. A folha não pode ficar apontando para ele.
        let (projeto, terreo) = obra_com_terreo();
        let sumido = Id::novo();
        assert_ne!(sumido, terreo);
        assert_eq!(nivel_depois_do_passo(&projeto, Some(sumido)), Some(terreo));
    }

    #[test]
    fn refazer_de_sem_nivel_para_o_terreo_que_voltou() {
        // Refazer o primeiro traço: a folha estava em "nenhum nível" e o Térreo voltou.
        let (projeto, terreo) = obra_com_terreo();
        assert_eq!(nivel_depois_do_passo(&projeto, None), Some(terreo));
    }

    #[test]
    fn sem_nivel_nenhum_o_passo_deixa_sem_nivel() {
        let bytes = include_bytes!("../testes/dados/obra-com-moveis.axarq");
        let relogio = crate::relogio::RelogioFixo { ms: 1_000.0 };
        let projeto = crate::abrir::abrir_bytes(bytes, std::sync::Arc::new(relogio))
            .expect("a obra abre")
            .projeto;
        assert_eq!(nivel_depois_do_passo(&projeto, Some(Id::novo())), None);
        assert_eq!(nivel_depois_do_passo(&projeto, None), None);
    }

    #[test]
    fn dica_do_projeto_vazio_fala_do_dedo_quando_ele_desenha() {
        assert_eq!(
            texto_da_dica(false, Ferramenta::Parede),
            "Desenhe as paredes com a caneta. Elas saem retas."
        );
        assert_eq!(
            texto_da_dica(true, Ferramenta::Parede),
            "Desenhe as paredes com a caneta ou o dedo. Elas saem retas."
        );
        assert_eq!(
            texto_da_dica(false, Ferramenta::Selecionar),
            "Para desenhar, toque em Parede."
        );
        assert_eq!(
            texto_da_dica(true, Ferramenta::Selecionar),
            "Para desenhar, toque em Parede."
        );
    }
}

#[cfg(test)]
mod testes_de_medida {
    use super::*;

    /// Uma cota de aresta de cômodo, de (0, 0) a (1000, 0), com a trava e a edição pedidas.
    fn cota_de_teste(trava: Trava, editavel: bool) -> Cota {
        Cota {
            alvo: Alvo::Aresta {
                de: PontoPlanta::novo(0.0, 0.0),
                ate: PontoPlanta::novo(1000.0, 0.0),
            },
            de: PontoPlanta::novo(0.0, 0.0),
            ate: PontoPlanta::novo(1000.0, 0.0),
            valor: 1000.0,
            comodo: Some(modelo::Id::novo()),
            trava,
            editavel,
            normal: (0.0, 1.0),
        }
    }

    fn p(x: f64, y: f64) -> Ponto {
        Ponto { x, y }
    }

    /// Uma cota horizontal de `x0` a `x1` na altura `y`: a linha é o trecho, o texto fica no meio (30 x 14 px).
    fn cota(x0: f64, x1: f64, y: f64, mm: f64, edicao: bool) -> CotaNaTela {
        let centro = p((x0 + x1) / 2.0, y);
        CotaNaTela {
            linha: (p(x0, y), p(x1, y)),
            texto: Retangulo::do_texto(centro, 0.0, 30.0, ALTURA_DO_VALOR_PX),
            angulo: 0.0,
            comprimento_mm: mm,
            em_edicao: edicao,
            importante: false,
        }
    }

    /// Uma cota de `de` a `ate` (px), com o texto no meio e o ângulo legível da linha.
    fn cota_livre(de: Ponto, ate: Ponto, mm: f64) -> CotaNaTela {
        let angulo = angulo_da_linha(de, ate);
        CotaNaTela {
            linha: (de, ate),
            texto: Retangulo::do_texto(meio(de, ate), angulo, 30.0, ALTURA_DO_VALOR_PX),
            angulo,
            comprimento_mm: mm,
            em_edicao: false,
            importante: false,
        }
    }

    #[test]
    fn valor_inteiro_e_sem_casa_decimal_quando_a_parte_e_pequena() {
        assert_eq!(texto_do_valor(3250.0, false), "3250");
        assert_eq!(texto_do_valor(3250.04, false), "3250");
        assert_eq!(texto_do_valor(3249.96, false), "3250");
    }

    #[test]
    fn valor_com_uma_casa_e_virgula_quando_a_parte_passa_de_005() {
        assert_eq!(texto_do_valor(3250.5, false), "3250,5");
        assert_eq!(texto_do_valor(3250.07, false), "3250,1");
    }

    #[test]
    fn cota_de_eixo_leva_o_sufixo() {
        assert_eq!(texto_do_valor(2480.0, true), "2480 eixo");
        assert_eq!(texto_do_valor(2480.5, true), "2480,5 eixo");
    }

    #[test]
    fn valor_que_nao_e_finito_vira_interrogacao() {
        assert_eq!(texto_do_valor(f64::NAN, false), "?");
    }

    #[test]
    fn so_reenquadra_se_cabia_e_deixou_de_caber() {
        assert!(deve_reenquadrar(true, false));
        assert!(!deve_reenquadrar(true, true));
        assert!(!deve_reenquadrar(false, false));
        assert!(!deve_reenquadrar(false, true));
    }

    #[test]
    fn cota_destacada_e_a_cujo_meio_coincide_com_a_medida_mudada() {
        let destaque = [PontoPlanta::novo(1500.4, 0.2)];
        let (de, ate) = (PontoPlanta::novo(0.0, 0.0), PontoPlanta::novo(3000.0, 0.0));
        assert!(cota_destacada(de, ate, &destaque));
        // Meio em (1500, 50): 50 mm longe do destaque.
        assert!(!cota_destacada(
            de,
            PontoPlanta::novo(3000.0, 100.0),
            &destaque
        ));
        assert!(!cota_destacada(de, ate, &[]));
    }

    #[test]
    fn contorno_do_trecho_fica_com_a_espessura_e_a_abertura() {
        let a = PontoPlanta::novo(0.0, 0.0);
        let b = PontoPlanta::novo(1000.0, 0.0);
        let c = retangulo_do_trecho(a, b, 200.0, 500.0, -50.0, 50.0);
        assert_eq!(c.len(), 4);
        // Abertura de 200 a 500 mm, com 100 mm de espessura: 50 mm para cada lado do eixo.
        assert!(
            c.iter()
                .any(|q| (q.x - 200.0).abs() < 1e-9 && (q.y + 50.0).abs() < 1e-9)
        );
        assert!(
            c.iter()
                .any(|q| (q.x - 500.0).abs() < 1e-9 && (q.y - 50.0).abs() < 1e-9)
        );
    }

    /// Uma parede de `a` a `b` (100 mm) no nível da sala, com o lado de referência pedido.
    fn parede_com_lado(
        lado: modelo::LadoReferencia,
        a: PontoPlanta,
        b: PontoPlanta,
    ) -> (Projeto, modelo::Id<Parede>, modelo::Id<Nivel>) {
        let (mut projeto, ambiente, nivel) = croqui::criar::projeto_novo("Lado");
        let id = projeto
            .transacao("parede com lado", |tx| {
                Ok(tx.inserir(Parede {
                    ambiente,
                    nivel: Some(nivel),
                    inicio: a,
                    fim: b,
                    espessura: 100.0,
                    altura: 2700.0,
                    lado_referencia: lado,
                    fase: modelo::Fase::Existente,
                    etiquetas: vec![],
                    material_face_esquerda: None,
                    material_face_direita: None,
                }))
            })
            .expect("a parede entra")
            .0;
        (projeto, id, nivel)
    }

    /// Os afastamentos (mm) dos pontos em relação ao eixo de `a` a `b`, pela normal da parede.
    fn afastamentos(pontos: &[PontoPlanta], a: PontoPlanta, b: PontoPlanta) -> Vec<f64> {
        let (dx, dy) = (b.x - a.x, b.y - a.y);
        let comprimento = dx.hypot(dy);
        let n = (-dy / comprimento, dx / comprimento);
        pontos
            .iter()
            .map(|p| (p.x - a.x) * n.0 + (p.y - a.y) * n.1)
            .collect()
    }

    /// A faixa do corpo da parede, em mm a partir do eixo, pelo lado de referência (como `croqui::criar`).
    fn faixa_esperada(lado: modelo::LadoReferencia) -> (f64, f64) {
        match lado {
            modelo::LadoReferencia::Esquerdo => (-100.0, 0.0),
            modelo::LadoReferencia::Direito => (0.0, 100.0),
            modelo::LadoReferencia::Centro => (-50.0, 50.0),
        }
    }

    #[test]
    fn contorno_do_selecionado_segue_o_lado_de_referencia_a_0_e_30_graus() {
        use modelo::LadoReferencia::{Centro, Direito, Esquerdo};
        let a = PontoPlanta::novo(0.0, 0.0);
        for graus in [0.0_f64, 30.0] {
            let t = graus.to_radians();
            let b = PontoPlanta::novo(1000.0 * t.cos(), 1000.0 * t.sin());
            for lado in [Esquerdo, Direito, Centro] {
                let (projeto, id, _) = parede_com_lado(lado, a, b);
                let contorno = contorno_do_item(&projeto, croqui::itens::Item::Parede(id))
                    .expect("o contorno da parede");
                let afs = afastamentos(&contorno, a, b);
                let menor = afs.iter().cloned().fold(f64::INFINITY, f64::min);
                let maior = afs.iter().cloned().fold(f64::NEG_INFINITY, f64::max);
                let (lo, hi) = faixa_esperada(lado);
                assert!(
                    (menor - lo).abs() < 1e-6 && (maior - hi).abs() < 1e-6,
                    "{lado:?} a {graus} graus: afastamentos {afs:?}, esperado {lo}..{hi}"
                );
            }
        }
    }

    #[test]
    fn contorno_da_abertura_segue_o_lado_de_referencia() {
        use modelo::LadoReferencia::Direito;
        let a = PontoPlanta::novo(0.0, 0.0);
        let b = PontoPlanta::novo(3000.0, 0.0);
        let (mut projeto, _, nivel) = parede_com_lado(Direito, a, b);
        let janela = croqui::itens::ModeloDeAbertura::janela();
        let (abertura, _) = croqui::itens::inserir_abertura(
            &mut projeto,
            nivel,
            PontoPlanta::novo(1500.0, 0.0),
            300.0,
            &janela,
            modelo::LadoPorta::Esquerda,
            modelo::Fase::Existente,
        )
        .expect("a janela entra na parede");
        let contorno = contorno_do_item(&projeto, croqui::itens::Item::Abertura(abertura))
            .expect("o contorno da abertura");
        let afs = afastamentos(&contorno, a, b);
        assert!(
            afs.iter().all(|v| *v >= -1e-6 && *v <= 100.0 + 1e-6),
            "a janela fica na faixa do corpo à direita: {afs:?}"
        );
        assert!(afs.iter().any(|v| (v - 100.0).abs() < 1e-6));
    }

    #[test]
    fn caixa_do_nivel_usa_os_quatro_cantos_do_corpo_pelo_lado_de_referencia() {
        use modelo::LadoReferencia::{Centro, Direito, Esquerdo};
        let a = PontoPlanta::novo(0.0, 0.0);
        for graus in [0.0_f64, 30.0] {
            let t = graus.to_radians();
            let b = PontoPlanta::novo(1000.0 * t.cos(), 1000.0 * t.sin());
            for lado in [Esquerdo, Direito, Centro] {
                let (projeto, _, nivel) = parede_com_lado(lado, a, b);
                let caixa = caixa_do_nivel(&projeto, Some(nivel)).expect("caixa da parede");
                let (lo, hi) = faixa_esperada(lado);
                let (ux, uy) = (b.x / 1000.0, b.y / 1000.0);
                let (nx, ny) = (-uy, ux);
                let no = |s: f64, k: f64| PontoPlanta::novo(s * ux + k * nx, s * uy + k * ny);
                let cantos = vec![no(0.0, lo), no(1000.0, lo), no(1000.0, hi), no(0.0, hi)];
                let minx = cantos.iter().map(|p| p.x).fold(f64::INFINITY, f64::min);
                let miny = cantos.iter().map(|p| p.y).fold(f64::INFINITY, f64::min);
                let maxx = cantos.iter().map(|p| p.x).fold(f64::NEG_INFINITY, f64::max);
                let maxy = cantos.iter().map(|p| p.y).fold(f64::NEG_INFINITY, f64::max);
                assert!(
                    (caixa.0.x - minx).abs() < 1e-6
                        && (caixa.0.y - miny).abs() < 1e-6
                        && (caixa.1.x - maxx).abs() < 1e-6
                        && (caixa.1.y - maxy).abs() < 1e-6,
                    "{lado:?} a {graus} graus: caixa {caixa:?}, cantos do corpo {cantos:?}"
                );
            }
        }
    }

    #[test]
    fn enquadramento_inclui_o_arco_da_porta_e_as_cotas() {
        let (mut projeto, _ambiente, nivel) = croqui::criar::projeto_novo("Enquadrar");
        let pontos: Vec<PontoPlanta> = [
            (0.0, 0.0),
            (4000.0, 0.0),
            (4000.0, 3000.0),
            (0.0, 3000.0),
            (0.0, 0.0),
        ]
        .iter()
        .map(|&(x, y)| PontoPlanta::novo(x, y))
        .collect();
        let onde = croqui::criar::Onde {
            ambiente: None,
            nivel: Some(nivel),
        };
        croqui::criar::criar_paredes(
            &mut projeto,
            &pontos,
            1.0,
            50.0,
            onde,
            &croqui::criar::Pincel::default(),
            &BTreeSet::new(),
        )
        .expect("o retângulo vira paredes");
        let antes = caixa_do_nivel(&projeto, Some(nivel)).expect("caixa das paredes");
        assert_eq!(
            enquadramento_do_nivel(&projeto, Some(nivel), &[]),
            Some(antes),
            "sem cotas, o enquadramento é o das paredes"
        );
        // Porta de 900 mm na parede de baixo: o arco (raio 900) sai 900 mm para fora da parede de y = 0.
        let porta = croqui::itens::ModeloDeAbertura {
            tipo: modelo::TipoAbertura::Porta,
            largura: 900.0,
            altura: 2100.0,
            peitoril: 0.0,
        };
        croqui::itens::inserir_abertura(
            &mut projeto,
            nivel,
            PontoPlanta::novo(2000.0, 0.0),
            300.0,
            &porta,
            modelo::LadoPorta::Esquerda,
            modelo::Fase::Existente,
        )
        .expect("a porta entra na parede");
        let depois = caixa_do_nivel(&projeto, Some(nivel)).expect("caixa com a porta");
        assert!(
            depois.0.y <= -900.0 + 1e-6,
            "o arco da porta entra: {depois:?}"
        );
        assert!(depois.0.y < antes.0.y);
    }

    #[test]
    fn toque_na_cota_decide_corrigir_so_explicar_ou_nada() {
        let mut cota = cota_de_teste(Trava::Livre, true);
        assert_eq!(toque_na_cota(&cota), ToqueNaCota::Corrigir);
        cota.editavel = false;
        assert_eq!(toque_na_cota(&cota), ToqueNaCota::SemEdicao);
        cota.trava = Trava::Conferir;
        assert_eq!(toque_na_cota(&cota), ToqueNaCota::SoExplicar);
        cota.trava = Trava::Travada;
        assert_eq!(toque_na_cota(&cota), ToqueNaCota::SoExplicar);
    }

    #[test]
    fn so_se_trava_aresta_de_comodo_que_se_corrige() {
        let mut cota = cota_de_teste(Trava::Livre, true);
        assert!(pode_travar(&cota));
        cota.comodo = None;
        assert!(!pode_travar(&cota));
        let eixo = Cota {
            alvo: Alvo::Eixo {
                parede: modelo::Id::novo(),
                de: PontoPlanta::novo(0.0, 0.0),
                ate: PontoPlanta::novo(1000.0, 0.0),
            },
            ..cota_de_teste(Trava::Livre, true)
        };
        assert!(!pode_travar(&eixo));
    }

    #[test]
    fn frase_da_medida_mostra_de_e_para() {
        assert_eq!(frase_da_medida(3000.0, 3200.0), "Medida: 3000 → 3200 mm");
    }

    #[test]
    fn painel_vai_ao_lado_oposto_do_item() {
        let paisagem = Tela {
            largura: 1000.0,
            altura: 500.0,
        };
        let em_pe = Tela {
            largura: 500.0,
            altura: 1000.0,
        };
        // Item na metade direita: painel à esquerda. Na esquerda: à direita (o padrão).
        assert!(posicao_do_painel(p(800.0, 100.0), paisagem).esquerda);
        assert!(!posicao_do_painel(p(200.0, 100.0), paisagem).esquerda);
        // Em pé, item na metade de baixo: painel em cima. Deitado, o painel fica embaixo.
        assert!(posicao_do_painel(p(100.0, 800.0), em_pe).em_cima);
        assert!(!posicao_do_painel(p(100.0, 100.0), em_pe).em_cima);
        assert!(!posicao_do_painel(p(800.0, 400.0), paisagem).em_cima);
    }

    #[test]
    fn tecla_enter_com_foco_em_controle_nao_e_comando_da_folha() {
        assert!(tecla_e_do_controle("Enter", "BUTTON"));
        assert!(tecla_e_do_controle("Enter", "select"));
        assert!(tecla_e_do_controle("Enter", "INPUT"));
        assert!(!tecla_e_do_controle("Enter", "BODY"));
        assert!(!tecla_e_do_controle("3", "BUTTON"));
    }

    #[test]
    fn caixa_da_cota_cabe_ou_sai_da_folha() {
        let tela = Tela {
            largura: 400.0,
            altura: 300.0,
        };
        let camera = Camera::enquadrar(None, tela);
        let dentro = caixa_cabe_na_tela(
            PontoPlanta::novo(0.0, 0.0),
            PontoPlanta::novo(100.0, 100.0),
            camera,
            tela,
        );
        assert!(dentro);
        let fora = caixa_cabe_na_tela(
            PontoPlanta::novo(0.0, 0.0),
            PontoPlanta::novo(1_000_000.0, 100.0),
            camera,
            tela,
        );
        assert!(!fora);
    }

    #[test]
    fn angulo_legivel_nunca_fica_de_cabeca_para_baixo() {
        for graus in [
            0.0, 45.0, -45.0, 89.0, 90.0, -90.0, 120.0, -120.0, 179.0, -179.0, 270.0, 360.0, 720.5,
        ] {
            let a = angulo_legivel(graus);
            assert!((-90.0..90.0).contains(&a), "{graus} deu {a}");
        }
    }

    #[test]
    fn angulo_legivel_arredonda_a_1e_6_grau_antes_de_comparar() {
        // 89,9999999 grau é vertical (a 1e-7 de 90): sai como -90, igual a 90, e não como 89,9999999.
        assert_eq!(angulo_legivel(89.9999999), -90.0);
        assert_eq!(angulo_legivel(90.0), -90.0);
        assert_eq!(angulo_legivel(269.9999999), -90.0);
        assert_eq!(angulo_legivel(-89.9999999), -90.0);
        assert_eq!(angulo_legivel(-0.0000001), 0.0);
    }

    #[test]
    fn angulo_legivel_mantem_o_sentido_da_linha() {
        assert_eq!(angulo_legivel(0.0), 0.0);
        assert_eq!(angulo_legivel(-45.0), -45.0);
        // Vertical lê de baixo para cima, pela direita: é -90 (o intervalo é [-90, 90)).
        assert_eq!(angulo_legivel(-90.0), -90.0);
        assert_eq!(angulo_legivel(90.0), -90.0);
        assert_eq!(angulo_legivel(270.0), -90.0);
        // Uma linha de 180 graus (da direita para a esquerda) sai como a de 0.
        assert_eq!(angulo_legivel(180.0), 0.0);
        assert!((angulo_legivel(120.0) - (-60.0)).abs() < 1e-9);
    }

    #[test]
    fn angulo_da_linha_segue_a_tela_com_y_para_baixo() {
        // Vai para a direita: 0. Vai para cima na tela (y menor): -90, de baixo para cima. Para baixo
        // na tela (90) também sai -90: o texto nunca fica de cabeça para baixo nem sai de cima para baixo.
        assert_eq!(angulo_da_linha(p(0.0, 0.0), p(10.0, 0.0)), 0.0);
        assert_eq!(angulo_da_linha(p(0.0, 10.0), p(0.0, 0.0)), -90.0);
        assert_eq!(angulo_da_linha(p(0.0, 0.0), p(0.0, 10.0)), -90.0);
    }

    #[test]
    fn caixa_de_toque_tem_44_px() {
        let c = caixa_de_toque(p(100.0, 50.0));
        assert_eq!(c.x1 - c.x0, 44.0);
        assert_eq!(c.y1 - c.y0, 44.0);
        assert!(c.contem(p(122.0, 72.0)));
        assert!(!c.contem(p(123.0, 50.0)));
    }

    #[test]
    fn colisao_so_conta_quando_cruza() {
        let a = Caixa {
            x0: 0.0,
            y0: 0.0,
            x1: 10.0,
            y1: 10.0,
        };
        let b = Caixa {
            x0: 5.0,
            y0: 5.0,
            x1: 15.0,
            y1: 15.0,
        };
        let encostada = Caixa {
            x0: 10.0,
            y0: 0.0,
            x1: 20.0,
            y1: 10.0,
        };
        assert!(a.colide(&b));
        assert!(!a.colide(&encostada));
    }

    #[test]
    fn geometria_da_cota_na_parede_fica_a_26_px_para_dentro() {
        // Mesma aresta do teste do croqui: na parede de frente, a linha fica a 26 px.
        let g = geometria_da_cota_na_parede(p(100.0, 200.0), p(300.0, 200.0), (0.0, 1.0));
        assert_eq!(g.linha.0, p(100.0, 226.0));
        assert_eq!(g.linha.1, p(300.0, 226.0));
        assert_eq!(g.texto, p(200.0, 226.0));
    }

    #[test]
    fn geometria_da_cota_fica_a_18_px_para_dentro_e_tem_dois_tracos() {
        // Aresta horizontal de (100, 200) a (300, 200), normal para baixo na tela (dentro do cômodo).
        let g = geometria_da_cota(p(100.0, 200.0), p(300.0, 200.0), (0.0, 1.0));
        assert_eq!(g.linha.0, p(100.0, 218.0));
        assert_eq!(g.linha.1, p(300.0, 218.0));
        assert_eq!(g.texto, p(200.0, 218.0));
        assert_eq!(g.tracos.len(), 2);
        assert_eq!(g.angulo, 0.0);
    }

    #[test]
    fn cota_vertical_sai_legivel_mesmo_com_o_ponto_inicial_embaixo() {
        // Vertical lê de baixo para cima, pela direita: -90, nos dois sentidos da linha.
        let g = geometria_da_cota(p(50.0, 300.0), p(50.0, 100.0), (1.0, 0.0));
        assert_eq!(g.angulo, -90.0);
        let h = geometria_da_cota(p(50.0, 100.0), p(50.0, 300.0), (1.0, 0.0));
        assert_eq!(h.angulo, -90.0);
    }

    #[test]
    fn cota_sob_toque_pega_a_mais_perto_do_centro_dentro_de_44() {
        let centros = [Some(p(100.0, 100.0)), Some(p(110.0, 100.0)), None];
        // O toque está a 5 px do primeiro e a 5 px do segundo: o primeiro (menor índice) empata e ganha.
        assert_eq!(cota_sob_toque(p(105.0, 100.0), &centros), Some(0));
        // Mais perto do segundo.
        assert_eq!(cota_sob_toque(p(108.0, 100.0), &centros), Some(1));
        // Longe de todas.
        assert_eq!(cota_sob_toque(p(300.0, 300.0), &centros), None);
        // Escondida não recebe toque.
        assert_eq!(cota_sob_toque(p(50.0, 50.0), &[None]), None);
    }

    #[test]
    fn a_mais_comprida_fica_e_a_outra_se_cobre_some() {
        let cotas = [
            cota(0.0, 50.0, 10.0, 2000.0, false),
            cota(10.0, 60.0, 12.0, 5000.0, false),
        ];
        assert_eq!(quais_cotas_aparecem(&cotas), vec![false, true]);
    }

    #[test]
    fn a_cota_em_edicao_aparece_mesmo_se_a_mais_comprida_se_cobre() {
        let cotas = [
            cota(0.0, 50.0, 10.0, 2000.0, true),
            cota(10.0, 60.0, 12.0, 5000.0, false),
        ];
        assert_eq!(quais_cotas_aparecem(&cotas), vec![true, false]);
    }

    #[test]
    fn cotas_que_nao_se_cobrem_aparecem_todas() {
        let cotas = [
            cota(0.0, 50.0, 0.0, 2000.0, false),
            cota(100.0, 150.0, 0.0, 1000.0, false),
        ];
        assert_eq!(quais_cotas_aparecem(&cotas), vec![true, true]);
    }

    #[test]
    fn texto_que_cruza_a_linha_da_outra_esconde_a_outra() {
        // A linha horizontal passa por baixo do texto vertical da outra cota (que cai sobre ela).
        let horizontal = cota(0.0, 200.0, 0.0, 4000.0, false);
        let vertical = CotaNaTela {
            linha: (p(150.0, -60.0), p(150.0, 60.0)),
            texto: Retangulo::do_texto(p(150.0, 2.0), -90.0, 30.0, ALTURA_DO_VALOR_PX),
            angulo: -90.0,
            comprimento_mm: 1000.0,
            em_edicao: false,
            importante: false,
        };
        assert!(cotas_se_cobrem(&horizontal, &vertical));
        assert_eq!(
            quais_cotas_aparecem(&[horizontal, vertical]),
            vec![true, false]
        );
    }

    #[test]
    fn cota_para_conferir_ganha_da_livre_mais_comprida_na_mesma_aresta() {
        // A livre de 4000 mm e a de conferir de 3900 mm, na mesma aresta: a de conferir é a que aparece.
        let livre = cota(0.0, 200.0, 0.0, 4000.0, false);
        let conferir = CotaNaTela {
            importante: true,
            comprimento_mm: 3900.0,
            ..cota(0.0, 200.0, 0.0, 3900.0, false)
        };
        assert!(cotas_se_cobrem(&livre, &conferir));
        assert_eq!(quais_cotas_aparecem(&[livre, conferir]), vec![false, true]);
    }

    #[test]
    fn perpendiculares_que_se_cruzam_nos_cantos_aparecem_as_duas() {
        // Linhas em cruz, com os textos afastados 22 px de cada linha (como as cotas de uma sala).
        let horizontal = CotaNaTela {
            linha: (p(0.0, 0.0), p(200.0, 0.0)),
            texto: Retangulo::do_texto(p(100.0, 22.0), 0.0, 30.0, ALTURA_DO_VALOR_PX),
            angulo: 0.0,
            comprimento_mm: 4000.0,
            em_edicao: false,
            importante: false,
        };
        let vertical = CotaNaTela {
            linha: (p(0.0, 100.0), p(0.0, 0.0)),
            texto: Retangulo::do_texto(p(-22.0, 50.0), -90.0, 30.0, ALTURA_DO_VALOR_PX),
            angulo: -90.0,
            comprimento_mm: 3000.0,
            em_edicao: false,
            importante: false,
        };
        assert!(!cotas_se_cobrem(&horizontal, &vertical));
        assert_eq!(
            quais_cotas_aparecem(&[horizontal, vertical]),
            vec![true, true]
        );
    }

    #[test]
    fn paralelas_num_corredor_a_45_graus_aparecem_as_duas() {
        // Duas cotas paralelas a 45 graus, 60 px afastadas. As caixas retas delas se sobreporiam; as
        // linhas e os textos girados não.
        let a = cota_livre(p(0.0, 0.0), p(100.0, 100.0), 3000.0);
        let b = cota_livre(p(-42.4, 42.4), p(57.6, 142.4), 3000.0);
        assert!(!cotas_se_cobrem(&a, &b));
        assert_eq!(quais_cotas_aparecem(&[a, b]), vec![true, true]);
    }

    #[test]
    fn paralelas_quase_no_mesmo_lugar_se_escondem_so_com_trecho_comum() {
        let a = cota(0.0, 100.0, 0.0, 3000.0, false);
        let b = cota(20.0, 120.0, 0.5, 2000.0, false);
        assert!(cotas_se_cobrem(&a, &b), "no mesmo lugar, com trecho comum");
        // Mesma altura, sem trecho comum: não se cobrem.
        let c = cota(300.0, 400.0, 0.0, 1000.0, false);
        assert!(!cotas_se_cobrem(&a, &c));
    }

    #[test]
    fn nome_do_comodo_se_esconde_quando_a_cota_cruza_o_nome() {
        let cota_sobre_o_nome = cota(0.0, 200.0, 50.0, 4000.0, false);
        let nome = Caixa {
            x0: 80.0,
            y0: 40.0,
            x1: 120.0,
            y1: 60.0,
        };
        assert!(rotulo_colide_com_cota(nome, &cota_sobre_o_nome));
        let longe = Caixa {
            x0: 80.0,
            y0: 120.0,
            x1: 120.0,
            y1: 140.0,
        };
        assert!(!rotulo_colide_com_cota(longe, &cota_sobre_o_nome));
    }

    #[test]
    fn rotulo_do_comodo_cai_do_nome_e_area_para_so_o_nome_e_para_nada() {
        let grande = Caixa {
            x0: 0.0,
            y0: 0.0,
            x1: 400.0,
            y1: 200.0,
        };
        assert_eq!(
            rotulo_do_comodo(grande, "Sala", "12,00 m²"),
            RotuloDoComodo::NomeEArea
        );
        let estreita = Caixa {
            x0: 0.0,
            y0: 0.0,
            x1: 70.0,
            y1: 200.0,
        };
        assert_eq!(
            rotulo_do_comodo(estreita, "Sala", "12,00 m²"),
            RotuloDoComodo::SoNome
        );
        let minuscula = Caixa {
            x0: 0.0,
            y0: 0.0,
            x1: 20.0,
            y1: 10.0,
        };
        assert_eq!(
            rotulo_do_comodo(minuscula, "Sala", "12,00 m²"),
            RotuloDoComodo::Nada
        );
    }

    #[test]
    fn a_caixa_do_rotulo_so_existe_quando_ha_rotulo() {
        assert!(caixa_do_rotulo(p(0.0, 0.0), "Sala", "1 m²", RotuloDoComodo::Nada).is_none());
        let c =
            caixa_do_rotulo(p(0.0, 0.0), "Sala", "1 m²", RotuloDoComodo::SoNome).expect("caixa");
        assert_eq!(c.y1 - c.y0, ALTURA_DO_NOME_PX);
    }

    #[test]
    fn area_do_comodo_tem_duas_casas_e_virgula() {
        assert_eq!(texto_da_area(12_000_000.0), "12,00 m²");
        assert_eq!(texto_da_area(3_456_789.0), "3,46 m²");
    }

    #[test]
    fn raio_do_toque_e_22_px_pelo_zoom_entre_20_e_400_mm() {
        assert_eq!(raio_do_toque_mm(1.0), 22.0_f64.clamp(20.0, 400.0));
        assert_eq!(raio_do_toque_mm(0.5), 44.0);
        assert_eq!(raio_do_toque_mm(10.0), 20.0);
        assert_eq!(raio_do_toque_mm(0.0001), 400.0);
    }

    #[test]
    fn rotulo_da_trava_muda_com_a_situacao() {
        assert_eq!(rotulo_da_trava(Trava::Livre), "Travar");
        assert_eq!(rotulo_da_trava(Trava::Travada), "Destravar");
        assert_eq!(rotulo_da_trava(Trava::Conferir), "Destravar");
    }

    fn previa(moveis: usize, paredes: usize, comodos: usize) -> Previa {
        Previa {
            mudancas: Vec::new(),
            moveis_no_ambiente: moveis,
            paredes_de_fora: paredes,
            comodos_que_nao_acompanham: comodos,
        }
    }

    #[test]
    fn frases_da_previa_com_singular_e_plural() {
        assert_eq!(
            frases_da_previa(&previa(2, 1, 1)),
            vec![
                "2 móveis ficam onde estão.",
                "1 parede que veio do projeto vai mudar.",
                "1 cômodo não acompanha a mudança.",
            ]
        );
        assert_eq!(
            frases_da_previa(&previa(1, 3, 2)),
            vec![
                "1 móvel fica onde está.",
                "3 paredes que vieram do projeto vão mudar.",
                "2 cômodos não acompanham a mudança.",
            ]
        );
        assert!(frases_da_previa(&previa(0, 0, 0)).is_empty());
    }

    #[test]
    fn so_pergunta_quando_ha_algo_alem_da_propria_medida() {
        assert!(!precisa_perguntar(&previa(0, 0, 0)));
        assert!(precisa_perguntar(&previa(0, 0, 1)));
        assert!(precisa_perguntar(&previa(1, 0, 0)));
        assert!(precisa_perguntar(&previa(0, 2, 0)));
    }

    fn mudanca(de: f64, para: f64) -> Mudanca {
        Mudanca {
            de,
            para,
            meio: PontoPlanta::novo(0.0, 0.0),
        }
    }

    #[test]
    fn outras_mudancas_nomeia_ate_tres_e_diz_o_resto() {
        assert_eq!(texto_das_outras_mudancas(&[]), None);
        assert_eq!(
            texto_das_outras_mudancas(&[mudanca(5000.0, 5100.0)]).as_deref(),
            Some("Também mudou: 5000 → 5100 mm.")
        );
        assert_eq!(
            texto_das_outras_mudancas(&[mudanca(5000.0, 5100.0), mudanca(2000.0, 1900.0)])
                .as_deref(),
            Some("Também mudou: 5000 → 5100 mm e 2000 → 1900 mm.")
        );
        let muitas = [
            mudanca(1000.0, 1100.0),
            mudanca(2000.0, 2100.0),
            mudanca(3000.0, 3100.0),
            mudanca(4000.0, 4100.0),
            mudanca(5000.0, 5100.0),
        ];
        assert_eq!(
            texto_das_outras_mudancas(&muitas).as_deref(),
            Some("Também mudou: 1000 → 1100 mm, 2000 → 2100 mm e 3000 → 3100 mm e mais 2.")
        );
    }

    #[test]
    fn campo_de_valor_o_primeiro_digito_substitui_e_a_virgula_aceita_uma_casa() {
        let mut campo = CampoDeValor::com_valor(5000.0);
        assert_eq!(campo.texto(), "5000");
        campo.tecla(TeclaDoValor::Digito(3));
        campo.tecla(TeclaDoValor::Digito(2));
        campo.tecla(TeclaDoValor::Digito(5));
        campo.tecla(TeclaDoValor::Digito(0));
        assert_eq!(campo.valor(), Some(3250.0));
        campo.tecla(TeclaDoValor::Virgula);
        campo.tecla(TeclaDoValor::Digito(5));
        campo.tecla(TeclaDoValor::Digito(9));
        assert_eq!(campo.texto(), "3250,5");
        assert_eq!(campo.valor(), Some(3250.5));
    }

    #[test]
    fn campo_de_valor_apagar_limpar_e_aceitar_zero_mas_nao_vazio() {
        let mut campo = CampoDeValor::com_valor(5000.0);
        campo.tecla(TeclaDoValor::Apagar);
        assert_eq!(campo.texto(), "500");
        campo.tecla(TeclaDoValor::Limpar);
        assert_eq!(campo.valor(), None);
        campo.tecla(TeclaDoValor::Digito(0));
        assert_eq!(campo.valor(), Some(0.0));
        campo.tecla(TeclaDoValor::Digito(7));
        assert_eq!(campo.texto(), "7");
        assert_eq!(campo.valor(), Some(7.0));
    }

    #[test]
    fn campo_de_valor_nao_passa_de_seis_inteiros_nem_de_uma_decimal() {
        let mut campo = CampoDeValor::com_valor(1.0);
        for _ in 0..9 {
            campo.tecla(TeclaDoValor::Digito(9));
        }
        assert_eq!(campo.texto(), "999999");
        campo.tecla(TeclaDoValor::Virgula);
        campo.tecla(TeclaDoValor::Digito(1));
        campo.tecla(TeclaDoValor::Digito(2));
        assert_eq!(campo.texto(), "999999,1");
    }

    #[test]
    fn teclado_fisico_chega_ao_campo() {
        assert_eq!(
            tecla_do_teclado("7"),
            Some(AcaoDoTeclado::Valor(TeclaDoValor::Digito(7)))
        );
        assert_eq!(
            tecla_do_teclado("."),
            Some(AcaoDoTeclado::Valor(TeclaDoValor::Virgula))
        );
        assert_eq!(
            tecla_do_teclado(","),
            Some(AcaoDoTeclado::Valor(TeclaDoValor::Virgula))
        );
        assert_eq!(
            tecla_do_teclado("Backspace"),
            Some(AcaoDoTeclado::Valor(TeclaDoValor::Apagar))
        );
        assert_eq!(tecla_do_teclado("Enter"), Some(AcaoDoTeclado::Aplicar));
        assert_eq!(tecla_do_teclado("Escape"), Some(AcaoDoTeclado::Cancelar));
        assert_eq!(tecla_do_teclado("a"), None);
    }

    fn nomes(v: &[&str]) -> Vec<String> {
        v.iter().map(|c| (*c).to_owned()).collect()
    }

    fn vai(
        aberturas: usize,
        pontos: usize,
        moveis: usize,
        vistas: usize,
        saem: &[&str],
        crescem: &[&str],
        ficam: &[&str],
    ) -> VaiJunto {
        VaiJunto {
            aberturas,
            pontos,
            moveis,
            vistas,
            saem: nomes(saem),
            crescem: nomes(crescem),
            ficam: nomes(ficam),
        }
    }

    #[test]
    fn frases_do_apagar_no_singular_e_no_plural() {
        assert_eq!(
            frases_do_apagar(&vai(1, 3, 2, 1, &["Cômodo 2"], &["Cômodo 1"], &[])),
            vec![
                "1 abertura sai junto.",
                "3 pontos de instalação saem junto.",
                "2 móveis encostados ficam soltos.",
                "1 vista fica vazia.",
                "O Cômodo 2 deixa de existir.",
                "O Cômodo 1 passa a ocupar o espaço.",
            ]
        );
        assert_eq!(
            frases_do_apagar(&vai(
                0,
                0,
                0,
                0,
                &["Sala", "Cozinha"],
                &["Hall"],
                &["X", "Y"]
            )),
            vec![
                "Os Sala e Cozinha deixam de existir.",
                "O Hall passa a ocupar o espaço.",
                "Os X e Y ficam como estavam, sem acompanhar as paredes.",
            ]
        );
        assert_eq!(
            frases_do_apagar(&vai(0, 0, 0, 0, &[], &[], &["X"])),
            vec!["O X fica como estava, sem acompanhar as paredes."]
        );
        assert_eq!(
            frases_do_apagar(&vai(0, 0, 0, 0, &["A", "B", "C"], &[], &[])),
            vec!["Os A, B e C deixam de existir."]
        );
        assert!(frases_do_apagar(&vai(0, 0, 0, 0, &[], &[], &[])).is_empty());
    }

    #[test]
    fn apagar_so_e_direto_quando_nada_sai_junto() {
        assert!(apagar_sem_perguntar(&VaiJunto::default()));
        assert!(!apagar_sem_perguntar(&vai(1, 0, 0, 0, &[], &[], &[])));
        assert!(!apagar_sem_perguntar(&vai(0, 0, 0, 0, &["Sala"], &[], &[])));
        assert!(!apagar_sem_perguntar(&vai(0, 0, 0, 0, &[], &["Sala"], &[])));
        assert!(!apagar_sem_perguntar(&vai(0, 0, 0, 0, &[], &[], &["Sala"])));
    }

    #[test]
    fn rotulo_da_parede_nova_mostra_a_altura_so_quando_ha_uma() {
        assert_eq!(rotulo_da_espessura_nova(150.0), "Espessura 150");
        assert_eq!(rotulo_da_espessura_nova(90.0), "Espessura 90");
        assert_eq!(rotulo_da_espessura_nova(100.0), "Espessura 100");
        assert_eq!(rotulo_da_altura_nova(Some(2700.0)), "Altura 2700");
        assert_eq!(rotulo_da_altura_nova(Some(90.0)), "Altura 90");
        assert_eq!(rotulo_da_altura_nova(Some(100.0)), "Altura 100");
        assert_eq!(rotulo_da_altura_nova(None), "Altura do nível");
        assert_eq!(frase_da_espessura(90.0), "Espessura 90 mm.");
    }

    #[test]
    fn ferramentas_e_seus_avisos() {
        assert_eq!(Ferramenta::TODAS.len(), 6);
        assert_eq!(Ferramenta::TODAS[0], Ferramenta::Selecionar);
        assert_eq!(Ferramenta::Selecionar.rotulo(), "Selecionar");
        assert!(Ferramenta::Selecionar.modelo_de_abertura().is_none());
        assert_eq!(Ferramenta::Selecionar.aviso_fora_da_parede(), None);
        assert_eq!(Ferramenta::Vao.rotulo(), "Vão");
        assert!(Ferramenta::Parede.modelo_de_abertura().is_none());
        assert!(Ferramenta::Porta.modelo_de_abertura().is_some());
        assert_eq!(
            Ferramenta::Porta.aviso_fora_da_parede(),
            Some("Toque ou arraste na parede em que a porta fica.")
        );
        assert_eq!(
            Ferramenta::Janela.aviso_fora_da_parede(),
            Some("Toque ou arraste na parede em que a janela fica.")
        );
        assert_eq!(
            Ferramenta::Vao.aviso_fora_da_parede(),
            Some("Toque ou arraste na parede em que o vão fica.")
        );
        assert_eq!(Ferramenta::Apagar.aviso_fora_da_parede(), None);
    }

    #[test]
    fn traco_curto_so_troca_a_frase_a_partir_de_48_px() {
        let curto = "Traço curto demais: a parede precisa ter pelo menos 100 mm.".to_owned();
        let troca = "Não entendi esse desenho. Para porta ou janela, ligue o botão e arraste sobre a parede.";
        let reta = |comprimento: f64| {
            vec![
                PontoPlanta::novo(0.0, 0.0),
                PontoPlanta::novo(comprimento, 0.0),
            ]
        };
        // Com 1 px por mm, a diagonal é o próprio comprimento em px.
        assert_eq!(
            frase_do_traco_recusado(curto.clone(), &reta(47.0), 1.0),
            curto
        );
        assert_eq!(
            frase_do_traco_recusado(curto.clone(), &reta(48.0), 1.0),
            troca
        );
        // Com 0,5 px por mm, 96 mm dão 48 px: a conta usa o zoom.
        assert_eq!(
            frase_do_traco_recusado(curto.clone(), &reta(96.0), 0.5),
            troca
        );
        assert_eq!(
            frase_do_traco_recusado(curto.clone(), &reta(94.0), 0.5),
            curto
        );
    }

    #[test]
    fn diagonal_e_toque_de_79_a_8_px() {
        let reta = |comprimento: f64| {
            vec![
                PontoPlanta::novo(0.0, 0.0),
                PontoPlanta::novo(comprimento, 0.0),
            ]
        };
        assert_eq!(diagonal_do_traco_px(&reta(7.9), 1.0), 7.9);
        assert!(traco_e_toque(&reta(7.9), 1.0));
        assert_eq!(diagonal_do_traco_px(&reta(8.0), 1.0), 8.0);
        assert!(!traco_e_toque(&reta(8.0), 1.0));
        // Sem ponto, a diagonal é 0; um ponto só também é toque.
        assert_eq!(diagonal_do_traco_px(&[], 1.0), 0.0);
        assert!(traco_e_toque(&[], 1.0));
        assert_eq!(
            diagonal_do_traco_px(&[PontoPlanta::novo(5.0, 5.0)], 1.0),
            0.0
        );
        assert!(traco_e_toque(&[PontoPlanta::novo(5.0, 5.0)], 1.0));
    }

    #[test]
    fn outro_motivo_e_lista_vazia_ficam_como_estao() {
        let outro = "Toque sobre uma parede.".to_owned();
        let longo = vec![
            PontoPlanta::novo(0.0, 0.0),
            PontoPlanta::novo(4000.0, 3000.0),
        ];
        assert_eq!(frase_do_traco_recusado(outro.clone(), &longo, 1.0), outro);
        let curto = "Traço curto demais: a parede precisa ter pelo menos 100 mm.".to_owned();
        assert_eq!(frase_do_traco_recusado(curto.clone(), &[], 1.0), curto);
    }

    #[test]
    fn o_texto_das_alturas_da_parede_nova_e_fixo() {
        assert_eq!(
            ALTURAS_DA_PAREDE_NOVA,
            [2400.0, 2500.0, 2600.0, 2700.0, 2800.0, 3000.0]
        );
    }

    #[test]
    fn cotas_na_tela_seguem_a_camera_e_escondem_a_que_se_cobre() {
        use modelo::PontoPlanta as P;
        let camera = Camera {
            centro: P::novo(0.0, 0.0),
            px_por_mm: 1.0,
        };
        let tela = Tela {
            largura: 1000.0,
            altura: 1000.0,
        };
        let cota = |de: (f64, f64), ate: (f64, f64), valor: f64, x: f64| Cota {
            alvo: Alvo::Aresta {
                de: P::novo(de.0, de.1),
                ate: P::novo(ate.0, ate.1),
            },
            de: P::novo(de.0, de.1),
            ate: P::novo(ate.0, ate.1),
            valor,
            comodo: None,
            trava: Trava::Livre,
            editavel: true,
            normal: (x, 0.0),
        };
        // Duas cotas horizontais quase no mesmo lugar: a mais comprida aparece, a outra some.
        let cotas = [
            cota((0.0, 0.0), (3000.0, 0.0), 3000.0, 0.0),
            cota((10.0, 0.0), (2000.0, 0.0), 1990.0, 0.0),
        ];
        let pronta = cotas_na_tela(&cotas, camera, tela, None);
        assert_eq!(pronta[0].texto, "3000");
        assert!(pronta[0].visivel);
        assert!(!pronta[1].visivel);
        // A que está em edição aparece mesmo assim.
        let editada = cotas_na_tela(&cotas, camera, tela, Some(&cotas[1].alvo));
        assert!(editada[1].visivel);
        // Toque sobre o texto da cota visível pega a visível; a escondida não recebe toque.
        let centro = pronta[0].geometria.texto;
        assert_eq!(cota_no_toque(&pronta, centro), Some(0));
        // No meio da parede, o toque é da parede (ou da porta e da janela dela), não da cota ao lado.
        let com_normal = [Cota {
            normal: (0.0, 1.0),
            ..cotas[0].clone()
        }];
        let pronta = cotas_na_tela(&com_normal, camera, tela, None);
        let na_parede = meio(
            camera.para_tela(cotas[0].de, tela),
            camera.para_tela(cotas[0].ate, tela),
        );
        assert_eq!(cota_no_toque(&pronta, pronta[0].geometria.texto), Some(0));
        assert_eq!(cota_no_toque(&pronta, na_parede), None);
        assert_eq!(cota_no_toque(&pronta, p(-500.0, -500.0)), None);
    }

    #[test]
    fn trava_padrao_so_marca_o_que_o_croqui_trava() {
        use modelo::PontoPlanta as P;
        let base = Cota {
            alvo: Alvo::Aresta {
                de: P::novo(0.0, 0.0),
                ate: P::novo(1000.0, 0.0),
            },
            de: P::novo(0.0, 0.0),
            ate: P::novo(1000.0, 0.0),
            valor: 1000.0,
            comodo: None,
            trava: Trava::Livre,
            editavel: true,
            normal: (0.0, 1.0),
        };
        // Sem cômodo (obra do desktop): desmarcado, para a correção passar.
        assert!(!trava_padrao(&base));
        let com_comodo = Cota {
            comodo: Some(Id::novo()),
            ..base.clone()
        };
        assert!(trava_padrao(&com_comodo));
        let nao_editavel = Cota {
            editavel: false,
            ..com_comodo.clone()
        };
        assert!(!trava_padrao(&nao_editavel));
        let de_eixo = Cota {
            alvo: Alvo::Eixo {
                parede: Id::novo(),
                de: P::novo(0.0, 0.0),
                ate: P::novo(1000.0, 0.0),
            },
            ..com_comodo.clone()
        };
        assert!(!trava_padrao(&de_eixo));
    }

    #[test]
    fn cotas_que_se_cruzam_nos_cantos_aparecem_todas() {
        use modelo::PontoPlanta as P;
        // Retângulo de 4 x 3 m por dentro: as cotas de cada lado ficam 22 px para dentro e as verticais
        // cruzam as horizontais nos cantos. Só os textos se cobrem, então as quatro aparecem.
        let camera = Camera {
            centro: P::novo(2000.0, 1500.0),
            px_por_mm: 0.14,
        };
        let tela = Tela {
            largura: 1000.0,
            altura: 1000.0,
        };
        let cota = |de: (f64, f64), ate: (f64, f64), normal: (f64, f64)| {
            let valor = (ate.0 - de.0).hypot(ate.1 - de.1);
            Cota {
                alvo: Alvo::Aresta {
                    de: P::novo(de.0, de.1),
                    ate: P::novo(ate.0, ate.1),
                },
                de: P::novo(de.0, de.1),
                ate: P::novo(ate.0, ate.1),
                valor,
                comodo: None,
                trava: Trava::Livre,
                editavel: true,
                normal,
            }
        };
        let cotas = [
            cota((0.0, 3000.0), (4000.0, 3000.0), (0.0, -1.0)),
            cota((0.0, 0.0), (4000.0, 0.0), (0.0, 1.0)),
            cota((0.0, 0.0), (0.0, 3000.0), (1.0, 0.0)),
            cota((4000.0, 0.0), (4000.0, 3000.0), (-1.0, 0.0)),
        ];
        let pronta = cotas_na_tela(&cotas, camera, tela, None);
        assert!(pronta.iter().all(|c| c.visivel), "{pronta:?}");
        // Dois textos que se cobrem não aparecem juntos.
        let textos: Vec<Caixa> = pronta
            .iter()
            .map(|c| caixa_do_texto_da_cota(&c.geometria, &c.texto))
            .collect();
        for i in 0..textos.len() {
            for j in (i + 1)..textos.len() {
                assert!(!textos[i].colide(&textos[j]), "textos {i} e {j} se cobrem");
            }
        }
        // Duas cotas paralelas quase no mesmo lugar continuam se escondendo (o teste acima).
        let quase = [
            cota((0.0, 0.0), (3000.0, 0.0), (0.0, 1.0)),
            cota((0.0, 0.5), (3000.0, 0.5), (0.0, 1.0)),
        ];
        let visiveis = cotas_na_tela(&quase, camera, tela, None)
            .iter()
            .filter(|c| c.visivel)
            .count();
        assert_eq!(visiveis, 1);
    }

    /// Uma cota de aresta de `comodo` (ou sem cômodo), de `de` a `ate` (mm), com a normal e a situação pedidas.
    /// A trava segue a situação: `Conferida` é travada, `Conferir` é conferir, o resto é livre.
    fn par(
        comodo: Option<Id<modelo::Comodo>>,
        de: (f64, f64),
        ate: (f64, f64),
        normal: (f64, f64),
        situacao: Situacao,
    ) -> (Cota, Situacao) {
        let trava = match situacao {
            Situacao::Conferida => Trava::Travada,
            Situacao::Conferir => Trava::Conferir,
            Situacao::Estimada | Situacao::Calculada => Trava::Livre,
        };
        let (a, b) = (
            PontoPlanta::novo(de.0, de.1),
            PontoPlanta::novo(ate.0, ate.1),
        );
        let cota = Cota {
            alvo: Alvo::Aresta { de: a, ate: b },
            de: a,
            ate: b,
            valor: (b.x - a.x).hypot(b.y - a.y),
            comodo,
            trava,
            editavel: comodo.is_some(),
            normal,
        };
        (cota, situacao)
    }

    /// Uma cota de eixo (parede sem cômodo): nunca se trava, então não entra na conta do contador.
    fn par_de_eixo(situacao: Situacao) -> (Cota, Situacao) {
        let (mut cota, _) = par(None, (0.0, 0.0), (1000.0, 0.0), (0.0, 1.0), situacao);
        cota.alvo = Alvo::Eixo {
            parede: Id::novo(),
            de: cota.de,
            ate: cota.ate,
        };
        (cota, situacao)
    }

    #[test]
    fn contador_conta_so_o_que_falta_e_pode_travar() {
        let a = Some(Id::novo());
        let (e, c, f, k) = (
            Situacao::Estimada,
            Situacao::Calculada,
            Situacao::Conferida,
            Situacao::Conferir,
        );
        let cota = |s| par(a, (0.0, 0.0), (1000.0, 0.0), (0.0, 1.0), s);
        let quatro = [cota(e), cota(e), cota(e), cota(e)];
        assert_eq!(
            texto_do_contador(&quatro).as_deref(),
            Some("Faltam 4 medidas")
        );
        let duas = [cota(e), cota(e), cota(c), cota(f)];
        assert_eq!(
            texto_do_contador(&duas).as_deref(),
            Some("Faltam 2 medidas")
        );
        let uma = [cota(e), cota(c), cota(f)];
        assert_eq!(texto_do_contador(&uma).as_deref(), Some("Falta 1 medida"));
        // "Conferir" conta: a trava gravada não casa mais e a medida tem de ser conferida de novo.
        let conferir = [cota(e), cota(k)];
        assert_eq!(
            texto_do_contador(&conferir).as_deref(),
            Some("Faltam 2 medidas")
        );
        let so_conferir = [cota(c), cota(k)];
        assert_eq!(
            texto_do_contador(&so_conferir).as_deref(),
            Some("Falta 1 medida")
        );
        let zero = [cota(c), cota(f)];
        assert_eq!(
            texto_do_contador(&zero).as_deref(),
            Some("Medidas conferidas")
        );
        // Sala conferida mais um eixo (parede solta, estimada): nada a confirmar, e o contador fica desligado.
        let sala_e_eixo = [cota(f), cota(c), par_de_eixo(e)];
        assert_eq!(
            texto_do_contador(&sala_e_eixo).as_deref(),
            Some("Nada a confirmar")
        );
        assert_eq!(
            frase_do_fim(&sala_e_eixo),
            "Não falta nenhuma medida para confirmar. As que estão em cinza são de parede solta e não podem ser travadas."
        );
        assert_eq!(frase_do_fim(&zero), "Todas as medidas foram conferidas.");
        assert_eq!(texto_do_contador(&[]), None);
        let so_eixo = [par_de_eixo(e), par_de_eixo(e)];
        assert_eq!(texto_do_contador(&so_eixo), None);
        assert!(falta_conferir(&cota(e).0, e));
        assert!(falta_conferir(&cota(k).0, k));
        assert!(!falta_conferir(&par_de_eixo(e).0, e));
        assert!(!falta_conferir(&cota(c).0, c));
    }

    /// Só a parede solta (eixo) é "parede solta"; a aresta que não pode ser travada (sem cômodo, ou de cômodo sem
    /// edição) é "esta medida". A faixa do fim pede a frase longa só quando todas as estimadas que sobram são de eixo.
    #[test]
    fn frase_da_parede_solta_so_para_o_eixo() {
        let a = Some(Id::novo());
        let (e, f) = (Situacao::Estimada, Situacao::Conferida);
        let longa = "Não falta nenhuma medida para confirmar. As que estão em cinza são de parede solta e não podem ser travadas.";
        let curta = "Não falta nenhuma medida para confirmar. As que estão em cinza não podem ser travadas.";
        let sem_comodo = || par(None, (0.0, 0.0), (1000.0, 0.0), (0.0, 1.0), e);
        let sem_edicao = || {
            let (mut cota, _) = par(a, (0.0, 0.0), (1000.0, 0.0), (0.0, 1.0), e);
            cota.editavel = false;
            (cota, e)
        };
        let eixo = || par_de_eixo(e);
        assert_eq!(
            frase_da_situacao(&sem_comodo().0, e),
            Some("Esta medida vale, mas não pode ser travada aqui.")
        );
        assert_eq!(
            frase_da_situacao(&sem_edicao().0, e),
            Some("Esta medida vale, mas não pode ser travada aqui.")
        );
        assert_eq!(
            frase_da_situacao(&eixo().0, e),
            Some("Parede solta: a medida vale, mas não pode ser travada.")
        );
        assert_eq!(frase_do_fim(&[eixo(), par_de_eixo(f)]), longa);
        assert_eq!(frase_do_fim(&[eixo(), f_de(a, f)]), longa);
        assert_eq!(frase_do_fim(&[sem_comodo(), par_de_eixo(f)]), curta);
        assert_eq!(frase_do_fim(&[sem_edicao(), f_de(a, f)]), curta);
        // Mistura: uma estimada que não é de eixo basta para a frase curta.
        assert_eq!(frase_do_fim(&[eixo(), sem_comodo(), f_de(a, f)]), curta);
        assert_eq!(
            frase_do_fim(&[f_de(a, f), f_de(a, f)]),
            "Todas as medidas foram conferidas."
        );
    }

    /// Uma aresta de cômodo, com a situação dada (a trava combina com ela, como em `par`).
    fn f_de(comodo: Option<Id<modelo::Comodo>>, situacao: Situacao) -> (Cota, Situacao) {
        par(comodo, (0.0, 0.0), (1000.0, 0.0), (0.0, 1.0), situacao)
    }

    #[test]
    fn proxima_da_a_volta_no_comodo_e_depois_vai_ao_vizinho() {
        let a = Some(Id::novo());
        let b = Some(Id::novo());
        let n = (0.0, 1.0);
        let (e, c) = (Situacao::Estimada, Situacao::Calculada);
        let mut cotas = vec![
            par(a, (0.0, 0.0), (1000.0, 0.0), n, e),
            par(a, (0.0, 100.0), (1000.0, 100.0), n, e),
            par(b, (0.0, 200.0), (1000.0, 200.0), n, e),
            par(a, (0.0, 300.0), (1000.0, 300.0), n, c),
            par(b, (0.0, 400.0), (1000.0, 400.0), n, e),
        ];
        // Depois da 1 (do cômodo A), a próxima do A é a 0, que vem dando a volta.
        assert_eq!(proxima_a_conferir(&cotas, Some(1)), Some(0));
        cotas[0].0.trava = Trava::Travada;
        cotas[0].1 = Situacao::Conferida;
        // Depois da 0, a 1 é a próxima do mesmo cômodo.
        assert_eq!(proxima_a_conferir(&cotas, Some(0)), Some(1));
        cotas[1].0.trava = Trava::Travada;
        cotas[1].1 = Situacao::Conferida;
        // O A não tem mais nada: vai ao vizinho B, a partir de depois da 1.
        assert_eq!(proxima_a_conferir(&cotas, Some(1)), Some(2));
    }

    #[test]
    fn proxima_sem_ponto_de_partida_e_a_primeira() {
        let a = Some(Id::novo());
        let n = (0.0, 1.0);
        let cotas = [
            par(a, (0.0, 0.0), (1000.0, 0.0), n, Situacao::Conferida),
            par(a, (0.0, 100.0), (1000.0, 100.0), n, Situacao::Calculada),
            par(a, (0.0, 200.0), (1000.0, 200.0), n, Situacao::Estimada),
            par(a, (0.0, 300.0), (1000.0, 300.0), n, Situacao::Estimada),
        ];
        assert_eq!(proxima_a_conferir(&cotas, None), Some(2));
        assert_eq!(proxima_a_conferir(&cotas[..2], None), None);
        assert_eq!(proxima_a_conferir(&[], None), None);
        // Um índice que não existe na lista vale como "sem ponto de partida".
        assert_eq!(proxima_a_conferir(&cotas, Some(9)), Some(2));
    }

    #[test]
    fn confirmada_e_achada_mesmo_depois_de_andar() {
        let a = Some(Id::novo());
        let b = Some(Id::novo());
        let n = (0.0, 1.0);
        let antiga = par(a, (0.0, 0.0), (2850.0, 0.0), n, Situacao::Estimada).0;
        let mut longe = par(a, (1500.0, 0.0), (4350.0, 0.0), n, Situacao::Conferida);
        longe.0.valor = 2850.3;
        let mut perto = par(a, (1000.0, 40.0), (3850.0, 40.0), n, Situacao::Conferida);
        perto.0.valor = 2850.2;
        let mut outro_comodo = par(b, (0.0, 0.0), (2850.0, 0.0), n, Situacao::Conferida);
        outro_comodo.0.valor = 2850.0;
        let virada = par(
            a,
            (0.0, 0.0),
            (2850.0, 0.0),
            (0.0, -1.0),
            Situacao::Conferida,
        );
        let outra_medida = par(a, (0.0, 0.0), (2900.0, 0.0), n, Situacao::Conferida);
        let lista = [outro_comodo, longe, perto, virada, outra_medida];
        // A de meio mais perto da antiga é a 2 (tem 2850,2), mesmo a 1 também batendo.
        assert_eq!(achar_confirmada(&lista, &antiga, 2850.0), Some(2));
        assert_eq!(achar_confirmada(&lista, &antiga, 2900.0), Some(4));
        assert_eq!(achar_confirmada(&lista, &antiga, 2700.0), None);
    }

    #[test]
    fn camera_so_muda_se_a_cota_nao_cabe() {
        let tela = Tela {
            largura: 1000.0,
            altura: 500.0,
        };
        let camera = Camera {
            centro: PontoPlanta::novo(0.0, 0.0),
            px_por_mm: 0.1,
        };
        let n = (0.0, 1.0);
        let a = Some(Id::novo());
        // Cabe: 2000 mm são 200 px no centro da folha.
        let dentro = par(a, (-1000.0, 0.0), (1000.0, 0.0), n, Situacao::Estimada).0;
        assert_eq!(camera_para_a_cota(&dentro, camera, tela), None);
        // Não cabe: a cota sai da folha, e a câmera passa a estar centrada nela, na mesma escala.
        let fora = par(a, (4500.0, 0.0), (5500.0, 0.0), n, Situacao::Estimada).0;
        let centrada =
            camera_para_a_cota(&fora, camera, tela).expect("a cota fora da folha move a câmera");
        assert_eq!(centrada.centro.x, 5000.0);
        assert_eq!(centrada.px_por_mm, 0.1);
        // Maior que a folha: a câmera enquadra a cota inteira.
        let grande = par(a, (0.0, 0.0), (8000.0, 0.0), n, Situacao::Estimada).0;
        let apertada = Camera {
            centro: PontoPlanta::novo(0.0, 0.0),
            px_por_mm: 0.2,
        };
        let enquadrada = camera_para_a_cota(&grande, apertada, tela)
            .expect("a cota maior que a folha move a câmera");
        assert!(caixa_cabe_na_tela(grande.de, grande.ate, enquadrada, tela));
    }

    #[test]
    fn frases_da_situacao() {
        let a = Some(Id::novo());
        let n = (0.0, 1.0);
        let (pode, _) = par(a, (0.0, 0.0), (1000.0, 0.0), n, Situacao::Estimada);
        let eixo = par_de_eixo(Situacao::Estimada).0;
        assert_eq!(
            frase_da_situacao(&pode, Situacao::Estimada),
            Some("Ainda não conferida. Meça e confirme.")
        );
        assert_eq!(
            frase_da_situacao(&eixo, Situacao::Estimada),
            Some("Parede solta: a medida vale, mas não pode ser travada.")
        );
        assert_eq!(
            frase_da_situacao(&pode, Situacao::Calculada),
            Some("Calculada pelas medidas já conferidas.")
        );
        assert_eq!(
            frase_da_situacao(&pode, Situacao::Conferida),
            Some("Medida conferida.")
        );
        assert_eq!(frase_da_situacao(&pode, Situacao::Conferir), None);
    }

    #[test]
    fn proxima_pega_a_conferir_quando_so_ela_falta() {
        let a = Some(Id::novo());
        let n = (0.0, 1.0);
        let (c, k) = (Situacao::Calculada, Situacao::Conferir);
        // Só a do meio (trava que não casa mais) falta: é ela a próxima, a partir de qualquer ponto de partida.
        let lista = [
            par(a, (0.0, 0.0), (1000.0, 0.0), n, c),
            par(a, (0.0, 0.0), (1000.0, 0.0), n, k),
            par(a, (0.0, 0.0), (1000.0, 0.0), n, c),
        ];
        assert_eq!(proxima_a_conferir(&lista, None), Some(1));
        assert_eq!(proxima_a_conferir(&lista, Some(0)), Some(1));
        assert_eq!(proxima_a_conferir(&lista, Some(2)), Some(1));
    }

    #[test]
    fn aplicar_cedo_demais_so_nos_500_ms_da_proxima() {
        // Nenhuma abertura sozinha: a pessoa abriu, então "Aplicar" vale.
        assert!(!aplicar_cedo_demais(None, 1_000.0));
        // Aberta sozinha: 0, 499 ms e 500 ms depois. Só antes de 500 ms é cedo.
        assert!(aplicar_cedo_demais(Some(1_000.0), 1_000.0));
        assert!(aplicar_cedo_demais(Some(1_000.0), 1_499.0));
        assert!(!aplicar_cedo_demais(Some(1_000.0), 1_500.0));
        // Relógio que voltou: a diferença é negativa, e não conta como espera.
        assert!(!aplicar_cedo_demais(Some(1_000.0), 999.0));
        assert_eq!(ESPERA_DA_PROXIMA_MS, 500.0);
    }

    #[test]
    fn proxima_em_pe_fica_inteira_e_fora_do_painel() {
        // Folha em pé, 788 x 858 px, escala 0,1 px/mm, câmera em (0, 0).
        let em_pe = Tela {
            largura: 788.0,
            altura: 858.0,
        };
        let camera = Camera {
            centro: PontoPlanta::novo(0.0, 0.0),
            px_por_mm: 0.1,
        };
        let a = Some(Id::novo());
        // Cota horizontal de 4000 mm com o meio em (0, 0): cabe, mas o painel cobre o valor. A câmera nova
        // mantém a escala e centra o meio em (394, 143) da folha, no terço de cima.
        let horizontal = par(
            a,
            (-2000.0, 0.0),
            (2000.0, 0.0),
            (0.0, 1.0),
            Situacao::Estimada,
        )
        .0;
        let nova = camera_para_a_cota(&horizontal, camera, em_pe)
            .expect("o painel cobre o valor: a câmera muda");
        assert_eq!(nova.px_por_mm, 0.1);
        assert!(nova.centro.x.abs() < 1e-6, "centro x: {}", nova.centro.x);
        assert!(
            (nova.centro.y + 2860.0).abs() < 1e-6,
            "centro y: {}",
            nova.centro.y
        );
        let texto = texto_da_cota_na_folha(&horizontal, nova, em_pe);
        assert!(!painel_cobre(texto, em_pe));
        assert!(caixa_cabe_na_tela(
            horizontal.de,
            horizontal.ate,
            nova,
            em_pe
        ));

        // Cota vertical de 4000 mm com o meio em (0, 0): a câmera vai para (2626,67; 0) e o meio cai em
        // (131,33; 429), no terço da esquerda.
        let vertical = par(
            a,
            (0.0, -2000.0),
            (0.0, 2000.0),
            (1.0, 0.0),
            Situacao::Estimada,
        )
        .0;
        let nova = camera_para_a_cota(&vertical, camera, em_pe)
            .expect("o painel cobre o valor: a câmera muda");
        assert_eq!(nova.px_por_mm, 0.1);
        assert!(
            (nova.centro.x - 2626.666).abs() < 0.01,
            "centro x: {}",
            nova.centro.x
        );
        assert!(nova.centro.y.abs() < 1e-6, "centro y: {}", nova.centro.y);
        let texto = texto_da_cota_na_folha(&vertical, nova, em_pe);
        assert!(!painel_cobre(texto, em_pe));
    }

    #[test]
    fn proxima_deitada_que_cabe_nunca_mexe_na_camera() {
        // Folha deitada, 1146 x 546 px. O painel fica sempre do lado oposto ao valor, então, com a cota cabendo,
        // a câmera não muda em nenhum ponto da grade de 20 px.
        let deitada = Tela {
            largura: 1146.0,
            altura: 546.0,
        };
        let camera = Camera {
            centro: PontoPlanta::novo(0.0, 0.0),
            px_por_mm: 0.1,
        };
        let a = Some(Id::novo());
        for x in (20..=1126).step_by(20) {
            for y in (20..=526).step_by(20) {
                // Cota de 300 mm (30 px) cujo meio cai no ponto (x, y) da folha.
                let meio_x = (f64::from(x) - deitada.largura / 2.0) / camera.px_por_mm;
                let meio_y = (deitada.altura / 2.0 - f64::from(y)) / camera.px_por_mm;
                let cota = par(
                    a,
                    (meio_x - 150.0, meio_y),
                    (meio_x + 150.0, meio_y),
                    (0.0, 1.0),
                    Situacao::Estimada,
                )
                .0;
                assert_eq!(
                    camera_para_a_cota(&cota, camera, deitada),
                    None,
                    "a câmera mudou com a cota no ponto ({x}, {y})"
                );
            }
        }
    }

    #[test]
    fn proxima_no_retangulo_de_verdade() {
        use croqui::criar::{Onde, Pincel, criar_paredes, projeto_novo};
        use croqui::medidas;

        let (mut projeto, _ambiente, nivel) = projeto_novo("Retangulo");
        let onde = Onde {
            ambiente: None,
            nivel: Some(nivel),
        };
        let contorno = [
            PontoPlanta::novo(0.0, 0.0),
            PontoPlanta::novo(4000.0, 0.0),
            PontoPlanta::novo(4000.0, 3000.0),
            PontoPlanta::novo(0.0, 3000.0),
            PontoPlanta::novo(0.0, 0.0),
        ];
        criar_paredes(
            &mut projeto,
            &contorno,
            1.0,
            50.0,
            onde,
            &Pincel::default(),
            &BTreeSet::new(),
        )
        .expect("o retângulo vira paredes");

        // Quatro cotas, todas estimadas: confirmar uma resolve a oposta (4 -> 2 -> 0).
        let antes = medidas::cotas_com_situacao(&projeto, nivel);
        assert_eq!(
            texto_do_contador(&antes).as_deref(),
            Some("Faltam 4 medidas")
        );
        let primeira = proxima_a_conferir(&antes, None).expect("falta uma medida");
        let antiga = antes[primeira].0.clone();
        medidas::definir(
            &mut projeto,
            nivel,
            &antiga.alvo,
            antiga.valor,
            true,
            &BTreeSet::new(),
        )
        .expect("confirmar com o valor que já está");

        let depois = medidas::cotas_com_situacao(&projeto, nivel);
        assert_eq!(
            texto_do_contador(&depois).as_deref(),
            Some("Faltam 2 medidas")
        );
        let confirmada = achar_confirmada(&depois, &antiga, antiga.valor)
            .expect("a medida confirmada é achada na lista nova");
        let segunda = proxima_a_conferir(&depois, Some(confirmada)).expect("falta a segunda");
        let cota2 = depois[segunda].0.clone();
        medidas::definir(
            &mut projeto,
            nivel,
            &cota2.alvo,
            cota2.valor,
            true,
            &BTreeSet::new(),
        )
        .expect("confirmar a segunda");

        let fim = medidas::cotas_com_situacao(&projeto, nivel);
        assert_eq!(
            texto_do_contador(&fim).as_deref(),
            Some("Medidas conferidas")
        );
        assert_eq!(proxima_a_conferir(&fim, Some(segunda)), None);
    }
}

#[cfg(test)]
mod testes_de_gestos {
    use super::*;

    #[test]
    fn frase_do_apagado_por_tipo() {
        assert_eq!(frase_do_apagado(None), "Parede apagada.");
        assert_eq!(
            frase_do_apagado(Some(TipoAbertura::Porta)),
            "Porta apagada."
        );
        assert_eq!(
            frase_do_apagado(Some(TipoAbertura::Janela)),
            "Janela apagada."
        );
        assert_eq!(frase_do_apagado(Some(TipoAbertura::Vao)), "Vão apagado.");
    }

    #[test]
    fn dica_dos_gestos_e_a_frase_da_tela() {
        assert_eq!(
            TEXTO_DOS_GESTOS,
            "Arco na parede vira porta, retângulo vira janela, rabisco apaga."
        );
    }

    #[test]
    fn ajuda_tem_quatro_linhas_na_ordem_da_tela() {
        let ordem: Vec<Desenho> = LINHAS_DA_AJUDA.iter().map(|l| l.desenho).collect();
        assert_eq!(
            ordem,
            vec![
                Desenho::Traco,
                Desenho::Arco,
                Desenho::Retangulo,
                Desenho::Rabisco
            ]
        );
        assert!(LINHAS_DA_AJUDA.iter().all(|l| !l.texto.is_empty()));
    }

    #[test]
    fn cada_desenho_da_ajuda_tem_gesto_em_caminho_svg() {
        for linha in LINHAS_DA_AJUDA.iter() {
            let (guia, gesto) = caminhos_do_desenho(linha.desenho);
            assert!(
                gesto.starts_with('M'),
                "{:?}: gesto sem M: {gesto}",
                linha.desenho
            );
            assert!(
                guia.is_empty() || guia.starts_with('M'),
                "{:?}: guia sem M: {guia}",
                linha.desenho
            );
        }
        // O traço não tem guia: o próprio gesto é o desenho.
        assert_eq!(caminhos_do_desenho(Desenho::Traco).0, "");
    }

    #[test]
    fn era_parede_so_vale_na_revisao_e_no_nivel_do_gesto() {
        let (a, b) = (Id::novo(), Id::novo());
        assert!(era_parede_vale(7, 7, Some(a), Some(a)));
        assert!(
            !era_parede_vale(7, 8, Some(a), Some(a)),
            "outra mudança tira o botão"
        );
        assert!(!era_parede_vale(7, 6, Some(a), Some(a)));
        assert!(
            !era_parede_vale(7, 7, Some(a), Some(b)),
            "trocar de nível tira o botão"
        );
        assert!(!era_parede_vale(7, 7, None, Some(a)));
        assert!(
            era_parede_vale(7, 7, None, None),
            "obra sem nível: o gesto e a folha ficam sem nível"
        );
    }

    #[test]
    fn ajuda_do_rabisco_diz_o_vaivem_de_cinco_passadas() {
        assert_eq!(
            LINHAS_DA_AJUDA[3].texto,
            "Rabisco (vaivém, 5 passadas ou mais) sobre a parede ou a abertura: apaga."
        );
    }
}

#[cfg(test)]
mod testes_de_a_conferir {
    use super::*;
    use croqui::itens::{self, ModeloDeAbertura};
    use modelo::{Ambiente, Etiqueta, Fase, LadoPorta, LadoReferencia};

    /// Sala de 4000 x 3000 (interior) com quatro paredes; devolve o projeto e o nível.
    fn sala() -> (Projeto, Id<Nivel>) {
        let p = PontoPlanta::novo;
        let trechos = [
            (p(-75.0, -75.0), p(4075.0, -75.0)),
            (p(4075.0, -75.0), p(4075.0, 3075.0)),
            (p(4075.0, 3075.0), p(-75.0, 3075.0)),
            (p(-75.0, 3075.0), p(-75.0, -75.0)),
        ];
        let mut projeto = Projeto::novo("teste");
        let nivel = Id::novo();
        let ambiente = Id::novo();
        projeto
            .transacao("montar", |tx| {
                tx.inserir_com_id(
                    nivel,
                    Nivel {
                        nome: "Térreo".into(),
                        elevacao: 0.0,
                        pe_direito: 2700.0,
                        ordem: 0,
                        etiquetas: vec![],
                    },
                )?;
                tx.inserir_com_id(
                    ambiente,
                    Ambiente {
                        nome: "Ambiente".into(),
                        pe_direito: 2700.0,
                        ordem: 0,
                        nivel: Some(nivel),
                        etiquetas: vec![],
                        codigo: 0,
                    },
                )?;
                for (inicio, fim) in trechos {
                    tx.inserir(Parede {
                        ambiente,
                        nivel: None,
                        inicio,
                        fim,
                        espessura: 150.0,
                        altura: 2700.0,
                        lado_referencia: LadoReferencia::Centro,
                        fase: Fase::Existente,
                        etiquetas: vec![],
                        material_face_esquerda: None,
                        material_face_direita: None,
                    });
                }
                Ok(())
            })
            .expect("sala de teste");
        (projeto, nivel)
    }

    /// Insere a abertura pelo `itens::inserir_abertura`, no toque (2000, 0), na parede de baixo.
    fn inserir(projeto: &mut Projeto, nivel: Id<Nivel>, modelo: &ModeloDeAbertura) -> Id<Abertura> {
        itens::inserir_abertura(
            projeto,
            nivel,
            PontoPlanta::novo(2000.0, 0.0),
            200.0,
            modelo,
            LadoPorta::Esquerda,
            Fase::Existente,
        )
        .expect("abertura de teste")
        .0
    }

    fn marca(projeto: &Projeto, nome: &str) -> Id<Etiqueta> {
        projeto
            .etiquetas()
            .iter()
            .find(|(_, e)| e.nome == nome)
            .map(|(id, _)| id)
            .expect("marca A DEFINIR")
    }

    #[test]
    fn porta_recem_inserida_esta_a_conferir() {
        let (mut projeto, nivel) = sala();
        let porta = inserir(&mut projeto, nivel, &ModeloDeAbertura::porta());
        assert!(abertura_a_conferir(&projeto, porta));
    }

    #[test]
    fn com_as_marcas_tiradas_nao_esta_mais_a_conferir() {
        let (mut projeto, nivel) = sala();
        let janela = inserir(&mut projeto, nivel, &ModeloDeAbertura::janela());
        assert!(abertura_a_conferir(&projeto, janela));
        projeto
            .transacao("confirmar", |tx| {
                tx.alterar(janela, |a| a.etiquetas.clear())
            })
            .expect("tirar as marcas");
        assert!(!abertura_a_conferir(&projeto, janela));
    }

    #[test]
    fn abertura_que_nao_existe_nao_esta_a_conferir() {
        let (projeto, _) = sala();
        assert!(!abertura_a_conferir(&projeto, Id::novo()));
    }

    #[test]
    fn so_a_marca_do_peitoril_tambem_conta() {
        let (mut projeto, nivel) = sala();
        let janela = inserir(&mut projeto, nivel, &ModeloDeAbertura::janela());
        let altura = marca(&projeto, ETIQUETA_A_DEFINIR_ALTURA);
        projeto
            .transacao("tirar a marca da altura", |tx| {
                tx.alterar(janela, |a| a.etiquetas.retain(|e| *e != altura))
            })
            .expect("tirar a marca da altura");
        assert!(abertura_a_conferir(&projeto, janela));
    }
}
