//! A folha do croqui no iPad (T1, PR 5a): a câmera, as tolerâncias pelo zoom, a grade, a máquina de
//! entrada (caneta, dedo e mouse) e os níveis. Sem `web_sys`: a folha (`tela/folha.rs`) só traduz os
//! eventos do navegador para estas funções e desenha o que elas devolvem; por isso tudo aqui roda e
//! testa no Linux.
//!
//! Convenções: o mundo está em mm, com Y para cima (como o `modelo`); a tela, em pixels da folha, com Y
//! para baixo. A câmera guarda o centro (mm do mundo, no centro da folha) e a escala em pixels por mm.

use std::collections::BTreeSet;

use cad2d::vistas::{Escopo, ParametrosVista, gerar_planta, para_svg};
use modelo::{Id, Nivel, Parede, PontoPlanta, Projeto};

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

fn limitar_escala(escala: f64) -> f64 {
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
/// - cancelar (`pointercancel`) desiste do traço.
#[derive(Debug)]
pub struct Entrada {
    contatos: Vec<Contato>,
    ignorados: BTreeSet<i32>,
    traco: Option<Traco>,
    navegacao: Option<Navegacao>,
    caneta: Option<i32>,
    dedo_desenha: bool,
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
        }
    }

    /// Liga ou desliga "Desenhar com o dedo". Vale para os próximos contatos.
    pub fn definir_dedo_desenha(&mut self, ligado: bool) {
        self.dedo_desenha = ligado;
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
        acoes.extend(self.comecar_traco(id, Tipo::Caneta, ponto, quadro.agora));
        acoes
    }

    fn pressionar_mouse(&mut self, id: i32, ponto: Ponto, quadro: Quadro) -> Vec<Acao> {
        let mut acoes = Vec::new();
        self.desistir_do_traco(&mut acoes);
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
            None if self.dedo_desenha => {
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
        let toque =
            !contato.em_gesto && contato.maximo < TOQUE_PX && quadro.agora - contato.t0 < TOQUE_MS;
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
pub fn texto_da_dica(dedo_desenha: bool) -> &'static str {
    if dedo_desenha {
        "Desenhe as paredes com a caneta ou o dedo. Elas saem retas."
    } else {
        "Desenhe as paredes com a caneta. Elas saem retas."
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
    for (id, parede) in projeto.paredes().iter() {
        if nivel_da_parede_na_folha(projeto, id) != nivel {
            continue;
        }
        let meia = parede.espessura / 2.0;
        for p in [parede.inicio, parede.fim] {
            let (minimo, maximo) = caixa.get_or_insert((p, p));
            minimo.x = minimo.x.min(p.x - meia);
            minimo.y = minimo.y.min(p.y - meia);
            maximo.x = maximo.x.max(p.x + meia);
            maximo.y = maximo.y.max(p.y + meia);
        }
    }
    caixa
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

pub fn planta_do_nivel(projeto: &Projeto, nivel: Option<Id<Nivel>>) -> Option<PlantaDoCroqui> {
    let parametros = ParametrosVista {
        cotas: false,
        ..ParametrosVista::default()
    };
    let mut vista = gerar_planta(projeto, Escopo::Nivel(nivel), &parametros);
    if vista.paredes == 0 {
        return None;
    }
    let svg = para_svg(&mut vista.documento, 50.0);
    let (x, y, largura, altura) = caixa_do_viewbox(&svg)?;
    let sem_fundo: String = svg
        .lines()
        .filter(|linha| !linha.trim_start().starts_with("<rect "))
        .collect::<Vec<_>>()
        .join("\n");
    Some(PlantaDoCroqui {
        url: crate::planta::url_do_svg(&sem_fundo),
        x,
        y,
        largura,
        altura,
        formas: contar_formas(&sem_fundo),
    })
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
            texto_da_dica(false),
            "Desenhe as paredes com a caneta. Elas saem retas."
        );
        assert_eq!(
            texto_da_dica(true),
            "Desenhe as paredes com a caneta ou o dedo. Elas saem retas."
        );
    }
}
