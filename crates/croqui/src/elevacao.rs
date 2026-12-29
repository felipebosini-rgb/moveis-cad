//! Elevação: a parede vista de frente, como quem está em pé no cômodo a vê.
//!
//! Uma parede tem início, fim e `lado_referencia` escolhidos por quem a desenhou. Quem está no
//! cômodo não vê nada disso: vê um canto esquerdo e mede dali. Por isso toda distância deste
//! módulo é `x`: milímetros a partir do canto esquerdo interno da face, visto de dentro do
//! cômodo. O arquivo guarda `s`: milímetros ao longo do eixo da parede, desde o `inicio` dela.
//!
//! A conta, com `N` a normal da face para dentro do cômodo e `r = (−N.y, N.x)` a direita de quem
//! olha: `E` é a ponta da face com menor projeção em `r`; `largura = |D − E|`; para cada parede
//! da face, `crescente = u·r > 0` e `origem = (inicio − E)·r`, o `x` do início da parede.
//!
//! Exemplo: a cozinha tem x de 0 a 4000, e a parede de baixo vai de x = −75 para leste (`s`
//! cresce para o leste). Quem está na cozinha olha para o sul e tem o oeste à direita. Uma porta
//! de 800 com a borda oeste em x = 400 do mundo tem `posicao` 475 (a borda mais perto do início
//! da parede). Como a parede não cresce para a direita de quem olha, `origem` é 4075, e a porta
//! fica a `origem − posicao − largura` = 4075 − 475 − 800 = **2800** do canto esquerdo da
//! cozinha. Um ponto a 300 mm desse canto fica em `s` = 4075 − 300 = **3775**.
//! Do corredor, embaixo da parede (E = (0, −150)), a mesma porta fica a **400** do canto
//! esquerdo, e o ponto a 300 mm fica em `s` = 300 − (−75) = 375. A porta é a mesma nos dois lados,
//! mas os pontos são dois, um de cada lado: cada lado só enxerga o seu (o da cozinha está em
//! `s` = 3775, o do corredor em `s` = 375).
//!
//! Em tela, a elevação do `cad2d` desta parede é `Olhar::ParaEsquerda` se `crescente` (o `x` é
//! `h + origem`) e `Olhar::ParaDireita` se não (`x = h + origem − comprimento`).
//!
//! O caminho da tubulação de um ponto de parede é gravado como sentido da parede (`inicio` ou
//! `fim`), e a tela precisa dele como quem olha o vê: esquerda, direita, cima e baixo. `na_face`
//! e `na_parede` convertem entre os dois; `trocar_de_parede` troca `inicio` por `fim` quando o
//! ponto muda de parede e o `crescente` dela muda. As curvas são medidas na face, por
//! `faixas_do_ponto`.

use modelo::{
    Abertura, ApoioDoPonto, CaminhoDoCano, Comodo, ETIQUETA_A_DEFINIR_ALTURA,
    ETIQUETA_A_DEFINIR_PE_DIREITO, ETIQUETA_A_DEFINIR_PEITORIL, Etiqueta, Fase, Id, LadoReferencia,
    Nivel, Parede, Ponto, PontoPlanta, Projeto, Registro, SentidoAbertura, SentidoDoCano,
    TipoAbertura, TipoDeFolha, TipoDePonto, TrechoDoCano, motivo_de_cano_invalido,
};

use crate::itens::{
    ALTURA_DA_ABERTURA, LARGURA_DA_ABERTURA, MSG_RECUSA, PEITORIL, conferir, conferir_topo,
    espaco_do_trecho, numero, ocupados_da_parede, rede_do_nivel, sentido_padrao, sobrepoe, sujeito,
    trecho_em, trocado,
};
use crate::medidas::{self, Alvo, Trava};
use crate::rede::Rede;

/// Tolerância, em mm, para um canto ou a reta de uma parede bater com a face (a de `medidas`).
const TOLERANCIA_DA_FACE: f64 = 0.5;
/// Sobreposição mínima, em mm, para uma parede (ou abertura, ou ponto) entrar na face.
const SOBREPOSICAO_MINIMA: f64 = 1.0;
/// Até quantos mm o toque pode ficar fora do trecho da parede do cômodo.
const ALCANCE_DO_TOQUE: f64 = 300.0;
/// Folga, em mm, nas comparações de posição.
const FOLGA: f64 = 1e-6;
/// Folga, em mm, da curva que termina na borda. A tela mostra uma casa decimal, então meio décimo
/// é a mesma medida: a curva até essa folga fora da face é presa à borda (não passa).
const FOLGA_DA_CURVA: f64 = 0.05;
/// Parede paralela à face quando `|u·r|` está a até isto de 1.
const PARALELA: f64 = 1e-6;
/// Normais iguais (produto acima de 1 menos isto) ou opostas (produto abaixo de menos 1 mais isto).
const NORMAIS: f64 = 1e-9;
/// Mensagem quando o alvo não bate com nenhuma face do nível.
const MSG_MUDOU: &str = "Essa parede mudou. Toque nela de novo.";

/// Qual face se vê de frente. Os cantos são os de quem olha: trocar um pelo outro é a face do
/// outro lado.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum AlvoDaFace {
    /// Um lado de um espaço fechado, visto de dentro.
    Aresta {
        esquerdo: PontoPlanta,
        direito: PontoPlanta,
    },
    /// Trecho de parede sem espaço fechado de nenhum lado, visto do lado de referência. Cantos no
    /// eixo.
    Solta {
        parede: Id<Parede>,
        esquerdo: PontoPlanta,
        direito: PontoPlanta,
    },
}

/// A face de frente: a parede como quem está no cômodo a vê.
#[derive(Clone, Debug, PartialEq)]
pub struct Face {
    pub alvo: AlvoDaFace,
    pub nivel: Id<Nivel>,
    /// `None` na parede solta e no espaço fechado que ainda não é um cômodo do projeto.
    pub comodo: Option<Id<Comodo>>,
    pub largura: f64,
    pub pe_direito: f64,
    /// Em ordem de `x0` (empate: `Id`).
    pub paredes: Vec<ParedeDaFace>,
    /// Em ordem de `distancia` (empate: `Id`), como os pontos.
    pub aberturas: Vec<AberturaDaFace>,
    pub pontos: Vec<PontoDaFace>,
}

/// Uma parede da face. A elevação do `cad2d` desta parede é `Olhar::ParaEsquerda` se `crescente`
/// (`x = h + origem`) e `Olhar::ParaDireita` se não (`x = h + origem − comprimento`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ParedeDaFace {
    pub parede: Id<Parede>,
    /// O trecho da face que esta parede cobre, já limitado a `0..=largura`.
    pub x0: f64,
    pub x1: f64,
    pub altura: f64,
    pub comprimento: f64,
    /// `x` do início da parede (pode ser negativo ou passar da largura).
    pub origem: f64,
    pub crescente: bool,
    /// Se o `lado_referencia` dos pontos desta face nesta parede é `true`.
    pub referencia: bool,
}

impl ParedeDaFace {
    /// `x` de um ponto do eixo, a `s` mm do início da parede.
    pub fn x_do_eixo(&self, s: f64) -> f64 {
        if self.crescente {
            self.origem + s
        } else {
            self.origem - s
        }
    }

    /// `s` (mm do início da parede) de um ponto de `x` da face.
    pub fn eixo_do_x(&self, x: f64) -> f64 {
        if self.crescente {
            x - self.origem
        } else {
            self.origem - x
        }
    }

    /// `distancia` (borda esquerda da abertura, do canto esquerdo da face) de uma abertura com
    /// `posicao` (a borda mais perto do início da parede) e `largura`.
    pub fn distancia_da_abertura(&self, posicao: f64, largura: f64) -> f64 {
        if self.crescente {
            self.origem + posicao
        } else {
            self.origem - posicao - largura
        }
    }

    /// `posicao` da abertura, o inverso de [`ParedeDaFace::distancia_da_abertura`].
    pub fn posicao_da_abertura(&self, distancia: f64, largura: f64) -> f64 {
        if self.crescente {
            distancia - self.origem
        } else {
            self.origem - distancia - largura
        }
    }
}

/// Porta, janela ou vão da face. `distancia` é do canto esquerdo da face à borda esquerda da
/// abertura.
#[derive(Clone, Debug, PartialEq)]
pub struct AberturaDaFace {
    pub id: Id<Abertura>,
    pub parede: Id<Parede>,
    pub tipo: TipoAbertura,
    pub fase: Fase,
    pub distancia: f64,
    pub largura: f64,
    pub altura: f64,
    pub peitoril: f64,
    pub altura_a_definir: bool,
    pub peitoril_a_definir: bool,
}

/// Ponto de instalação da face. `altura` é do piso acabado do nível; `None` é "a definir" (nunca
/// preenchida aqui).
#[derive(Clone, Debug, PartialEq)]
pub struct PontoDaFace {
    pub id: Id<Ponto>,
    pub parede: Id<Parede>,
    pub tipo: TipoDePonto,
    pub fase: Fase,
    pub distancia: f64,
    pub altura: Option<f64>,
    /// Caminhos da tubulação deste ponto, como a face os mostra, na ordem do primeiro lado (cima,
    /// baixo, esquerda, direita). Vazio quando não há caminho gravado.
    pub cano: Vec<CaminhoNaFace>,
}

/// Para onde um trecho da tubulação vai, visto por quem olha a face (não o sentido gravado).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LadoDoTrecho {
    Cima,
    Baixo,
    Esquerda,
    Direita,
}

impl LadoDoTrecho {
    /// `true` para cima e baixo (trecho em pé); `false` para esquerda e direita (deitado).
    pub const fn em_pe(self) -> bool {
        matches!(self, LadoDoTrecho::Cima | LadoDoTrecho::Baixo)
    }
}

/// Um trecho visto na face. `comprimento` é em mm; `None` no último (vai até a borda) e no trecho
/// que falta a medida.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TrechoNaFace {
    pub lado: LadoDoTrecho,
    pub comprimento: Option<f64>,
}

/// Um caminho: os trechos, a partir do ponto. O último vai até a borda e não tem medida.
pub type CaminhoNaFace = Vec<TrechoNaFace>;

/// Como um trecho termina na face.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FimDoTrecho {
    /// Termina numa curva dentro da face (ou exatamente na borda).
    Curva,
    /// Último trecho: vai até a borda.
    Borda,
    /// Falta a medida: vai até a borda e o caminho para aqui.
    Falta,
    /// A curva ficaria fora da face: vai até a borda e o caminho para aqui.
    Passa,
}

/// Um trecho no lugar: `x` do canto esquerdo da face, `y` do piso, em mm.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TrechoDaFaixa {
    pub lado: LadoDoTrecho,
    pub de: (f64, f64),
    pub ate: (f64, f64),
    pub fim: FimDoTrecho,
    /// Onde a curva fica: mm do piso no trecho em pé, mm do canto esquerdo no deitado. `Some` em
    /// `Curva` e em `Passa` (aí pode ser negativa ou passar da face); `None` em `Borda` e `Falta`.
    pub curva: Option<f64>,
}

/// O caminho da tubulação de um ponto, na face.
#[derive(Clone, Debug, PartialEq)]
pub enum FaixasDoPonto {
    /// O ponto não tem altura: não há de onde partir.
    SemAltura,
    /// O ponto está fora da face: não há lugar certo de onde partir.
    ForaDaFace,
    /// Uma lista de trechos por caminho, na ordem de `PontoDaFace::cano`.
    Faixas(Vec<Vec<TrechoDaFaixa>>),
}

/// Vetor de `de` até `ate`, em mm.
fn vetor(de: PontoPlanta, ate: PontoPlanta) -> (f64, f64) {
    (ate.x - de.x, ate.y - de.y)
}

fn produto(a: (f64, f64), b: (f64, f64)) -> f64 {
    a.0 * b.0 + a.1 * b.1
}

/// Direita de quem olha, dada a normal `N` para dentro do cômodo.
fn direita(normal: (f64, f64)) -> (f64, f64) {
    (-normal.1, normal.0)
}

fn perto(a: PontoPlanta, b: PontoPlanta) -> bool {
    (a.x - b.x).hypot(a.y - b.y) <= TOLERANCIA_DA_FACE
}

fn altura_da_parede(projeto: &Projeto, parede: Id<Parede>) -> f64 {
    projeto.obter(parede).map_or(0.0, |p| p.altura)
}

/// Um lado do nível: uma face de cômodo ou de espaço fechado, ou um trecho solto.
#[derive(Clone, Debug)]
struct Lado {
    /// `Some` no trecho solto, com a parede dele.
    solta: Option<Id<Parede>>,
    comodo: Option<Id<Comodo>>,
    normal: (f64, f64),
    e: PontoPlanta,
    d: PontoPlanta,
    largura: f64,
    paredes: Vec<ParedeDaFace>,
}

impl Lado {
    fn alvo(&self) -> AlvoDaFace {
        match self.solta {
            Some(parede) => AlvoDaFace::Solta {
                parede,
                esquerdo: self.e,
                direito: self.d,
            },
            None => AlvoDaFace::Aresta {
                esquerdo: self.e,
                direito: self.d,
            },
        }
    }

    /// `x` de um ponto da planta nesta face.
    fn x_do_ponto(&self, p: PontoPlanta) -> f64 {
        produto(vetor(self.e, p), direita(self.normal))
    }
}

/// Cotas seguidas que se juntam numa face só.
struct Grupo {
    comodo: Option<Id<Comodo>>,
    normal: (f64, f64),
    pontos: Vec<PontoPlanta>,
}

/// Canto esquerdo e direito de uma face, dados os pontos dela e a normal para dentro.
fn cantos(pontos: &[PontoPlanta], normal: (f64, f64)) -> Option<(PontoPlanta, PontoPlanta)> {
    if pontos.iter().any(|p| !p.x.is_finite() || !p.y.is_finite()) {
        return None;
    }
    let r = direita(normal);
    let x = |p: &PontoPlanta| p.x * r.0 + p.y * r.1;
    let e = *pontos.iter().min_by(|a, b| x(a).total_cmp(&x(b)))?;
    let d = *pontos.iter().max_by(|a, b| x(a).total_cmp(&x(b)))?;
    Some((e, d))
}

/// Par de grupos a juntar: mesmo cômodo, mesma normal e uma ponta em comum. Limite: dois espaços
/// sem cômodo (`None` nos dois) cujos cantos coincidem a até 0,5 mm também se juntam.
fn par_para_juntar(grupos: &[Grupo]) -> Option<(usize, usize)> {
    for (i, a) in grupos.iter().enumerate() {
        for (j, b) in grupos.iter().enumerate().skip(i + 1) {
            let mesma_normal = produto(a.normal, b.normal) > 1.0 - NORMAIS;
            let ponta_comum = a
                .pontos
                .iter()
                .any(|p| b.pontos.iter().any(|q| perto(*p, *q)));
            if a.comodo == b.comodo && mesma_normal && ponta_comum {
                return Some((i, j));
            }
        }
    }
    None
}

/// Paredes da rede que estão na face de `normal` com canto `e` e `largura`: paralelas, com a face
/// do lado do cômodo (ou o eixo) a até meio mm da reta da aresta, e cobrindo mais de 1 mm dela.
fn paredes_da_face(
    projeto: &Projeto,
    rede: &Rede,
    normal: (f64, f64),
    e: PontoPlanta,
    largura: f64,
) -> Vec<ParedeDaFace> {
    let r = direita(normal);
    let mut paredes: Vec<ParedeDaFace> = rede
        .paredes()
        .iter()
        .filter_map(|w| {
            if (produto(w.direcao, r).abs() - 1.0).abs() > PARALELA {
                return None;
            }
            let n = w.normal();
            let mais = produto(n, normal) > 0.0;
            let (lo, hi) = w.faixa_do_corpo();
            let off = if mais { hi } else { lo };
            let dist_eixo = produto(vetor(e, w.inicio), normal);
            let dist_face = dist_eixo + off * produto(n, normal);
            if dist_face.abs() > TOLERANCIA_DA_FACE && dist_eixo.abs() > TOLERANCIA_DA_FACE {
                return None;
            }
            let ta = produto(vetor(e, w.inicio), r);
            let tb = produto(vetor(e, w.fim), r);
            let x0 = ta.min(tb).max(0.0);
            let x1 = ta.max(tb).min(largura);
            if x1 - x0 <= SOBREPOSICAO_MINIMA {
                return None;
            }
            Some(ParedeDaFace {
                parede: w.id,
                x0,
                x1,
                altura: altura_da_parede(projeto, w.id),
                comprimento: w.comprimento,
                origem: ta,
                crescente: produto(w.direcao, r) > 0.0,
                referencia: mais == (w.lado != LadoReferencia::Direito),
            })
        })
        .collect();
    paredes.sort_by(|a, b| a.x0.total_cmp(&b.x0).then(a.parede.cmp(&b.parede)));
    paredes
}

/// Todos os lados do nível, com as cotas seguidas juntas. Os trechos soltos vêm depois.
fn lados_do_nivel(projeto: &Projeto, nivel: Id<Nivel>) -> Vec<Lado> {
    let rede = rede_do_nivel(projeto, nivel);
    let cotas = medidas::medidas_da_planta(projeto, nivel);
    let mut grupos: Vec<Grupo> = cotas
        .iter()
        .filter(|c| matches!(c.alvo, Alvo::Aresta { .. }) && c.trava != Trava::Conferir)
        .map(|c| Grupo {
            comodo: c.comodo,
            normal: c.normal,
            pontos: vec![c.de, c.ate],
        })
        .collect();
    while let Some((i, j)) = par_para_juntar(&grupos) {
        let outro = grupos.remove(j);
        grupos[i].pontos.extend(outro.pontos);
    }

    let mut lados = Vec::new();
    for g in &grupos {
        let Some((e, d)) = cantos(&g.pontos, g.normal) else {
            continue;
        };
        let largura = (d.x - e.x).hypot(d.y - e.y);
        let paredes = paredes_da_face(projeto, &rede, g.normal, e, largura);
        lados.push(Lado {
            solta: None,
            comodo: g.comodo,
            normal: g.normal,
            e,
            d,
            largura,
            paredes,
        });
    }
    for c in &cotas {
        let Alvo::Eixo { parede, .. } = &c.alvo else {
            continue;
        };
        let Some(w) = rede.parede(*parede) else {
            continue;
        };
        let n = w.normal();
        let normal = if w.lado == LadoReferencia::Direito {
            (-n.0, -n.1)
        } else {
            n
        };
        let Some((e, d)) = cantos(&[c.de, c.ate], normal) else {
            continue;
        };
        let largura = (d.x - e.x).hypot(d.y - e.y);
        lados.push(Lado {
            solta: Some(*parede),
            comodo: None,
            normal,
            e,
            d,
            largura,
            paredes: vec![ParedeDaFace {
                parede: *parede,
                x0: 0.0,
                x1: largura,
                altura: altura_da_parede(projeto, *parede),
                comprimento: w.comprimento,
                origem: produto(vetor(e, w.inicio), direita(normal)),
                crescente: produto(w.direcao, direita(normal)) > 0.0,
                referencia: true,
            }],
        });
    }
    lados
}

/// O lado cujos dois cantos batem com os do alvo (até 0,5 mm, esquerdo com esquerdo). Aresta só
/// casa com aresta; solta só com a mesma parede.
fn bate(lado: &Lado, alvo: &AlvoDaFace) -> bool {
    let (parede, esquerdo, direito) = match *alvo {
        AlvoDaFace::Aresta { esquerdo, direito } => (None, esquerdo, direito),
        AlvoDaFace::Solta {
            parede,
            esquerdo,
            direito,
        } => (Some(parede), esquerdo, direito),
    };
    lado.solta == parede && perto(lado.e, esquerdo) && perto(lado.d, direito)
}

/// Pé-direito da face: o efetivo do cômodo, ou a maior altura das paredes sem cômodo.
fn montar_face(projeto: &Projeto, nivel: Id<Nivel>, lado: &Lado) -> Face {
    let pe_direito = lado
        .comodo
        .and_then(|c| projeto.pe_direito_efetivo(c))
        .unwrap_or_else(|| lado.paredes.iter().map(|p| p.altura).fold(0.0, f64::max));

    let mut aberturas: Vec<AberturaDaFace> = Vec::new();
    for (id, ab) in projeto.aberturas().iter() {
        for pw in lado.paredes.iter().filter(|p| p.parede == ab.parede) {
            let (a, b) = (
                pw.x_do_eixo(ab.posicao),
                pw.x_do_eixo(ab.posicao + ab.largura),
            );
            if a.max(b).min(pw.x1) - a.min(b).max(pw.x0) <= SOBREPOSICAO_MINIMA {
                continue;
            }
            aberturas.push(AberturaDaFace {
                id,
                parede: ab.parede,
                tipo: ab.tipo,
                fase: ab.fase,
                distancia: pw.distancia_da_abertura(ab.posicao, ab.largura),
                largura: ab.largura,
                altura: ab.altura,
                peitoril: ab.peitoril,
                altura_a_definir: projeto.campo_a_definir(&ab.etiquetas, ETIQUETA_A_DEFINIR_ALTURA),
                peitoril_a_definir: projeto
                    .campo_a_definir(&ab.etiquetas, ETIQUETA_A_DEFINIR_PEITORIL),
            });
        }
    }
    aberturas.sort_by(|a, b| a.distancia.total_cmp(&b.distancia).then(a.id.cmp(&b.id)));

    let mut pontos: Vec<PontoDaFace> = Vec::new();
    for (id, p) in projeto.pontos().iter() {
        let ApoioDoPonto::Parede {
            parede,
            posicao,
            lado_referencia,
        } = &p.apoio
        else {
            continue;
        };
        let Some(pw) = lado.paredes.iter().find(|pw| pw.parede == *parede) else {
            continue;
        };
        if pw.referencia != *lado_referencia {
            continue;
        }
        let x = pw.x_do_eixo(*posicao);
        if x < pw.x0 - FOLGA || x > pw.x1 + FOLGA {
            continue;
        }
        let mut cano = caminhos_na_face(&p.cano, pw.crescente);
        ordenar_caminhos(&mut cano);
        pontos.push(PontoDaFace {
            id,
            parede: *parede,
            tipo: p.tipo,
            fase: p.fase,
            distancia: x,
            altura: p.altura,
            cano,
        });
    }
    pontos.sort_by(|a, b| a.distancia.total_cmp(&b.distancia).then(a.id.cmp(&b.id)));

    Face {
        alvo: lado.alvo(),
        nivel,
        comodo: lado.comodo,
        largura: lado.largura,
        pe_direito,
        paredes: lado.paredes.clone(),
        aberturas,
        pontos,
    }
}

/// A face de frente de `alvo`, no nível. Se o alvo não bate com nenhum lado (cantos que mudaram,
/// `NaN`, parede que não existe), devolve `Err` e nada muda.
pub fn face(projeto: &Projeto, nivel: Id<Nivel>, alvo: &AlvoDaFace) -> Result<Face, String> {
    let lados = lados_do_nivel(projeto, nivel);
    let lado = lados
        .iter()
        .find(|l| bate(l, alvo))
        .ok_or_else(|| MSG_MUDOU.to_string())?;
    Ok(montar_face(projeto, nivel, lado))
}

/// Qual face se vê ao tocar a parede `parede` em `toque`. Ordem: o lado tocado com `x` a até 300
/// mm do trecho; depois o outro lado; depois o trecho solto que contém `s` (ou o mais perto).
/// Dentro de cada grupo, a menor distância ao trecho; empate, o menor `x0`; depois a ordem da lista.
pub fn face_no_toque(
    projeto: &Projeto,
    nivel: Id<Nivel>,
    parede: Id<Parede>,
    toque: PontoPlanta,
) -> Option<AlvoDaFace> {
    if !toque.x.is_finite() || !toque.y.is_finite() {
        return None;
    }
    let rede = rede_do_nivel(projeto, nivel);
    let w = rede.parede(parede)?;
    let n = w.normal();
    let rel = vetor(w.inicio, toque);
    let s = produto(rel, w.direcao);
    let d = produto(rel, n);
    let (lo, hi) = w.faixa_do_corpo();
    let tocado_e_mais = d >= (lo + hi) / 2.0;

    let lados = lados_do_nivel(projeto, nivel);
    // (índice do lado, falta, x0) do melhor candidato de cada grupo.
    let mut do_tocado: Option<(usize, f64, f64)> = None;
    let mut do_outro: Option<(usize, f64, f64)> = None;
    for (i, lado) in lados.iter().enumerate() {
        if lado.solta.is_some() {
            continue;
        }
        let Some(pw) = lado.paredes.iter().find(|p| p.parede == parede) else {
            continue;
        };
        let x = lado.x_do_ponto(toque);
        let falta = if x < pw.x0 {
            pw.x0 - x
        } else if x > pw.x1 {
            x - pw.x1
        } else {
            0.0
        };
        if falta > ALCANCE_DO_TOQUE {
            continue;
        }
        let grupo = if (produto(n, lado.normal) > 0.0) == tocado_e_mais {
            &mut do_tocado
        } else {
            &mut do_outro
        };
        let melhor = match grupo {
            None => true,
            Some((_, f, x0)) => falta < *f || (falta == *f && pw.x0 < *x0),
        };
        if melhor {
            *grupo = Some((i, falta, pw.x0));
        }
    }
    if let Some((i, _, _)) = do_tocado.or(do_outro) {
        return Some(lados[i].alvo());
    }

    // Trecho solto: o que contém `s`, ou o mais perto.
    let mut solta: Option<(usize, f64)> = None;
    for (i, lado) in lados.iter().enumerate() {
        if lado.solta != Some(parede) {
            continue;
        }
        let s0 = produto(vetor(w.inicio, lado.e), w.direcao);
        let s1 = produto(vetor(w.inicio, lado.d), w.direcao);
        let (a, b) = (s0.min(s1), s0.max(s1));
        let dist = if s < a {
            a - s
        } else if s > b {
            s - b
        } else {
            0.0
        };
        if solta.is_none_or(|(_, m)| dist < m) {
            solta = Some((i, dist));
        }
    }
    solta.map(|(i, _)| lados[i].alvo())
}

/// Trecho de `s` que a parede da face cobre (do menor ao maior).
fn trecho_em_s(p: &ParedeDaFace) -> (f64, f64) {
    let (a, b) = (p.eixo_do_x(p.x0), p.eixo_do_x(p.x1));
    (a.min(b), a.max(b))
}

/// A face do outro lado da parede: a de normal oposta que mais compartilha paredes com `alvo`
/// (mais de 1 mm, somado em `s`; empate, a ordem da lista). Trecho solto não tem outro lado.
pub fn outro_lado(projeto: &Projeto, nivel: Id<Nivel>, alvo: &AlvoDaFace) -> Option<AlvoDaFace> {
    if matches!(alvo, AlvoDaFace::Solta { .. }) {
        return None;
    }
    let lados = lados_do_nivel(projeto, nivel);
    let i = lados.iter().position(|l| bate(l, alvo))?;
    let a = &lados[i];
    let mut melhor: Option<(f64, usize)> = None;
    for (j, b) in lados.iter().enumerate() {
        if j == i || b.solta.is_some() || produto(a.normal, b.normal) >= -1.0 + NORMAIS {
            continue;
        }
        let total: f64 = a
            .paredes
            .iter()
            .filter_map(|pa| {
                let pb = b.paredes.iter().find(|pb| pb.parede == pa.parede)?;
                let (a0, a1) = trecho_em_s(pa);
                let (b0, b1) = trecho_em_s(pb);
                Some((a1.min(b1) - a0.max(b0)).max(0.0))
            })
            .sum();
        if total > SOBREPOSICAO_MINIMA && melhor.is_none_or(|(t, _)| total > t) {
            melhor = Some((total, j));
        }
    }
    melhor.map(|(_, j)| lados[j].alvo())
}

/// Pé-direito aceito, em mm. Pega o erro de digitar em centímetros (270).
const PE_DIREITO: (f64, f64) = (1000.0, 10_000.0);
/// Até quantos mm uma parede pode estar do pé-direito antigo e ainda contar como "na altura antiga".
const ALTURA_ANTIGA: f64 = 0.5;

/// O que a mudança do pé-direito fez com as paredes do cômodo.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct PeDireitoFeito {
    /// Paredes que mudaram de altura.
    pub ajustadas: usize,
    /// Paredes que já tinham outra altura de propósito (meia parede, por exemplo) e ficaram como estavam.
    pub mantidas: usize,
}

/// Uma parede do cômodo com a altura que ela ganha e as marcas "A DEFINIR" que saem dela.
struct MudancaDeParede {
    parede: Id<Parede>,
    antiga: f64,
    nova: f64,
    marcas: Vec<Id<Etiqueta>>,
}

impl MudancaDeParede {
    /// Se a transação precisa tocar na parede: muda a altura ou perde marca.
    fn muda(&self) -> bool {
        (self.nova - self.antiga).abs() > FOLGA || !self.marcas.is_empty()
    }
}

/// Nome da abertura no meio da frase da recusa.
fn nome_da_abertura(tipo: TipoAbertura) -> &'static str {
    match tipo {
        TipoAbertura::Porta => "porta",
        TipoAbertura::Janela => "janela",
        TipoAbertura::Vao => "vão",
    }
}

/// Junta até três itens da recusa; o resto vira "e mais N".
fn resumir(itens: &[String]) -> String {
    const MOSTRADOS: usize = 3;
    let mostrados = itens
        .iter()
        .take(MOSTRADOS)
        .cloned()
        .collect::<Vec<_>>()
        .join(", ");
    match itens.len().saturating_sub(MOSTRADOS) {
        0 => mostrados,
        resto => format!("{mostrados} e mais {resto}"),
    }
}

/// Cômodos que têm uma face com `parede`, de qualquer lado, sem repetir.
fn donos_da_parede(lados: &[Lado], parede: Id<Parede>) -> Vec<Id<Comodo>> {
    let mut donos: Vec<Id<Comodo>> = Vec::new();
    for lado in lados {
        if let Some(c) = lado.comodo
            && lado.paredes.iter().any(|p| p.parede == parede)
            && !donos.contains(&c)
        {
            donos.push(c);
        }
    }
    donos
}

/// Cômodos do nível que não aparecem em nenhum lado detectado (o contorno gravado deles não bate
/// mais com a planta) e são donos de `parede` pelo contorno gravado. Um lado do contorno gravado
/// de um desses cômodos conta quando:
/// 1. é paralelo à parede;
/// 2. o corpo da parede (de `lo` a `hi`, medido na normal `N` para dentro do cômodo, a partir do
///    lado) contém a reta do lado, ou ela está a no máximo uma espessura da parede dele;
/// 3. os lados que cumprem 1 e 2 cobrem, juntos, mais de 1 mm da parede (o trecho `T`);
/// 4. nenhum lado detectado com cômodo, com a mesma normal, tem a parede num trecho que cruza `T`
///    em mais de 1 mm: esse lado já tem dono de verdade, e o cômodo gravado é antigo.
///
/// Por que 2: a comum muda de 150 para 200 mm com o lado de referência parado. A face do corredor
/// anda 50 mm, e o contorno gravado dele (que ainda está a 150) fica dentro do corpo da parede, a
/// 50 mm da face nova. Se a folga fosse 0,5 mm, esse vizinho não contaria, e a comum baixaria.
///
/// Por que 4: a sala cresceu de 3000 para 3200 mm, e o cômodo gravado de 3000 ficou no mesmo
/// canto. O lado de baixo dele cai sobre a parede de baixo da sala, mas esse lado já tem o cômodo
/// da sala. Se contasse, a parede ficaria presa ao pé-direito velho (o "fantasma" que o Windows
/// deixa quando a pessoa detecta de novo).
fn donos_pelo_contorno_gravado(
    projeto: &Projeto,
    rede: &Rede,
    nivel: Id<Nivel>,
    lados: &[Lado],
    parede: Id<Parede>,
) -> Vec<Id<Comodo>> {
    let Some(w) = rede.parede(parede) else {
        return Vec::new();
    };
    let (lo, hi) = w.faixa_do_corpo();
    let esp = hi - lo;
    let n_parede = w.normal();
    let mut donos = Vec::new();
    for (id, c) in projeto.comodos().iter() {
        if c.nivel != nivel || lados.iter().any(|l| l.comodo == Some(id)) {
            continue;
        }
        let n = c.contorno.len();
        if n < 3 {
            continue;
        }
        let area: f64 = (0..n)
            .map(|i| {
                let (a, b) = (c.contorno[i], c.contorno[(i + 1) % n]);
                a.x * b.y - b.x * a.y
            })
            .sum();
        if !area.is_finite() || area == 0.0 {
            continue;
        }
        // Área positiva: o contorno anda no sentido anti-horário, e a normal para dentro é a
        // esquerda de cada lado (e a direita, se a área for negativa).
        let sinal = area.signum();
        // Os lados que cumprem 1 e 2: o trecho deles em `s` da parede e a normal do lado.
        let mut candidatos: Vec<((f64, f64), (f64, f64))> = Vec::new();
        for i in 0..n {
            let (a, b) = (c.contorno[i], c.contorno[(i + 1) % n]);
            let (dx, dy) = (b.x - a.x, b.y - a.y);
            let comprimento = dx.hypot(dy);
            if !comprimento.is_finite() || comprimento < 1.0 {
                continue;
            }
            let direcao = (dx / comprimento, dy / comprimento);
            let normal = (sinal * -dy / comprimento, sinal * dx / comprimento);
            if (produto(w.direcao, direcao).abs() - 1.0).abs() > PARALELA {
                continue;
            }
            let do_lado = produto(vetor(a, w.inicio), normal);
            let k = produto(n_parede, normal);
            let (p, q) = (do_lado + lo * k, do_lado + hi * k);
            if !(p.min(q) - esp <= 0.0 && 0.0 <= p.max(q) + esp) {
                continue;
            }
            let sa = produto(vetor(w.inicio, a), w.direcao);
            let sb = produto(vetor(w.inicio, b), w.direcao);
            let (s0, s1) = (sa.min(sb).max(0.0), sa.max(sb).min(w.comprimento));
            if s1 > s0 {
                candidatos.push(((s0, s1), normal));
            }
        }
        // Para cada normal, o trecho T dos lados dela tem de passar de 1 mm, e nenhum lado detectado
        // com cômodo, com a mesma normal, pode ter a parede sobre T.
        let dono = candidatos.iter().any(|(_, normal)| {
            let intervalos: Vec<(f64, f64)> = candidatos
                .iter()
                .filter(|(_, m)| produto(*m, *normal) > 1.0 - PARALELA)
                .map(|(iv, _)| *iv)
                .collect();
            let t = juntar_trechos(intervalos);
            let tamanho: f64 = t.iter().map(|(a, b)| b - a).sum();
            tamanho > SOBREPOSICAO_MINIMA
                && !lados.iter().any(|l| {
                    l.comodo.is_some()
                        && produto(l.normal, *normal) > 1.0 - PARALELA
                        && l.paredes.iter().any(|pw| {
                            pw.parede == parede && {
                                let (s_a, s_b) = (pw.eixo_do_x(pw.x0), pw.eixo_do_x(pw.x1));
                                mm_sobre(&t, s_a.min(s_b), s_a.max(s_b)) > SOBREPOSICAO_MINIMA
                            }
                        })
                })
        });
        if dono {
            donos.push(id);
        }
    }
    donos
}

/// União de intervalos em `s`, em ordem e sem sobreposição.
fn juntar_trechos(mut intervalos: Vec<(f64, f64)>) -> Vec<(f64, f64)> {
    intervalos.sort_by(|a, b| a.0.total_cmp(&b.0));
    let mut juntos: Vec<(f64, f64)> = Vec::new();
    for (a, b) in intervalos {
        match juntos.last_mut() {
            Some(ultimo) if a <= ultimo.1 => ultimo.1 = ultimo.1.max(b),
            _ => juntos.push((a, b)),
        }
    }
    juntos
}

/// Quantos mm de `[a, b]` estão dentro de `t` (intervalos já juntados).
fn mm_sobre(t: &[(f64, f64)], a: f64, b: f64) -> f64 {
    t.iter()
        .map(|(t0, t1)| (b.min(*t1) - a.max(*t0)).max(0.0))
        .sum()
}

/// Aberturas da parede que passam de `altura_nova`, por posição (empate: `Id`).
fn aberturas_que_passam(projeto: &Projeto, parede: Id<Parede>, altura_nova: f64) -> Vec<String> {
    let mut passam: Vec<(f64, Id<Abertura>, String)> = projeto
        .aberturas()
        .iter()
        .filter(|(_, a)| a.parede == parede && a.peitoril + a.altura > altura_nova + FOLGA)
        .map(|(id, a)| {
            (
                a.posicao,
                id,
                format!(
                    "{} de {} mm (até {} mm)",
                    nome_da_abertura(a.tipo),
                    numero(a.largura),
                    numero(a.peitoril + a.altura)
                ),
            )
        })
        .collect();
    passam.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)));
    passam.into_iter().map(|(_, _, texto)| texto).collect()
}

/// Pontos da parede (de qualquer lado) com altura acima de `altura_nova`, por posição (empate: `Id`).
fn pontos_da_parede_que_passam(
    projeto: &Projeto,
    parede: Id<Parede>,
    altura_nova: f64,
) -> Vec<String> {
    let mut passam: Vec<(f64, Id<Ponto>, String)> = projeto
        .pontos()
        .iter()
        .filter_map(|(id, p)| {
            let ApoioDoPonto::Parede {
                parede: onde,
                posicao,
                ..
            } = &p.apoio
            else {
                return None;
            };
            let h = p.altura?;
            if *onde != parede || h <= altura_nova + FOLGA {
                return None;
            }
            Some((*posicao, id, texto_do_ponto(p.tipo, h)))
        })
        .collect();
    passam.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)));
    passam.into_iter().map(|(_, _, texto)| texto).collect()
}

/// Pontos de piso ou forro do cômodo acima de `valor`, por `Id`.
fn pontos_de_piso_e_forro_que_passam(
    projeto: &Projeto,
    comodo: Id<Comodo>,
    valor: f64,
) -> Vec<String> {
    let mut passam: Vec<(Id<Ponto>, String)> = projeto
        .pontos()
        .iter()
        .filter_map(|(id, p)| {
            let (ApoioDoPonto::Piso { comodo: onde, .. }
            | ApoioDoPonto::Forro { comodo: onde, .. }) = &p.apoio
            else {
                return None;
            };
            let h = p.altura?;
            if *onde != comodo || h <= valor + FOLGA {
                return None;
            }
            Some((id, texto_do_ponto(p.tipo, h)))
        })
        .collect();
    passam.sort_by_key(|a| a.0);
    passam.into_iter().map(|(_, texto)| texto).collect()
}

/// "tomada alta (a 2300 mm)".
fn texto_do_ponto(tipo: TipoDePonto, altura: f64) -> String {
    format!("{} (a {} mm)", tipo.nome().to_lowercase(), numero(altura))
}

/// Define o pé-direito do cômodo da face `alvo`, em mm. Paredes que estavam na altura antiga do
/// cômodo acompanham o valor, sem baixar uma parede que um vizinho mais alto ainda pede. Se uma
/// parede que baixa teria abertura ou ponto acima do valor novo, ou o forro do cômodo passaria
/// dele, recusa e o projeto fica como estava. Uma transação.
pub fn definir_pe_direito(
    projeto: &mut Projeto,
    nivel: Id<Nivel>,
    alvo: &AlvoDaFace,
    valor: f64,
) -> Result<(PeDireitoFeito, Registro), String> {
    conferir("O pé-direito", valor, PE_DIREITO)?;
    let fa = face(projeto, nivel, alvo)?;
    let comodo = match (fa.comodo, fa.alvo) {
        (Some(c), _) => c,
        (None, AlvoDaFace::Solta { .. }) => {
            return Err(
                "Esta parede está solta: não há cômodo para gravar o pé-direito.".to_owned(),
            );
        }
        (None, AlvoDaFace::Aresta { .. }) => {
            return Err(
                "O contorno deste espaço não bate com nenhum cômodo do projeto: não dá para gravar o pé-direito dele."
                    .to_owned(),
            );
        }
    };
    let pe_antigo = projeto
        .pe_direito_efetivo(comodo)
        .ok_or_else(|| MSG_RECUSA.to_owned())?;
    let lados = lados_do_nivel(projeto, nivel);
    let rede = rede_do_nivel(projeto, nivel);

    // Paredes do cômodo, uma vez cada, na ordem em que as faces dele as dão.
    let mut do_comodo: Vec<ParedeDaFace> = Vec::new();
    for lado in lados.iter().filter(|l| l.comodo == Some(comodo)) {
        for pw in &lado.paredes {
            if !do_comodo.iter().any(|q| q.parede == pw.parede) {
                do_comodo.push(*pw);
            }
        }
    }

    let mut feito = PeDireitoFeito::default();
    let mut mudancas: Vec<MudancaDeParede> = Vec::new();
    for pw in &do_comodo {
        let mut donos = donos_da_parede(&lados, pw.parede);
        for c in donos_pelo_contorno_gravado(projeto, &rede, nivel, &lados, pw.parede) {
            if !donos.contains(&c) {
                donos.push(c);
            }
        }
        let maior_antigo = donos
            .iter()
            .filter_map(|c| projeto.pe_direito_efetivo(*c))
            .fold(f64::MIN, f64::max);
        let tinha_a_altura_antiga = (pw.altura - pe_antigo).abs() <= ALTURA_ANTIGA
            || (pw.altura - maior_antigo).abs() <= ALTURA_ANTIGA;
        if !tinha_a_altura_antiga {
            feito.mantidas += 1;
            continue;
        }
        // O maior entre o valor e o pé-direito dos outros donos: a parede comum não baixa
        // abaixo do vizinho que é mais alto.
        let nova = donos
            .iter()
            .filter(|c| **c != comodo)
            .filter_map(|c| projeto.pe_direito_efetivo(*c))
            .fold(valor, f64::max);
        // A marca "A DEFINIR: altura" sai só da parede que fica exatamente no valor.
        let marcas = match projeto.obter(pw.parede) {
            Some(p) if nova == valor => {
                projeto.marcas_a_definir(&p.etiquetas, &[ETIQUETA_A_DEFINIR_ALTURA])
            }
            _ => Vec::new(),
        };
        if (nova - pw.altura).abs() > FOLGA {
            feito.ajustadas += 1;
        }
        mudancas.push(MudancaDeParede {
            parede: pw.parede,
            antiga: pw.altura,
            nova,
            marcas,
        });
    }

    // Recusas, antes de gravar: forro do cômodo, depois o que passa das paredes que baixam.
    let topo_do_forro = projeto
        .forros()
        .iter()
        .filter(|(_, f)| f.comodo == comodo)
        .map(|(_, f)| f.altura + f.espessura)
        .fold(f64::MIN, f64::max);
    if topo_do_forro > valor {
        return Err(format!(
            "O forro deste cômodo vai até {} mm do piso. Baixe o forro no programa do Windows antes de usar o pé-direito de {} mm.",
            numero(topo_do_forro),
            numero(valor)
        ));
    }
    let baixam: Vec<&MudancaDeParede> = mudancas
        .iter()
        .filter(|m| m.nova < m.antiga - FOLGA)
        .collect();
    let mut passam: Vec<String> = Vec::new();
    for m in &baixam {
        passam.extend(aberturas_que_passam(projeto, m.parede, m.nova));
    }
    for m in &baixam {
        passam.extend(pontos_da_parede_que_passam(projeto, m.parede, m.nova));
    }
    passam.extend(pontos_de_piso_e_forro_que_passam(projeto, comodo, valor));
    if !passam.is_empty() {
        return Err(format!(
            "Não dá para usar o pé-direito de {} mm. Passam dele: {}. Corrija antes.",
            numero(valor),
            resumir(&passam)
        ));
    }

    // Nada a mudar: o cômodo já tem esse valor e nenhuma parede nem marca sai.
    let c = projeto.obter(comodo).ok_or_else(|| MSG_RECUSA.to_owned())?;
    let marcas_do_comodo = projeto.marcas_a_definir(&c.etiquetas, &[ETIQUETA_A_DEFINIR_PE_DIREITO]);
    let muda_comodo = c.pe_direito != Some(valor) || !marcas_do_comodo.is_empty();
    if !muda_comodo && !mudancas.iter().any(MudancaDeParede::muda) {
        return Err("Essa medida já é essa.".to_owned());
    }

    let (_, registro) = projeto
        .transacao("Definir pé-direito", |tx| {
            tx.alterar(comodo, |c| {
                c.pe_direito = Some(valor);
                c.etiquetas.retain(|e| !marcas_do_comodo.contains(e));
            })?;
            for m in mudancas.iter().filter(|m| m.muda()) {
                tx.alterar(m.parede, |p| {
                    p.altura = m.nova;
                    p.etiquetas.retain(|e| !m.marcas.contains(e));
                })?;
            }
            Ok(())
        })
        .map_err(|_| MSG_RECUSA.to_owned())?;
    Ok((feito, registro))
}

/// O que a pessoa digitou ou confirmou numa abertura. `None`: esse campo não foi tocado.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct MudancaDaAbertura {
    pub distancia: Option<f64>,
    pub largura: Option<f64>,
    pub altura: Option<f64>,
    pub peitoril: Option<f64>,
}

/// De que canto da face, de quem olha, a distância foi medida.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Canto {
    #[default]
    Esquerdo,
    Direito,
}

/// Como aplicar uma [`MudancaDaAbertura`].
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ModoDaMudanca {
    /// `Direito`: `MudancaDaAbertura::distancia` vai do canto direito da face à borda direita da abertura.
    pub canto: Canto,
    /// `true`: os valores entram e nenhuma marca "A DEFINIR" sai (a pessoa ainda não conferiu tudo).
    pub manter_marcas: bool,
}

/// A distância pedida, já lida: `esquerda` é a que vai para a abertura (do canto esquerdo da face);
/// `digitada` é a que a pessoa escreveu, do canto `canto`.
#[derive(Clone, Copy, Debug)]
struct DistanciaPedida {
    esquerda: f64,
    digitada: f64,
    canto: Canto,
}

/// Diferença, em mm, abaixo da qual duas medidas são a mesma (a de `itens`).
const MESMA_MEDIDA: f64 = 1e-9;

/// Duas medidas são a mesma se a diferença é de até `MESMA_MEDIDA`.
fn mesma(a: f64, b: f64) -> bool {
    (a - b).abs() <= MESMA_MEDIDA
}

/// Posição que está a menos de 1e-6 de um inteiro vira o inteiro. Nunca sai `-0`.
fn inteiro_se_perto(p: f64) -> f64 {
    let r = p.round();
    let p = if (p - r).abs() < FOLGA { r } else { p };
    if p == 0.0 { 0.0 } else { p }
}

/// Se `centro` cai no trecho da face (com a folga).
fn no_trecho(p: &ParedeDaFace, centro: f64) -> bool {
    centro >= p.x0 - FOLGA && centro <= p.x1 + FOLGA
}

/// Frase da distância que não cabe, com a faixa `lo`..`hi` já no `canto` pedido (do direito, a
/// faixa é a espelhada da do esquerdo). Porta e janela: "ela"; vão: "ele".
fn frase_da_distancia_no_canto(tipo: TipoAbertura, canto: Canto, lo: f64, hi: f64) -> String {
    let (coisa, pronome) = match tipo {
        TipoAbertura::Porta => ("a porta", "ela"),
        TipoAbertura::Janela => ("a janela", "ela"),
        TipoAbertura::Vao => ("o vão", "ele"),
    };
    // Inteiros que cabem: o menor para cima e o maior para baixo. Se não sobra nenhum (o trecho
    // livre cabe só entre dois números com vírgula), mostra os dois com uma casa decimal, sem
    // arredondar para dentro: o menor para baixo e o maior para cima.
    let (a, b) = ((lo - FOLGA).ceil(), (hi + FOLGA).floor());
    let (de, ate) = if a <= b {
        (numero(a + 0.0), numero(b + 0.0))
    } else {
        (
            uma_casa((lo * 10.0 + 1e-6).floor() / 10.0),
            uma_casa((hi * 10.0 - 1e-6).ceil() / 10.0),
        )
    };
    let lado = match canto {
        Canto::Esquerdo => "esquerdo",
        Canto::Direito => "direito",
    };
    format!(
        "Com essa distância {coisa} não cabe: neste trecho da parede, {pronome} pode ficar de {de} a {ate} mm do canto {lado}."
    )
}

/// Uma casa decimal, com vírgula, como a tela escreve.
fn uma_casa(v: f64) -> String {
    format!("{v:.1}").replace('.', ",")
}

/// Parede e posição (`posicao`, da borda mais perto do início da parede) de uma abertura cuja
/// distância ou largura mudou. A parede é a atual se o centro cai nela, senão a primeira da face em
/// que ele cai. A distância tem de caber no espaço útil do trecho; quem digitou a trena recebe o
/// número ou um aviso, e a abertura não é empurrada para onde cabe.
fn posicao_pedida(
    projeto: &Projeto,
    nivel: Id<Nivel>,
    fa: &Face,
    id: Id<Abertura>,
    atual: &Abertura,
    pedida: DistanciaPedida,
    largura: f64,
) -> Result<(ParedeDaFace, f64), String> {
    let distancia = pedida.esquerda;
    let centro = distancia + largura / 2.0;
    let dest = fa
        .paredes
        .iter()
        .find(|p| p.parede == atual.parede && no_trecho(p, centro))
        .or_else(|| fa.paredes.iter().find(|p| no_trecho(p, centro)))
        .copied();
    let Some(dest) = dest else {
        conferir("A distância", pedida.digitada, (0.0, fa.largura - largura))?;
        return Err("Não há parede nessa distância.".to_owned());
    };

    let rede = rede_do_nivel(projeto, nivel);
    let trecho = trecho_em(&rede, dest.parede, dest.eixo_do_x(centro))
        .ok_or_else(|| "Não há parede nessa distância.".to_owned())?;
    let espaco = espaco_do_trecho(&rede, trecho);
    let livre = (espaco.b - espaco.a).max(0.0);
    if livre + MESMA_MEDIDA < largura {
        return Err(format!(
            "{} de {} mm não cabe nesse trecho, que tem {} mm livres.",
            sujeito(atual.tipo),
            numero(largura),
            numero(livre)
        ));
    }
    // A distância que cabe vai de quando a abertura encosta no início do espaço até quando
    // encosta no fim. Arredonda o menor para cima e o maior para baixo.
    let pa = dest.distancia_da_abertura(espaco.a, largura);
    let pb = dest.distancia_da_abertura(espaco.b - largura, largura);
    let (lo, hi) = (pa.min(pb), pa.max(pb));
    if distancia < lo - FOLGA || distancia > hi + FOLGA {
        // Do canto direito, a faixa é a espelhada: a borda direita vai de `fa.largura - largura`
        // menos o fim da faixa até menos o começo.
        let (lo, hi) = match pedida.canto {
            Canto::Esquerdo => (lo, hi),
            Canto::Direito => (fa.largura - largura - hi, fa.largura - largura - lo),
        };
        return Err(frase_da_distancia_no_canto(
            atual.tipo,
            pedida.canto,
            lo,
            hi,
        ));
    }

    let ocupados = ocupados_da_parede(projeto, dest.parede, Some(id));
    let posicao = dest.posicao_da_abertura(distancia, largura);
    if sobrepoe(posicao, largura, &ocupados) {
        return Err("Essa posição fica sobre outra abertura da parede.".to_owned());
    }
    Ok((dest, inteiro_se_perto(posicao)))
}

/// Altera as medidas de uma abertura da face `alvo` (ou confirma a altura e o peitoril). A borda
/// esquerda de quem olha é a que fica: uma largura nova sem distância mantém a distância. Mudou de
/// parede com a `referencia` diferente, a porta inverte a dobradiça e o lado para onde abre, para
/// continuar abrindo para o mesmo lugar do mundo. Uma transação.
pub fn definir_abertura(
    projeto: &mut Projeto,
    nivel: Id<Nivel>,
    alvo: &AlvoDaFace,
    id: Id<Abertura>,
    mudanca: &MudancaDaAbertura,
) -> Result<Registro, String> {
    definir_abertura_com(projeto, nivel, alvo, id, mudanca, ModoDaMudanca::default())
}

/// [`definir_abertura`] com o modo: a distância pode ser medida do canto direito, e as marcas
/// "A DEFINIR" podem ficar (`manter_marcas`). Com `ModoDaMudanca::default()`, é a mesma conta.
pub fn definir_abertura_com(
    projeto: &mut Projeto,
    nivel: Id<Nivel>,
    alvo: &AlvoDaFace,
    id: Id<Abertura>,
    mudanca: &MudancaDaAbertura,
    modo: ModoDaMudanca,
) -> Result<Registro, String> {
    if mudanca.distancia.is_none()
        && mudanca.largura.is_none()
        && mudanca.altura.is_none()
        && mudanca.peitoril.is_none()
    {
        return Err("Digite uma medida.".to_owned());
    }
    let fa = face(projeto, nivel, alvo)?;
    let atual = projeto
        .aberturas()
        .obter(id)
        .cloned()
        .ok_or_else(|| "A abertura não existe mais.".to_owned())?;
    let na_face = fa
        .aberturas
        .iter()
        .find(|a| a.id == id)
        .ok_or_else(|| "Essa abertura não está nesta parede.".to_owned())?;

    // Só se confere o que a pessoa mudou: obra importada pode já passar do limite, e a correção
    // tem de passar.
    let largura = mudanca.largura.unwrap_or(atual.largura);
    let altura = mudanca.altura.unwrap_or(atual.altura);
    let peitoril = mudanca.peitoril.unwrap_or(atual.peitoril);
    if mudanca.largura.is_some() && !mesma(largura, atual.largura) {
        conferir("A largura da abertura", largura, LARGURA_DA_ABERTURA)?;
    }
    if mudanca.altura.is_some() && !mesma(altura, atual.altura) {
        conferir("A altura da abertura", altura, ALTURA_DA_ABERTURA)?;
    }
    if mudanca.peitoril.is_some() && !mesma(peitoril, atual.peitoril) {
        conferir("O peitoril", peitoril, PEITORIL)?;
    }

    // Com canto direito, a distância digitada é da borda direita da face à direita da abertura: a
    // conta é pela esquerda, com a largura nova. Sem distância digitada, o canto não tem efeito.
    let canto = if mudanca.distancia.is_some() {
        modo.canto
    } else {
        Canto::Esquerdo
    };
    let distancia_digitada = mudanca.distancia.unwrap_or(na_face.distancia);
    let distancia_pedida = match canto {
        Canto::Direito if distancia_digitada.is_finite() && distancia_digitada >= 0.0 => {
            fa.largura - distancia_digitada - largura
        }
        _ => distancia_digitada,
    };
    let distancia_mudou =
        mudanca.distancia.is_some() && !mesma(distancia_pedida, na_face.distancia);
    let largura_mudou = mudanca.largura.is_some() && !mesma(largura, atual.largura);
    // Mais larga que a face inteira não cabe em nenhuma parede dela: recusa antes de procurar a
    // parede, para a frase dizer o problema (e não uma faixa de distância que não existe). Só
    // quando a distância ou a largura mudou.
    if (distancia_mudou || largura_mudou) && largura > fa.largura + FOLGA {
        return Err(format!(
            "{} de {} mm não cabe nesta parede, que tem {} mm.",
            sujeito(atual.tipo),
            numero(largura),
            numero(fa.largura)
        ));
    }
    // Do canto direito, a distância digitada tem de ser um número de 0 para cima. Antes de converter,
    // recusa o que não é (a faixa é a do digitado, de 0 até o que sobra da face).
    if canto == Canto::Direito && !(distancia_digitada.is_finite() && distancia_digitada >= 0.0) {
        conferir(
            "A distância",
            distancia_digitada,
            (0.0, fa.largura - largura),
        )?;
    }

    let (dest, posicao) = if distancia_mudou || largura_mudou {
        let pedida = DistanciaPedida {
            esquerda: distancia_pedida,
            digitada: distancia_digitada,
            canto,
        };
        posicao_pedida(projeto, nivel, &fa, id, &atual, pedida, largura)?
    } else {
        let no_lugar = fa
            .paredes
            .iter()
            .find(|p| p.parede == atual.parede)
            .copied()
            .ok_or_else(|| "Essa abertura não está nesta parede.".to_owned())?;
        (no_lugar, atual.posicao)
    };
    // O topo só se confere se a abertura passa do que já passava, ou se a parede de destino é mais
    // baixa que a atual.
    let topo_passou = peitoril + altura > atual.peitoril + atual.altura + MESMA_MEDIDA;
    let parede_baixou = dest.altura < altura_da_parede(projeto, atual.parede) - MESMA_MEDIDA;
    if topo_passou || parede_baixou {
        conferir_topo(peitoril, altura, dest.altura)?;
    }

    let parede_nova = dest.parede;
    let mudou_de_parede = parede_nova != atual.parede;
    let referencia_mudou = mudou_de_parede
        && fa
            .paredes
            .iter()
            .find(|p| p.parede == atual.parede)
            .is_some_and(|p| p.referencia != dest.referencia);
    // Ao trocar de parede com a referência diferente, a abertura inverte a dobradiça e o lado para
    // onde abre, e continua abrindo para o mesmo lugar do mundo (como `criar.rs` faz). Sem sentido
    // gravado, só a porta de giro de uma folha tem padrão desenhado (o critério de `cad2d`): ganha o
    // padrão invertido. O resto continua sem sentido: o arquivo não diz para onde abre, e o app não
    // inventa.
    let giro_de_uma_folha = atual.tipo == TipoAbertura::Porta
        && atual
            .detalhe
            .as_ref()
            .is_none_or(|d| d.folha != TipoDeFolha::Correr && d.folhas < 2);
    let sentido = match atual.sentido {
        Some(s) if referencia_mudou => Some(invertido(s)),
        None if referencia_mudou && giro_de_uma_folha => Some(invertido(sentido_padrao())),
        outro => outro,
    };

    // A DEFINIR: o campo que foi digitado (ou confirmado) perde a marca, mesmo com valor igual.
    let mut campos: Vec<&str> = Vec::new();
    if mudanca.altura.is_some() {
        campos.push(ETIQUETA_A_DEFINIR_ALTURA);
    }
    if mudanca.peitoril.is_some() {
        campos.push(ETIQUETA_A_DEFINIR_PEITORIL);
    }
    // `manter_marcas`: os valores entram e nenhuma marca sai.
    let marcas = if modo.manter_marcas {
        Vec::new()
    } else {
        projeto.marcas_a_definir(&atual.etiquetas, &campos)
    };

    let muda = parede_nova != atual.parede
        || !mesma(posicao, atual.posicao)
        || !mesma(largura, atual.largura)
        || !mesma(altura, atual.altura)
        || !mesma(peitoril, atual.peitoril)
        || sentido != atual.sentido
        || !marcas.is_empty();
    if !muda {
        return Err("Essa medida já é essa.".to_owned());
    }

    let (_, registro) = projeto
        .transacao("Alterar porta/janela/vão", |tx| {
            tx.alterar(id, |a| {
                a.parede = parede_nova;
                a.posicao = posicao;
                a.largura = largura;
                a.altura = altura;
                a.peitoril = peitoril;
                a.sentido = sentido;
                a.etiquetas.retain(|e| !marcas.contains(e));
            })
        })
        .map_err(|_| MSG_RECUSA.to_owned())?;
    Ok(registro)
}

/// O sentido de uma abertura depois de trocar de parede com a referência diferente: a dobradiça
/// vai para o outro lado e a folha abre para o outro lado da referência.
fn invertido(s: SentidoAbertura) -> SentidoAbertura {
    SentidoAbertura {
        dobradica: trocado(s.dobradica),
        abre_para_referencia: !s.abre_para_referencia,
    }
}

/// Tipo que não fica na parede: não entra em ponto de parede.
fn tipo_de_parede(tipo: TipoDePonto) -> Result<(), String> {
    if matches!(tipo, TipoDePonto::LuzDeTeto | TipoDePonto::Ralo) {
        return Err(format!("{} não fica na parede.", tipo.nome()));
    }
    Ok(())
}

/// A parede da face que cobre `x` (com a folga). A `preferida`, se cobrir `x`, ganha; senão a
/// primeira da face.
fn parede_em_x(fa: &Face, x: f64, preferida: Option<Id<Parede>>) -> Option<ParedeDaFace> {
    let cobre = |p: &&ParedeDaFace| x >= p.x0 - FOLGA && x <= p.x1 + FOLGA;
    preferida
        .and_then(|id| fa.paredes.iter().find(|p| p.parede == id && cobre(p)))
        .or_else(|| fa.paredes.iter().find(cobre))
        .copied()
}

/// Distância de um ponto na face, de 0 a `largura`, com a folga de `FOLGA`: a largura que a tela
/// mostra é arredondada, e a digitada de volta tem de passar. A mensagem diz a largura.
fn conferir_distancia_na_face(distancia: f64, largura: f64) -> Result<(), String> {
    if distancia.is_finite() && distancia >= 0.0 && distancia <= largura + FOLGA {
        return Ok(());
    }
    conferir("A distância", distancia, (0.0, largura))
}

/// `s` (mm desde o início da parede) do ponto a `x` do canto esquerdo da face. Preso a
/// `0..=comprimento`; inteiro se está a 1e-6 de um inteiro.
fn posicao_no_eixo(pw: &ParedeDaFace, x: f64) -> f64 {
    inteiro_se_perto(pw.eixo_do_x(x).max(0.0).min(pw.comprimento))
}

/// Duas alturas de ponto são as mesmas; `None` só é igual a `None`.
fn mesma_altura(a: Option<f64>, b: Option<f64>) -> bool {
    match (a, b) {
        (Some(x), Some(y)) => mesma(x, y),
        (None, None) => true,
        _ => false,
    }
}

/// O que muda na altura de um ponto.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum AlturaDoPonto {
    #[default]
    Manter,
    Definir(f64),
    ADefinir,
}

/// O que a pessoa mudou num ponto. `distancia` é do canto `canto` da face ao centro do ponto.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct MudancaDoPonto {
    pub distancia: Option<f64>,
    pub canto: Canto,
    pub altura: AlturaDoPonto,
}

/// `x` (mm do canto esquerdo da face) de uma distância medida do `canto`. Do direito, é a largura
/// menos a distância, preso a 0 (a folga de `conferir_distancia_na_face` deixa passar 1e-6 a mais).
fn x_da_distancia(distancia: f64, canto: Canto, largura: f64) -> f64 {
    match canto {
        Canto::Esquerdo => distancia,
        Canto::Direito => (largura - distancia).max(0.0),
    }
}

/// Coloca um ponto de instalação na parede da face `alvo`, à `distancia` mm do canto esquerdo da
/// face. `altura` `None` fica `None`: nunca se inventa uma altura pelo tipo. Uma transação.
pub fn inserir_ponto(
    projeto: &mut Projeto,
    nivel: Id<Nivel>,
    alvo: &AlvoDaFace,
    tipo: TipoDePonto,
    distancia: f64,
    altura: Option<f64>,
) -> Result<(Id<Ponto>, Registro), String> {
    inserir_ponto_com(
        projeto,
        nivel,
        alvo,
        tipo,
        distancia,
        Canto::Esquerdo,
        altura,
    )
}

/// [`inserir_ponto`] com o canto de onde a `distancia` é medida: do canto direito da face, a
/// posição do ponto é a largura da face menos a distância. Uma transação.
pub fn inserir_ponto_com(
    projeto: &mut Projeto,
    nivel: Id<Nivel>,
    alvo: &AlvoDaFace,
    tipo: TipoDePonto,
    distancia: f64,
    canto: Canto,
    altura: Option<f64>,
) -> Result<(Id<Ponto>, Registro), String> {
    inserir_ponto_com_cano(projeto, nivel, alvo, tipo, distancia, canto, altura, &[])
}

/// [`inserir_ponto_com`] que grava também o caminho da tubulação, numa transação só ("Colocar
/// ponto"). O caminho é conferido como em [`definir_cano_do_ponto`]: se não serve, nada é gravado.
#[allow(clippy::too_many_arguments)]
pub fn inserir_ponto_com_cano(
    projeto: &mut Projeto,
    nivel: Id<Nivel>,
    alvo: &AlvoDaFace,
    tipo: TipoDePonto,
    distancia: f64,
    canto: Canto,
    altura: Option<f64>,
    cano: &[CaminhoNaFace],
) -> Result<(Id<Ponto>, Registro), String> {
    tipo_de_parede(tipo)?;
    let fa = face(projeto, nivel, alvo)?;
    conferir_distancia_na_face(distancia, fa.largura)?;
    let x = x_da_distancia(distancia, canto, fa.largura);
    let pw =
        parede_em_x(&fa, x, None).ok_or_else(|| "Não há parede nessa distância.".to_owned())?;
    if let Some(h) = altura {
        conferir("A altura", h, (0.0, pw.altura))?;
    }
    let gravado = cano_para_gravar(cano, pw.crescente)?;
    let ponto = Ponto {
        tipo,
        apoio: ApoioDoPonto::Parede {
            parede: pw.parede,
            posicao: posicao_no_eixo(&pw, x),
            lado_referencia: pw.referencia,
        },
        altura,
        cano: gravado,
        potencia_w: None,
        comandos: Vec::new(),
        circuito: None,
        observacao: String::new(),
        fase: Fase::Existente,
        etiquetas: Vec::new(),
    };
    projeto
        .transacao("Colocar ponto", |tx| Ok(tx.inserir(ponto)))
        .map_err(|_| MSG_RECUSA.to_owned())
}

/// Leva o ponto da face `alvo` para a `distancia` (mm do canto esquerdo da face). A parede atual
/// tem preferência se cobre o novo lugar; a parede nova tem de dar espaço à altura do ponto. Uma
/// transação.
pub fn mover_ponto(
    projeto: &mut Projeto,
    nivel: Id<Nivel>,
    alvo: &AlvoDaFace,
    id: Id<Ponto>,
    distancia: f64,
) -> Result<Registro, String> {
    let mudanca = MudancaDoPonto {
        distancia: Some(distancia),
        canto: Canto::Esquerdo,
        altura: AlturaDoPonto::Manter,
    };
    alterar_ponto_com(projeto, nivel, alvo, id, &mudanca, "Mover ponto")
}

/// Muda a distância e/ou a altura do ponto de parede `id` da face `alvo`, numa transação só. Sem
/// `distancia`, a parede, a posição e o lado ficam como estão gravados. A altura só é validada
/// quando muda: quando foi pedida ou quando a parede de destino é outra (uma correção só da
/// distância, na mesma parede, não a confere). O modelo garante o resto. Uma transação, de nome
/// "Alterar ponto".
pub fn alterar_ponto(
    projeto: &mut Projeto,
    nivel: Id<Nivel>,
    alvo: &AlvoDaFace,
    id: Id<Ponto>,
    mudanca: &MudancaDoPonto,
) -> Result<Registro, String> {
    alterar_ponto_com(projeto, nivel, alvo, id, mudanca, "Alterar ponto")
}

/// A conta de [`alterar_ponto`] e de [`mover_ponto`], com o nome da transação.
fn alterar_ponto_com(
    projeto: &mut Projeto,
    nivel: Id<Nivel>,
    alvo: &AlvoDaFace,
    id: Id<Ponto>,
    mudanca: &MudancaDoPonto,
    nome: &str,
) -> Result<Registro, String> {
    if mudanca.distancia.is_none() && mudanca.altura == AlturaDoPonto::Manter {
        return Err("Digite uma medida.".to_owned());
    }
    let atual = projeto
        .pontos()
        .obter(id)
        .cloned()
        .ok_or_else(|| "O ponto não existe mais.".to_owned())?;
    let fa = face(projeto, nivel, alvo)?;
    if !fa.pontos.iter().any(|p| p.id == id) {
        return Err("Esse ponto não está nesta parede.".to_owned());
    }
    let ApoioDoPonto::Parede {
        parede: parede_atual,
        posicao: posicao_atual,
        lado_referencia: lado_atual,
    } = atual.apoio
    else {
        return Err("Esse ponto não está nesta parede.".to_owned());
    };

    // Lugar novo: sem distância pedida, é o gravado.
    let (parede_nova, posicao_nova, lado_novo) = match mudanca.distancia {
        Some(distancia) => {
            conferir_distancia_na_face(distancia, fa.largura)?;
            let x = x_da_distancia(distancia, mudanca.canto, fa.largura);
            let pw = parede_em_x(&fa, x, Some(parede_atual))
                .ok_or_else(|| "Não há parede nessa distância.".to_owned())?;
            (pw.parede, posicao_no_eixo(&pw, x), pw.referencia)
        }
        None => (parede_atual, posicao_atual, lado_atual),
    };
    let mudou_de_parede = parede_nova != parede_atual;
    // Se a parede muda, o caminho da tubulação troca `inicio` por `fim` quando o `crescente` muda.
    // Na mesma parede ele não é tocado.
    let trocas = if mudou_de_parede {
        let de = fa
            .paredes
            .iter()
            .find(|w| w.parede == parede_atual)
            .copied()
            .ok_or_else(|| MSG_MUDOU.to_owned())?;
        let para = fa
            .paredes
            .iter()
            .find(|w| w.parede == parede_nova)
            .copied()
            .ok_or_else(|| MSG_MUDOU.to_owned())?;
        Some((de, para))
    } else {
        None
    };

    let (altura_nova, marcas) = match mudanca.altura {
        AlturaDoPonto::Manter => (atual.altura, Vec::new()),
        AlturaDoPonto::ADefinir => (None, Vec::new()),
        AlturaDoPonto::Definir(h) => (
            Some(h),
            projeto.marcas_a_definir(&atual.etiquetas, &[ETIQUETA_A_DEFINIR_ALTURA]),
        ),
    };
    let altura_pedida = matches!(mudanca.altura, AlturaDoPonto::Definir(_));
    if let Some(h) = altura_nova.filter(|_| altura_pedida || mudou_de_parede) {
        conferir("A altura", h, (0.0, altura_da_parede(projeto, parede_nova)))?;
    }

    // Mesma medida: a mesma parede, o mesmo lado, a mesma posição (a que a tela mostra), a mesma
    // altura e nenhuma marca a tirar.
    let mesmo_lugar =
        !mudou_de_parede && lado_novo == lado_atual && mesma(posicao_nova, posicao_atual);
    if mesmo_lugar && mesma_altura(altura_nova, atual.altura) && marcas.is_empty() {
        return Err("Essa medida já é essa.".to_owned());
    }
    let apoio = ApoioDoPonto::Parede {
        parede: parede_nova,
        posicao: posicao_nova,
        lado_referencia: lado_novo,
    };
    let (_, registro) = projeto
        .transacao(nome, |tx| {
            tx.alterar(id, |p| {
                p.apoio = apoio;
                p.altura = altura_nova;
                p.etiquetas.retain(|e| !marcas.contains(e));
                if let Some((de, para)) = &trocas {
                    trocar_de_parede(&mut p.cano, de, para);
                }
            })
        })
        .map_err(|_| MSG_RECUSA.to_owned())?;
    Ok(registro)
}

/// Define a altura do ponto, que tem de estar numa parede. `None` volta a ser "a definir". Definir
/// uma altura tira a marca "A DEFINIR" do ponto. Uma transação.
pub fn definir_altura_do_ponto(
    projeto: &mut Projeto,
    id: Id<Ponto>,
    altura: Option<f64>,
) -> Result<Registro, String> {
    let atual = projeto
        .pontos()
        .obter(id)
        .cloned()
        .ok_or_else(|| "O ponto não existe mais.".to_owned())?;
    let ApoioDoPonto::Parede { parede, .. } = atual.apoio else {
        return Err("Esse ponto não está numa parede.".to_owned());
    };
    if let Some(h) = altura {
        conferir("A altura", h, (0.0, altura_da_parede(projeto, parede)))?;
    }
    let marcas = if altura.is_some() {
        projeto.marcas_a_definir(&atual.etiquetas, &[ETIQUETA_A_DEFINIR_ALTURA])
    } else {
        Vec::new()
    };
    if mesma_altura(altura, atual.altura) && marcas.is_empty() {
        return Err("Essa medida já é essa.".to_owned());
    }
    let (_, registro) = projeto
        .transacao("Altura do ponto", |tx| {
            tx.alterar(id, |p| {
                p.altura = altura;
                p.etiquetas.retain(|e| !marcas.contains(e));
            })
        })
        .map_err(|_| MSG_RECUSA.to_owned())?;
    Ok(registro)
}

/// Apaga o ponto. Uma transação.
pub fn apagar_ponto(projeto: &mut Projeto, id: Id<Ponto>) -> Result<Registro, String> {
    if !projeto.pontos().contem(id) {
        return Err("O ponto não existe mais.".to_owned());
    }
    let (_, registro) = projeto
        .transacao("Apagar ponto", |tx| tx.remover_ponto_em_cascata(id))
        .map_err(|_| MSG_RECUSA.to_owned())?;
    Ok(registro)
}

/// Ordem do lado na lista de caminhos: cima, baixo, esquerda, direita.
fn ordem_do_lado(lado: LadoDoTrecho) -> u8 {
    match lado {
        LadoDoTrecho::Cima => 0,
        LadoDoTrecho::Baixo => 1,
        LadoDoTrecho::Esquerda => 2,
        LadoDoTrecho::Direita => 3,
    }
}

/// Põe os caminhos na ordem do primeiro lado (estável). O caminho vazio vai para o fim.
fn ordenar_caminhos(cano: &mut [CaminhoNaFace]) {
    cano.sort_by_key(|c| c.first().map_or(4, |t| ordem_do_lado(t.lado)));
}

/// O lado de quem olha que um sentido gravado ocupa. Se a parede cresce para a direita de quem
/// olha (`crescente`), o início dela está à esquerda e o fim à direita; se não cresce, o contrário.
fn na_face(sentido: SentidoDoCano, crescente: bool) -> LadoDoTrecho {
    match (sentido, crescente) {
        (SentidoDoCano::Cima, _) => LadoDoTrecho::Cima,
        (SentidoDoCano::Baixo, _) => LadoDoTrecho::Baixo,
        (SentidoDoCano::Inicio, true) | (SentidoDoCano::Fim, false) => LadoDoTrecho::Esquerda,
        (SentidoDoCano::Inicio, false) | (SentidoDoCano::Fim, true) => LadoDoTrecho::Direita,
    }
}

/// A inversa exata de [`na_face`]: o sentido gravado de um lado de quem olha.
fn na_parede(lado: LadoDoTrecho, crescente: bool) -> SentidoDoCano {
    match (lado, crescente) {
        (LadoDoTrecho::Cima, _) => SentidoDoCano::Cima,
        (LadoDoTrecho::Baixo, _) => SentidoDoCano::Baixo,
        (LadoDoTrecho::Esquerda, true) | (LadoDoTrecho::Direita, false) => SentidoDoCano::Inicio,
        (LadoDoTrecho::Esquerda, false) | (LadoDoTrecho::Direita, true) => SentidoDoCano::Fim,
    }
}

/// O caminho gravado de uma parede (com `crescente`), visto pela face, sem reordenar.
fn caminhos_na_face(cano: &[CaminhoDoCano], crescente: bool) -> Vec<CaminhoNaFace> {
    cano.iter()
        .map(|caminho| {
            caminho
                .trechos
                .iter()
                .map(|t| TrechoNaFace {
                    lado: na_face(t.sentido, crescente),
                    comprimento: t.comprimento,
                })
                .collect()
        })
        .collect()
}

/// Quando o ponto passa de uma parede para outra, o sentido gravado troca se o `crescente` mudou.
/// O critério é o `crescente`, não a `referencia` (a porta usa a referência porque a dobradiça
/// depende dela). Só o sentido troca: comprimentos, cima e baixo ficam.
fn trocar_de_parede(cano: &mut [CaminhoDoCano], de: &ParedeDaFace, para: &ParedeDaFace) {
    if de.crescente == para.crescente {
        return;
    }
    for trecho in cano.iter_mut().flat_map(|c| c.trechos.iter_mut()) {
        trecho.sentido = match trecho.sentido {
            SentidoDoCano::Inicio => SentidoDoCano::Fim,
            SentidoDoCano::Fim => SentidoDoCano::Inicio,
            outro => outro,
        };
    }
}

/// A frase de um motivo de [`motivo_de_cano_invalido`]: primeira letra maiúscula e ponto final.
fn frase_do_motivo(motivo: &str) -> String {
    let mut letras = motivo.chars();
    let mut frase: String = letras
        .next()
        .into_iter()
        .flat_map(char::to_uppercase)
        .collect();
    frase.extend(letras);
    frase.push('.');
    frase
}

/// `v` dentro de `0..=limite`, com a folga de `FOLGA`.
fn dentro(v: f64, limite: f64) -> bool {
    (-FOLGA..=limite + FOLGA).contains(&v)
}

/// Onde fica um caminho da tubulação, trecho por trecho, a partir de `inicio` (`(distancia,
/// altura)`). Cada trecho vai até a curva ou até a borda. Para na curva que sai da face
/// (`Passa`), na medida que falta (`Falta`) e no último trecho (`Borda`).
fn faixas_do_caminho(
    face: &Face,
    inicio: (f64, f64),
    caminho: &CaminhoNaFace,
) -> Vec<TrechoDaFaixa> {
    let mut faixas = Vec::new();
    let mut atual = inicio;
    for (i, trecho) in caminho.iter().enumerate() {
        let (cx, cy) = atual;
        let em_pe = trecho.lado.em_pe();
        // A borda da face para onde o trecho vai, e o sentido em que a medida corre.
        let (borda, sinal) = match trecho.lado {
            LadoDoTrecho::Cima => (face.pe_direito, 1.0),
            LadoDoTrecho::Baixo => (0.0, -1.0),
            LadoDoTrecho::Esquerda => (0.0, -1.0),
            LadoDoTrecho::Direita => (face.largura, 1.0),
        };
        let ate_a_borda = if em_pe { (cx, borda) } else { (borda, cy) };
        let (coordenada, limite) = if em_pe {
            (cy, face.pe_direito)
        } else {
            (cx, face.largura)
        };
        if i + 1 == caminho.len() {
            faixas.push(TrechoDaFaixa {
                lado: trecho.lado,
                de: atual,
                ate: ate_a_borda,
                fim: FimDoTrecho::Borda,
                curva: None,
            });
            break;
        }
        let Some(comprimento) = trecho.comprimento else {
            faixas.push(TrechoDaFaixa {
                lado: trecho.lado,
                de: atual,
                ate: ate_a_borda,
                fim: FimDoTrecho::Falta,
                curva: None,
            });
            break;
        };
        let curva = coordenada + sinal * comprimento;
        if !(-(FOLGA_DA_CURVA + FOLGA)..=limite + FOLGA_DA_CURVA + FOLGA).contains(&curva) {
            faixas.push(TrechoDaFaixa {
                lado: trecho.lado,
                de: atual,
                ate: ate_a_borda,
                fim: FimDoTrecho::Passa,
                curva: Some(curva),
            });
            break;
        }
        // Dentro da folga, a curva é presa à borda: fica exatamente na borda ou em +0,0.
        let curva = if curva <= 0.0 {
            0.0
        } else if curva >= limite {
            limite
        } else {
            curva
        };
        let ate = if em_pe { (cx, curva) } else { (curva, cy) };
        faixas.push(TrechoDaFaixa {
            lado: trecho.lado,
            de: atual,
            ate,
            fim: FimDoTrecho::Curva,
            curva: Some(curva),
        });
        atual = ate;
    }
    faixas
}

/// Onde fica o caminho da tubulação de `ponto`, na `face`, trecho por trecho (ver
/// [`TrechoDaFaixa`]). Sem altura não há de onde partir; fora da face, não há lugar certo.
pub fn faixas_do_ponto(face: &Face, ponto: &PontoDaFace) -> FaixasDoPonto {
    let Some(altura) = ponto.altura else {
        return FaixasDoPonto::SemAltura;
    };
    if !dentro(ponto.distancia, face.largura) || !dentro(altura, face.pe_direito) {
        return FaixasDoPonto::ForaDaFace;
    }
    let inicio = (ponto.distancia, altura);
    FaixasDoPonto::Faixas(
        ponto
            .cano
            .iter()
            .map(|caminho| faixas_do_caminho(face, inicio, caminho))
            .collect(),
    )
}

/// O caminho da face como o `modelo` grava, numa parede de `crescente`: põe em ordem, troca o lado
/// de quem olha pelo sentido da parede e confere com `motivo_de_cano_invalido` (a frase dela, com a
/// primeira letra maiúscula e ponto final).
fn cano_para_gravar(cano: &[CaminhoNaFace], crescente: bool) -> Result<Vec<CaminhoDoCano>, String> {
    let mut ordenado = cano.to_vec();
    ordenar_caminhos(&mut ordenado);
    let gravado: Vec<CaminhoDoCano> = ordenado
        .iter()
        .map(|c| CaminhoDoCano {
            trechos: c
                .iter()
                .map(|t| TrechoDoCano {
                    sentido: na_parede(t.lado, crescente),
                    comprimento: t.comprimento,
                })
                .collect(),
        })
        .collect();
    if let Some(motivo) = motivo_de_cano_invalido(&gravado) {
        return Err(frase_do_motivo(motivo));
    }
    Ok(gravado)
}

/// Grava o caminho da tubulação do ponto de parede `id`, como a face `alvo` o mostra (por quem
/// olha). Os caminhos vão para a ordem de cima, baixo, esquerda e direita. Lista vazia tira o
/// caminho. Caminho que passa da face não é recusado. Uma transação, "Tubulação do ponto".
pub fn definir_cano_do_ponto(
    projeto: &mut Projeto,
    nivel: Id<Nivel>,
    alvo: &AlvoDaFace,
    id: Id<Ponto>,
    cano: &[CaminhoNaFace],
) -> Result<Registro, String> {
    let atual = projeto
        .pontos()
        .obter(id)
        .cloned()
        .ok_or_else(|| "O ponto não existe mais.".to_owned())?;
    let fa = face(projeto, nivel, alvo)?;
    let neste_lado = || "Esse ponto não está nesta parede.".to_owned();
    if !fa.pontos.iter().any(|p| p.id == id) {
        return Err(neste_lado());
    }
    let ApoioDoPonto::Parede { parede, .. } = atual.apoio else {
        return Err(neste_lado());
    };
    let crescente = fa
        .paredes
        .iter()
        .find(|w| w.parede == parede)
        .map(|w| w.crescente)
        .ok_or_else(neste_lado)?;

    let gravado = cano_para_gravar(cano, crescente)?;
    let mut hoje = caminhos_na_face(&atual.cano, crescente);
    ordenar_caminhos(&mut hoje);
    if hoje == caminhos_na_face(&gravado, crescente) {
        return Err("A tubulação já é essa.".to_owned());
    }
    let (_, registro) = projeto
        .transacao("Tubulação do ponto", |tx| {
            tx.alterar(id, |p| p.cano = gravado.clone())
        })
        .map_err(|_| MSG_RECUSA.to_owned())?;
    Ok(registro)
}

#[cfg(test)]
mod testes_da_frase {
    use super::*;

    /// Frase da distância que não cabe, do canto esquerdo (a de sempre).
    fn frase_da_distancia(tipo: TipoAbertura, lo: f64, hi: f64) -> String {
        frase_da_distancia_no_canto(tipo, Canto::Esquerdo, lo, hi)
    }

    #[test]
    fn frase_da_distancia_com_inteiros_e_com_virgula() {
        assert_eq!(
            frase_da_distancia(TipoAbertura::Porta, 0.0, 1550.0),
            "Com essa distância a porta não cabe: neste trecho da parede, ela pode ficar de 0 a 1550 mm do canto esquerdo."
        );
        assert_eq!(
            frase_da_distancia(TipoAbertura::Janela, 100.5, 900.2),
            "Com essa distância a janela não cabe: neste trecho da parede, ela pode ficar de 101 a 900 mm do canto esquerdo."
        );
        assert_eq!(
            frase_da_distancia(TipoAbertura::Vao, 524.6, 524.6),
            "Com essa distância o vão não cabe: neste trecho da parede, ele pode ficar de 524,6 a 524,6 mm do canto esquerdo."
        );
        // Sem inteiro no intervalo: uma casa, o menor para baixo e o maior para cima (não para dentro).
        assert_eq!(
            frase_da_distancia(TipoAbertura::Porta, 100.37, 100.66),
            "Com essa distância a porta não cabe: neste trecho da parede, ela pode ficar de 100,3 a 100,7 mm do canto esquerdo."
        );
    }
}

#[cfg(test)]
mod testes_do_cano {
    use super::*;

    fn parede(crescente: bool, referencia: bool) -> ParedeDaFace {
        ParedeDaFace {
            parede: Id::novo(),
            x0: 0.0,
            x1: 4000.0,
            altura: 2700.0,
            comprimento: 4000.0,
            origem: 0.0,
            crescente,
            referencia,
        }
    }

    fn cano() -> Vec<CaminhoDoCano> {
        vec![CaminhoDoCano {
            trechos: vec![
                TrechoDoCano {
                    sentido: SentidoDoCano::Inicio,
                    comprimento: Some(800.0),
                },
                TrechoDoCano {
                    sentido: SentidoDoCano::Cima,
                    comprimento: None,
                },
            ],
        }]
    }

    #[test]
    fn mesmo_crescente_nao_troca_mesmo_com_referencia_diferente() {
        let antes = cano();
        let mut mudado = cano();
        trocar_de_parede(&mut mudado, &parede(true, true), &parede(true, false));
        assert_eq!(mudado, antes);
    }

    #[test]
    fn crescente_diferente_troca_com_a_mesma_referencia() {
        let mut mudado = cano();
        trocar_de_parede(&mut mudado, &parede(true, true), &parede(false, true));
        let esperado = vec![CaminhoDoCano {
            trechos: vec![
                TrechoDoCano {
                    sentido: SentidoDoCano::Fim,
                    comprimento: Some(800.0),
                },
                TrechoDoCano {
                    sentido: SentidoDoCano::Cima,
                    comprimento: None,
                },
            ],
        }];
        assert_eq!(mudado, esperado);
    }
}
