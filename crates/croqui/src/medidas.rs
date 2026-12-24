//! Medidas do croqui: corrigir uma cota e a planta acompanhar.
//!
//! A cota é a distância entre duas pontas de um contorno de cômodo (a medida interna, a que a trena
//! mostra). Em parede sem cômodo, a cota é o trecho do eixo. Corrigir uma cota muda o comprimento de
//! alguns trechos de parede e deixa o resto da planta fechando.
//!
//! Como a conta funciona, sem matemática:
//!
//! 1. Os ângulos não mudam. Parede paralela continua paralela; então só muda QUANTO cada trecho mede.
//!    Cada trecho vira uma incógnita: quanto ele cresce (positivo) ou encolhe (negativo).
//! 2. Pense na planta como barbantes presos em nós. Cada trecho é um barbante com direção fixa. Se um
//!    barbante cresce, a ponta dele anda nessa direção. Um nó anda pela soma dos barbantes do caminho
//!    até ele, saindo de um nó de partida.
//! 3. Três tipos de linha, nesta ordem:
//!    - Fechamento: a planta é um laço, e dar a volta tem de chegar ao ponto de partida. Cada trecho
//!      que não entrou na árvore de caminhos fecha um laço e dá duas equações (x e y).
//!    - O alvo: a distância entre as pontas da cota tem de dar o valor pedido.
//!    - As travas: as outras medidas que a obra conferiu (travadas) continuam valendo.
//! 4. Entre as respostas possíveis, fica a que muda menos e prefere mexer nos trechos compridos. Uma
//!    mudança de 100 mm num trecho de 5000 mm custa menos que a mesma mudança num de 2000 mm, porque
//!    a conta pesa cada mudança pelo tamanho do trecho (custo ~ 1/raiz do comprimento). Isso se resolve
//!    por mínimos quadrados reponderados: repete-se a conta trocando o peso de cada trecho pelo peso
//!    que ele teria num custo que aproxima o "número de trechos mexidos". Em poucas voltas, os trechos
//!    que quase não mudaram ficam com peso enorme e saem da conta.
//! 5. Trechos que quase não mudaram são fixados em zero, e a conta é refeita (se a fixação conflitar
//!    com alguma linha, ela fica de fora).
//! 6. Um nó fica parado: escolhe-se o que deixa o maior comprimento de parede parada (e, no empate, o
//!    início da cota). Os demais nós andam a partir dele.
//!
//! Exemplo: planta em L, com um lado de 5000 mm oposto a 3000 + 2000 mm. Corrigir o 3000 para 3100
//! dá 5100 no lado oposto e mantém o 2000, porque o trecho de 5000 é o mais barato de mexer.
//!
//! Os números são reais (mm, `f64`). Duas funções usam a MESMA conta, [`prever`] e [`definir`]: a
//! primeira só devolve o que muda; a segunda grava. Erro nunca muda o projeto.

use std::collections::{BTreeMap, BTreeSet};

use modelo::{
    Abertura, Ambiente, ApoioDoPonto, Comodo, Erro, Id, MedidaTravada, Nivel, Parede, Ponto,
    PontoPlanta, Projeto, Registro, TipoAbertura, Tx, area_com_sinal, ponto_no_poligono,
};

use crate::linear::{Ajuste, Linha, ajustar};
use crate::rede::{No, ParedeDaRede, Rede};

/// Qual medida é corrigida. `de`/`ate` são as pontas como [`medidas_da_planta`] devolveu (acha-se de
/// novo, a até 0,5 mm).
#[derive(Clone, Debug, PartialEq)]
pub enum Alvo {
    /// Uma aresta do contorno de um cômodo (medida interna).
    Aresta { de: PontoPlanta, ate: PontoPlanta },
    /// Um trecho de parede sem cômodo, medido no eixo.
    Eixo {
        parede: Id<Parede>,
        de: PontoPlanta,
        ate: PontoPlanta,
    },
}

/// Situação da trava de uma cota.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Trava {
    /// Sem trava.
    Livre,
    /// Travada: a trava gravada casa com uma aresta do contorno detectado.
    Travada,
    /// A trava gravada não casa mais com nenhuma aresta (a parede mudou sem o croqui).
    Conferir,
}

/// Uma cota para mostrar e tocar.
#[derive(Clone, Debug, PartialEq)]
pub struct Cota {
    pub alvo: Alvo,
    pub de: PontoPlanta,
    pub ate: PontoPlanta,
    /// Distância entre `de` e `ate`, em mm.
    pub valor: f64,
    /// Cômodo a que a aresta pertence, se houver.
    pub comodo: Option<Id<Comodo>>,
    pub trava: Trava,
    /// Se a medida pode ser corrigida aqui.
    pub editavel: bool,
    /// Normal unitária, para DENTRO do cômodo (no eixo, a esquerda da parede).
    pub normal: (f64, f64),
}

/// Outra cota que muda junto com a corrigida. `meio` fica na posição nova.
#[derive(Clone, Debug, PartialEq)]
pub struct Mudanca {
    pub de: f64,
    pub para: f64,
    pub meio: PontoPlanta,
}

/// O que a correção faria, sem gravar nada.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Previa {
    /// Outras cotas que mudam.
    pub mudancas: Vec<Mudanca>,
    /// Móveis nos ambientes das paredes que mudam (eles não se mexem).
    pub moveis_no_ambiente: usize,
    /// Paredes que mudam e não foram desenhadas nesta sessão do croqui.
    pub paredes_de_fora: usize,
    /// Cômodos do nível sem contorno detectado que têm vértice a até 1 mm de face ou eixo de parede
    /// que muda, mais os pisos e forros com contorno próprio dos cômodos que são reescritos.
    pub comodos_que_nao_acompanham: usize,
}

const MSG_FAIXA: &str = "A medida precisa ficar entre 100 mm e 100 000 mm.";
const MSG_MUDOU: &str = "Essa medida mudou. Toque nela de novo.";
const MSG_NAO_EDITAVEL: &str = "Essa medida não pode ser corrigida aqui.";
const MSG_ANGULOS: &str = "Essa medida não pode mudar sem mudar os ângulos.";
const MSG_NAO_TRAVA: &str = "Essa medida não pode ser travada aqui.";
const MSG_PAREDE_CURTA: &str = "Uma parede ficaria com menos de 100 mm.";
const MSG_DEMAIS: &str =
    "Essa correção mexeria demais no resto da planta. Corrija antes as outras medidas.";
const MSG_FORMATO: &str = "Essa medida mudaria o formato do cômodo.";
const MSG_PISO: &str = "Há um ponto de piso ou forro que ficaria fora do cômodo.";
const MSG_PONTO_DE_PAREDE: &str = "Um ponto de parede não cabe mais nessa parede.";
const MSG_SOBREPOSTA: &str = "Uma abertura ficaria sobre outra nessa parede.";
const MSG_ERRO: &str = "Não foi possível corrigir a medida.";
const MSG_TRAVA_SEM_NO: &str = "Há uma medida travada que não dá para conferir. Destrave-a antes.";
const MSG_JA_E_ESSA: &str = "Essa medida já é essa.";
const MSG_DEMAIS_TRAVADAS: &str =
    "Essa correção mexeria demais no resto da planta. Confira as medidas travadas.";

/// Faixa aceita para o valor de uma medida (mm).
const MIN_MM: f64 = 100.0;
const MAX_MM: f64 = 100_000.0;
/// Mínimo de comprimento de uma aresta ou de um trecho de eixo para virar cota (mm).
const MIN_COTA_MM: f64 = 10.0;
/// Distância abaixo da qual duas medidas são "a mesma" (mm).
const IGUAL_MM: f64 = 0.05;
/// Mudança a partir da qual outra cota aparece na prévia (mm).
const MUDANCA_MM: f64 = 0.05;
/// Tolerância para casar pontas de trava e vértices de contorno (mm).
const TOL_PONTA: f64 = 0.5;
/// Tolerância para uma aresta estar sobre a face (ou o eixo) de uma parede (mm, na normal).
const TOL_FACE: f64 = 0.5;
/// Sobreposição mínima, ao longo da parede, para uma aresta contar como face dela (mm).
const SOBREPOSICAO_MM: f64 = 1.0;
/// Quanto uma sobreposição de aberturas que já existia pode crescer numa correção sem ser recusada (mm).
const AUMENTO_DA_SOBREPOSICAO_MM: f64 = 0.01;
/// Direções a menos deste ângulo (graus) são a mesma.
const GRUPO_GRAUS: f64 = 0.05;
/// Tolerância das linhas de fechamento e do alvo (mm).
const TOL_ALVO: f64 = 1e-6;
/// Tolerância das travas (mm): uma trava redundante que confere dentro disto não é conflito.
const TOL_TRAVA: f64 = 0.5;
/// Deslocamento abaixo do qual um nó não anda (mm).
const PARADO_MM: f64 = 1e-6;
/// Número máximo de voltas do ajuste de pesos.
const VOLTAS: usize = 40;
/// Tamanho mínimo que um trecho que encurtou pode ter (mm).
const PAREDE_MIN_MM: f64 = 100.0;
/// Contornos equivalentes: cada vértice a até isto de outro (mm).
const EQUIVALENTE_MM: f64 = 0.5;
/// Quantas travas aparecem na mensagem de conflito.
const TRAVAS_NA_MENSAGEM: usize = 4;

fn dist(a: PontoPlanta, b: PontoPlanta) -> f64 {
    (b.x - a.x).hypot(b.y - a.y)
}

fn unitario(dx: f64, dy: f64) -> (f64, f64) {
    let c = dx.hypot(dy);
    if c <= 1e-12 {
        (0.0, 0.0)
    } else {
        (dx / c, dy / c)
    }
}

fn perto(a: PontoPlanta, b: PontoPlanta) -> bool {
    dist(a, b) <= TOL_PONTA
}

/// Duas pontas casam com uma aresta (em qualquer ordem).
fn casa_trava(t: &MedidaTravada, a: PontoPlanta, b: PontoPlanta) -> bool {
    (perto(t.de, a) && perto(t.ate, b)) || (perto(t.de, b) && perto(t.ate, a))
}

fn pontos_iguais(
    a_de: PontoPlanta,
    a_ate: PontoPlanta,
    b_de: PontoPlanta,
    b_ate: PontoPlanta,
) -> bool {
    (perto(a_de, b_de) && perto(a_ate, b_ate)) || (perto(a_de, b_ate) && perto(a_ate, b_de))
}

/// Dois contornos são o mesmo (cada vértice perto de um do outro).
fn equivalentes(a: &[PontoPlanta], b: &[PontoPlanta]) -> bool {
    let perto_de =
        |p: &PontoPlanta, c: &[PontoPlanta]| c.iter().any(|q| dist(*p, *q) <= EQUIVALENTE_MM);
    !a.is_empty()
        && a.len() == b.len()
        && a.iter().all(|p| perto_de(p, b))
        && b.iter().all(|q| perto_de(q, a))
}

/// +1 se o contorno anda no sentido anti-horário (o interior fica à esquerda), −1 se não.
fn orientacao_do(pontos: &[PontoPlanta]) -> f64 {
    if area_com_sinal(pontos) >= 0.0 {
        1.0
    } else {
        -1.0
    }
}

/// Normal para dentro do contorno de uma aresta de `a` a `b`.
fn normal_interna(a: PontoPlanta, b: PontoPlanta, orientacao: f64) -> (f64, f64) {
    let (ux, uy) = unitario(b.x - a.x, b.y - a.y);
    (-orientacao * uy, orientacao * ux)
}

/// Diferença circular entre dois ângulos em graus, módulo 180.
fn diferenca_180(a: f64, b: f64) -> f64 {
    let d = (a - b).rem_euclid(180.0);
    d.min(180.0 - d)
}

/// Direção que cada parede usa nas contas. Paredes a até 0,05° (módulo 180°) são o mesmo grupo, e a
/// direção do grupo é a da parede mais comprida dele, orientada como cada parede.
fn direcoes_de_grupo(rede: &Rede) -> Vec<(f64, f64)> {
    let ws = rede.paredes();
    let angulos: Vec<f64> = ws
        .iter()
        .map(|w| {
            w.direcao
                .1
                .atan2(w.direcao.0)
                .to_degrees()
                .rem_euclid(180.0)
        })
        .collect();
    // Paredes exatamente horizontais ou verticais lideram o grupo; depois, a mais comprida.
    let exata = |w: &ParedeDaRede| w.direcao.0 == 0.0 || w.direcao.1 == 0.0;
    let mut ordem: Vec<usize> = (0..ws.len()).collect();
    ordem.sort_by(|&a, &b| {
        exata(&ws[b])
            .cmp(&exata(&ws[a]))
            .then(ws[b].comprimento.total_cmp(&ws[a].comprimento))
            .then(a.cmp(&b))
    });
    let mut lideres: Vec<usize> = Vec::new();
    for &i in &ordem {
        if !lideres
            .iter()
            .any(|&l| diferenca_180(angulos[l], angulos[i]) <= GRUPO_GRAUS)
        {
            lideres.push(i);
        }
    }
    (0..ws.len())
        .map(|i| {
            let lider = lideres
                .iter()
                .copied()
                .find(|&l| diferenca_180(angulos[l], angulos[i]) <= GRUPO_GRAUS)
                .unwrap_or(i);
            let d = ws[lider].direcao;
            let produto = d.0 * ws[i].direcao.0 + d.1 * ws[i].direcao.1;
            if produto < 0.0 { (-d.0, -d.1) } else { d }
        })
        .collect()
}

fn dir_do(dir: &[(f64, f64)], parede: usize) -> (f64, f64) {
    dir.get(parede).copied().unwrap_or((1.0, 0.0))
}

/// Se a aresta `a`→`b` está sobre a face ou o eixo de `w` (paralela e a até 0,5 mm na normal), devolve
/// a faixa dela ao longo da parede (já ordenada).
fn faixa_sobre_parede(w: &ParedeDaRede, a: PontoPlanta, b: PontoPlanta) -> Option<(f64, f64)> {
    let (ux, uy) = unitario(b.x - a.x, b.y - a.y);
    if ux == 0.0 && uy == 0.0 {
        return None;
    }
    if (w.direcao.0 * uy - w.direcao.1 * ux).abs() > 1e-3 {
        return None;
    }
    let n = w.normal();
    let (lo, hi) = w.faixa_do_corpo();
    let ra = (a.x - w.inicio.x, a.y - w.inicio.y);
    let rb = (b.x - w.inicio.x, b.y - w.inicio.y);
    let da = ra.0 * n.0 + ra.1 * n.1;
    let db = rb.0 * n.0 + rb.1 * n.1;
    let sobre = [lo, hi, 0.0]
        .iter()
        .any(|&off| (da - off).abs() <= TOL_FACE && (db - off).abs() <= TOL_FACE);
    if !sobre {
        return None;
    }
    let sa = ra.0 * w.direcao.0 + ra.1 * w.direcao.1;
    let sb = rb.0 * w.direcao.0 + rb.1 * w.direcao.1;
    Some((sa.min(sb), sa.max(sb)))
}

/// Paredes da rede sobre uma aresta, com a sobreposição (mm) de cada uma.
fn paredes_da_aresta(rede: &Rede, a: PontoPlanta, b: PontoPlanta) -> Vec<(usize, f64)> {
    rede.paredes()
        .iter()
        .enumerate()
        .filter_map(|(i, w)| {
            let (s0, s1) = faixa_sobre_parede(w, a, b)?;
            let sobra = s1.min(w.comprimento) - s0.max(0.0);
            (sobra > SOBREPOSICAO_MM).then_some((i, sobra))
        })
        .collect()
}

/// Nó de um vértice do contorno: o nó que é ponta de trecho de uma parede da aresta de antes E de uma
/// da aresta de depois; o mais perto do vértice (empate: o de menor índice).
fn no_do_vertice(
    rede: &Rede,
    nos_da_parede: &[Vec<usize>],
    antes: &[(usize, f64)],
    depois: &[(usize, f64)],
    vertice: PontoPlanta,
) -> Option<usize> {
    let do_lado = |lista: &[(usize, f64)]| -> BTreeSet<usize> {
        lista
            .iter()
            .filter_map(|(i, _)| nos_da_parede.get(*i))
            .flatten()
            .copied()
            .collect()
    };
    let (a, b) = (do_lado(antes), do_lado(depois));
    let nos = rede.nos();
    a.intersection(&b)
        .copied()
        .filter(|&n| n < nos.len())
        .min_by(|&x, &y| dist(nos[x].ponto, vertice).total_cmp(&dist(nos[y].ponto, vertice)))
}

/// Por parede da rede: os nós que são ponta de trecho dela; por trecho: a parede dele.
fn mapear_nos(rede: &Rede) -> (Vec<Vec<usize>>, Vec<usize>) {
    let mut nos_da_parede: Vec<Vec<usize>> = vec![Vec::new(); rede.paredes().len()];
    let mut parede_do_trecho = Vec::with_capacity(rede.trechos().len());
    for t in rede.trechos() {
        let wi = rede
            .paredes()
            .iter()
            .position(|p| p.id == t.parede)
            .unwrap_or(usize::MAX);
        parede_do_trecho.push(wi);
        if let Some(v) = nos_da_parede.get_mut(wi) {
            v.push(t.de);
            v.push(t.ate);
        }
    }
    for v in nos_da_parede.iter_mut() {
        v.sort_unstable();
        v.dedup();
    }
    (nos_da_parede, parede_do_trecho)
}

/// Um contorno detectado de um ambiente do nível, com o que a conta precisa dele.
struct Contorno {
    ambiente: Id<Ambiente>,
    pontos: Vec<PontoPlanta>,
    /// Por aresta i (de `pontos[i]` a `pontos[i+1]`): paredes da rede sobre ela e a sobreposição.
    paredes: Vec<Vec<(usize, f64)>>,
    /// Por vértice i: o nó da rede, se houver.
    nos: Vec<Option<usize>>,
    comodo: Option<Id<Comodo>>,
    orientacao: f64,
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Origem {
    /// Aresta `aresta` do contorno `contorno`.
    Aresta { contorno: usize, aresta: usize },
    /// Trava que não casa com nenhuma aresta: só mostrada.
    Extra,
    /// Trecho de parede sem face de cômodo.
    Eixo,
}

/// Cota interna: a pública e o que a conta precisa.
struct Interna {
    cota: Cota,
    origem: Origem,
    /// Valor da trava que casa com esta aresta.
    trava_valor: Option<f64>,
    /// Nós (na rede) das pontas `de` e `ate`.
    nos: Option<(usize, usize)>,
    /// Direção da medida, no sentido de `de` para `ate`.
    u: (f64, f64),
}

/// Tudo que se deduz do projeto para um nível (sem gravar nada).
struct Analise {
    rede: Rede,
    contornos: Vec<Contorno>,
    cotas: Vec<Interna>,
    dir: Vec<(f64, f64)>,
    parede_do_trecho: Vec<usize>,
    comodos: Vec<(Id<Comodo>, Comodo)>,
}

fn analisar(projeto: &Projeto, nivel: Id<Nivel>) -> Analise {
    let vista = projeto.vista();
    // Sem nível no projeto, as paredes e os ambientes sem nível valem para o nível de quem chama.
    let base = vista.nivel_mais_baixo().or(Some(nivel));
    let rede = Rede::do_nivel_com_mais_baixo(projeto, nivel, base);

    let mut ambientes: Vec<Id<Ambiente>> = vista
        .ambientes()
        .iter()
        .filter(|(_, a)| a.nivel.or(base) == Some(nivel))
        .map(|(id, _)| id)
        .collect();
    ambientes.sort();
    let comodos: Vec<(Id<Comodo>, Comodo)> = vista
        .comodos()
        .iter()
        .filter(|(_, c)| c.nivel == nivel)
        .map(|(id, c)| (id, c.clone()))
        .collect();

    let mut contornos: Vec<Contorno> = Vec::new();
    for &amb in &ambientes {
        for pontos in projeto.detectar_contornos_de_ambiente(amb) {
            if pontos.len() < 3 {
                continue;
            }
            let orientacao = orientacao_do(&pontos);
            contornos.push(Contorno {
                ambiente: amb,
                pontos,
                paredes: Vec::new(),
                nos: Vec::new(),
                comodo: None,
                orientacao,
            });
        }
    }
    for (cid, comodo) in &comodos {
        if let Some(k) = contornos
            .iter()
            .position(|c| c.comodo.is_none() && equivalentes(&c.pontos, &comodo.contorno))
        {
            contornos[k].comodo = Some(*cid);
        }
    }

    let (nos_da_parede, parede_do_trecho) = mapear_nos(&rede);
    let dir = direcoes_de_grupo(&rede);
    for c in contornos.iter_mut() {
        let n = c.pontos.len();
        let paredes: Vec<Vec<(usize, f64)>> = (0..n)
            .map(|i| paredes_da_aresta(&rede, c.pontos[i], c.pontos[(i + 1) % n]))
            .collect();
        let mut nos: Vec<Option<usize>> = (0..n)
            .map(|i| {
                no_do_vertice(
                    &rede,
                    &nos_da_parede,
                    &paredes[(i + n - 1) % n],
                    &paredes[i],
                    c.pontos[i],
                )
            })
            .collect();
        // Aresta sem parede (degrau de paredes colineares de espessura diferente): as duas pontas
        // usam o nó comum, mais perto, das paredes da aresta de antes e da de depois.
        // Reserva do degrau: vale também quando um dos dois vértices ficou sem nó.
        for i in 0..n {
            let sem_parede = paredes[i].is_empty();
            let falta_no = nos[i].is_none() || nos[(i + 1) % n].is_none();
            if !sem_parede && !falta_no {
                continue;
            }
            let antes = &paredes[(i + n - 1) % n];
            let depois = &paredes[(i + 1) % n];
            for v in [i, (i + 1) % n] {
                // Aresta com parede: só o vértice sem nó recebe a reserva; o que já tinha nó fica.
                if sem_parede || nos[v].is_none() {
                    nos[v] = no_do_vertice(&rede, &nos_da_parede, antes, depois, c.pontos[v]);
                }
            }
        }
        c.paredes = paredes;
        c.nos = nos;
    }

    let mut cotas: Vec<Interna> = Vec::new();
    for (k, c) in contornos.iter().enumerate() {
        let n = c.pontos.len();
        for i in 0..n {
            let (a, b) = (c.pontos[i], c.pontos[(i + 1) % n]);
            let valor = dist(a, b);
            if valor < MIN_COTA_MM {
                continue;
            }
            let nos = match (c.nos[i], c.nos[(i + 1) % n]) {
                (Some(x), Some(y)) => Some((x, y)),
                _ => None,
            };
            let (ux, uy) = unitario(b.x - a.x, b.y - a.y);
            let u = match c.paredes[i]
                .iter()
                .max_by(|x, y| x.1.total_cmp(&y.1))
                .and_then(|(w, _)| dir.get(*w).copied())
            {
                Some(d) if d.0 * ux + d.1 * uy >= 0.0 => d,
                Some(d) => (-d.0, -d.1),
                None => (ux, uy),
            };
            cotas.push(Interna {
                cota: Cota {
                    alvo: Alvo::Aresta { de: a, ate: b },
                    de: a,
                    ate: b,
                    valor,
                    comodo: c.comodo,
                    trava: Trava::Livre,
                    // Os dois vértices no mesmo nó: a aresta não tem comprimento que a conta possa mexer.
                    editavel: nos.is_some_and(|(x, y)| x != y),
                    normal: normal_interna(a, b, c.orientacao),
                },
                origem: Origem::Aresta {
                    contorno: k,
                    aresta: i,
                },
                trava_valor: None,
                nos,
                u,
            });
        }
    }

    // Travas: a que casa com uma aresta do contorno do cômodo vira "travada"; as outras, extras.
    let mut casadas: Vec<Vec<bool>> = comodos
        .iter()
        .map(|(_, c)| vec![false; c.medidas_travadas.len()])
        .collect();
    for (ci_idx, (cid, comodo)) in comodos.iter().enumerate() {
        let Some(k) = contornos.iter().position(|c| c.comodo == Some(*cid)) else {
            continue;
        };
        let n = contornos[k].pontos.len();
        for (ti, t) in comodo.medidas_travadas.iter().enumerate() {
            for i in 0..n {
                let (a, b) = (contornos[k].pontos[i], contornos[k].pontos[(i + 1) % n]);
                if !casa_trava(t, a, b) {
                    continue;
                }
                let alvo = Origem::Aresta {
                    contorno: k,
                    aresta: i,
                };
                if let Some(it) = cotas
                    .iter_mut()
                    .find(|it| it.origem == alvo && it.trava_valor.is_none())
                {
                    it.trava_valor = Some(t.valor());
                    it.cota.trava = Trava::Travada;
                    casadas[ci_idx][ti] = true;
                    break;
                }
            }
        }
    }
    for (ci_idx, (cid, comodo)) in comodos.iter().enumerate() {
        for (ti, t) in comodo.medidas_travadas.iter().enumerate() {
            if casadas[ci_idx][ti] {
                continue;
            }
            cotas.push(Interna {
                cota: Cota {
                    alvo: Alvo::Aresta {
                        de: t.de,
                        ate: t.ate,
                    },
                    de: t.de,
                    ate: t.ate,
                    valor: t.valor(),
                    comodo: Some(*cid),
                    trava: Trava::Conferir,
                    editavel: false,
                    normal: normal_interna(t.de, t.ate, orientacao_do(&comodo.contorno)),
                },
                origem: Origem::Extra,
                trava_valor: None,
                nos: None,
                u: unitario(t.ate.x - t.de.x, t.ate.y - t.de.y),
            });
        }
    }

    // Eixo: trecho de parede sem face de contorno ao longo dele.
    for (j, t) in rede.trechos().iter().enumerate() {
        let Some(&wi) = parede_do_trecho.get(j) else {
            continue;
        };
        let Some(w) = rede.paredes().get(wi) else {
            continue;
        };
        if t.s1 - t.s0 < MIN_COTA_MM {
            continue;
        }
        let tem_face = contornos.iter().any(|c| {
            let n = c.pontos.len();
            (0..n).any(|i| {
                faixa_sobre_parede(w, c.pontos[i], c.pontos[(i + 1) % n])
                    .is_some_and(|(a, b)| b.min(t.s1) - a.max(t.s0) > SOBREPOSICAO_MM)
            })
        });
        if tem_face {
            continue;
        }
        if rede.nos().get(t.de).is_none() || rede.nos().get(t.ate).is_none() {
            continue;
        }
        // Pontas reais do trecho na parede (s0 a s1): a trena mede assim, não entre os nós.
        let (de, ate) = (w.ponto_em(t.s0), w.ponto_em(t.s1));
        cotas.push(Interna {
            cota: Cota {
                alvo: Alvo::Eixo {
                    parede: w.id,
                    de,
                    ate,
                },
                de,
                ate,
                valor: t.s1 - t.s0,
                comodo: None,
                trava: Trava::Livre,
                editavel: true,
                normal: w.normal(),
            },
            origem: Origem::Eixo,
            trava_valor: None,
            nos: Some((t.de, t.ate)),
            u: dir_do(&dir, wi),
        });
    }

    Analise {
        rede,
        contornos,
        cotas,
        dir,
        parede_do_trecho,
        comodos,
    }
}

/// Cotas do nível para mostrar, na ordem determinística: arestas dos contornos (por ambiente e por
/// Id), travas que não casam, e depois os trechos de eixo.
pub fn medidas_da_planta(projeto: &Projeto, nivel: Id<Nivel>) -> Vec<Cota> {
    analisar(projeto, nivel)
        .cotas
        .into_iter()
        .map(|it| it.cota)
        .collect()
}

/// De onde vem o valor de uma cota, para a tela.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Situacao {
    /// Travada: alguém mediu e confirmou.
    Conferida,
    /// Livre, mas as travas que existem e os ângulos já a determinam.
    Calculada,
    /// Livre e ainda solta: é o palpite do desenho.
    Estimada,
    /// A trava gravada não casa mais com a parede (`Trava::Conferir`).
    Conferir,
}

/// Semente fixa do empurrão de [`situacoes_de`]. Qualquer valor serve; fixo, para o resultado ser
/// sempre o mesmo.
const SEMENTE_DO_EMPURRAO: u64 = 20_261_224;

/// As cotas de [`medidas_da_planta`], na mesma ordem, cada uma com a situação dela.
///
/// Como se decide, sem matemática: empurre a planta para um lado qualquer, respeitando os ângulos e as
/// travas. A medida que não se mexe já está decidida, então é calculada; a que anda é só um palpite do
/// desenho. Vale também para cota de eixo e para parede comum entre dois cômodos.
pub fn cotas_com_situacao(projeto: &Projeto, nivel: Id<Nivel>) -> Vec<(Cota, Situacao)> {
    let an = analisar(projeto, nivel);
    let situacoes = situacoes_de(&an);
    an.cotas
        .into_iter()
        .zip(situacoes)
        .map(|(it, situacao)| (it.cota, situacao))
        .collect()
}

/// Uma linha que prende a medida entre os nós `x` e `y` a não mudar de comprimento na direção `u`.
fn linha_da_medida(n: usize, x: usize, y: usize, u: (f64, f64)) -> Option<Linha> {
    if x == y || x >= n || y >= n {
        return None;
    }
    let mut coef = vec![0.0; 2 * n];
    coef[2 * y] += u.0;
    coef[2 * y + 1] += u.1;
    coef[2 * x] -= u.0;
    coef[2 * x + 1] -= u.1;
    Some(Linha {
        coef,
        alvo: 0.0,
        tolerancia: TOL_ALVO,
    })
}

/// A situação de cada cota de `an.cotas`, na mesma ordem.
fn situacoes_de(an: &Analise) -> Vec<Situacao> {
    // Sem nenhuma cota conferida, a planta inteira pode crescer ou encolher sem girar parede: nenhuma medida
    // está decidida. Então a resposta sai direta, sem montar as linhas nem ajustar a rede.
    if an.cotas.iter().all(|it| it.cota.trava != Trava::Travada) {
        return an
            .cotas
            .iter()
            .map(|it| match it.cota.trava {
                Trava::Conferir => Situacao::Conferir,
                Trava::Travada => Situacao::Conferida,
                Trava::Livre => Situacao::Estimada,
            })
            .collect();
    }
    let n = an.rede.nos().len();
    // Parede não gira: a normal do trecho não muda entre as pontas dele.
    let mut linhas: Vec<Linha> = Vec::new();
    for (j, t) in an.rede.trechos().iter().enumerate() {
        if t.de == t.ate || t.de >= n || t.ate >= n {
            continue;
        }
        let u = dir_do(
            &an.dir,
            an.parede_do_trecho.get(j).copied().unwrap_or(usize::MAX),
        );
        let m = (-u.1, u.0);
        let mut coef = vec![0.0; 2 * n];
        coef[2 * t.ate] += m.0;
        coef[2 * t.ate + 1] += m.1;
        coef[2 * t.de] -= m.0;
        coef[2 * t.de + 1] -= m.1;
        linhas.push(Linha {
            coef,
            alvo: 0.0,
            tolerancia: TOL_ALVO,
        });
    }
    // Cota conferida: o comprimento dela não muda.
    for it in &an.cotas {
        if it.cota.trava != Trava::Travada {
            continue;
        }
        if let Some((x, y)) = it.nos {
            linhas.extend(linha_da_medida(n, x, y, it.u));
        }
    }

    // Empurrão: posição de cada nó (dx, dy) sorteada de semente fixa, entre 0 e 1000 mm.
    let mut semente = SEMENTE_DO_EMPURRAO;
    let x0: Vec<f64> = (0..2 * n)
        .map(|_| {
            semente = semente
                .wrapping_mul(6_364_136_223_846_793_005)
                .wrapping_add(1_442_695_040_888_963_407);
            1000.0 * ((semente >> 11) as f64 / (1u64 << 53) as f64)
        })
        .collect();
    let d = ajustar(&x0, &linhas).x;

    an.cotas
        .iter()
        .map(|it| match it.cota.trava {
            Trava::Travada => Situacao::Conferida,
            Trava::Conferir => Situacao::Conferir,
            Trava::Livre => match it.nos.and_then(|(x, y)| linha_da_medida(n, x, y, it.u)) {
                // A medida muda com o empurrão se ele anda a ponta: então ninguém a decidiu.
                Some(linha) => {
                    let mexe: f64 = linha.coef.iter().zip(&d).map(|(c, v)| c * v).sum();
                    if mexe.abs() < 1e-6 {
                        Situacao::Calculada
                    } else {
                        Situacao::Estimada
                    }
                }
                None => Situacao::Estimada,
            },
        })
        .collect()
}

/// Cômodo com o contorno e as travas depois da mudança: (cômodo, contorno, travas).
type ComodoNovo = (Id<Comodo>, Vec<PontoPlanta>, Vec<MedidaTravada>);

/// Mudança (de/para) de cada cota e a contagem do que mais é afetado. Só entram o que muda de fato.
#[derive(Clone, Debug, Default)]
struct Plano {
    paredes: Vec<(Id<Parede>, PontoPlanta, PontoPlanta)>,
    aberturas: Vec<(Id<Abertura>, f64)>,
    pontos: Vec<(Id<Ponto>, f64)>,
    comodos: Vec<ComodoNovo>,
    previa: Previa,
}

fn aplicar(tx: &mut Tx<'_>, plano: &Plano) -> Result<(), Erro> {
    for (id, ini, fim) in &plano.paredes {
        let (ini, fim) = (*ini, *fim);
        tx.alterar(*id, |p: &mut Parede| {
            p.inicio = ini;
            p.fim = fim;
        })?;
    }
    for (id, pos) in &plano.aberturas {
        let pos = *pos;
        tx.alterar(*id, |a: &mut Abertura| a.posicao = pos)?;
    }
    for (id, pos) in &plano.pontos {
        let pos = *pos;
        tx.alterar(*id, |p: &mut Ponto| {
            if let ApoioDoPonto::Parede { posicao, .. } = &mut p.apoio {
                *posicao = pos;
            }
        })?;
    }
    for (id, contorno, travas) in &plano.comodos {
        tx.alterar(*id, |c: &mut Comodo| {
            c.contorno = contorno.clone();
            c.medidas_travadas = travas.clone();
        })?;
    }
    Ok(())
}

/// Acha a cota pedida pelas pontas (em qualquer ordem, a até 0,5 mm).
fn achar_cota(an: &Analise, alvo: &Alvo) -> Option<usize> {
    an.cotas.iter().position(|it| match (&it.cota.alvo, alvo) {
        (Alvo::Aresta { .. }, Alvo::Aresta { de, ate }) => {
            pontos_iguais(it.cota.de, it.cota.ate, *de, *ate)
        }
        (
            Alvo::Eixo { parede: p1, .. },
            Alvo::Eixo {
                parede: p2,
                de,
                ate,
            },
        ) => p1 == p2 && pontos_iguais(it.cota.de, it.cota.ate, *de, *ate),
        _ => false,
    })
}

/// Plano que só muda a trava de uma cota (sem mexer em parede).
fn plano_de_trava(an: &Analise, ci: usize, travar: bool) -> Result<Plano, String> {
    let it = &an.cotas[ci];
    if it.origem == Origem::Eixo {
        return if travar {
            Err(MSG_NAO_TRAVA.into())
        } else {
            Ok(Plano::default())
        };
    }
    let Some(cid) = it.cota.comodo else {
        return if travar {
            Err(MSG_NAO_TRAVA.into())
        } else {
            Ok(Plano::default())
        };
    };
    if travar && (it.origem == Origem::Extra || !it.cota.editavel) {
        return Err(MSG_NAO_TRAVA.into());
    }
    let Some((_, comodo)) = an.comodos.iter().find(|(id, _)| *id == cid) else {
        return Err(MSG_ERRO.into());
    };
    let mut travas: Vec<MedidaTravada> = comodo
        .medidas_travadas
        .iter()
        .filter(|t| !casa_trava(t, it.cota.de, it.cota.ate))
        .copied()
        .collect();
    if travar {
        travas.push(MedidaTravada {
            de: it.cota.de,
            ate: it.cota.ate,
        });
    }
    Ok(Plano {
        comodos: vec![(cid, comodo.contorno.clone(), travas)],
        ..Plano::default()
    })
}

/// Resultado da conta: quanto cada trecho do componente muda, e o deslocamento de cada nó.
struct Conta {
    /// Nós do componente, em ordem de busca. `ordem[0]` é o início da cota.
    ordem: Vec<usize>,
    /// Posição (antes da mudança) de cada nó do componente, na ordem de `ordem`.
    pontos: Vec<PontoPlanta>,
    /// Trechos do componente (índices da rede), na ordem das colunas.
    trechos: Vec<usize>,
    /// Nó local de início e de fim de cada trecho.
    de: Vec<usize>,
    ate: Vec<usize>,
    comprimento: Vec<f64>,
    u: Vec<(f64, f64)>,
    /// Mudança de comprimento de cada trecho (mm).
    dl: Vec<f64>,
    /// Há medida travada no componente (ela entra na conta).
    com_travas: bool,
    /// Deslocamento de cada nó local, antes de escolher o que fica parado.
    desloc: Vec<(f64, f64)>,
}

/// Tipo de linha da conta, para explicar conflitos.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Tipo {
    Fecho,
    Alvo,
    Trava(f64),
    Fixo,
}

/// Mínimos quadrados com pesos: a variável é y = ΔL·√w, então o custo Σ w·ΔL² vira Σ y².
fn ajustar_pesos(nt: usize, linhas: &[Linha], w: &[f64]) -> (Vec<f64>, Ajuste, Vec<Linha>) {
    let raiz: Vec<f64> = w.iter().map(|v| v.sqrt()).collect();
    // A tolerância de cada linha é em mm (resíduo do alvo). `ajustar` a compara com o resíduo
    // normalizado (dividido pela norma da linha), então ela precisa ser dividida pela norma da
    // linha já escalada: senão uma linha de norma grande aceita resíduo grande como zero.
    let escalada: Vec<Linha> = linhas
        .iter()
        .map(|l| {
            let coef: Vec<f64> = l.coef.iter().zip(&raiz).map(|(c, r)| c / r).collect();
            let norma = coef.iter().map(|c| c * c).sum::<f64>().sqrt();
            let tolerancia = if norma > 0.0 {
                l.tolerancia / norma
            } else {
                l.tolerancia
            };
            Linha {
                coef,
                alvo: l.alvo,
                tolerancia,
            }
        })
        .collect();
    let x0 = vec![0.0; nt];
    let aj = ajustar(&x0, &escalada);
    let dl: Vec<f64> = (0..nt)
        .map(|m| aj.x.get(m).copied().unwrap_or(0.0) / raiz[m])
        .collect();
    (dl, aj, escalada)
}

/// Monta e resolve a conta da cota `ci` para o valor `valor`.
fn resolver(an: &Analise, ci: usize, valor: f64) -> Result<Conta, String> {
    let alvo = &an.cotas[ci];
    let (na, nb) = alvo.nos.ok_or_else(|| MSG_NAO_EDITAVEL.to_string())?;
    let nos = an.rede.nos();
    let tr = an.rede.trechos();

    // Componente ligado ao início da cota: busca em largura (ordem determinística).
    let mut adj: Vec<Vec<usize>> = vec![Vec::new(); nos.len()];
    for (j, t) in tr.iter().enumerate() {
        if let Some(v) = adj.get_mut(t.de) {
            v.push(j);
        }
        if let Some(v) = adj.get_mut(t.ate) {
            v.push(j);
        }
    }
    let mut local = vec![usize::MAX; nos.len()];
    let mut ordem = vec![na];
    // Por nó local: (trecho que o trouxe, nó local de quem trouxe).
    let mut pai: Vec<(usize, usize)> = vec![(usize::MAX, usize::MAX)];
    if let Some(l) = local.get_mut(na) {
        *l = 0;
    }
    let mut k = 0;
    while k < ordem.len() {
        let n = ordem[k];
        for j in adj[n].clone() {
            let t = tr[j];
            let outro = if t.de == n { t.ate } else { t.de };
            if local[outro] == usize::MAX {
                local[outro] = ordem.len();
                ordem.push(outro);
                pai.push((j, k));
            }
        }
        k += 1;
    }
    if local[nb] == usize::MAX {
        return Err(MSG_ERRO.into());
    }
    // Trava gravada sem nó: não dá para conferi-la. Ela conta se alguma parede da aresta dela está
    // no componente do alvo (o nó da ponta dessa parede está nele).
    for it in an.cotas.iter() {
        if it.cota.trava != Trava::Travada || it.nos.is_some() {
            continue;
        }
        let Origem::Aresta { contorno, aresta } = it.origem else {
            continue;
        };
        let no_componente = an.contornos[contorno].paredes[aresta]
            .iter()
            .any(|(wi, _)| {
                let id = an.rede.paredes()[*wi].id;
                [false, true]
                    .iter()
                    .filter_map(|&fim| an.rede.no_da_ponta(id, fim))
                    .any(|n| local.get(n).is_some_and(|&l| l != usize::MAX))
            });
        if no_componente {
            return Err(MSG_TRAVA_SEM_NO.into());
        }
    }

    let trechos: Vec<usize> = (0..tr.len())
        .filter(|&j| local[tr[j].de] != usize::MAX)
        .collect();
    let nt = trechos.len();
    let nc = ordem.len();
    let mut coluna = vec![usize::MAX; tr.len()];
    for (m, &j) in trechos.iter().enumerate() {
        coluna[j] = m;
    }
    let de: Vec<usize> = trechos.iter().map(|&j| local[tr[j].de]).collect();
    let ate: Vec<usize> = trechos.iter().map(|&j| local[tr[j].ate]).collect();
    let comprimento: Vec<f64> = trechos.iter().map(|&j| tr[j].s1 - tr[j].s0).collect();
    let u: Vec<(f64, f64)> = trechos
        .iter()
        .map(|&j| {
            dir_do(
                &an.dir,
                an.parede_do_trecho.get(j).copied().unwrap_or(usize::MAX),
            )
        })
        .collect();

    // Deslocamento de cada nó como soma de ±ΔL dos trechos do caminho (matriz s[nó][trecho]).
    let mut s = vec![vec![0.0f64; nt]; nc];
    let mut arvore = vec![false; nt];
    for k in 1..nc {
        let (j, p) = pai[k];
        let sinal = if tr[j].ate == ordem[k] { 1.0 } else { -1.0 };
        let mut linha = s[p].clone();
        linha[coluna[j]] += sinal;
        arvore[coluna[j]] = true;
        s[k] = linha;
    }

    let mut linhas: Vec<Linha> = Vec::new();
    let mut tipos: Vec<Tipo> = Vec::new();
    // 1. Fechamento: cada trecho fora da árvore fecha um laço (x e y).
    for m in 0..nt {
        if arvore[m] {
            continue;
        }
        let (dk, ak) = (de[m], ate[m]);
        let mut cx = vec![0.0; nt];
        let mut cy = vec![0.0; nt];
        for q in 0..nt {
            let dif = s[ak][q] - s[dk][q];
            cx[q] = dif * u[q].0;
            cy[q] = dif * u[q].1;
        }
        cx[m] -= u[m].0;
        cy[m] -= u[m].1;
        for c in [cx, cy] {
            linhas.push(Linha {
                coef: c,
                alvo: 0.0,
                tolerancia: TOL_ALVO,
            });
            tipos.push(Tipo::Fecho);
        }
    }
    // 2. O alvo: u·(Δfim − Δinício) = valor − valor atual.
    let idx_alvo = linhas.len();
    let coef_de = |lb: usize, la: usize, uv: (f64, f64)| -> Vec<f64> {
        (0..nt)
            .map(|q| (s[lb][q] - s[la][q]) * (u[q].0 * uv.0 + u[q].1 * uv.1))
            .collect()
    };
    let (la, lb) = (local[na], local[nb]);
    linhas.push(Linha {
        coef: coef_de(lb, la, alvo.u),
        alvo: valor - alvo.cota.valor,
        tolerancia: TOL_ALVO,
    });
    tipos.push(Tipo::Alvo);
    // 3. Travas válidas de todo o componente, menos a do próprio alvo (a mais valiosa primeiro).
    let mut travas: Vec<(f64, usize)> = Vec::new();
    for (oi, it) in an.cotas.iter().enumerate() {
        if oi == ci || it.cota.trava != Trava::Travada {
            continue;
        }
        let (Some((x, y)), Some(v)) = (it.nos, it.trava_valor) else {
            continue;
        };
        if local[x] != usize::MAX && local[y] != usize::MAX {
            travas.push((v, oi));
        }
    }
    travas.sort_by(|a, b| b.0.total_cmp(&a.0).then(a.1.cmp(&b.1)));
    let com_travas = !travas.is_empty();
    for (v, oi) in travas {
        let it = &an.cotas[oi];
        let Some((x, y)) = it.nos else {
            continue;
        };
        linhas.push(Linha {
            coef: coef_de(local[y], local[x], it.u),
            alvo: v - it.cota.valor,
            tolerancia: TOL_TRAVA,
        });
        tipos.push(Tipo::Trava(v));
    }

    // Pesos: custo ~ 1/raiz(L), com uma pequena preferência pelos trechos mais compridos.
    let delta = valor - alvo.cota.valor;
    let mut ordenados: Vec<usize> = (0..nt).collect();
    ordenados.sort_by(|&a, &b| comprimento[b].total_cmp(&comprimento[a]).then(a.cmp(&b)));
    let mut c = vec![0.0; nt];
    for (r, &m) in ordenados.iter().enumerate() {
        let posicao = if nt > 1 {
            r as f64 / (nt - 1) as f64
        } else {
            0.0
        };
        c[m] = (1.0 + 0.01 * posicao) / comprimento[m].sqrt();
    }
    let piso = 1e-3 * delta.abs();
    let mut eps = delta.abs();
    let mut w = c.clone();
    let (mut dl, _, _) = ajustar_pesos(nt, &linhas, &w);
    for _ in 0..VOLTAS {
        let novo: Vec<f64> = (0..nt)
            .map(|m| c[m] / (dl[m] * dl[m] + eps * eps).powf(0.75))
            .collect();
        if novo.iter().any(|v| !v.is_finite() || *v <= 0.0) {
            break;
        }
        eps = (eps / 2.0).max(piso);
        w = novo;
        let (dl_novo, _, _) = ajustar_pesos(nt, &linhas, &w);
        let mudou = dl
            .iter()
            .zip(&dl_novo)
            .map(|(a, b)| (a - b).abs())
            .fold(0.0, f64::max);
        dl = dl_novo;
        if eps <= piso && mudou < 1e-4 {
            break;
        }
    }

    // Fixação: trecho que quase não mudou vira zero (linhas a mais; se conflitarem, ficam de fora).
    let limite = 0.01f64.max(1e-3 * delta.abs());
    let mut finais = linhas.clone();
    let mut tipos_finais = tipos.clone();
    for (m, &d) in dl.iter().enumerate() {
        if d.abs() < limite {
            let mut coef = vec![0.0; nt];
            coef[m] = 1.0;
            finais.push(Linha {
                coef,
                alvo: 0.0,
                tolerancia: TOL_ALVO,
            });
            tipos_finais.push(Tipo::Fixo);
        }
    }
    let (dl, aj, _) = ajustar_pesos(nt, &finais, &w);
    if dl.iter().any(|v| !v.is_finite()) {
        return Err(MSG_ERRO.into());
    }

    for conf in &aj.conflitos {
        match tipos_finais[conf.linha] {
            Tipo::Fixo => {}
            Tipo::Fecho | Tipo::Alvo => return Err(MSG_ANGULOS.into()),
            Tipo::Trava(v) => {
                // Resolve só com fechamentos e travas (sem o alvo) para saber o valor que o alvo teria.
                let sem_alvo: Vec<Linha> = linhas
                    .iter()
                    .enumerate()
                    .filter(|(k, _)| *k != idx_alvo)
                    .map(|(_, l)| l.clone())
                    .collect();
                let (dl_sem, _, _) = ajustar_pesos(nt, &sem_alvo, &w);
                let mudaria: f64 = coef_de(lb, la, alvo.u)
                    .iter()
                    .zip(&dl_sem)
                    .map(|(c, x)| c * x)
                    .sum();
                let esperado = alvo.cota.valor + mudaria;
                let mut valores = vec![v];
                for &dep in &conf.depende_de {
                    if let Some(Tipo::Trava(dv)) = tipos_finais.get(dep) {
                        valores.push(*dv);
                    }
                }
                return Err(msg_travas(valores, valor, esperado));
            }
        }
    }
    if !aj.aceitas.contains(&idx_alvo) && !aj.redundantes.contains(&idx_alvo) {
        return Err(MSG_ANGULOS.into());
    }

    // Deslocamento de cada nó: Σ ΔL·u dos trechos do caminho.
    let mut desloc = vec![(0.0, 0.0); nc];
    for (k, d) in desloc.iter_mut().enumerate() {
        for m in 0..nt {
            let v = s[k][m] * dl[m];
            d.0 += v * u[m].0;
            d.1 += v * u[m].1;
        }
    }
    let pontos: Vec<PontoPlanta> = ordem.iter().map(|&n| nos[n].ponto).collect();
    Ok(Conta {
        ordem,
        pontos,
        trechos,
        de,
        ate,
        comprimento,
        u,
        dl,
        desloc,
        com_travas,
    })
}

/// Mensagem do conflito com travas. `pedido` é o valor digitado; `esperado`, o que a medida teria
/// só com as travas e os fechamentos. Valores em mm inteiros; a diferença, com uma casa decimal
/// (vírgula) quando é menor que 1 mm.
fn msg_travas(valores: Vec<f64>, pedido: f64, esperado: f64) -> String {
    let mut inteiros: Vec<i64> = valores.iter().map(|v| v.round() as i64).collect();
    inteiros.sort_unstable();
    inteiros.dedup();
    let mut nomes: Vec<String> = inteiros
        .iter()
        .take(TRAVAS_NA_MENSAGEM)
        .map(|v| v.to_string())
        .collect();
    let lista = match nomes.len() {
        0 => String::new(),
        1 => nomes.remove(0),
        _ => {
            let ultimo = nomes.pop().unwrap_or_default();
            format!("{} e {}", nomes.join(", "), ultimo)
        }
    };
    let diferenca = (pedido - esperado).abs();
    let por = if diferenca < 1.0 {
        format!("{diferenca:.1}").replace('.', ",")
    } else {
        format!("{}", diferenca.round() as i64)
    };
    let seria = esperado.round() as i64;
    if inteiros.len() == 1 {
        format!(
            "Não fecha com a medida travada ({lista} mm) por {por} mm. Com ela, esta medida seria {seria} mm. Use esse valor, destrave-a ou confira a espessura das paredes."
        )
    } else {
        format!(
            "Não fecha com as medidas travadas ({lista} mm) por {por} mm. Com elas, esta medida seria {seria} mm. Use esse valor, destrave uma delas ou confira a espessura das paredes."
        )
    }
}

/// Recusas de tamanho: parede que encurta demais, e correção que mexe demais no resto da planta.
fn verificar_trechos(
    conta: &Conta,
    alvo: (PontoPlanta, PontoPlanta),
    delta: f64,
) -> Result<(), String> {
    let demais = if conta.com_travas {
        MSG_DEMAIS_TRAVADAS
    } else {
        MSG_DEMAIS
    };
    let (a, b) = alvo;
    let comp = dist(a, b);
    let (ux, uy) = unitario(b.x - a.x, b.y - a.y);
    for m in 0..conta.trechos.len() {
        let dl = conta.dl[m];
        if dl < -0.01 && conta.comprimento[m] + dl < PAREDE_MIN_MM {
            return Err(MSG_PAREDE_CURTA.into());
        }
        let (pd, pa) = (conta.pontos[conta.de[m]], conta.pontos[conta.ate[m]]);
        let paralelo = (conta.u[m].0 * ux + conta.u[m].1 * uy).abs() > 0.999;
        let no_alvo = [pd, pa].iter().all(|p| {
            let rel = (p.x - a.x, p.y - a.y);
            let ao_longo = rel.0 * ux + rel.1 * uy;
            let lateral = (ux * rel.1 - uy * rel.0).abs();
            lateral <= 1.0 && ao_longo >= -1.0 && ao_longo <= comp + 1.0
        });
        let do_alvo = paralelo && no_alvo;
        if !do_alvo && dl.abs() > 10.0 * delta.abs() && dl.abs() > 50.0 {
            return Err(demais.into());
        }
    }
    Ok(())
}

/// Posições depois da conta: por nó, o deslocamento, a posição nova e se anda.
struct Mov {
    desloc: Vec<(f64, f64)>,
    pos: Vec<PontoPlanta>,
    andou: Vec<bool>,
}

fn snap(v: f64) -> f64 {
    if (v - v.round()).abs() < 1e-6 {
        v.round()
    } else {
        v
    }
}

fn eixo_de(p: (f64, f64), eixo: usize) -> f64 {
    if eixo == 0 { p.0 } else { p.1 }
}

fn set_eixo(p: &mut (f64, f64), eixo: usize, v: f64) {
    if eixo == 0 {
        p.0 = v;
    } else {
        p.1 = v;
    }
}

fn movimento(conta: &Conta, nos_ponto: &[PontoPlanta]) -> Mov {
    let nc = conta.ordem.len();
    let nt = conta.trechos.len();
    // O nó parado: o que deixa mais comprimento de parede parado (empate: o primeiro, o início).
    let mut melhor: Option<(f64, usize)> = None;
    for c in 0..nc {
        let (cx, cy) = conta.desloc[c];
        let parado: Vec<bool> = conta
            .desloc
            .iter()
            .map(|(x, y)| (x - cx).hypot(y - cy) < PARADO_MM)
            .collect();
        let pontuacao: f64 = (0..nt)
            .filter(|&m| parado[conta.de[m]] && parado[conta.ate[m]])
            .map(|m| conta.comprimento[m])
            .sum();
        if melhor.is_none_or(|(s, _)| pontuacao > s) {
            melhor = Some((pontuacao, c));
        }
    }
    let c = melhor.map_or(0, |(_, c)| c);
    let (tx, ty) = conta.desloc[c];
    let mut local: Vec<(f64, f64)> = conta.desloc.iter().map(|(x, y)| (x - tx, y - ty)).collect();
    for v in local.iter_mut() {
        if v.0.abs() < PARADO_MM {
            v.0 = 0.0;
        }
        if v.1.abs() < PARADO_MM {
            v.1 = 0.0;
        }
    }
    let mut desloc = vec![(0.0, 0.0); nos_ponto.len()];
    for (k, &n) in conta.ordem.iter().enumerate() {
        desloc[n] = local[k];
    }
    // Nós que tinham a mesma coordenada e andaram o mesmo tanto continuam iguais, bit a bit.
    for eixo in 0..2 {
        let mut vistos: Vec<(u64, f64)> = Vec::new();
        for (k, &n) in conta.ordem.iter().enumerate() {
            let v = eixo_de(desloc[n], eixo);
            if v == 0.0 {
                continue;
            }
            let bits = eixo_de((conta.pontos[k].x, conta.pontos[k].y), eixo).to_bits();
            match vistos
                .iter()
                .find(|e| e.0 == bits && (e.1 - v).abs() < PARADO_MM)
                .map(|e| e.1)
            {
                Some(igual) => set_eixo(&mut desloc[n], eixo, igual),
                None => vistos.push((bits, v)),
            }
        }
    }
    let mut pos = nos_ponto.to_vec();
    let mut andou = vec![false; nos_ponto.len()];
    for &n in &conta.ordem {
        let (dx, dy) = desloc[n];
        if dx == 0.0 && dy == 0.0 {
            continue;
        }
        andou[n] = true;
        let x = if dx != 0.0 {
            snap(nos_ponto[n].x + dx)
        } else {
            nos_ponto[n].x
        };
        let y = if dy != 0.0 {
            snap(nos_ponto[n].y + dy)
        } else {
            nos_ponto[n].y
        };
        pos[n] = PontoPlanta::novo(x, y);
    }
    Mov { desloc, pos, andou }
}

/// Ponta nova de uma parede cujo nó andou: soma-se sempre o vetor `ponta − nó` ao nó novo. Para ponta
/// exata, o vetor é zero (a ponta vai para o nó); para ponta a até 1 mm do nó, ela mantém a folga.
fn nova_ponta(no: &No, ponta: PontoPlanta, pos_novo: PontoPlanta) -> PontoPlanta {
    PontoPlanta::novo(
        pos_novo.x + (ponta.x - no.ponto.x),
        pos_novo.y + (ponta.y - no.ponto.y),
    )
}

fn proj(p: PontoPlanta, ini: PontoPlanta, dir: (f64, f64)) -> f64 {
    (p.x - ini.x) * dir.0 + (p.y - ini.y) * dir.1
}

/// Trecho da parede `wi` que contém a posição `c` (mm do início, no eixo antigo).
fn trecho_que_contem(an: &Analise, wi: usize, c: f64) -> Option<usize> {
    let mut mais_perto: Option<(f64, usize)> = None;
    for (j, t) in an.rede.trechos().iter().enumerate() {
        if an.parede_do_trecho.get(j) != Some(&wi) {
            continue;
        }
        if c >= t.s0 - 1e-6 && c <= t.s1 + 1e-6 {
            return Some(j);
        }
        let d = if c < t.s0 { t.s0 - c } else { c - t.s1 };
        if mais_perto.is_none_or(|(md, _)| d < md) {
            mais_perto = Some((d, j));
        }
    }
    mais_perto.map(|(_, j)| j)
}

fn msg_cabe(tipo: TipoAbertura, mm: f64) -> String {
    let n = mm.max(0.0).round() as i64;
    let nome = match tipo {
        TipoAbertura::Porta => "A porta",
        TipoAbertura::Janela => "A janela",
        TipoAbertura::Vao => "O vão",
    };
    format!("{nome} não cabe mais nessa parede: ela ficaria com {n} mm.")
}

/// Posição nova, ancorada no início do trecho e, se não couber, no fim. `Err` com o tamanho do trecho.
fn posicao_no_trecho(
    an: &Analise,
    mov: &Mov,
    ini: PontoPlanta,
    dir: (f64, f64),
    j: usize,
    c_antigo: f64,
    largura: f64,
) -> Result<f64, f64> {
    let t = an.rede.trechos()[j];
    let nos = an.rede.nos();
    // `t.s0` e `t.s1` são as pontas reais da parede (T na face: a ponta fica a alguns mm do nó, no
    // eixo da outra parede). O desvio entre a ponta e o nó não muda, então soma-se à projeção nova.
    let velho_ini = an
        .parede_do_trecho
        .get(j)
        .and_then(|&wi| an.rede.paredes().get(wi))
        .map_or(ini, |w| w.inicio);
    let desvio_de = t.s0 - proj(nos[t.de].ponto, velho_ini, dir);
    let desvio_ate = t.s1 - proj(nos[t.ate].ponto, velho_ini, dir);
    let s_de = proj(mov.pos[t.de], ini, dir) + desvio_de;
    let s_ate = proj(mov.pos[t.ate], ini, dir) + desvio_ate;
    let (lo, hi) = (s_de.min(s_ate), s_de.max(s_ate));
    let cabe = |p: f64| p >= lo - 1e-6 && p + largura <= hi + 1e-6;
    // Ruído de ponto flutuante logo antes do início vira o início.
    let limpa = |p: f64| if (-1e-6..0.0).contains(&p) { 0.0 } else { p };
    let p1 = s_de + (c_antigo - t.s0) - largura / 2.0;
    // Trecho que não mudou de comprimento fica onde está: não precisa caber de novo.
    let parado = ((hi - lo) - (t.s1 - t.s0)).abs() < 1e-6;
    if parado || cabe(p1) {
        return Ok(limpa(p1));
    }
    let p2 = s_ate - (t.s1 - c_antigo) - largura / 2.0;
    if cabe(p2) {
        return Ok(limpa(p2));
    }
    Err(hi - lo)
}

/// Geometria nova: paredes, aberturas e pontos de parede (sem cômodos).
fn geometria(projeto: &Projeto, an: &Analise, mov: &Mov) -> Result<Plano, String> {
    let rede = &an.rede;
    let nos = rede.nos();
    let mut plano = Plano::default();
    let mut ini_fim: Vec<(PontoPlanta, PontoPlanta)> =
        rede.paredes().iter().map(|w| (w.inicio, w.fim)).collect();
    for (wi, w) in rede.paredes().iter().enumerate() {
        let (Some(na), Some(nb)) = (rede.no_da_ponta(w.id, false), rede.no_da_ponta(w.id, true))
        else {
            continue;
        };
        if !mov.andou[na] && !mov.andou[nb] {
            continue;
        }
        // Ponta de nó que não andou fica bit a bit (mesmo a 0,6 mm do nó).
        let ini = if mov.andou[na] {
            nova_ponta(&nos[na], w.inicio, mov.pos[na])
        } else {
            w.inicio
        };
        let fim = if mov.andou[nb] {
            nova_ponta(&nos[nb], w.fim, mov.pos[nb])
        } else {
            w.fim
        };
        ini_fim[wi] = (ini, fim);
        plano.paredes.push((w.id, ini, fim));
    }

    // Aberturas e pontos de parede: a distância ao início do trecho em que estão é a que se mantém.
    let vista = projeto.vista();
    // (parede, posição antiga, posição nova, largura, mudou)
    let mut colocadas: Vec<(usize, f64, f64, f64, bool)> = Vec::new();
    for (aid, ab) in vista.aberturas().iter() {
        let Some(wi) = rede.paredes().iter().position(|p| p.id == ab.parede) else {
            continue;
        };
        let c_antigo = ab.posicao + ab.largura / 2.0;
        let Some(j) = trecho_que_contem(an, wi, c_antigo) else {
            continue;
        };
        let t = rede.trechos()[j];
        let dir = rede.paredes()[wi].direcao;
        // Posição é medida do início da parede: se o início andou, a abertura anda mesmo com o trecho parado.
        if !mov.andou[t.de] && !mov.andou[t.ate] && ini_fim[wi].0 == rede.paredes()[wi].inicio {
            colocadas.push((wi, ab.posicao, ab.posicao, ab.largura, false));
            continue;
        }
        let nova = posicao_no_trecho(an, mov, ini_fim[wi].0, dir, j, c_antigo, ab.largura)
            .map_err(|tam| msg_cabe(ab.tipo, tam))?;
        let mudou = (nova - ab.posicao).abs() > 1e-9;
        if mudou {
            plano.aberturas.push((aid, nova));
        }
        colocadas.push((wi, ab.posicao, nova, ab.largura, mudou));
    }
    for (i, a) in colocadas.iter().enumerate() {
        for b in &colocadas[i + 1..] {
            if a.0 != b.0 || !(a.4 || b.4) {
                continue;
            }
            let sobra = (a.2 + a.3).min(b.2 + b.3) - a.2.max(b.2);
            let sobra_antes = (a.1 + a.3).min(b.1 + b.3) - a.1.max(b.1);
            // Sobreposição nova recusa. Uma que já existia (projeto importado) só recusa se cresceu
            // mais que AUMENTO_DA_SOBREPOSICAO_MM.
            let ja_havia = sobra_antes > 1e-6;
            if sobra > 1e-6 && (!ja_havia || sobra - sobra_antes > AUMENTO_DA_SOBREPOSICAO_MM) {
                return Err(MSG_SOBREPOSTA.into());
            }
        }
    }
    for (pid, p) in vista.pontos().iter() {
        let ApoioDoPonto::Parede {
            parede, posicao, ..
        } = &p.apoio
        else {
            continue;
        };
        let Some(wi) = rede.paredes().iter().position(|w| w.id == *parede) else {
            continue;
        };
        let Some(j) = trecho_que_contem(an, wi, *posicao) else {
            continue;
        };
        let t = rede.trechos()[j];
        let dir = rede.paredes()[wi].direcao;
        // Mesma regra da abertura: a posição é medida do início da parede.
        if !mov.andou[t.de] && !mov.andou[t.ate] && ini_fim[wi].0 == rede.paredes()[wi].inicio {
            continue;
        }
        let nova = posicao_no_trecho(an, mov, ini_fim[wi].0, dir, j, *posicao, 0.0)
            .map_err(|_| MSG_PONTO_DE_PAREDE.to_string())?;
        if (nova - *posicao).abs() > 1e-9 {
            plano.pontos.push((pid, nova));
        }
    }
    Ok(plano)
}

/// Cômodos que mudam de forma, como ficam (os detectados depois da mudança), e as travas deles.
/// Confere, num ensaio, que cada cômodo continua com o formato de antes e que os pontos de piso e
/// forro continuam dentro.
fn comodos_depois(
    projeto: &Projeto,
    an: &Analise,
    ci: usize,
    mov: &Mov,
    travar: bool,
    geo: &Plano,
) -> Result<Vec<ComodoNovo>, String> {
    let mut ensaio = projeto.clone();
    ensaio
        .transacao("Ensaio da medida", |tx| aplicar(tx, geo))
        .map_err(|_| MSG_ERRO.to_string())?;
    let ambientes_da_rede: BTreeSet<Id<Ambiente>> =
        an.contornos.iter().map(|c| c.ambiente).collect();
    let detectados: BTreeMap<Id<Ambiente>, Vec<Vec<PontoPlanta>>> = ambientes_da_rede
        .into_iter()
        .map(|a| (a, ensaio.detectar_contornos_de_ambiente(a)))
        .collect();
    let alvo_origem = match an.cotas[ci].origem {
        Origem::Aresta { contorno, aresta } => Some((contorno, aresta)),
        _ => None,
    };
    let mut saida: Vec<ComodoNovo> = Vec::new();
    for (cid, comodo) in &an.comodos {
        let Some(k) = an.contornos.iter().position(|c| c.comodo == Some(*cid)) else {
            continue;
        };
        let c = &an.contornos[k];
        let n = c.pontos.len();
        if !(0..n).any(|i| c.nos[i].is_some_and(|no| mov.andou[no])) {
            continue;
        }
        let movidos: Vec<PontoPlanta> = (0..n)
            .map(|i| {
                let (dx, dy) = c.nos[i].map_or((0.0, 0.0), |no| mov.desloc[no]);
                PontoPlanta::novo(c.pontos[i].x + dx, c.pontos[i].y + dy)
            })
            .collect();
        let novo = detectados
            .get(&c.ambiente)
            .and_then(|todos| todos.iter().find(|d| equivalentes(d, &movidos)))
            .cloned()
            .ok_or_else(|| MSG_FORMATO.to_string())?;

        let aresta_do_alvo = match alvo_origem {
            Some((kk, i)) if kk == k => Some(i),
            _ => None,
        };
        let mut travas: Vec<MedidaTravada> = Vec::new();
        for t in &comodo.medidas_travadas {
            if aresta_do_alvo.is_some_and(|i| casa_trava(t, c.pontos[i], c.pontos[(i + 1) % n])) {
                continue;
            }
            // As pontas da trava andam junto com o vértice que elas estão.
            let mover = |p: PontoPlanta| -> PontoPlanta {
                c.pontos
                    .iter()
                    .enumerate()
                    .filter(|(_, q)| dist(p, **q) <= TOL_PONTA)
                    .min_by(|(_, q1), (_, q2)| dist(p, **q1).total_cmp(&dist(p, **q2)))
                    .map_or(p, |(i, _)| movidos[i])
            };
            travas.push(MedidaTravada {
                de: mover(t.de),
                ate: mover(t.ate),
            });
        }
        if let Some(i) = aresta_do_alvo
            && travar
        {
            travas.push(MedidaTravada {
                de: movidos[i],
                ate: movidos[(i + 1) % n],
            });
        }
        saida.push((*cid, novo, travas));
    }

    for (_, pt) in ensaio.vista().pontos().iter() {
        let (cid, ponto) = match &pt.apoio {
            ApoioDoPonto::Piso { comodo, ponto } | ApoioDoPonto::Forro { comodo, ponto } => {
                (*comodo, *ponto)
            }
            ApoioDoPonto::Parede { .. } => continue,
        };
        if let Some((_, contorno, _)) = saida.iter().find(|(id, _, _)| *id == cid)
            && !ponto_no_poligono(ponto, contorno)
        {
            return Err(MSG_PISO.into());
        }
    }
    Ok(saida)
}

/// Ponto a até 1 mm de uma face ou do eixo da parede, dentro do trecho dela.
fn perto_da_parede(w: &ParedeDaRede, p: PontoPlanta) -> bool {
    let (dx, dy) = (p.x - w.inicio.x, p.y - w.inicio.y);
    let s = dx * w.direcao.0 + dy * w.direcao.1;
    let d = dx * w.normal().0 + dy * w.normal().1;
    let (lo, hi) = w.faixa_do_corpo();
    s >= -1.0 && s <= w.comprimento + 1.0 && [0.0, lo, hi].iter().any(|f| (d - f).abs() <= 1.0)
}

/// Prévia: outras cotas que mudam, móveis e paredes de fora.
fn previa_de(
    projeto: &Projeto,
    an: &Analise,
    ci: usize,
    mov: &Mov,
    do_croqui: &BTreeSet<Id<Parede>>,
    geo: &Plano,
    comodos: &[ComodoNovo],
) -> Previa {
    let mut mudancas = Vec::new();
    for (oi, it) in an.cotas.iter().enumerate() {
        if oi == ci {
            continue;
        }
        let Some((x, y)) = it.nos else {
            continue;
        };
        let (dx, dy) = (mov.desloc[x], mov.desloc[y]);
        if dx == (0.0, 0.0) && dy == (0.0, 0.0) {
            continue;
        }
        let de = PontoPlanta::novo(it.cota.de.x + dx.0, it.cota.de.y + dx.1);
        let ate = PontoPlanta::novo(it.cota.ate.x + dy.0, it.cota.ate.y + dy.1);
        let para = dist(de, ate);
        if (para - it.cota.valor).abs() > MUDANCA_MM {
            mudancas.push(Mudanca {
                de: it.cota.valor,
                para,
                meio: PontoPlanta::novo((de.x + ate.x) / 2.0, (de.y + ate.y) / 2.0),
            });
        }
    }
    let ambientes: BTreeSet<Id<Ambiente>> = geo
        .paredes
        .iter()
        .filter_map(|(id, _, _)| an.rede.paredes().iter().find(|p| p.id == *id))
        .map(|p| p.ambiente)
        .collect();
    let moveis_no_ambiente = projeto
        .vista()
        .moveis()
        .iter()
        .filter(|(_, m)| ambientes.contains(&m.ambiente))
        .count();
    let paredes_de_fora = geo
        .paredes
        .iter()
        .filter(|(id, _, _)| !do_croqui.contains(id))
        .count();
    // Cômodo que não tinha contorno detectado e tem vértice na parede que muda: não acompanha.
    let que_mudam: Vec<&ParedeDaRede> = an
        .rede
        .paredes()
        .iter()
        .filter(|w| geo.paredes.iter().any(|(id, _, _)| *id == w.id))
        .collect();
    let sem_contorno = an
        .comodos
        .iter()
        .filter(|(cid, _)| !an.contornos.iter().any(|c| c.comodo == Some(*cid)))
        .filter(|(_, c)| {
            c.contorno
                .iter()
                .any(|q| que_mudam.iter().any(|w| perto_da_parede(w, *q)))
        })
        .count();
    // Pisos e forros com contorno próprio dos cômodos que foram reescritos.
    let reescritos: BTreeSet<Id<Comodo>> = comodos.iter().map(|(id, _, _)| *id).collect();
    let pisos = projeto
        .vista()
        .pisos()
        .iter()
        .filter(|(_, p)| p.contorno.is_some() && reescritos.contains(&p.comodo))
        .count();
    let forros = projeto
        .vista()
        .forros()
        .iter()
        .filter(|(_, f)| f.contorno.is_some() && reescritos.contains(&f.comodo))
        .count();
    Previa {
        mudancas,
        moveis_no_ambiente,
        paredes_de_fora,
        comodos_que_nao_acompanham: sem_contorno + pisos + forros,
    }
}

/// A conta inteira, sem gravar. [`prever`] e [`definir`] usam esta função.
/// Devolve o plano e o nome da transação.
fn planejar(
    projeto: &Projeto,
    nivel: Id<Nivel>,
    alvo: &Alvo,
    valor: f64,
    travar: bool,
    do_croqui: &BTreeSet<Id<Parede>>,
) -> Result<(Plano, &'static str), String> {
    if !valor.is_finite() || !(MIN_MM..=MAX_MM).contains(&valor) {
        return Err(MSG_FAIXA.into());
    }
    let an = analisar(projeto, nivel);
    let ci = achar_cota(&an, alvo).ok_or_else(|| MSG_MUDOU.to_string())?;
    let (valor_atual, editavel, origem, tem_comodo) = {
        let it = &an.cotas[ci];
        (
            it.cota.valor,
            it.cota.editavel,
            it.origem,
            it.cota.comodo.is_some(),
        )
    };
    let delta = valor - valor_atual;
    if delta.abs() <= IGUAL_MM {
        let nome = if travar {
            "Travar medida"
        } else {
            "Destravar medida"
        };
        return Ok((plano_de_trava(&an, ci, travar)?, nome));
    }
    if !editavel {
        return Err(MSG_NAO_EDITAVEL.into());
    }
    if travar && (!matches!(origem, Origem::Aresta { .. }) || !tem_comodo) {
        return Err(MSG_NAO_TRAVA.into());
    }

    let conta = resolver(&an, ci, valor)?;
    let (a, b) = (an.cotas[ci].cota.de, an.cotas[ci].cota.ate);
    verificar_trechos(&conta, (a, b), delta)?;
    let nos_ponto: Vec<PontoPlanta> = an.rede.nos().iter().map(|n| n.ponto).collect();
    let mov = movimento(&conta, &nos_ponto);
    let mut geo = geometria(projeto, &an, &mov)?;
    let comodos = comodos_depois(projeto, &an, ci, &mov, travar, &geo)?;
    geo.previa = previa_de(projeto, &an, ci, &mov, do_croqui, &geo, &comodos);
    let plano = Plano { comodos, ..geo };
    Ok((plano, "Corrigir medida"))
}

/// O que a correção faria, sem gravar nada. Erro: a mensagem em português, e o projeto não muda.
pub fn prever(
    projeto: &Projeto,
    nivel: Id<Nivel>,
    alvo: &Alvo,
    valor: f64,
    do_croqui: &BTreeSet<Id<Parede>>,
) -> Result<Previa, String> {
    planejar(projeto, nivel, alvo, valor, false, do_croqui).map(|(plano, _)| plano.previa)
}

/// Corrige a medida e grava (paredes, aberturas, pontos de parede, cômodos e travas), numa transação só.
/// `travar`: a aresta do alvo passa a ter a trava com o valor novo. Devolve a prévia e o registro
/// para o desfazer. Erro: nada muda.
pub fn definir(
    projeto: &mut Projeto,
    nivel: Id<Nivel>,
    alvo: &Alvo,
    valor: f64,
    travar: bool,
    do_croqui: &BTreeSet<Id<Parede>>,
) -> Result<(Previa, Registro), String> {
    let (plano, nome) = planejar(projeto, nivel, alvo, valor, travar, do_croqui)?;
    if nome != "Corrigir medida" && nada_muda(projeto, &plano) {
        return Err(MSG_JA_E_ESSA.into());
    }
    let (_, registro) = projeto
        .transacao(nome, |tx| aplicar(tx, &plano))
        .map_err(|_| MSG_ERRO.to_string())?;
    Ok((plano.previa, registro))
}

/// O plano não muda parede, abertura, ponto nem cômodo (nem as travas deles).
fn nada_muda(projeto: &Projeto, plano: &Plano) -> bool {
    plano.paredes.is_empty()
        && plano.aberturas.is_empty()
        && plano.pontos.is_empty()
        && plano.comodos.iter().all(|(cid, contorno, travas)| {
            projeto.vista().comodos().obter(*cid).is_some_and(|c| {
                c.contorno == *contorno
                    && c.medidas_travadas.len() == travas.len()
                    && travas.iter().all(|t| c.medidas_travadas.contains(t))
            })
        })
}

/// Trava ou destrava a medida (só aresta de cômodo). Erro: nada muda.
pub fn travar(
    projeto: &mut Projeto,
    nivel: Id<Nivel>,
    alvo: &Alvo,
    travada: bool,
) -> Result<Registro, String> {
    let an = analisar(projeto, nivel);
    let ci = achar_cota(&an, alvo).ok_or_else(|| MSG_MUDOU.to_string())?;
    let plano = plano_de_trava(&an, ci, travada)?;
    let nome = if travada {
        "Travar medida"
    } else {
        "Destravar medida"
    };
    let (_, registro) = projeto
        .transacao(nome, |tx| aplicar(tx, &plano))
        .map_err(|_| MSG_ERRO.to_string())?;
    Ok(registro)
}

#[cfg(test)]
mod testes_de_mensagem {
    use super::*;

    #[test]
    fn duas_travas_citam_as_duas_e_o_valor_que_a_medida_teria() {
        assert_eq!(
            msg_travas(vec![4987.0, 2480.0], 2360.0, 2357.0),
            "Não fecha com as medidas travadas (2480 e 4987 mm) por 3 mm. Com elas, esta medida seria 2357 mm. Use esse valor, destrave uma delas ou confira a espessura das paredes."
        );
    }

    #[test]
    fn uma_trava_so_nao_usa_o_plural() {
        assert_eq!(
            msg_travas(vec![3012.0], 3015.0, 3012.0),
            "Não fecha com a medida travada (3012 mm) por 3 mm. Com ela, esta medida seria 3012 mm. Use esse valor, destrave-a ou confira a espessura das paredes."
        );
    }

    #[test]
    fn diferenca_menor_que_um_milimetro_tem_uma_casa_com_virgula() {
        let m = msg_travas(vec![3012.0], 3012.6, 3012.0);
        assert!(m.contains("por 0,6 mm"), "{m}");
    }

    #[test]
    fn no_maximo_quatro_travas_e_sem_repetir_valor() {
        let m = msg_travas(
            vec![1000.0, 1000.2, 2000.0, 3000.0, 4000.0, 5000.0],
            10.0,
            9.0,
        );
        assert!(m.contains("(1000, 2000, 3000 e 4000 mm)"), "{m}");
        assert!(!m.contains("5000"), "{m}");
    }

    #[test]
    fn trecho_com_travas_usa_a_mensagem_de_confirmar_as_travadas() {
        let conta = Conta {
            ordem: vec![0, 1],
            pontos: vec![PontoPlanta::novo(0.0, 0.0), PontoPlanta::novo(1000.0, 0.0)],
            trechos: vec![0],
            de: vec![0],
            ate: vec![1],
            comprimento: vec![1000.0],
            u: vec![(1.0, 0.0)],
            dl: vec![-500.0],
            desloc: vec![(0.0, 0.0), (0.0, 0.0)],
            com_travas: true,
        };
        let longe = (
            PontoPlanta::novo(5000.0, 0.0),
            PontoPlanta::novo(5001.0, 0.0),
        );
        assert_eq!(
            verificar_trechos(&conta, longe, 1.0).expect_err("mexeria demais"),
            "Essa correção mexeria demais no resto da planta. Confira as medidas travadas."
        );
        let sem = Conta {
            com_travas: false,
            ..conta
        };
        assert_eq!(
            verificar_trechos(&sem, longe, 1.0).expect_err("mexeria demais"),
            "Essa correção mexeria demais no resto da planta. Corrija antes as outras medidas."
        );
    }
}
