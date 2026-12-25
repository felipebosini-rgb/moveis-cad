//! Balões com o número de cada peça nas vistas de marcenaria (D8, M4b). Cada peça leva um balão (círculo;
//! cápsula para três dígitos ou mais; "?" em vermelho com contorno duplo para a peça sem número) num lugar
//! livre da parte que ela deixa ver. Se não cabe ali, o balão vai para fora, com uma chamada até a peça.
//! O que outra peça tapa não conta. Medidas de papel (mm) valem vezes a escala da vista; as do modelo, não.
//! A hachura da seção do corte não é obstáculo: um balão "dentro" de uma seção hachurada grande sai sobre a
//! hachura, que é só o padrão de fundo da seção.

use std::cmp::Ordering;
use std::collections::{BTreeMap, BTreeSet};

use modelo::{Chapa, Documento2D, Entidade2D, Forma2D, Id, IdQualquer, Movel, Uuid};

use super::super::CodigoDeAviso;
use super::super::construtor::{Construtor, camadas};
use super::super::geo::{P, Poligono, TOL, dentro_ou_na_fronteira, dist, finito, ponto_a_segmento};
use super::super::rotulos::{self, COR_A_DEFINIR};
use super::pecas::Peca;
use super::projecao::{ParteVisivel, Quadro, partes_visiveis_da_peca, vistos_do_quadro};

/// Raio do balão de um ou dois dígitos, e do contorno de dentro do "?", em mm de papel.
const RAIO: f64 = 3.0;
/// Raio do segundo contorno do "?", em mm de papel.
const RAIO_DE_FORA: f64 = 3.6;
/// Altura do número, em mm de papel.
const ALTURA_DO_TEXTO: f64 = 2.5;
/// Folga entre o texto e a borda do balão, em mm de papel.
const FOLGA: f64 = 0.5;
/// Primeira distância do balão de fora à âncora, em mm de papel, se o balão tem até dois dígitos. Com mais,
/// a distância é `a + 2` (ver `distancias`), para a cápsula não cobrir a âncora.
const DISTANCIA_MINIMA: f64 = 5.0;
/// Passo entre as distâncias do balão de fora, em mm de papel.
const PASSO: f64 = 2.0;
/// Distância máxima do balão de fora à âncora, em mm de papel (não inclusiva).
const DISTANCIA_MAXIMA: f64 = 30.0;
/// Raio do ponto na âncora, em mm de papel.
const RAIO_DO_PONTO: f64 = 0.4;
/// Folga mínima, em mm do modelo, de um ponto até a borda da parte que o vê (a da própria silhueta e a da
/// tapa, na interna): a fresta entre peças não passa de 1,25 mm de cada lado, e um fundo de 3 mm ainda deixa
/// o centro da faixa valendo.
pub(super) const FOLGA_VISIVEL: f64 = 1.25;
/// Folga que o texto ganha nos quatro lados antes de o balão poder encostar nele, em mm de papel.
const FOLGA_DO_TEXTO: f64 = 1.0;
/// Folga mínima, em mm do modelo, contra as arestas de quem tapa a peça na externa. Nas outras vistas, a
/// folga contra a tapa é a `FOLGA_VISIVEL`.
pub(super) const FOLGA_NA_EXTERNA: f64 = 2.5;
/// Folga mínima no corte, em mm do modelo: lá nada tapa, e a seção pode ser fina.
pub(super) const FOLGA_NO_CORTE: f64 = 0.2;
/// Frações do lado mais comprido da região em que a chamada pode sair, na ordem das âncoras de
/// reserva (depois da âncora de maior folga): 1/4, 3/4, 1/8, 7/8, 3/8, 5/8, 1/16, 15/16.
const FRACOES_DA_ANCORA: [f64; 8] = [0.25, 0.75, 0.125, 0.875, 0.375, 0.625, 0.0625, 0.9375];
/// Pontos por lado da grade de cada parte (ímpar: a amostra do meio cai no centro).
const AMOSTRAS: usize = 25;
/// Balões por vista. Passando disso, as peças restantes ficam sem balão, com aviso.
const MAX_BALOES: usize = 400;
/// Comparações que a avaliação das peças pode gastar (cada teste de ponto contra aresta e de tapador conta,
/// e cada tapador guardado custa 1). Acabou: as peças que sobram não são avaliadas e vão para o aviso; as já
/// avaliadas ainda são colocadas.
pub(super) const ORCAMENTO_DA_AVALIACAO: u64 = 40_000_000;
/// Comparações que a colocação dos balões pode gastar (cada teste de candidato contra obstáculo e de chamada
/// conta). Acabou: as peças que sobram ficam sem balão, com aviso.
pub(super) const ORCAMENTO_DA_COLOCACAO: u64 = 40_000_000;
/// Quantos números o aviso de sem lugar lista antes de "e mais N".
const NUMEROS_NO_AVISO: usize = 20;
/// Ângulos (graus) em que o balão de fora é tentado, na ordem da busca.
const ANGULOS: [f64; 16] = [
    45.0, 135.0, -45.0, -135.0, 0.0, 90.0, 180.0, -90.0, 22.5, 67.5, 112.5, 157.5, -22.5, -67.5,
    -112.5, -157.5,
];

/// De onde vêm as partes visíveis das peças de uma vista. Cada quadro só é contado dentro de `escrever`,
/// peça a peça: não se guardam os quadros inteiros com o que cada peça tapa.
pub(super) enum Visao<'a, 'p> {
    /// As peças num quadro, com a regra de tapar (externa e interna).
    Pecas {
        pecas: &'a [Peca<'p>],
        q: &'a Quadro,
    },
    /// O corte: cada polígono da seção desenhada é uma parte, e nada tapa a seção.
    Secoes {
        cortadas: &'a [Peca<'p>],
        secoes: &'a [Vec<Poligono>],
    },
    /// Peças já prontas (id, número e partes): a entrada dos testes, que não tem projeto nem peças.
    #[cfg(test)]
    Prontas(Vec<(Id<Chapa>, u32, Vec<ParteVisivel>)>),
}

/// Um ponto que vale numa parte: onde, a folga até a borda e a distância ao centro da caixa da parte.
#[derive(Clone, Copy)]
struct Ponto {
    p: P,
    folga: f64,
    dc: f64,
}

/// O resultado da conta de uma peça num quadro: a âncora (o ponto de maior folga), a área visível e os
/// pontos que valem.
struct Avaliacao {
    ancora: Ponto,
    area: f64,
    pontos: Vec<Ponto>,
}

/// Se a peça tem ponto que vale num quadro, se a conta acabou o orçamento, ou se não tem nada.
enum Avaliou {
    Nada,
    Esgotou,
    Feito(Avaliacao),
}

/// As avaliações da vista: a de maior área de cada peça (a 1º vence empate de 0,1%), as peças que ficaram
/// sem conta e se a conta acabou.
#[derive(Default)]
struct Escolha {
    escolhidas: BTreeMap<Id<Chapa>, (u32, Avaliacao)>,
    sem_conta: BTreeSet<Id<Chapa>>,
    esgotado: bool,
}

impl Escolha {
    /// Avalia uma peça num quadro e guarda a avaliação se ela tem mais área visível que a guardada.
    fn avaliar(
        &mut self,
        id: Id<Chapa>,
        numero: u32,
        partes: &[ParteVisivel],
        folgas: Folgas,
        trab: &mut u64,
    ) {
        if self.esgotado {
            self.sem_conta.insert(id);
            return;
        }
        match avaliar(partes, folgas, trab) {
            Avaliou::Nada => {}
            Avaliou::Esgotou => {
                self.esgotado = true;
                self.sem_conta.insert(id);
            }
            Avaliou::Feito(av) => {
                let troca = match self.escolhidas.get(&id) {
                    None => true,
                    Some((_, atual)) => av.area > atual.area * 1.001,
                };
                if troca {
                    self.escolhidas.insert(id, (numero, av));
                }
            }
        }
    }
}

/// Onde o balão de uma peça coube: no ponto (dentro da parte), ou fora, com a chamada até a âncora.
enum Tentativa {
    Achou(P, Option<(P, P)>),
    Nao,
    Esgotou,
}

/// Uma peça com o quadro escolhido: a âncora e os pontos que valem nele.
struct Pronta {
    id: Id<Chapa>,
    numero: u32,
    av: Avaliacao,
}

/// Um balão já posto: o centro, a âncora, a chamada (se tem) e se ficou sem lugar livre.
struct Colocado {
    id: Id<Chapa>,
    numero: u32,
    centro: P,
    ancora: P,
    chamada: Option<(P, P)>,
    sem_lugar: bool,
}

/// Os obstáculos de um quadro: as caixas (textos, cotas e balões postos), só os textos (para a
/// chamada), as chamadas, e os segmentos do desenho (só para a folga do centro na 1ª passada).
struct Obstaculos {
    caixas: Vec<[f64; 4]>,
    textos: Vec<[f64; 4]>,
    chamadas: Vec<(P, P)>,
    segmentos: Vec<(P, P)>,
}

/// A forma e o texto de um balão. `a` e `b` são as meias dimensões, em mm de papel.
struct Forma {
    texto: String,
    a: f64,
    b: f64,
    duplo: bool,
}

/// A forma do balão do número `numero`. Zero é "?". Até dois dígitos, círculo de raio 3; com três ou mais,
/// a cápsula cresce 1 mm de papel por dígito a mais.
fn forma(numero: u32) -> Forma {
    if numero == 0 {
        return Forma {
            texto: "?".to_owned(),
            a: RAIO_DE_FORA,
            b: RAIO_DE_FORA,
            duplo: true,
        };
    }
    let texto = numero.to_string();
    let n = texto.len();
    let a = if n <= 2 { RAIO } else { RAIO + (n - 2) as f64 };
    Forma {
        texto,
        a,
        b: RAIO,
        duplo: false,
    }
}

/// A caixa do balão centrado em `centro`: as meias dimensões mais a folga, em mm do modelo.
fn caixa_do_balao(centro: P, f: &Forma, esc: f64) -> [f64; 4] {
    let (a, b) = ((f.a + FOLGA) * esc, (f.b + FOLGA) * esc);
    [centro.0 - a, centro.1 - b, centro.0 + a, centro.1 + b]
}

/// O contorno do balão centrado em `centro`, sem a folga: a caixa que a passada 2 testa contra segmento.
fn contorno_do_balao(centro: P, f: &Forma, esc: f64) -> [f64; 4] {
    let (a, b) = (f.a * esc, f.b * esc);
    [centro.0 - a, centro.1 - b, centro.0 + a, centro.1 + b]
}

/// Quanto de "orçamento" resta depois de gastar `custo`. `false` se não bastou (zera o que sobrou).
fn gasta(trab: &mut u64, custo: u64) -> bool {
    if *trab < custo {
        *trab = 0;
        false
    } else {
        *trab -= custo;
        true
    }
}

/// A menor distância de `p` às arestas de um polígono.
fn distancia_as_arestas(p: P, pol: &Poligono) -> f64 {
    let n = pol.pts.len();
    (0..n)
        .map(|k| ponto_a_segmento(p, pol.pts[k], pol.pts[(k + 1) % n]).0)
        .fold(f64::INFINITY, f64::min)
}

/// A área, em mm², da caixa de um polígono (só para ordenar os que tapam).
fn area_da_caixa(c: &[f64; 4]) -> f64 {
    (c[2] - c[0]) * (c[3] - c[1])
}

/// Se `p` está dentro da caixa, com a tolerância do desenho (o mesmo que `dentro_ou_na_fronteira`
/// aceita como fronteira: sem isso um ponto de fronteira fora da caixa seria esquecido).
fn dentro_da_caixa(p: P, c: &[f64; 4]) -> bool {
    c[0] - TOL <= p.0 && p.0 <= c[2] + TOL && c[1] - TOL <= p.1 && p.1 <= c[3] + TOL
}

/// A distância de `p` até a caixa (zero se está dentro): cota inferior da distância às arestas do
/// polígono que a caixa envolve.
fn distancia_a_caixa(p: P, c: &[f64; 4]) -> f64 {
    let dx = (c[0] - p.0).max(0.0).max(p.0 - c[2]);
    let dy = (c[1] - p.1).max(0.0).max(p.1 - c[3]);
    (dx * dx + dy * dy).sqrt()
}

/// Se algum polígono de `tapam` cobre `p`, na ordem `ordem`. Cada um custa 1 pelo teste da caixa e,
/// só se `p` está dentro dela, o número de arestas pelo teste do polígono. `None` se o orçamento
/// acabou.
fn tapado(p: P, tapam: &[Poligono], ordem: &[usize], trab: &mut u64) -> Option<bool> {
    for &k in ordem {
        let t = &tapam[k];
        if !gasta(trab, 1) {
            return None;
        }
        if !dentro_da_caixa(p, &t.caixa) {
            continue;
        }
        if !gasta(trab, t.pts.len() as u64) {
            return None;
        }
        if dentro_ou_na_fronteira(t, p) {
            return Some(true);
        }
    }
    Some(false)
}

/// As folgas mínimas de um ponto visível, em mm do modelo: até as arestas de quem tapa e até as da própria
/// silhueta. Na externa, a tapa pede 2,5 (o vão de 3 mm da frente não dá balão à peça de trás); no corte,
/// 0,2 (nada tapa, e a seção pode ser fina).
#[derive(Clone, Copy)]
pub(super) struct Folgas {
    pub(super) tapam: f64,
    pub(super) silhueta: f64,
}

/// A ordem em que os tapadores de uma parte são testados: os de maior caixa primeiro (a caixa maior tende a
/// cobrir o ponto, e o primeiro que tapa encerra a conta). A ordem é só de custo; o resultado é o mesmo.
fn ordem_dos_tapadores(parte: &ParteVisivel) -> Vec<usize> {
    let mut ordem: Vec<usize> = (0..parte.tapam.len()).collect();
    ordem.sort_by(|&a, &b| {
        area_da_caixa(&parte.tapam[b].caixa).total_cmp(&area_da_caixa(&parte.tapam[a].caixa))
    });
    ordem
}

/// As menores distâncias de `p` às arestas da silhueta e às dos polígonos que a tapam (a segunda é infinita
/// sem tapador). Um polígono cuja caixa está mais longe que a menor distância às arestas dos tapadores já
/// achada não muda o resultado: pula (custa 1). `None` se o orçamento acabou.
fn distancias_do_ponto(
    p: P,
    silhueta: &Poligono,
    tapam: &[Poligono],
    ordem: &[usize],
    trab: &mut u64,
) -> Option<(f64, f64)> {
    if !gasta(trab, silhueta.pts.len() as u64) {
        return None;
    }
    let d_silhueta = distancia_as_arestas(p, silhueta);
    let mut d_tapam = f64::INFINITY;
    for &k in ordem {
        let t = &tapam[k];
        if !gasta(trab, 1) {
            return None;
        }
        if distancia_a_caixa(p, &t.caixa) > d_tapam + TOL {
            continue;
        }
        if !gasta(trab, t.pts.len() as u64) {
            return None;
        }
        d_tapam = d_tapam.min(distancia_as_arestas(p, t));
    }
    Some((d_silhueta, d_tapam))
}

/// A folga de `p` como ponto visível da parte: `Some(Some(folga))` se vale (dentro da silhueta, fora de todo
/// tapador, com a folga contra a tapa e contra a silhueta), `Some(None)` se não vale, `None` se a conta acabou.
/// A folga devolvida é a menor distância a qualquer aresta (é ela que cabe o balão).
fn ponto_visivel(
    p: P,
    parte: &ParteVisivel,
    ordem: &[usize],
    folgas: Folgas,
    trab: &mut u64,
) -> Option<Option<f64>> {
    let s = &parte.silhueta;
    if !gasta(trab, 1 + s.pts.len() as u64) {
        return None;
    }
    if !dentro_ou_na_fronteira(s, p) {
        return Some(None);
    }
    if tapado(p, &parte.tapam, ordem, trab)? {
        return Some(None);
    }
    let (d_silhueta, d_tapam) = distancias_do_ponto(p, s, &parte.tapam, ordem, trab)?;
    let vale = d_silhueta >= folgas.silhueta && d_tapam >= folgas.tapam;
    Some(vale.then(|| d_silhueta.min(d_tapam)))
}

/// Se `p` já vale como ponto visível de alguma das partes anteriores da mesma peça (`partes` e `ordens` são
/// as anteriores). `None` se a conta acabou.
fn ja_visivel_antes(
    p: P,
    partes: &[ParteVisivel],
    ordens: &[Vec<usize>],
    folgas: Folgas,
    trab: &mut u64,
) -> Option<bool> {
    for (parte, ordem) in partes.iter().zip(ordens) {
        if ponto_visivel(p, parte, ordem, folgas, trab)?.is_some() {
            return Some(true);
        }
    }
    Some(false)
}

/// Qual dos dois pontos é o melhor âncora: a maior folga (empate de até 1e-6), depois o mais perto do
/// centro da caixa da parte, depois o menor y, depois o menor x. `Less` quer dizer que `a` é melhor.
fn melhor(a: &Ponto, b: &Ponto) -> Ordering {
    if (a.folga - b.folga).abs() > 1e-6 {
        return b.folga.total_cmp(&a.folga);
    }
    a.dc.total_cmp(&b.dc)
        .then(a.p.1.total_cmp(&b.p.1))
        .then(a.p.0.total_cmp(&b.p.0))
}

/// A conta de uma peça num quadro: os pontos que valem de cada parte (com a folga e a área visível),
/// e a âncora. Ponto que vale: `ponto_visivel` (dentro da silhueta, fora dos tapadores, com as folgas). A
/// grade é de `AMOSTRAS` por `AMOSTRAS` células sobre a caixa de cada parte. Um ponto que já vale numa parte
/// anterior da peça entra nos pontos, mas não soma área de novo (M4b correções-2, item 6).
fn avaliar(partes: &[ParteVisivel], folgas: Folgas, trab: &mut u64) -> Avaliou {
    let mut pontos: Vec<Ponto> = Vec::new();
    let mut area = 0.0;
    let ordens: Vec<Vec<usize>> = partes.iter().map(ordem_dos_tapadores).collect();
    for (k, parte) in partes.iter().enumerate() {
        // Cada tapador guardado custa 1: a conta da peça também cresce com o que a tapa.
        if !gasta(trab, parte.tapam.len() as u64) {
            return Avaliou::Esgotou;
        }
        let s = &parte.silhueta;
        let [x0, y0, x1, y1] = s.caixa;
        let (w, h) = (x1 - x0, y1 - y0);
        if !(w > 0.0 && h > 0.0 && w.is_finite() && h.is_finite()) {
            continue;
        }
        let centro = ((x0 + x1) / 2.0, (y0 + y1) / 2.0);
        let celula = (w / AMOSTRAS as f64) * (h / AMOSTRAS as f64);
        for i in 0..AMOSTRAS {
            for j in 0..AMOSTRAS {
                let p = (
                    x0 + (i as f64 + 0.5) * w / AMOSTRAS as f64,
                    y0 + (j as f64 + 0.5) * h / AMOSTRAS as f64,
                );
                if !finito(p) {
                    continue;
                }
                let folga = match ponto_visivel(p, parte, &ordens[k], folgas, trab) {
                    None => return Avaliou::Esgotou,
                    Some(None) => continue,
                    Some(Some(folga)) => folga,
                };
                match ja_visivel_antes(p, &partes[..k], &ordens[..k], folgas, trab) {
                    None => return Avaliou::Esgotou,
                    Some(true) => {}
                    Some(false) => area += celula,
                }
                pontos.push(Ponto {
                    p,
                    folga,
                    dc: dist(p, centro),
                });
            }
        }
    }
    let Some(ancora) = pontos.iter().copied().reduce(|a, b| {
        if melhor(&b, &a) == Ordering::Less {
            b
        } else {
            a
        }
    }) else {
        return Avaliou::Nada;
    };
    Avaliou::Feito(Avaliacao {
        ancora,
        area,
        pontos,
    })
}

/// Se o segmento `a`-`b` corta o interior da caixa (encostar na borda não é tocar): recorte de Liang-Barsky
/// com os limites abertos.
fn segmento_toca_caixa(a: P, b: P, c: &[f64; 4]) -> bool {
    let d = (b.0 - a.0, b.1 - a.1);
    let (mut t0, mut t1) = (0.0_f64, 1.0_f64);
    for (p, dd, lo, hi) in [(a.0, d.0, c[0], c[2]), (a.1, d.1, c[1], c[3])] {
        if dd == 0.0 {
            if !(lo < p && p < hi) {
                return false;
            }
        } else {
            let (ta, tb) = ((lo - p) / dd, (hi - p) / dd);
            let (ta, tb) = if ta <= tb { (ta, tb) } else { (tb, ta) };
            t0 = t0.max(ta);
            t1 = t1.min(tb);
        }
    }
    t1 - t0 > 1e-9
}

/// Se duas caixas se sobrepõem por área (encostar não conta).
fn sobrepoe(a: &[f64; 4], b: &[f64; 4]) -> bool {
    a[0] < b[2] && a[2] > b[0] && a[1] < b[3] && a[3] > b[1]
}

/// Se dois segmentos se cruzam ou se tocam (conservador: colinear conta).
fn segmentos_se_cruzam(a: (P, P), b: (P, P)) -> bool {
    let orient = |p: P, q: P, r: P| (q.0 - p.0) * (r.1 - p.1) - (q.1 - p.1) * (r.0 - p.0);
    let (o1, o2) = (orient(a.0, a.1, b.0), orient(a.0, a.1, b.1));
    let (o3, o4) = (orient(b.0, b.1, a.0), orient(b.0, b.1, a.1));
    o1 * o2 <= 0.0 && o3 * o4 <= 0.0
}

/// As passadas da volta "fora", da mais exigente para a mais frouxa (`PASSADAS`). A 1ª: caixas do desenho (com
/// as de cota) e segmentos. A 2ª: textos (com os balões postos), chamadas e segmentos, mas não a caixa inteira
/// de uma cota; contra segmento, a caixa testada é a do contorno do balão, sem a folga. A 3ª: as caixas, sem
/// segmentos. A 4ª: só os textos e as chamadas. Entre uma passada e a seguinte, todas as peças passam pela
/// anterior antes de alguma ir à próxima.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Passada {
    Completa,
    TextosESegmentos,
    SemSegmentos,
    SoTextos,
}

/// A ordem das passadas da volta "fora" (ver `Passada`).
const PASSADAS: [Passada; 4] = [
    Passada::Completa,
    Passada::TextosESegmentos,
    Passada::SemSegmentos,
    Passada::SoTextos,
];

/// Se a caixa do balão está livre na passada: não toca caixa de obstáculo (na 2ª e na 4ª, só texto) nem
/// chamada, e (na 1ª, com a caixa cheia; na 2ª, com o `nucleo`, o contorno sem a folga) não toca segmento do
/// desenho. `None` se o orçamento acabou.
fn livre(
    caixa: &[f64; 4],
    nucleo: &[f64; 4],
    obs: &Obstaculos,
    passada: Passada,
    trab: &mut u64,
) -> Option<bool> {
    let so_textos = matches!(passada, Passada::TextosESegmentos | Passada::SoTextos);
    let barreiras = if so_textos { &obs.textos } else { &obs.caixas };
    for outra in barreiras {
        if !gasta(trab, 1) {
            return None;
        }
        if sobrepoe(caixa, outra) {
            return Some(false);
        }
    }
    for &(a, b) in &obs.chamadas {
        if !gasta(trab, 1) {
            return None;
        }
        if segmento_toca_caixa(a, b, caixa) {
            return Some(false);
        }
    }
    let alvo_do_segmento = match passada {
        Passada::Completa => Some(caixa),
        Passada::TextosESegmentos => Some(nucleo),
        Passada::SemSegmentos | Passada::SoTextos => None,
    };
    if let Some(alvo) = alvo_do_segmento {
        for &(a, b) in &obs.segmentos {
            if !gasta(trab, 1) {
                return None;
            }
            if segmento_toca_caixa(a, b, alvo) {
                return Some(false);
            }
        }
    }
    Some(true)
}

/// Se a chamada não cruza texto nem outra chamada. `None` se o orçamento acabou.
fn chamada_livre(seg: (P, P), obs: &Obstaculos, trab: &mut u64) -> Option<bool> {
    for t in &obs.textos {
        if !gasta(trab, 1) {
            return None;
        }
        if segmento_toca_caixa(seg.0, seg.1, t) {
            return Some(false);
        }
    }
    for &outra in &obs.chamadas {
        if !gasta(trab, 1) {
            return None;
        }
        if segmentos_se_cruzam(seg, outra) {
            return Some(false);
        }
    }
    Some(true)
}

/// A distância, a partir do centro do balão, até a borda dele na direção `(ux, uy)` (vetor unitário). A
/// borda é a de um círculo (a = b) ou de uma cápsula de meias `a` e `b`, em mm do modelo.
fn saida(a: f64, b: f64, ux: f64, uy: f64) -> f64 {
    let h = a - b;
    if h <= 0.0 {
        return b;
    }
    let (ux, uy) = (ux.abs(), uy.abs());
    let t_plano = if uy > 0.0 { b / uy } else { f64::INFINITY };
    if t_plano * ux <= h {
        return t_plano;
    }
    h * ux + (h * h * ux * ux - h * h + b * b).max(0.0).sqrt()
}

/// Distâncias, em mm de papel, em que o balão de fora é tentado: a primeira é `max(5, a + 2)` (`a`, a meia
/// largura do balão), e as seguintes de 2 em 2, até menos de 30. O "?" (a = 3,6) começa em 5,6 mm.
fn distancias(a: f64) -> impl Iterator<Item = f64> {
    let primeira = DISTANCIA_MINIMA.max(a + 2.0);
    (0..)
        .map(move |k| primeira + PASSO * k as f64)
        .take_while(|d| *d < DISTANCIA_MAXIMA)
}

/// Tenta o balão dentro da parte visível: os pontos com folga para o balão inteiro, por distância à
/// âncora (empate: menor y, menor x); o primeiro livre ganha, sem chamada.
fn dentro(pr: &Pronta, forma: &Forma, esc: f64, obs: &Obstaculos, trab: &mut u64) -> Tentativa {
    let limite = (forma.a.max(forma.b) + FOLGA) * esc;
    let anc = pr.av.ancora.p;
    let mut cands: Vec<(f64, P)> = pr
        .av
        .pontos
        .iter()
        .filter(|p| p.folga >= limite)
        .map(|p| (dist(p.p, anc), p.p))
        .collect();
    cands.sort_by(|a, b| {
        a.0.total_cmp(&b.0)
            .then(a.1.1.total_cmp(&b.1.1))
            .then(a.1.0.total_cmp(&b.1.0))
    });
    for (_, p) in cands {
        let caixa = caixa_do_balao(p, forma, esc);
        let nucleo = contorno_do_balao(p, forma, esc);
        match livre(&caixa, &nucleo, obs, Passada::Completa, trab) {
            None => return Tentativa::Esgotou,
            Some(true) => return Tentativa::Achou(p, None),
            Some(false) => {}
        }
    }
    Tentativa::Nao
}

/// As âncoras de uma peça, na ordem em que a chamada é tentada: a de maior folga, e depois um ponto
/// perto de cada fração de `FRACOES_DA_ANCORA` do lado mais comprido da caixa dos pontos que valem
/// (empate: horizontal). Uma peça fina e comprida tem a âncora do meio cercada e o quarto livre.
/// Um ponto já na lista não entra de novo.
fn ancoras(pr: &Pronta) -> Vec<P> {
    let pontos = &pr.av.pontos;
    let mut saida = vec![pr.av.ancora.p];
    let (mut x0, mut y0, mut x1, mut y1) = (
        f64::INFINITY,
        f64::INFINITY,
        f64::NEG_INFINITY,
        f64::NEG_INFINITY,
    );
    for q in pontos {
        x0 = x0.min(q.p.0);
        y0 = y0.min(q.p.1);
        x1 = x1.max(q.p.0);
        y1 = y1.max(q.p.1);
    }
    if pontos.is_empty() {
        return saida;
    }
    let horizontal = (x1 - x0) >= (y1 - y0);
    let (inicio, comprimento) = if horizontal {
        (x0, x1 - x0)
    } else {
        (y0, y1 - y0)
    };
    for fracao in FRACOES_DA_ANCORA {
        let alvo = inicio + fracao * comprimento;
        let escolhido = pontos.iter().copied().reduce(|a, b| {
            if perto_do_alvo(&b, &a, alvo, horizontal) == Ordering::Less {
                b
            } else {
                a
            }
        });
        if let Some(e) = escolhido.filter(|e| !saida.contains(&e.p)) {
            saida.push(e.p);
        }
    }
    saida
}

/// Qual dos dois pontos está mais perto do alvo, só no eixo da fração (diferença até 1e-6 é empate):
/// depois a maior folga (mesma tolerância), o menor y e o menor x. `Less` quer dizer que `a` ganha.
fn perto_do_alvo(a: &Ponto, b: &Ponto, alvo: f64, horizontal: bool) -> Ordering {
    let eixo = |q: &Ponto| if horizontal { q.p.0 } else { q.p.1 };
    let (da, db) = ((eixo(a) - alvo).abs(), (eixo(b) - alvo).abs());
    if (da - db).abs() > 1e-6 {
        return da.total_cmp(&db);
    }
    if (a.folga - b.folga).abs() > 1e-6 {
        return b.folga.total_cmp(&a.folga);
    }
    a.p.1.total_cmp(&b.p.1).then(a.p.0.total_cmp(&b.p.0))
}

/// Tenta o balão fora da parte: para cada âncora de `ancoras`, centro = âncora + distância na direção,
/// com as distâncias e os ângulos da tabela; o centro tem de estar livre na passada e a chamada (da borda do
/// balão até a âncora) não pode cruzar texto nem outra chamada. O primeiro livre ganha; a âncora dele é a da
/// chamada.
fn fora(
    pr: &Pronta,
    forma: &Forma,
    esc: f64,
    passada: Passada,
    obs: &Obstaculos,
    trab: &mut u64,
) -> Tentativa {
    let (a, b) = (forma.a * esc, forma.b * esc);
    for anc in ancoras(pr) {
        for d in distancias(forma.a) {
            for ang in ANGULOS {
                let (sen, cos) = ang.to_radians().sin_cos();
                let u = (cos, sen);
                let centro = (anc.0 + u.0 * d * esc, anc.1 + u.1 * d * esc);
                let caixa = caixa_do_balao(centro, forma, esc);
                let nucleo = contorno_do_balao(centro, forma, esc);
                match livre(&caixa, &nucleo, obs, passada, trab) {
                    None => return Tentativa::Esgotou,
                    Some(false) => continue,
                    Some(true) => {}
                }
                let t = saida(a, b, u.0, u.1);
                let inicio = (centro.0 - u.0 * t, centro.1 - u.1 * t);
                let chamada = (inicio, anc);
                match chamada_livre(chamada, obs, trab) {
                    None => return Tentativa::Esgotou,
                    Some(false) => continue,
                    Some(true) => return Tentativa::Achou(centro, Some(chamada)),
                }
            }
        }
    }
    Tentativa::Nao
}

/// Os segmentos do desenho: as linhas e os lados das polilinhas (fechadas por último lado), sem os não
/// finitos.
fn segmentos_do_documento(doc: &Documento2D) -> Vec<(P, P)> {
    let mut saida = Vec::new();
    for e in &doc.modelo {
        match &e.forma {
            Forma2D::Linha(l) => saida.push(((l.inicio.x, l.inicio.y), (l.fim.x, l.fim.y))),
            Forma2D::Polilinha(pl) => {
                let pts: Vec<P> = pl.vertices.iter().map(|v| (v.x, v.y)).collect();
                for w in pts.windows(2) {
                    saida.push((w[0], w[1]));
                }
                if pl.fechada && pts.len() > 2 {
                    saida.push((pts[pts.len() - 1], pts[0]));
                }
            }
            _ => {}
        }
    }
    saida.retain(|(a, b)| finito(*a) && finito(*b));
    saida
}

/// Os pontos da cápsula de meias `a` (horizontal) e `b` (vertical), em mm do modelo, centrada em `centro`:
/// duas meias-voltas de 8 lados, uma para cada lado.
fn capsula(centro: P, a: f64, b: f64) -> Vec<P> {
    let (h, r) = (a - b, b);
    let mut pts = Vec::with_capacity(18);
    for k in 0..=8 {
        let t = (-90.0 + 22.5 * k as f64).to_radians();
        pts.push((centro.0 + h + r * t.cos(), centro.1 + r * t.sin()));
    }
    for k in 0..=8 {
        let t = (90.0 + 22.5 * k as f64).to_radians();
        pts.push((centro.0 - h + r * t.cos(), centro.1 + r * t.sin()));
    }
    pts
}

/// Escreve o balão de `col` na camada de texto: contorno, número, chamada e ponto na âncora. O "?" leva
/// contorno duplo e tudo em vermelho. Devolve o `Id` do texto, se ele foi mesmo desenhado (o teto de
/// entidades pode recusá-lo).
fn desenhar(c: &mut Construtor<'_>, col: &Colocado, esc: f64) -> Option<Id<Entidade2D>> {
    let f = forma(col.numero);
    let base = col.id.uuid();
    let centro = col.centro;
    let mut vermelhos: Vec<Id<Entidade2D>> = Vec::new();
    if f.duplo {
        let id = c.id(base, "balao.contorno", 0);
        c.circulo(id, camadas::TEXTO, centro, RAIO * esc);
        vermelhos.push(id);
        let id = c.id(base, "balao.contorno", 1);
        c.circulo(id, camadas::TEXTO, centro, RAIO_DE_FORA * esc);
        vermelhos.push(id);
    } else if f.a <= f.b {
        let id = c.id(base, "balao.contorno", 0);
        c.circulo(id, camadas::TEXTO, centro, f.b * esc);
    } else {
        let pts = capsula(centro, f.a * esc, f.b * esc);
        let id = c.id(base, "balao.contorno", 0);
        c.polilinha(id, camadas::TEXTO, &pts, true);
    }
    let texto = c.id(base, "balao", 0);
    let desenhado = c.texto_centrado(texto, centro, ALTURA_DO_TEXTO * esc, &f.texto, 0.0);
    // O ponto marca onde a chamada chega; sem chamada ele cairia em cima do número.
    if let Some((inicio, fim)) = col.chamada {
        let id = c.id(base, "balao.chamada", 0);
        c.linha(id, camadas::TEXTO, inicio, fim);
        vermelhos.push(id);
        let id = c.id(base, "balao.ponto", 0);
        c.circulo(id, camadas::TEXTO, col.ancora, RAIO_DO_PONTO * esc);
        vermelhos.push(id);
    }
    if col.numero == 0 {
        for id in vermelhos {
            c.colorir(id, COR_A_DEFINIR);
        }
        c.colorir(texto, COR_A_DEFINIR);
    }
    desenhado.then_some(texto)
}

/// O rótulo de um número no aviso: "?" para a peça sem número.
fn rotulo(numero: u32) -> String {
    if numero == 0 {
        "?".to_owned()
    } else {
        numero.to_string()
    }
}

/// Escreve um balão por peça. `visoes`: os quadros em que a vista vê as peças; a mesma peça pode estar em
/// vários, e sai no de maior área visível (empate dentro de 0,1%: o primeiro). `folgas`: as folgas mínimas de
/// um ponto visível, em mm do modelo (ver [`Folgas`]). Chamar DEPOIS de `fechar_cotas` e do título. Devolve o
/// `Id` do texto de cada balão e a chapa dele. Com `baloes` desligado, não faz nada.
pub(super) fn escrever(
    c: &mut Construtor<'_>,
    movel: Id<Movel>,
    vista: &str,
    folgas: Folgas,
    visoes: &[Visao<'_, '_>],
) -> BTreeMap<Id<Entidade2D>, Uuid> {
    escrever_com_saldos(
        c,
        movel,
        vista,
        folgas,
        visoes,
        ORCAMENTO_DA_AVALIACAO,
        ORCAMENTO_DA_COLOCACAO,
    )
}

/// O mesmo que [`escrever`], com os dois saldos dados: o de avaliar e o de colocar, separados (os testes
/// passam saldos baixos para ver a conta acabar).
fn escrever_com_saldos(
    c: &mut Construtor<'_>,
    movel: Id<Movel>,
    vista: &str,
    folgas: Folgas,
    visoes: &[Visao<'_, '_>],
    saldo_avaliar: u64,
    saldo_colocar: u64,
) -> BTreeMap<Id<Entidade2D>, Uuid> {
    let mut origens = BTreeMap::new();
    if !c.p.baloes {
        return origens;
    }
    let esc = c.p.escala_valida();
    let mut trab_avaliar = saldo_avaliar;
    let mut escolha = Escolha::default();
    for visao in visoes {
        match visao {
            Visao::Pecas { pecas, q } => {
                let vistos = vistos_do_quadro(pecas, q);
                for (i, p) in pecas.iter().enumerate() {
                    if escolha.esgotado {
                        escolha.sem_conta.insert(p.id);
                        continue;
                    }
                    match partes_visiveis_da_peca(i, pecas, &vistos, q, &mut trab_avaliar) {
                        Some(partes) => escolha.avaliar(
                            p.id,
                            p.chapa.numero,
                            &partes,
                            folgas,
                            &mut trab_avaliar,
                        ),
                        // A conta estourou nesta peça: ela não é avaliada e vai para o aviso. O saldo é um só,
                        // então as seguintes também não montam os tapadores delas.
                        None => {
                            escolha.esgotado = true;
                            escolha.sem_conta.insert(p.id);
                        }
                    }
                }
            }
            Visao::Secoes { cortadas, secoes } => {
                for (p, secao) in cortadas.iter().zip(secoes.iter()) {
                    let partes: Vec<ParteVisivel> = secao
                        .iter()
                        .map(|s| ParteVisivel {
                            silhueta: s.clone(),
                            tapam: Vec::new(),
                        })
                        .collect();
                    escolha.avaliar(p.id, p.chapa.numero, &partes, folgas, &mut trab_avaliar);
                }
            }
            #[cfg(test)]
            Visao::Prontas(lista) => {
                for (id, numero, partes) in lista {
                    escolha.avaliar(*id, *numero, partes, folgas, &mut trab_avaliar);
                }
            }
        }
    }
    let Escolha {
        escolhidas,
        sem_conta,
        ..
    } = escolha;
    let mut deixadas = sem_conta
        .iter()
        .filter(|id| !escolhidas.contains_key(id))
        .count();
    // Peça que a conta de avaliar deixou de fora entra no número: o aviso avisa que a conta pode esconder outras.
    let da_conta = deixadas > 0;
    // Ordem: âncora de maior y, menor x, menor número, `Id`.
    let mut prontas: Vec<Pronta> = escolhidas
        .into_iter()
        .map(|(id, (numero, av))| Pronta { id, numero, av })
        .collect();
    prontas.sort_by(|a, b| {
        b.av.ancora
            .p
            .1
            .total_cmp(&a.av.ancora.p.1)
            .then(a.av.ancora.p.0.total_cmp(&b.av.ancora.p.0))
            .then(a.numero.cmp(&b.numero))
            .then(a.id.cmp(&b.id))
    });
    // Até `MAX_BALOES` balões: o resto, pela ordem, fica sem balão (com o aviso de limite).
    if prontas.len() > MAX_BALOES {
        deixadas += prontas.len() - MAX_BALOES;
        prontas.truncate(MAX_BALOES);
    }
    // O texto ganha uma folga de `FOLGA_DO_TEXTO` nos quatro lados: o balão não encosta nele. Essas caixas
    // engordadas entram nos obstáculos também; o balão já posto entra sem a folga (em `posto`).
    let folga_texto = FOLGA_DO_TEXTO * esc;
    let textos: Vec<[f64; 4]> = rotulos::caixas_dos_textos(&c.doc)
        .into_iter()
        .map(|[x0, y0, x1, y1]| {
            [
                x0 - folga_texto,
                y0 - folga_texto,
                x1 + folga_texto,
                y1 + folga_texto,
            ]
        })
        .collect();
    let mut caixas = rotulos::caixas_de_obstaculos(&c.doc, esc);
    caixas.extend(textos.iter().copied());
    let mut obs = Obstaculos {
        caixas,
        textos,
        chamadas: Vec::new(),
        segmentos: segmentos_do_documento(&c.doc),
    };
    // A colocação tem saldo próprio: as peças já avaliadas são colocadas mesmo se a avaliação acabou.
    let mut trab = saldo_colocar;
    let mut colocados: Vec<Colocado> = Vec::new();
    let mut parado = false;
    // Volta 1: dentro da parte visível.
    let mut pendentes: Vec<usize> = Vec::new();
    for (k, pr) in prontas.iter().enumerate() {
        if parado {
            deixadas += 1;
            continue;
        }
        match dentro(pr, &forma(pr.numero), esc, &obs, &mut trab) {
            Tentativa::Achou(centro, _) => {
                colocados.push(posto(&mut obs, pr, esc, centro, None, false))
            }
            Tentativa::Nao => pendentes.push(k),
            Tentativa::Esgotou => {
                parado = true;
                deixadas += 1;
            }
        }
    }
    // Volta 2: fora, com chamada, nas passadas de `PASSADAS`.
    let fila = volta_de_fora(
        &prontas,
        pendentes,
        esc,
        &mut obs,
        &mut trab,
        &mut colocados,
        &mut deixadas,
        &mut parado,
    );
    // Sem lugar: centrado na âncora, sem chamada, depois de todas as outras terem tido a sua vez. Na ordem.
    for k in fila {
        let pr = &prontas[k];
        colocados.push(posto(&mut obs, pr, esc, pr.av.ancora.p, None, true));
    }
    for col in &colocados {
        if let Some(texto) = desenhar(c, col, esc) {
            origens.insert(texto, col.id.uuid());
        }
    }
    avisar(c, movel, vista, &colocados, deixadas, da_conta);
    origens
}

/// A volta "fora" das peças que a volta "dentro" deixou (`fila`, na ordem): cada passada de `PASSADAS` percorre
/// as que sobraram da anterior, e o balão que coube entra em `colocados`. Devolve as que ficaram sem lugar (na
/// ordem). Com o orçamento esgotado, para, e as que faltam vão para `deixadas`.
#[allow(clippy::too_many_arguments)]
fn volta_de_fora(
    prontas: &[Pronta],
    fila: Vec<usize>,
    esc: f64,
    obs: &mut Obstaculos,
    trab: &mut u64,
    colocados: &mut Vec<Colocado>,
    deixadas: &mut usize,
    parado: &mut bool,
) -> Vec<usize> {
    let mut fila = fila;
    for passada in PASSADAS {
        let mut restantes: Vec<usize> = Vec::new();
        for k in fila {
            let pr = &prontas[k];
            if *parado {
                *deixadas += 1;
                continue;
            }
            match fora(pr, &forma(pr.numero), esc, passada, obs, trab) {
                Tentativa::Achou(centro, chamada) => {
                    colocados.push(posto(obs, pr, esc, centro, chamada, false));
                }
                Tentativa::Nao => restantes.push(k),
                Tentativa::Esgotou => {
                    *parado = true;
                    *deixadas += 1;
                }
            }
        }
        fila = restantes;
    }
    fila
}

/// Põe um balão no lugar: entra nos obstáculos (caixa e texto) e, se tem, a chamada.
fn posto(
    obs: &mut Obstaculos,
    pr: &Pronta,
    esc: f64,
    centro: P,
    chamada: Option<(P, P)>,
    sem_lugar: bool,
) -> Colocado {
    let caixa = caixa_do_balao(centro, &forma(pr.numero), esc);
    obs.caixas.push(caixa);
    obs.textos.push(caixa);
    if let Some(ch) = chamada {
        obs.chamadas.push(ch);
    }
    Colocado {
        id: pr.id,
        numero: pr.numero,
        centro,
        // A âncora é a que a chamada chega; sem chamada, a de maior folga.
        ancora: chamada.map_or(pr.av.ancora.p, |(_, fim)| fim),
        chamada,
        sem_lugar,
    }
}

/// Os avisos da vista: as peças sem lugar livre (com os números em ordem; "?" para a peça sem número,
/// que avisa sozinha também) e o limite de balões (as peças que ficaram sem balão). `da_conta`: a conta de
/// avaliar deixou peça de fora, então o número pode incluir peça escondida, e o aviso diz isso.
fn avisar(
    c: &mut Construtor<'_>,
    movel: Id<Movel>,
    vista: &str,
    colocados: &[Colocado],
    deixadas: usize,
    da_conta: bool,
) {
    let mut sem_lugar: Vec<u32> = colocados
        .iter()
        .filter(|col| col.sem_lugar)
        .map(|col| col.numero)
        .collect();
    if !sem_lugar.is_empty() {
        sem_lugar.sort_unstable();
        let total = sem_lugar.len();
        let lista = sem_lugar
            .iter()
            .take(NUMEROS_NO_AVISO)
            .map(|n| rotulo(*n))
            .collect::<Vec<_>>()
            .join(", ");
        let mais = if total > NUMEROS_NO_AVISO {
            format!(" e mais {}", total - NUMEROS_NO_AVISO)
        } else {
            String::new()
        };
        c.aviso(
            CodigoDeAviso::EtiquetaSemLugar,
            Some(IdQualquer::de(movel)),
            format!("Balão sem lugar livre na {vista}, ficou sobre a peça: {lista}{mais}."),
        );
    }
    if deixadas > 0 {
        // Só a conta de avaliar pede a nota: o teto de 400 e o saldo de colocar deixam peça de fora sem ela.
        let nota = if da_conta {
            " A conta pode incluir peças escondidas nesta vista."
        } else {
            ""
        };
        c.aviso(
            CodigoDeAviso::LimiteDeTrabalho,
            Some(IdQualquer::de(movel)),
            format!(
                "A {vista} passou do limite de balões: {deixadas} peça(s) ficaram sem balão.{nota}"
            ),
        );
    }
}

#[cfg(test)]
mod testes {
    use super::super::super::ids::TipoDeVista;
    use super::super::super::{AvisoDaVista, LimitesDaVista, ParametrosVista};
    use super::super::apoio_de_teste::mm;
    use super::super::projecao::cena_da_regua;
    use super::*;
    use modelo::{OrigemUsinagem, Papel, Ponto2, Projeto, Usinagem};

    /// Um retângulo de `x0..x1` por `y0..y1` (mm do modelo).
    fn retangulo(x0: f64, y0: f64, x1: f64, y1: f64) -> Poligono {
        Poligono::novo(vec![(x0, y0), (x1, y0), (x1, y1), (x0, y1)]).expect("retângulo")
    }

    /// Uma parte com uma silhueta e quem a tapa.
    fn parte(silhueta: Poligono, tapam: Vec<Poligono>) -> ParteVisivel {
        ParteVisivel { silhueta, tapam }
    }

    /// A conta como era antes do M4b-correções: cada ponto testa todos os polígonos que tapam, e a folga
    /// é a menor distância a todas as arestas. Serve de referência para o `avaliar` de atalhos.
    fn pontos_pela_conta_simples(partes: &[ParteVisivel], folgas: Folgas) -> Vec<(P, f64)> {
        let mut saida = Vec::new();
        for parte in partes {
            let s = &parte.silhueta;
            let [x0, y0, x1, y1] = s.caixa;
            let (w, h) = (x1 - x0, y1 - y0);
            for i in 0..AMOSTRAS {
                for j in 0..AMOSTRAS {
                    let p = (
                        x0 + (i as f64 + 0.5) * w / AMOSTRAS as f64,
                        y0 + (j as f64 + 0.5) * h / AMOSTRAS as f64,
                    );
                    if !dentro_ou_na_fronteira(s, p)
                        || parte.tapam.iter().any(|t| dentro_ou_na_fronteira(t, p))
                    {
                        continue;
                    }
                    let d_silhueta = distancia_as_arestas(p, s);
                    let d_tapam = parte
                        .tapam
                        .iter()
                        .map(|pol| distancia_as_arestas(p, pol))
                        .fold(f64::INFINITY, f64::min);
                    if d_silhueta >= folgas.silhueta && d_tapam >= folgas.tapam {
                        saida.push((p, d_silhueta.min(d_tapam)));
                    }
                }
            }
        }
        saida
    }

    #[test]
    fn folga_da_tapa_e_separada_da_folga_da_silhueta() {
        // Silhueta de 250 x 250 (células de 10 mm: os pontos caem em x = 5, 15, 25...). A peça que tapa
        // corta a silhueta até x = 13: os pontos em x = 15 estão a 2,0 mm da tapa.
        let s = retangulo(0.0, 0.0, 250.0, 250.0);
        let tapa = retangulo(-100.0, -100.0, 13.0, 400.0);
        let partes = vec![parte(s, vec![tapa])];
        let colunas = |f: Folgas| -> Vec<f64> {
            let mut trab = u64::MAX;
            let Avaliou::Feito(av) = avaliar(&partes, f, &mut trab) else {
                panic!("a conta devia terminar");
            };
            let mut xs: Vec<f64> = av.pontos.iter().map(|q| q.p.0).collect();
            xs.dedup();
            xs
        };
        // Com 2,5 mm contra a tapa, a coluna de 2,0 mm sai; com 1,25 mm, entra.
        let com_25 = colunas(Folgas {
            tapam: 2.5,
            silhueta: 1.25,
        });
        assert!(
            !com_25.iter().any(|x| (x - 15.0).abs() < 1e-9),
            "{com_25:?}"
        );
        assert!(com_25.iter().any(|x| (x - 25.0).abs() < 1e-9), "{com_25:?}");
        let com_125 = colunas(Folgas {
            tapam: 1.25,
            silhueta: 1.25,
        });
        assert!(
            com_125.iter().any(|x| (x - 15.0).abs() < 1e-9),
            "{com_125:?}"
        );
        // Sem tapa, a folga é só contra a silhueta: 6 mm tira a coluna de x = 5 (5 mm da borda).
        let sem_tapa = vec![parte(retangulo(0.0, 0.0, 250.0, 250.0), vec![])];
        let xs_de = |sil: f64| -> Vec<f64> {
            let mut trab = u64::MAX;
            let Avaliou::Feito(av) = avaliar(
                &sem_tapa,
                Folgas {
                    tapam: 2.5,
                    silhueta: sil,
                },
                &mut trab,
            ) else {
                panic!("a conta devia terminar");
            };
            av.pontos.iter().map(|q| q.p.0).collect()
        };
        assert!(!xs_de(6.0).iter().any(|x| (x - 5.0).abs() < 1e-9));
        assert!(xs_de(4.0).iter().any(|x| (x - 5.0).abs() < 1e-9));
    }

    #[test]
    fn ponto_ja_visto_numa_parte_anterior_da_peca_nao_soma_area_de_novo() {
        // Duas partes da mesma peça, a de 800 e a de 500 (a de 500 cabe dentro da de 800, na mesma altura):
        // a área da peça é a da de 800, sem contar a de 500 duas vezes.
        let f = Folgas {
            tapam: 2.5,
            silhueta: 1.25,
        };
        let grande = parte(retangulo(0.0, 0.0, 800.0, 100.0), vec![]);
        let pequena = parte(retangulo(0.0, 0.0, 500.0, 100.0), vec![]);
        let so_grande = {
            let mut trab = u64::MAX;
            match avaliar(std::slice::from_ref(&grande), f, &mut trab) {
                Avaliou::Feito(av) => av.area,
                _ => panic!("a conta devia terminar"),
            }
        };
        let duas = {
            let mut trab = u64::MAX;
            match avaliar(&[grande, pequena], f, &mut trab) {
                Avaliou::Feito(av) => av.area,
                _ => panic!("a conta devia terminar"),
            }
        };
        assert!(
            (duas - so_grande).abs() < 1e-6,
            "a área com as duas partes ({duas}) devia ser a da grande ({so_grande})"
        );
    }

    #[test]
    fn avaliar_com_atalhos_da_os_mesmos_pontos_e_folgas_que_a_conta_simples() {
        let casos: Vec<Vec<ParteVisivel>> = vec![
            vec![parte(
                retangulo(0.0, 0.0, 300.0, 200.0),
                vec![
                    retangulo(100.0, 50.0, 200.0, 150.0),
                    retangulo(250.0, -20.0, 320.0, 220.0),
                    Poligono::novo(vec![
                        (10.0, 10.0),
                        (120.0, 30.0),
                        (60.0, 190.0),
                        (20.0, 120.0),
                    ])
                    .expect("quadrilátero"),
                ],
            )],
            vec![
                parte(
                    retangulo(0.0, 0.0, 300.0, 200.0),
                    vec![retangulo(40.0, 40.0, 90.0, 90.0)],
                ),
                parte(
                    Poligono::novo(vec![(0.0, 0.0), (200.0, 0.0), (100.0, 180.0)])
                        .expect("triângulo"),
                    vec![
                        retangulo(50.0, -5.0, 90.0, 40.0),
                        retangulo(60.0, 60.0, 140.0, 120.0),
                    ],
                ),
            ],
            vec![parte(retangulo(0.0, 0.0, 40.0, 40.0), vec![])],
        ];
        for partes in &casos {
            for folgas in [
                Folgas {
                    tapam: FOLGA_NA_EXTERNA,
                    silhueta: FOLGA_VISIVEL,
                },
                Folgas {
                    tapam: FOLGA_VISIVEL,
                    silhueta: FOLGA_VISIVEL,
                },
            ] {
                let mut trab = u64::MAX;
                let Avaliou::Feito(av) = avaliar(partes, folgas, &mut trab) else {
                    panic!("a conta devia terminar");
                };
                let simples = pontos_pela_conta_simples(partes, folgas);
                assert_eq!(av.pontos.len(), simples.len(), "pontos que valem");
                for (q, (p, f)) in av.pontos.iter().zip(&simples) {
                    assert_eq!(q.p, *p);
                    assert!((q.folga - f).abs() <= 1e-9, "folga {} e {}", q.folga, f);
                }
            }
        }
    }

    #[test]
    fn a_ancora_do_meio_cercada_deixa_a_chamada_sair_do_quarto() {
        let esc = 20.0;
        // Uma tira de 600 x 18 mm do modelo: os pontos que valem correm no eixo dela, de x 10 a x 590.
        let pontos: Vec<Ponto> = (1..60)
            .map(|k| {
                let x = 10.0 * f64::from(k);
                Ponto {
                    p: (x, 9.0),
                    folga: x.min(600.0 - x).min(9.0),
                    dc: (x - 300.0).abs(),
                }
            })
            .collect();
        let pr = Pronta {
            id: Id::novo(),
            numero: 5,
            av: Avaliacao {
                ancora: Ponto {
                    p: (300.0, 9.0),
                    folga: 9.0,
                    dc: 0.0,
                },
                area: 0.0,
                pontos,
            },
        };
        let lista = ancoras(&pr);
        assert_eq!(lista[0], (300.0, 9.0), "a de maior folga vem primeiro");
        assert_eq!(lista[1], (150.0, 9.0), "a de 1/4 do comprimento vem depois");
        assert!(
            lista
                .iter()
                .enumerate()
                .all(|(i, a)| lista[..i].iter().all(|b| b != a)),
            "sem repetição: {lista:?}"
        );
        // Todo centro que o balão de fora tentaria a partir da âncora do meio fica ocupado.
        let f = forma(5);
        let mut caixas = Vec::new();
        for d in distancias(f.a) {
            for ang in ANGULOS {
                let (sen, cos) = ang.to_radians().sin_cos();
                let centro = (300.0 + cos * d * esc, 9.0 + sen * d * esc);
                caixas.push(caixa_do_balao(centro, &f, esc));
            }
        }
        let obs = Obstaculos {
            caixas,
            textos: Vec::new(),
            chamadas: Vec::new(),
            segmentos: Vec::new(),
        };
        let mut trab = u64::MAX;
        match fora(&pr, &f, esc, Passada::Completa, &obs, &mut trab) {
            Tentativa::Achou(_, Some((_, fim))) => {
                assert_eq!(fim, (150.0, 9.0), "a chamada devia chegar ao quarto")
            }
            outra => panic!("sem chamada: {}", matches!(outra, Tentativa::Nao)),
        }
    }

    /// Um quadrado de `lado` mm, com o canto em `(x0, y0)`, sem nada que o tape.
    fn quadrado(x0: f64, y0: f64, lado: f64) -> Vec<ParteVisivel> {
        vec![parte(retangulo(x0, y0, x0 + lado, y0 + lado), Vec::new())]
    }

    /// Roda a vista com as peças prontas e os saldos dados; devolve as chapas que levaram balão e os avisos.
    fn rodar(
        prontas: Vec<(Id<Chapa>, u32, Vec<ParteVisivel>)>,
        saldo_avaliar: u64,
        saldo_colocar: u64,
        limites: LimitesDaVista,
    ) -> (BTreeSet<Uuid>, Vec<AvisoDaVista>) {
        let par = ParametrosVista {
            escala: 20.0,
            baloes: true,
            limites,
            ..ParametrosVista::default()
        };
        let mut c = Construtor::novo(&par, TipoDeVista::MarcenariaExterna);
        let folgas = Folgas {
            tapam: FOLGA_VISIVEL,
            silhueta: FOLGA_VISIVEL,
        };
        let origens = escrever_com_saldos(
            &mut c,
            Id::novo(),
            "vista teste",
            folgas,
            &[Visao::Prontas(prontas)],
            saldo_avaliar,
            saldo_colocar,
        );
        (origens.values().copied().collect(), c.avisos)
    }

    /// O número de peças que ficaram sem balão, pelo aviso de limite (0 se não há aviso).
    fn sem_balao_pelo_aviso(avisos: &[AvisoDaVista]) -> usize {
        avisos
            .iter()
            .filter(|a| a.codigo == CodigoDeAviso::LimiteDeTrabalho)
            .map(|a| {
                let pedaco = a.mensagem.split(": ").nth(1).unwrap_or("");
                pedaco
                    .split(" peça(s)")
                    .next()
                    .and_then(|n| n.parse::<usize>().ok())
                    .unwrap_or(0)
            })
            .sum()
    }

    #[test]
    fn com_saldo_de_avaliar_que_acaba_as_ja_avaliadas_saem_e_as_outras_ficam_sem_balao() {
        // Três quadrados de 400 mm: cada um custa 5 625 para avaliar. Com saldo de 6 000, só o primeiro cabe.
        let mut parcial = false;
        for saldo in [0, 1_000, 6_000, 11_000, 17_000, 40_000_000] {
            let ids: Vec<Id<Chapa>> = (0..3).map(|_| Id::novo()).collect();
            let prontas = ids
                .iter()
                .enumerate()
                .map(|(k, id)| (*id, k as u32 + 1, quadrado(600.0 * k as f64, 0.0, 400.0)))
                .collect();
            let (colocados, avisos) = rodar(prontas, saldo, 40_000_000, LimitesDaVista::default());
            let sem = 3 - colocados.len();
            assert_eq!(sem_balao_pelo_aviso(&avisos), sem, "saldo {saldo}");
            assert!(
                avisos
                    .iter()
                    .all(|a| a.codigo != CodigoDeAviso::LimiteDeTrabalho || sem > 0),
                "saldo {saldo}: aviso sem peça faltando"
            );
            parcial |= colocados.len() == 1 || colocados.len() == 2;
        }
        assert!(parcial, "a conta devia acabar no meio para algum saldo");
        let ids: Vec<Id<Chapa>> = (0..3).map(|_| Id::novo()).collect();
        let prontas = ids
            .iter()
            .enumerate()
            .map(|(k, id)| (*id, k as u32 + 1, quadrado(600.0 * k as f64, 0.0, 400.0)))
            .collect();
        let (colocados, avisos) = rodar(prontas, 40_000_000, 40_000_000, LimitesDaVista::default());
        assert_eq!(colocados.len(), 3);
        assert!(avisos.is_empty(), "{avisos:?}");
    }

    #[test]
    fn com_saldo_de_colocar_que_acaba_as_restantes_ficam_sem_balao() {
        for saldo in [0, 50, 5_000, 200_000, 40_000_000] {
            let ids: Vec<Id<Chapa>> = (0..3).map(|_| Id::novo()).collect();
            let prontas = ids
                .iter()
                .enumerate()
                .map(|(k, id)| (*id, k as u32 + 1, quadrado(600.0 * k as f64, 0.0, 400.0)))
                .collect();
            let (colocados, avisos) = rodar(prontas, 40_000_000, saldo, LimitesDaVista::default());
            assert_eq!(
                sem_balao_pelo_aviso(&avisos),
                3 - colocados.len(),
                "saldo {saldo}: o aviso tem de contar as que ficaram sem balão"
            );
        }
        // Saldo zero: a primeira peça cabe sem nenhum teste contra obstáculo (não há nenhum ainda); a segunda
        // precisa testar o balão da primeira, estoura, e a terceira fica sem balão. Só o aviso conta as duas.
        let ids: Vec<Id<Chapa>> = (0..3).map(|_| Id::novo()).collect();
        let prontas = ids
            .iter()
            .enumerate()
            .map(|(k, id)| (*id, k as u32 + 1, quadrado(600.0 * k as f64, 0.0, 400.0)))
            .collect();
        let (colocados, avisos) = rodar(prontas, 40_000_000, 0, LimitesDaVista::default());
        assert_eq!(colocados.len(), 1, "{avisos:?}");
        assert_eq!(sem_balao_pelo_aviso(&avisos), 2);
    }

    #[test]
    fn peca_avaliada_num_quadro_usa_o_que_tem_quando_o_outro_quadro_estoura() {
        // A mesma chapa em dois quadros: o primeiro (5 625) cabe no saldo de 6 000; o segundo estoura.
        let id: Id<Chapa> = Id::novo();
        let prontas = vec![
            (id, 7, quadrado(0.0, 0.0, 400.0)),
            (id, 7, quadrado(0.0, 0.0, 400.0)),
        ];
        let (colocados, avisos) = rodar(prontas, 6_000, 40_000_000, LimitesDaVista::default());
        assert_eq!(colocados, BTreeSet::from([id.uuid()]), "{avisos:?}");
        assert_eq!(sem_balao_pelo_aviso(&avisos), 0, "{avisos:?}");
    }

    #[test]
    fn teto_de_400_corta_pela_ordem_e_a_ultima_da_ordem_fica_de_fora() {
        // 400 placas de 400 mm lado a lado (âncoras com o mesmo y: a de menor x vem primeiro) e um tampo fino
        // de 300 x 10 mm acima delas: o tampo tem âncora mais alta, vem primeiro e leva balão; quem fica de
        // fora é a placa de maior x, a última da ordem.
        let placas: Vec<Id<Chapa>> = (0..400).map(|_| Id::novo()).collect();
        let tampo: Id<Chapa> = Id::novo();
        let mut prontas: Vec<(Id<Chapa>, u32, Vec<ParteVisivel>)> = placas
            .iter()
            .enumerate()
            .map(|(k, id)| (*id, k as u32 + 1, quadrado(600.0 * k as f64, 0.0, 400.0)))
            .collect();
        prontas.push((
            tampo,
            401,
            vec![parte(retangulo(0.0, 500.0, 300.0, 510.0), Vec::new())],
        ));
        let (colocados, avisos) = rodar(prontas, 40_000_000, 40_000_000, LimitesDaVista::default());
        assert_eq!(colocados.len(), 400, "{avisos:?}");
        assert!(colocados.contains(&tampo.uuid()), "o tampo tem balão");
        assert!(
            !colocados.contains(&placas[399].uuid()),
            "a última da ordem (placa 400) fica de fora"
        );
        assert_eq!(sem_balao_pelo_aviso(&avisos), 1, "{avisos:?}");
    }

    /// Obstáculos vazios, para montar um cenário de cada vez.
    fn sem_obstaculos() -> Obstaculos {
        Obstaculos {
            caixas: Vec::new(),
            textos: Vec::new(),
            chamadas: Vec::new(),
            segmentos: Vec::new(),
        }
    }

    /// Se a caixa `balao` (o contorno é o mesmo, sem folga, neste teste) está livre em cada passada, na ordem
    /// de `PASSADAS`.
    fn livres_por_passada(balao: [f64; 4], obs: &Obstaculos) -> Vec<Option<bool>> {
        let mut trab = u64::MAX;
        PASSADAS
            .iter()
            .map(|p| livre(&balao, &balao, obs, *p, &mut trab))
            .collect()
    }

    #[test]
    fn passadas_da_volta_fora_sao_quatro_e_nessa_ordem() {
        assert!(
            PASSADAS
                == [
                    Passada::Completa,
                    Passada::TextosESegmentos,
                    Passada::SemSegmentos,
                    Passada::SoTextos
                ]
        );
    }

    #[test]
    fn passadas_da_volta_fora_separam_caixas_segmentos_e_textos() {
        let caixa = [0.0, 0.0, 10.0, 10.0];
        let balao = [2.0, 2.0, 8.0, 8.0];
        // Caixa de cota (só nas caixas): barra a 1ª e a 3ª; a 2ª e a 4ª não olham caixa de cota.
        let com_caixa = Obstaculos {
            caixas: vec![caixa],
            ..sem_obstaculos()
        };
        assert_eq!(
            livres_por_passada(balao, &com_caixa),
            [Some(false), Some(true), Some(false), Some(true)]
        );
        // Texto (nas caixas e nos textos): barra as quatro.
        let com_texto = Obstaculos {
            caixas: vec![caixa],
            textos: vec![caixa],
            ..sem_obstaculos()
        };
        assert_eq!(
            livres_por_passada(balao, &com_texto),
            [Some(false), Some(false), Some(false), Some(false)]
        );
        // Segmento do desenho: barra a 1ª e a 2ª (contorno), não a 3ª nem a 4ª.
        let com_segmento = Obstaculos {
            segmentos: vec![((0.0, 5.0), (10.0, 5.0))],
            ..sem_obstaculos()
        };
        assert_eq!(
            livres_por_passada(balao, &com_segmento),
            [Some(false), Some(false), Some(true), Some(true)]
        );
    }

    #[test]
    fn passada_2_testa_o_contorno_do_balao_sem_a_folga_contra_segmento() {
        // Caixa com folga de 0,5 mm de papel (1 a 9 de contorno, 0 a 10 de caixa). Um segmento na faixa da
        // folga (x = 0,5) só toca a caixa: a 2ª deixa, a 1ª não. Um que corta o contorno (x = 5) barra as duas.
        let caixa = [0.0, 0.0, 10.0, 10.0];
        let nucleo = [1.0, 1.0, 9.0, 9.0];
        let mut trab = u64::MAX;
        let na_folga = Obstaculos {
            segmentos: vec![((0.5, -5.0), (0.5, 15.0))],
            ..sem_obstaculos()
        };
        assert_eq!(
            livre(&caixa, &nucleo, &na_folga, Passada::Completa, &mut trab),
            Some(false)
        );
        assert_eq!(
            livre(
                &caixa,
                &nucleo,
                &na_folga,
                Passada::TextosESegmentos,
                &mut trab
            ),
            Some(true)
        );
        let no_contorno = Obstaculos {
            segmentos: vec![((5.0, -5.0), (5.0, 15.0))],
            ..sem_obstaculos()
        };
        assert_eq!(
            livre(
                &caixa,
                &nucleo,
                &no_contorno,
                Passada::TextosESegmentos,
                &mut trab
            ),
            Some(false)
        );
    }

    #[test]
    fn so_a_passada_2_acha_quando_a_caixa_de_cota_barra_a_1a_e_a_3a() {
        // Uma caixa de cota grande cobre a região inteira dos candidatos; nenhum texto nem segmento. A 1ª e a 3ª
        // não acham lugar; a 2ª acha (e acharia a 4ª também, que vem depois).
        let placa = peca_na_origem();
        let obs = Obstaculos {
            caixas: vec![[-2000.0, -2000.0, 2000.0, 2000.0]],
            ..sem_obstaculos()
        };
        let f = forma(1);
        let mut trab = u64::MAX;
        assert!(matches!(
            fora(&placa, &f, 20.0, Passada::Completa, &obs, &mut trab),
            Tentativa::Nao
        ));
        assert!(matches!(
            fora(&placa, &f, 20.0, Passada::SemSegmentos, &obs, &mut trab),
            Tentativa::Nao
        ));
        assert!(matches!(
            fora(&placa, &f, 20.0, Passada::TextosESegmentos, &obs, &mut trab),
            Tentativa::Achou(_, Some(_))
        ));
    }

    /// Uma peça com a âncora na origem (a única com folga), para o balão de fora.
    fn peca_na_origem() -> Pronta {
        Pronta {
            id: Id::novo(),
            numero: 1,
            av: Avaliacao {
                ancora: Ponto {
                    p: (0.0, 0.0),
                    folga: 5.0,
                    dc: 0.0,
                },
                area: 1.0,
                pontos: vec![Ponto {
                    p: (0.0, 0.0),
                    folga: 5.0,
                    dc: 0.0,
                }],
            },
        }
    }

    #[test]
    fn a_quarta_passada_acha_lugar_e_a_volta_de_fora_chega_a_ela() {
        // Caixa de cota grande (só nas caixas) e uma grade de segmentos a cada 100 mm: a 1ª e a 2ª barram (a
        // grade corta o contorno de todo candidato), a 3ª barra pela caixa, e só a 4ª acha. Sem a 4ª, a peça
        // fica sem lugar.
        let mut segmentos = Vec::new();
        for k in -8..=8 {
            let x = 100.0 * k as f64;
            segmentos.push(((x, -2000.0), (x, 2000.0)));
        }
        let obs = Obstaculos {
            caixas: vec![[-2000.0, -2000.0, 2000.0, 2000.0]],
            segmentos,
            ..sem_obstaculos()
        };
        let prontas = vec![peca_na_origem()];
        let mut obs = obs;
        let mut trab = u64::MAX;
        let mut colocados = Vec::new();
        let mut deixadas = 0;
        let mut parado = false;
        let sobram = volta_de_fora(
            &prontas,
            vec![0],
            20.0,
            &mut obs,
            &mut trab,
            &mut colocados,
            &mut deixadas,
            &mut parado,
        );
        assert!(sobram.is_empty(), "a 4ª passada devia achar lugar");
        assert_eq!(colocados.len(), 1);
        assert!(colocados[0].chamada.is_some(), "o balão sai com chamada");
        assert_eq!(deixadas, 0);
    }

    /// Se o ponto está dentro da cápsula de meias `a` (horizontal) e `b` (vertical) centrada em `c`.
    fn na_capsula(p: P, c: P, a: f64, b: f64) -> bool {
        let h = a - b;
        let dx = ((p.0 - c.0).abs() - h).max(0.0);
        let dy = p.1 - c.1;
        dx * dx + dy * dy <= b * b
    }

    #[test]
    fn primeira_distancia_de_fora_passa_da_capsula_com_mais_de_dois_digitos() {
        assert_eq!(distancias(3.0).next(), Some(5.0));
        assert_eq!(distancias(5.0).next(), Some(7.0), "4 dígitos: a + 2");
        assert_eq!(distancias(6.0).next(), Some(8.0), "5 dígitos: a + 2");
        assert_eq!(distancias(5.0).nth(1), Some(9.0), "depois, de 2 em 2");
        assert_eq!(
            distancias(3.6).next(),
            Some(5.6),
            "o \"?\" começa em 5,6 mm"
        );
        let esc = 20.0;
        for numero in [1234_u32, 12345] {
            let f = forma(numero);
            let d0 = distancias(f.a).next().expect("primeira distância");
            let anc: P = (1000.0, 0.0);
            for ang in ANGULOS {
                let (sen, cos) = ang.to_radians().sin_cos();
                let u = (cos, sen);
                let centro = (anc.0 + u.0 * d0 * esc, anc.1 + u.1 * d0 * esc);
                let t = saida(f.a * esc, f.b * esc, u.0, u.1);
                assert!(
                    t < d0 * esc - 1e-6,
                    "{numero} a {ang} graus: chamada sem comprimento"
                );
                assert!(
                    !na_capsula(anc, centro, f.a * esc, f.b * esc),
                    "{numero} a {ang} graus: a cápsula cobre a âncora"
                );
            }
        }
    }

    #[test]
    fn origens_so_recebe_o_texto_que_foi_desenhado() {
        // Teto de 3 entidades: o contorno do primeiro balão e o seu texto cabem; o do segundo, não.
        let limites = LimitesDaVista {
            max_entidades: 3,
            ..LimitesDaVista::default()
        };
        let ids: Vec<Id<Chapa>> = (0..2).map(|_| Id::novo()).collect();
        let prontas = ids
            .iter()
            .enumerate()
            .map(|(k, id)| (*id, k as u32 + 1, quadrado(600.0 * k as f64, 0.0, 400.0)))
            .collect();
        let par = ParametrosVista {
            escala: 20.0,
            baloes: true,
            limites,
            ..ParametrosVista::default()
        };
        let mut c = Construtor::novo(&par, TipoDeVista::MarcenariaExterna);
        let folgas = Folgas {
            tapam: FOLGA_VISIVEL,
            silhueta: FOLGA_VISIVEL,
        };
        let origens = escrever_com_saldos(
            &mut c,
            Id::novo(),
            "vista teste",
            folgas,
            &[Visao::Prontas(prontas)],
            40_000_000,
            40_000_000,
        );
        assert_eq!(origens.len(), 1, "só o primeiro texto coube");
        assert!(!origens.values().any(|u| *u == ids[1].uuid()));
        for id in origens.keys() {
            assert!(
                c.doc.modelo.iter().any(|e| e.id == *id),
                "origem de um texto que não foi desenhado"
            );
        }
    }

    #[test]
    fn sem_lugar_com_23_pecas_lista_20_numeros_e_mais_3() {
        // Faixas de texto longas cobrem o desenho: nenhum balão acha lugar, dentro nem fora. As 23 peças ficam
        // sem lugar, e o aviso lista os 20 primeiros números, em ordem, com "e mais 3".
        let par = ParametrosVista {
            escala: 20.0,
            baloes: true,
            ..ParametrosVista::default()
        };
        let mut c = Construtor::novo(&par, TipoDeVista::MarcenariaExterna);
        let base = Id::<Movel>::novo().uuid();
        let faixa = "X".repeat(2000);
        for k in -150..150 {
            let id = c.id(base, "faixa", k as u32);
            c.texto_centrado(id, (0.0, f64::from(k) * 50.0), 50.0, &faixa, 0.0);
        }
        let folgas = Folgas {
            tapam: FOLGA_VISIVEL,
            silhueta: FOLGA_VISIVEL,
        };
        // Numa fila de 23 quadrados de 300 mm, cada um com o seu número (de 23 a 1, para o aviso ordenar).
        let prontas: Vec<(Id<Chapa>, u32, Vec<ParteVisivel>)> = (0..23)
            .map(|k| {
                (
                    Id::novo(),
                    23 - k,
                    quadrado(600.0 * f64::from(k), 0.0, 300.0),
                )
            })
            .collect();
        escrever_com_saldos(
            &mut c,
            Id::novo(),
            "vista teste",
            folgas,
            &[Visao::Prontas(prontas)],
            40_000_000,
            40_000_000,
        );
        let msgs: Vec<&str> = c
            .avisos
            .iter()
            .filter(|a| a.codigo == CodigoDeAviso::EtiquetaSemLugar)
            .map(|a| a.mensagem.as_str())
            .collect();
        assert_eq!(msgs.len(), 1, "{msgs:?}");
        assert_eq!(
            msgs[0],
            "Balão sem lugar livre na vista teste, ficou sobre a peça: 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16, 17, 18, 19, 20 e mais 3."
        );
    }

    /// Uma peça em dois quadros, com a parte de uma e de outra: `Visao::Prontas` com duas entradas da mesma chapa.
    /// No primeiro, uma parte de 800 e outra de 500 sobrepostas (a de 500 cabe na de 800): a área é a de 800 x 300,
    /// sem contar a de 500 de novo. No segundo, uma de 900 x 300, mais à direita. O balão sai no de 900 (maior).
    #[test]
    fn area_em_dobro_escolhe_o_quadro_sem_contar_duas_vezes() {
        let id: Id<Chapa> = Id::novo();
        let quadro_a = vec![
            parte(retangulo(0.0, 0.0, 800.0, 300.0), Vec::new()),
            parte(retangulo(0.0, 0.0, 500.0, 300.0), Vec::new()),
        ];
        let quadro_b = vec![parte(retangulo(2000.0, 0.0, 2900.0, 300.0), Vec::new())];
        let f = Folgas {
            tapam: FOLGA_VISIVEL,
            silhueta: FOLGA_VISIVEL,
        };
        let par = ParametrosVista {
            escala: 20.0,
            baloes: true,
            ..ParametrosVista::default()
        };
        let mut c = Construtor::novo(&par, TipoDeVista::MarcenariaExterna);
        let visoes = [Visao::Prontas(vec![(id, 7, quadro_a), (id, 7, quadro_b)])];
        let origens = escrever_com_saldos(
            &mut c,
            Id::novo(),
            "vista teste",
            f,
            &visoes,
            40_000_000,
            40_000_000,
        );
        assert_eq!(origens.len(), 1, "{:?}", c.avisos);
        let xs: Vec<f64> = c
            .doc
            .modelo
            .iter()
            .filter_map(|e| match &e.forma {
                Forma2D::Texto(t) if t.valor == "7" => Some(t.posicao.x),
                _ => None,
            })
            .collect();
        assert_eq!(xs.len(), 1, "um balão com o número 7");
        assert!(
            (2000.0..=2900.0).contains(&xs[0]),
            "o balão devia sair no quadro de 900: x = {}",
            xs[0]
        );
    }

    /// O chanfro da base (600, 0), (900, 0), (900, 300): o mesmo da régua de `projecao`.
    fn chanfro_da_base() -> Usinagem {
        Usinagem::Recorte {
            contorno: [(600.0, 0.0), (900.0, 0.0), (900.0, 300.0)]
                .iter()
                .map(|&(x, y)| Ponto2::novo(mm(x), mm(y)))
                .collect(),
            origem: OrigemUsinagem::Manual,
            fita: None,
        }
    }

    /// A cena da régua no chanfro (a de `projecao`: base com o chanfro e régua de 200 mm em `[650, 118, 104]`),
    /// com a base numerada 1 e a régua 2. Sem número, o balão seria o "?", de raio 3,6 mm, e o laço que confere
    /// a âncora procura o raio de 3 mm.
    fn cena_com_chanfro() -> (Projeto, Id<Movel>) {
        let (mut p, m) = cena_da_regua(
            Some(chanfro_da_base()),
            (200.0, 10.0, 18.0),
            [650.0, 118.0, 104.0],
        );
        let papeis: Vec<(Id<Chapa>, Papel)> = p
            .chapas_do_movel(m)
            .map(|(id, c)| (id, c.papel.clone()))
            .collect();
        p.transacao("numerar", |tx| {
            tx.alterar(m, |mv: &mut Movel| mv.proximo_numero_peca = 1000)?;
            for (id, papel) in papeis {
                let n = if papel == Papel::Base { 1 } else { 2 };
                tx.alterar(id, |c: &mut Chapa| c.numero = n)?;
            }
            Ok(())
        })
        .expect("numerar");
        (p, m)
    }

    /// Se `p` cai numa das partes visíveis completas e fora de todo tapador delas (a conta sem corte de orçamento).
    fn ponto_visivel_completo(p: P, partes: &[ParteVisivel]) -> bool {
        partes.iter().any(|parte| {
            dentro_ou_na_fronteira(&parte.silhueta, p)
                && !parte.tapam.iter().any(|t| dentro_ou_na_fronteira(t, p))
        })
    }

    #[test]
    fn saldo_que_acaba_nos_tapadores_da_none_e_nao_visibilidade_parcial() {
        // A régua (2) é tapada em parte pelo chanfro da base, na frontal. Com saldo menor que o custo da conta
        // dos tapadores, a conta acaba dentro de `tapadores_de`: `partes_visiveis_da_peca` devolve `None` (a
        // peça vai para o aviso), e não a visibilidade pela metade, que o balão usaria.
        use super::super::pecas::pecas_do_movel;
        use super::super::projecao::{
            PlanoDeVista, Quadro, partes_visiveis_da_peca, vistos_do_quadro,
        };
        let (p, m) = cena_com_chanfro();
        let pecas = pecas_do_movel(&p, m, None);
        let q = Quadro::no_trecho(PlanoDeVista::Frontal);
        let vistos = vistos_do_quadro(&pecas.pecas, &q);
        let regua = pecas
            .pecas
            .iter()
            .position(|pc| pc.chapa.papel == Papel::PrateleiraFixa)
            .expect("régua");
        let mut cheio = u64::MAX;
        let completas = partes_visiveis_da_peca(regua, &pecas.pecas, &vistos, &q, &mut cheio)
            .expect("com o orçamento cheio, a conta fecha");
        assert!(
            completas.iter().any(|pt| !pt.tapam.is_empty()),
            "a régua devia ter tapadores na frontal"
        );
        let custo = (0..=100u64)
            .find(|k| {
                let mut t = *k;
                partes_visiveis_da_peca(regua, &pecas.pecas, &vistos, &q, &mut t).is_some()
            })
            .expect("a régua cabe num saldo");
        assert!(
            custo > 1,
            "o custo da régua no chanfro devia passar de 1: {custo}"
        );
        assert_eq!(custo, 6, "custo da conta da régua na frontal");
        for k in 0..custo {
            let mut t = k;
            assert!(
                partes_visiveis_da_peca(regua, &pecas.pecas, &vistos, &q, &mut t).is_none(),
                "saldo {k}: a conta acaba e devia dar None, não visibilidade parcial"
            );
        }
    }

    #[test]
    fn saldo_que_acaba_nos_tapadores_manda_a_peca_para_o_aviso_e_nenhum_balao_sai_em_ponto_tapado()
    {
        use super::super::pecas::pecas_do_movel;
        use super::super::projecao::{
            PlanoDeVista, Quadro, partes_visiveis_da_peca, vistos_do_quadro,
        };
        let (p, m) = cena_com_chanfro();
        let pecas = pecas_do_movel(&p, m, None);
        let q = Quadro::no_trecho(PlanoDeVista::Frontal);
        let vistos = vistos_do_quadro(&pecas.pecas, &q);
        // A conta completa de cada peça: é nela que cada balão tem de cair.
        let completas: Vec<Vec<ParteVisivel>> = (0..pecas.pecas.len())
            .map(|i| {
                let mut cheio = u64::MAX;
                partes_visiveis_da_peca(i, &pecas.pecas, &vistos, &q, &mut cheio)
                    .expect("com o orçamento cheio, nenhuma conta estoura")
            })
            .collect();
        let regua = pecas
            .pecas
            .iter()
            .position(|pc| pc.chapa.papel == Papel::PrateleiraFixa)
            .expect("régua");
        let folgas = Folgas {
            tapam: FOLGA_VISIVEL,
            silhueta: FOLGA_VISIVEL,
        };
        // Saldos que cruzam os milhares, até o de 40 000 000 (a conta de uma peça custa de milhares para cima).
        let saldos = [
            0, 1, 6, 40, 999, 1_000, 3_125, 4_000, 8_000, 9_000, 10_000, 14_000, 15_000, 20_000,
            200_000, 4_000_000, 40_000_000,
        ];
        let mut com_balao_e_aviso = false;
        let mut conferidos = 0;
        for saldo in saldos {
            let par = ParametrosVista {
                escala: 20.0,
                baloes: true,
                ..ParametrosVista::default()
            };
            let mut c = Construtor::novo(&par, TipoDeVista::MarcenariaExterna);
            let visoes = [Visao::Pecas {
                pecas: &pecas.pecas,
                q: &q,
            }];
            let origens =
                escrever_com_saldos(&mut c, m, "vista teste", folgas, &visoes, saldo, 40_000_000);
            let com_balao: BTreeSet<Uuid> = origens.values().copied().collect();
            // A régua é visível na conta completa, então sem balão só pode ser por falta de saldo: aí o aviso
            // de limite tem de estar. Com o saldo cheio, as duas peças levam balão.
            let sem_balao = sem_balao_pelo_aviso(&c.avisos);
            if !com_balao.contains(&pecas.pecas[regua].id.uuid()) {
                assert!(
                    sem_balao > 0,
                    "saldo {saldo}: régua sem balão e sem aviso de limite"
                );
            }
            if saldo == 40_000_000 {
                assert_eq!(
                    com_balao.len(),
                    2,
                    "com o saldo cheio, base e régua levam balão"
                );
            }
            if !com_balao.is_empty() && sem_balao > 0 {
                com_balao_e_aviso = true;
            }
            // Nenhum balão sai em ponto tapado: o centro (dentro) ou a ponta da chamada (fora) cai numa parte
            // visível da própria peça, com a conta completa dos tapadores.
            for (texto_id, uuid) in &origens {
                let i = pecas
                    .pecas
                    .iter()
                    .position(|pc| pc.id.uuid() == *uuid)
                    .expect("peça do balão");
                let centro = c
                    .doc
                    .modelo
                    .iter()
                    .find(|e| e.id == *texto_id)
                    .and_then(|e| match &e.forma {
                        Forma2D::Texto(t) => Some((t.posicao.x, t.posicao.y)),
                        _ => None,
                    })
                    .expect("centro do balão");
                let raio = 3.0 * 20.0;
                let ancora = c
                    .doc
                    .modelo
                    .iter()
                    .find_map(|e| match &e.forma {
                        Forma2D::Linha(l) if e.comuns.camada == camadas::TEXTO => {
                            let d = dist((l.inicio.x, l.inicio.y), centro);
                            ((d - raio).abs() <= 1e-6).then_some((l.fim.x, l.fim.y))
                        }
                        _ => None,
                    })
                    .unwrap_or(centro);
                assert!(
                    ponto_visivel_completo(ancora, &completas[i]),
                    "saldo {saldo}: balão da peça {i} sai em ponto tapado ou fora da peça: {ancora:?}"
                );
                conferidos += 1;
            }
        }
        assert!(
            com_balao_e_aviso,
            "um saldo devia pôr balão e deixar outra peça no aviso de limite"
        );
        assert!(conferidos > 0, "o laço da âncora não conferiu balão nenhum");
    }

    /// A mensagem do aviso de limite de balões, se a vista deu um.
    fn mensagem_do_limite(avisos: &[AvisoDaVista]) -> Option<&str> {
        avisos
            .iter()
            .find(|a| a.codigo == CodigoDeAviso::LimiteDeTrabalho)
            .map(|a| a.mensagem.as_str())
    }

    /// Três quadrados de 400 mm lado a lado, cada um com a sua chapa e o número de 1 a 3.
    fn tres_quadrados() -> Vec<(Id<Chapa>, u32, Vec<ParteVisivel>)> {
        (0..3)
            .map(|k| {
                (
                    Id::novo(),
                    k as u32 + 1,
                    quadrado(600.0 * k as f64, 0.0, 400.0),
                )
            })
            .collect()
    }

    #[test]
    fn aviso_com_peca_que_a_conta_deixou_de_fora_termina_com_a_nota() {
        // Saldo de avaliar de 6 000: a primeira cabe (5 625), e as duas outras estouram a conta e não são avaliadas.
        let (_, avisos) = rodar(
            tres_quadrados(),
            6_000,
            40_000_000,
            LimitesDaVista::default(),
        );
        let msg = mensagem_do_limite(&avisos).expect("aviso de limite");
        assert!(
            msg.ends_with(" A conta pode incluir peças escondidas nesta vista."),
            "{msg}"
        );
        assert!(msg.contains("2 peça(s) ficaram sem balão."), "{msg}");
    }

    #[test]
    fn aviso_do_teto_de_400_nao_leva_a_nota() {
        // 401 peças com conta feita: só o teto deixa uma de fora, e a conta não deixou nenhuma.
        let placas: Vec<(Id<Chapa>, u32, Vec<ParteVisivel>)> = (0..401)
            .map(|k| {
                (
                    Id::novo(),
                    k as u32 + 1,
                    quadrado(600.0 * k as f64, 0.0, 400.0),
                )
            })
            .collect();
        let (_, avisos) = rodar(placas, 40_000_000, 40_000_000, LimitesDaVista::default());
        let msg = mensagem_do_limite(&avisos).expect("aviso de limite");
        assert!(msg.ends_with("1 peça(s) ficaram sem balão."), "{msg}");
    }

    #[test]
    fn aviso_do_saldo_de_colocar_nao_leva_a_nota() {
        // Saldo de colocar zero: a primeira cabe, e as outras duas ficam sem balão. A conta de avaliar não deixou nenhuma.
        let (colocados, avisos) = rodar(tres_quadrados(), 40_000_000, 0, LimitesDaVista::default());
        assert_eq!(colocados.len(), 1, "{avisos:?}");
        let msg = mensagem_do_limite(&avisos).expect("aviso de limite");
        assert!(msg.ends_with("2 peça(s) ficaram sem balão."), "{msg}");
    }
}
