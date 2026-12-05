//! A ligação da cota às entidades: o ponto atual de cada ligação, as cotas que uma entidade leva
//! e a regra por posição.
//!
//! O original (`cad.edicao.pas`: `CotasLigadas`, `ListaTemLigacao`, `PontoDaLigacao`,
//! `LigacaoDaPosicao`, `ToleranciaAssociacao`) é lido como **especificação de comportamento**.
//!
//! # Duas regras
//!
//! - **Com associação** (o documento veio de um DXF com `DIMASSOC`, `Documento2D::tem_associacao`,
//!   ou alguma cota da lista tem ligação): a cota segue só as entidades a que as pontas 0 e 1
//!   (origens 13 e 14) estão **ligadas**.
//! - **Sem associação**: regra por posição (a etapa 11 do original). A cota segue a entidade que
//!   tem um ponto em cima da origem 13 ou 14 (tolerância [`tolerancia_associacao`]), **e** a
//!   regra de pertença deixa: uma cota cujas duas origens estão em pontos da **mesma** entidade
//!   pertence a ela, e só ela a leva; a entidade vizinha que encosta numa ponta não a arrasta.
//!   Se as origens estão em entidades diferentes (a cota não pertence a nenhuma) vale a
//!   coincidência simples. O gravador usa a mesma regra para escrever o `DIMASSOC` de um
//!   documento sem associação ([`ligacao_da_posicao`], pelo gancho
//!   [`Ganchos::ligacao_por_posicao`](crate::documento::Ganchos::ligacao_por_posicao)).
//!
//! # A ligação não é só a entidade 2D
//!
//! O plano aprovado diz que a cota ligada vira ligação geral: a uma entidade 2D **ou a um objeto
//! do modelo** (etapa 4). A entidade 2D é o que o DXF e o `DIMASSOC` conhecem; o objeto do
//! projeto (parede, abertura ou móvel, [`modelo::LigacaoObjeto`]) é a segunda variante de
//! [`AlvoDaLigacao`] e **não muda o formato**: o campo só existe no JSON quando é usado. Uma
//! cota ligada só a objetos **não conta** como ligada para o `DIMASSOC` (`Cota::ligada` olha as
//! entidades), então o DXF a grava pela regra por posição, como sempre. Quem reposiciona a cota
//! pelo projeto é [`crate::vistas::religar_cotas`].

use std::collections::{HashMap, HashSet};

use modelo::{
    Cota, Entidade2D, Forma2D, Id, LigacaoCota, LigacaoObjeto, Ponto2D, TipoCota, Vetor3D,
};

use super::alcas::{cota_com_alcas, ponto_de_insercao};
use super::entidades::pontos_da_entidade;
use super::geometria::{p2, ponto_do_arco, tolerancia_de_coincidencia, varredura_do_arco};

/// O que uma ligação de cota liga: uma entidade 2D ou um ponto de um objeto do projeto.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum AlvoDaLigacao {
    /// Uma entidade 2D do mesmo documento (modelo ou a mesma folha da cota).
    Entidade(Id<Entidade2D>),
    /// Um ponto de uma parede, abertura ou móvel do projeto (etapa 4B). A edição do desenho 2D
    /// não o move: quem o resolve é [`crate::vistas::religar_cotas`], pela geometria do projeto.
    Objeto(LigacaoObjeto),
}

/// O alvo da ligação, se a ponta está ligada. A entidade tem precedência sobre o objeto.
pub fn alvo_da_ligacao(ligacao: &LigacaoCota) -> Option<AlvoDaLigacao> {
    ligacao
        .entidade
        .map(AlvoDaLigacao::Entidade)
        .or_else(|| ligacao.objeto.map(AlvoDaLigacao::Objeto))
}

/// A ponta `ponta` da cota está ligada a um ponto de objeto do projeto?
pub fn ponta_ligada_a_objeto(cota: &Cota, ponta: usize) -> Option<LigacaoObjeto> {
    match cota.ligacoes.get(ponta).and_then(alvo_da_ligacao) {
        Some(AlvoDaLigacao::Objeto(l)) => Some(l),
        _ => None,
    }
}

/// A ponta `ponta` da cota (0 a 3, os bits do `DIMASSOC`) está ligada à entidade `id`?
pub fn ponta_ligada_a(cota: &Cota, ponta: usize, id: Id<Entidade2D>) -> bool {
    cota.ligacoes
        .get(ponta)
        .and_then(alvo_da_ligacao)
        .is_some_and(|a| a == AlvoDaLigacao::Entidade(id))
}

/// Qualquer ponta (0 a 3) está ligada à entidade `id`?
pub(crate) fn alguma_ponta_ligada_a(cota: &Cota, id: Id<Entidade2D>) -> bool {
    (0..cota.ligacoes.len()).any(|k| ponta_ligada_a(cota, k, id))
}

/// Tolerância de coincidência do ponto `p` com outro ponto: 1e-9 relativo ao tamanho da
/// coordenada (mínimo 1e-9). É a `ToleranciaAssociacao` do original.
pub fn tolerancia_associacao(p: Ponto2D) -> f64 {
    tolerancia_de_coincidencia(p)
}

/// O ponto `q` está em cima de `p` (a tolerância é a de `p`, o ponto da entidade)?
pub(crate) fn em_cima(q: Ponto2D, p: Ponto2D) -> bool {
    (q.x - p.x).hypot(q.y - p.y) <= tolerancia_associacao(p)
}

/// Alguma cota da lista tem ligação? (`ListaTemLigacao`): então a lista é tratada como associativa
/// mesmo que o documento não tenha vindo de um DXF com `DIMASSOC`.
pub fn lista_tem_ligacao(lista: &[Entidade2D]) -> bool {
    lista
        .iter()
        .any(|e| matches!(&e.forma, Forma2D::Cota(c) if c.ligada()))
}

/// O ponto onde a ligação está **agora**, pela geometria atual da `entidade` (o alvo dela) e pelo
/// osnap da ligação (grupo 72): 1 fim, 2 meio, 3 centro, 4 nó (ponto), 5 quadrante (o ângulo
/// guardado em `parametro`, em radianos), 7 inserção, 13 início.
///
/// - Linha: início, fim e meio. Polilinha: o segmento do `marcador` (1 = do vértice 0 ao 1;
///   `n` = o que fecha, só na fechada), com início, fim e meio (o meio de trecho em arco não é
///   tratado). Arco: início, fim, meio, centro e o ponto no ângulo guardado. Círculo: centro e o
///   ponto no ângulo guardado. Ponto: nó. Inserção, texto e MTEXT: inserção.
/// - `None` quando o programa não trata: o osnap não vale para a entidade, o marcador está fora do
///   limite, ou o número não é finito.
///
/// A `entidade` é a que a ligação aponta: quem chama a acha pelo `Id` ([`AlvoDaLigacao`]).
pub fn ponto_da_ligacao(entidade: &Entidade2D, ligacao: &LigacaoCota) -> Option<Ponto2D> {
    let ponto = ponto_da_ligacao_sem_conferir(entidade, ligacao)?;
    (ponto.x.is_finite() && ponto.y.is_finite()).then_some(ponto)
}

fn ponto_da_ligacao_sem_conferir(e: &Entidade2D, l: &LigacaoCota) -> Option<Ponto2D> {
    match &e.forma {
        Forma2D::Linha(x) => match l.osnap {
            13 => Some(p2(x.inicio)),
            1 => Some(p2(x.fim)),
            2 => Some(Ponto2D::novo(
                (x.inicio.x + x.fim.x) / 2.0,
                (x.inicio.y + x.fim.y) / 2.0,
            )),
            _ => None,
        },
        Forma2D::Polilinha(p) => {
            // Marcador (91) = número do segmento, a partir de 1: do vértice M-1 ao M (ou ao 0, no
            // segmento que fecha a polilinha).
            let n = p.vertices.len();
            let m = usize::try_from(l.marcador).ok().filter(|&m| m >= 1)?;
            if m > n || (m == n && !p.fechada) {
                return None;
            }
            let (a, b) = (p.vertices.get(m - 1)?, p.vertices.get(m % n)?);
            match l.osnap {
                13 => Some(Ponto2D::novo(a.x, a.y)),
                1 => Some(Ponto2D::novo(b.x, b.y)),
                // Meio de trecho em arco: não tratado.
                2 if a.bojo.abs() <= 1e-12 => {
                    Some(Ponto2D::novo((a.x + b.x) / 2.0, (a.y + b.y) / 2.0))
                }
                _ => None,
            }
        }
        Forma2D::Arco(a) => match l.osnap {
            13 => Some(ponto_do_arco(a, a.angulo_inicio)),
            1 => Some(ponto_do_arco(a, a.angulo_fim)),
            3 => Some(p2(a.centro)),
            2 => Some(ponto_do_arco(
                a,
                a.angulo_inicio + varredura_do_arco(a) / 2.0,
            )),
            5 => Some(ponto_do_arco(a, l.parametro.to_degrees())),
            _ => None,
        },
        Forma2D::Circulo(c) => match l.osnap {
            3 => Some(p2(c.centro)),
            5 => Some(Ponto2D::novo(
                c.centro.x + c.raio * l.parametro.cos(),
                c.centro.y + c.raio * l.parametro.sin(),
            )),
            _ => None,
        },
        Forma2D::Ponto(_) if l.osnap == 4 => ponto_de_insercao(&e.forma),
        Forma2D::Insercao(_) | Forma2D::Texto(_) | Forma2D::TextoMultilinha(_) if l.osnap == 7 => {
            ponto_de_insercao(&e.forma)
        }
        _ => None,
    }
}

/// A ligação da ponta pelo índice `i` do ponto da entidade ([`pontos_da_entidade`]), como o
/// AutoCAD 2020 grava (cad22): início 13 e fim 1 com o ponto `(0, 0, 2E50)`; centro 3, nó 4 e
/// inserção 7 com `(0, 0, 0)`. Polilinha: o vértice 0 é o início do segmento 1; os outros, o fim
/// do segmento que chega neles. Parâmetro (40): 0 e 1 na linha e na polilinha; no arco o ângulo da
/// ponta, em radianos. `None` se a entidade ou o ponto não têm osnap (hachura, cota...).
pub fn ligacao_do_ponto(entidade: &Entidade2D, i: usize) -> Option<LigacaoCota> {
    const LONGE: f64 = 2e50;
    let mut l = LigacaoCota {
        entidade: Some(entidade.id),
        subentidade: 2,
        ..LigacaoCota::default()
    };
    match &entidade.forma {
        Forma2D::Linha(_) => {
            if i == 0 {
                l.osnap = 13;
                l.parametro = 0.0;
            } else {
                l.osnap = 1;
                l.parametro = 1.0;
            }
            l.ponto = Vetor3D::novo(0.0, 0.0, LONGE);
        }
        Forma2D::Polilinha(_) => {
            if i == 0 {
                l.osnap = 13;
                l.marcador = 1;
                l.parametro = 0.0;
            } else {
                l.osnap = 1;
                l.marcador = i32::try_from(i).ok()?;
                l.parametro = 1.0;
            }
            l.ponto = Vetor3D::novo(0.0, 0.0, LONGE);
        }
        Forma2D::Arco(a) => match i {
            0 => l.osnap = 3,
            1 => {
                l.osnap = 13;
                l.parametro = a.angulo_inicio.to_radians();
                l.ponto = Vetor3D::novo(0.0, 0.0, LONGE);
            }
            _ => {
                l.osnap = 1;
                l.parametro = a.angulo_fim.to_radians();
                l.ponto = Vetor3D::novo(0.0, 0.0, LONGE);
            }
        },
        Forma2D::Circulo(_) => l.osnap = 3,
        Forma2D::Ponto(_) => l.osnap = 4,
        Forma2D::Insercao(_) | Forma2D::TextoMultilinha(_) => l.osnap = 7,
        // O texto com alinhamento usa o ponto de alinhamento como inserção (o segundo ponto).
        Forma2D::Texto(t) => {
            let da_insercao = if t.usa_ponto_alinhamento() { 1 } else { 0 };
            if i != da_insercao {
                return None;
            }
            l.osnap = 7;
        }
        _ => return None,
    }
    Some(l)
}

/// As duas origens (13 e 14) da cota estão em pontos de `pontos`?
pub(crate) fn origens_em(cota: &Cota, pontos: &[Ponto2D]) -> bool {
    let em = |q: Vetor3D| pontos.iter().any(|&p| em_cima(p2(q), p));
    em(cota.ponto13) && em(cota.ponto14)
}

/// Regra de pertença: a cota tem uma origem num ponto de `e` (quem chama já conferiu). Ela
/// acompanha `e`? Se as duas origens estão em pontos de `e`, sim. Se estão em outra entidade da
/// lista (e não em `e`), não: só a dona a leva. Se não pertence a nenhuma (origens em entidades
/// diferentes), vale a coincidência simples. `pontos_de_e` são os pontos de `e` **antes** da
/// mudança.
///
/// `[CONFERIR]` (como no original): duas entidades sobrepostas com as mesmas pontas fazem a cota
/// pertencer às duas, e ela acompanha a que for mudada.
pub fn cota_segue_entidade(
    lista: &[Entidade2D],
    cota: &Cota,
    e: Id<Entidade2D>,
    pontos_de_e: &[Ponto2D],
) -> bool {
    if origens_em(cota, pontos_de_e) {
        return true;
    }
    let outra_dona = lista.iter().any(|f| {
        f.id != e
            && !matches!(f.forma, Forma2D::Cota(_))
            && origens_em(cota, &pontos_da_entidade(&f.forma))
    });
    !outra_dona
}

/// A ligação que a regra por posição dá à ponta `ponta` (0 = origem 13, 1 = origem 14) da cota
/// linear ou alinhada `cota`, que está em `lista`: a entidade da lista com um ponto em cima da
/// origem (cota e janela não contam) que a regra de pertença deixa levar a cota. Se há mais de
/// uma, a **mais próxima** da origem; em empate, a primeira da lista. `None` se nenhuma, ou se a
/// cota não é linear nem alinhada.
///
/// É o que o gravador usa, num documento sem associação, para o AutoCAD levar as cotas como o
/// programa leva ([`GanchosCotas`](crate::GanchosCotas)).
pub fn ligacao_da_posicao(lista: &[Entidade2D], cota: &Cota, ponta: usize) -> Option<LigacaoCota> {
    if !cota_com_alcas(cota.tipo) || ponta > 1 {
        return None;
    }
    let q = p2(if ponta == 0 {
        cota.ponto13
    } else {
        cota.ponto14
    });
    let mut melhor: Option<(f64, LigacaoCota)> = None;
    let mut pontos: Vec<Ponto2D> = Vec::new();
    for f in lista {
        if matches!(f.forma, Forma2D::Cota(_) | Forma2D::Janela(_)) {
            continue;
        }
        pontos.clear();
        pontos.extend(pontos_da_entidade(&f.forma));
        // O primeiro ponto da entidade em cima da origem; se a regra de pertença ou o osnap não
        // servem, a entidade não vale (os outros pontos dela não são tentados).
        let Some((i, p)) = pontos.iter().enumerate().find(|&(_, &p)| em_cima(q, p)) else {
            continue;
        };
        let d = (q.x - p.x).hypot(q.y - p.y);
        if melhor.as_ref().is_some_and(|(m, _)| *m <= d) {
            continue;
        }
        if cota_segue_entidade(lista, cota, f.id, &pontos)
            && let Some(l) = ligacao_do_ponto(f, i)
        {
            melhor = Some((d, l));
        }
    }
    melhor.map(|(_, l)| l)
}

/// A ligação que a regra por posição dá às duas pontas de **cada** cota da lista, de uma vez: o
/// resultado tem uma entrada por entidade da `lista` (`[ponta 0, ponta 1]`; `[None, None]` onde
/// não é cota linear nem alinhada). Dá o mesmo que [`ligacao_da_posicao`] chamada para cada ponta de
/// cada cota (um teste compara os dois em desenhos aleatórios), mas em `n log n`: uma árvore das
/// origens, uma passada pelos pontos das entidades e a regra de pertença pelas donas já contadas.
/// Chamar [`ligacao_da_posicao`] por ponta varre a lista e aloca os pontos de toda entidade a cada
/// chamada (I3 da revisão do PR 34: gravar 8 000 cotas levava 10 s).
pub fn ligacoes_da_posicao_em_lote(lista: &[Entidade2D]) -> Vec<[Option<LigacaoCota>; 2]> {
    let mut saida: Vec<[Option<LigacaoCota>; 2]> = vec![[None, None]; lista.len()];
    let mapa = MapaDeOrigens::novo(lista);
    if mapa.vazio() {
        return saida;
    }
    // Um acerto: o primeiro ponto `i` da entidade `j` que está em cima da origem `ponta` da cota,
    // a distância dele a ela. Em ordem de entidade.
    struct Acerto {
        cota: usize,
        ponta: u8,
        j: usize,
        i: usize,
        distancia: f64,
    }
    let mut acertos: Vec<Acerto> = Vec::new();
    let mut donas: HashMap<usize, Vec<usize>> = HashMap::new();
    let mut pontos: Vec<Ponto2D> = Vec::new();
    let mut locais: Vec<(usize, u8, usize, f64)> = Vec::new();
    for (j, f) in lista.iter().enumerate() {
        if matches!(f.forma, Forma2D::Cota(_)) {
            continue;
        }
        pontos.clear();
        pontos.extend(pontos_da_entidade(&f.forma));
        locais.clear();
        for (i, &p) in pontos.iter().enumerate() {
            mapa.em_cima_de(p, |o| {
                locais.push((o.cota, o.ponta, i, (o.x - p.x).hypot(o.y - p.y)));
            });
        }
        // Por (cota, ponta) o primeiro ponto da entidade (o menor `i`).
        locais.sort_by_key(|a| (a.0, a.1, a.2));
        locais.dedup_by_key(|a| (a.0, a.1));
        // As donas: a entidade tem as duas origens (a janela também conta; não tem pontos).
        for par in locais.windows(2) {
            if par[0].0 == par[1].0 && par[0].1 == 0 && par[1].1 == 1 {
                donas.entry(par[0].0).or_default().push(j);
            }
        }
        if matches!(f.forma, Forma2D::Janela(_)) {
            continue;
        }
        acertos.extend(locais.iter().map(|&(cota, ponta, i, distancia)| Acerto {
            cota,
            ponta,
            j,
            i,
            distancia,
        }));
    }
    // A entidade válida mais próxima de cada origem (em empate, a primeira da lista): a regra de
    // pertença (só a dona leva a cota) e o osnap da entidade têm de servir.
    let mut melhor: HashMap<(usize, u8), f64> = HashMap::new();
    for a in acertos {
        if melhor
            .get(&(a.cota, a.ponta))
            .is_some_and(|&m| m <= a.distancia)
        {
            continue;
        }
        let segue = donas
            .get(&a.cota)
            .is_none_or(|d| d.is_empty() || d.contains(&a.j));
        if !segue {
            continue;
        }
        if let Some(l) = ligacao_do_ponto(&lista[a.j], a.i) {
            melhor.insert((a.cota, a.ponta), a.distancia);
            saida[a.cota][usize::from(a.ponta)] = Some(l);
        }
    }
    saida
}

/// As cotas (linear e alinhada) da `lista` que a `entidade` leva: as ligadas a ela (lista com
/// associação: `doc_associativo`, ou alguma cota da lista com ligação) ou, sem associação, as que
/// têm uma origem em cima de um ponto dela e que a regra de pertença deixa seguir. Na ordem da
/// lista. `CotasLigadas` do original.
///
/// As cotas de raio, diâmetro, angular e ordenada não entram (o programa não as redesenha).
pub fn cotas_ligadas_a(
    lista: &[Entidade2D],
    entidade: &Entidade2D,
    doc_associativo: bool,
) -> Vec<Id<Entidade2D>> {
    let associativa = doc_associativo || lista_tem_ligacao(lista);
    let alvos: HashSet<Id<Entidade2D>> = std::iter::once(entidade.id).collect();
    cotas_ligadas_a_todas(lista, &alvos, associativa)
        .into_iter()
        .map(|(_, cota)| cota)
        .collect()
}

/// Para cada cota (linear ou alinhada) da lista, as entidades alvo que a levam, na ordem da lista
/// das cotas. `associativa` escolhe a regra (ver o módulo). O resultado é `(alvo, cota)`, sem
/// repetir o par; uma cota ligada às duas pontas ao mesmo alvo sai uma vez.
///
/// Custo (revisão do PR 34, I1 e I2): com associação, uma passada pela lista. Sem, uma árvore das
/// origens das cotas (busca por faixa nos **dois** eixos, então uma coluna de cotas no mesmo X não
/// vira busca linear), uma busca por ponto dos alvos e a conta de pertença **só das cotas
/// candidatas** (as que têm uma origem em cima de um ponto de um alvo): editar uma entidade custa
/// o mesmo que ler a lista, e apagar muitas custa `n log n`, não `n²`.
pub(crate) fn cotas_ligadas_a_todas(
    lista: &[Entidade2D],
    alvos: &HashSet<Id<Entidade2D>>,
    associativa: bool,
) -> Vec<(Id<Entidade2D>, Id<Entidade2D>)> {
    let mut saida: Vec<(Id<Entidade2D>, Id<Entidade2D>)> = Vec::new();
    if associativa {
        for e in lista {
            let Forma2D::Cota(c) = &e.forma else { continue };
            if !cota_com_alcas(c.tipo) {
                continue;
            }
            let mut vistos: Vec<Id<Entidade2D>> = Vec::new();
            for k in 0..2 {
                let Some(AlvoDaLigacao::Entidade(x)) = c.ligacoes.get(k).and_then(alvo_da_ligacao)
                else {
                    continue;
                };
                if alvos.contains(&x) && !vistos.contains(&x) {
                    vistos.push(x);
                    saida.push((x, e.id));
                }
            }
        }
        return saida;
    }
    let mapa = MapaDeOrigens::novo(lista);
    if mapa.vazio() {
        return saida;
    }
    // Os pares (posição da entidade alvo, posição da cota com uma origem em cima de um ponto dela).
    let mut pares: Vec<(usize, usize)> = Vec::new();
    let mut pontos: Vec<Ponto2D> = Vec::new();
    let mut achadas: Vec<usize> = Vec::new();
    for (j, f) in lista.iter().enumerate() {
        if !alvos.contains(&f.id) || matches!(f.forma, Forma2D::Cota(_)) {
            continue;
        }
        pontos.clear();
        pontos.extend(pontos_da_entidade(&f.forma));
        achadas.clear();
        for &p in &pontos {
            mapa.em_cima_de(p, |entrada| achadas.push(entrada.cota));
        }
        achadas.sort_unstable();
        achadas.dedup();
        pares.extend(achadas.iter().map(|&cota| (j, cota)));
    }
    if pares.is_empty() {
        return saida;
    }
    // `donas`: as entidades que têm as duas origens da cota, só das cotas candidatas. Nenhuma dona,
    // ou esta entre elas: a cota segue.
    let mut candidatas: Vec<usize> = pares.iter().map(|&(_, cota)| cota).collect();
    candidatas.sort_unstable();
    candidatas.dedup();
    let donas = MapaDeOrigens::de_cotas(lista, &candidatas).donas(lista);
    // Na ordem da lista das cotas (como o laço do original); a ordem estável mantém, na mesma
    // cota, a ordem das entidades.
    pares.sort_by_key(|&(_, cota)| cota);
    for (j, cota) in pares {
        if donas
            .get(&cota)
            .is_none_or(|d| d.is_empty() || d.contains(&j))
        {
            saida.push((lista[j].id, lista[cota].id));
        }
    }
    saida
}

/// Uma origem (13 ou 14) de cota linear ou alinhada, para a busca por posição.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Origem {
    pub x: f64,
    pub y: f64,
    /// Posição da cota na lista.
    pub cota: usize,
    /// 0 = origem 13, 1 = origem 14.
    pub ponta: u8,
}

fn coordenada(o: &Origem, eixo: usize) -> f64 {
    if eixo == 0 { o.x } else { o.y }
}

/// Arruma `v` como árvore k-d implícita: o elemento do meio de cada fatia é o pivô (no eixo da
/// fatia, X e Y alternados por nível); à esquerda ficam os de coordenada menor ou igual, à direita
/// os de coordenada maior ou igual.
fn arrumar(v: &mut [Origem], eixo: usize) {
    if v.len() <= 1 {
        return;
    }
    let meio = v.len() / 2;
    v.select_nth_unstable_by(meio, |a, b| {
        coordenada(a, eixo).total_cmp(&coordenada(b, eixo))
    });
    let (esquerda, resto) = v.split_at_mut(meio);
    arrumar(esquerda, 1 - eixo);
    arrumar(&mut resto[1..], 1 - eixo);
}

/// As origens das cotas lineares e alinhadas de uma lista, numa árvore k-d: achar as cotas que têm
/// uma origem em cima de um ponto custa `O(raiz(n) + achadas)` no pior caso (e `O(log n)` no
/// comum), qualquer que seja a distribuição. Ordenar só por X (como a primeira versão) fazia a
/// busca varrer todas as origens do mesmo X: uma coluna de cotas virava `O(n²)` (I1 da revisão do
/// PR 34).
pub(crate) struct MapaDeOrigens {
    origens: Vec<Origem>,
}

impl MapaDeOrigens {
    /// Todas as cotas lineares e alinhadas da lista.
    pub(crate) fn novo(lista: &[Entidade2D]) -> Self {
        Self::coletar(lista, |_| true)
    }

    /// Só as cotas lineares e alinhadas nas posições `posicoes` (ordenadas, sem repetição).
    pub(crate) fn de_cotas(lista: &[Entidade2D], posicoes: &[usize]) -> Self {
        Self::coletar(lista, |k| posicoes.binary_search(&k).is_ok())
    }

    fn coletar(lista: &[Entidade2D], serve: impl Fn(usize) -> bool) -> Self {
        let mut origens = Vec::new();
        for (k, e) in lista.iter().enumerate() {
            let Forma2D::Cota(c) = &e.forma else { continue };
            if !matches!(c.tipo, TipoCota::Linear | TipoCota::Alinhada) || !serve(k) {
                continue;
            }
            for (ponta, p) in [(0u8, c.ponto13), (1u8, c.ponto14)] {
                if p.x.is_finite() && p.y.is_finite() {
                    origens.push(Origem {
                        x: p.x,
                        y: p.y,
                        cota: k,
                        ponta,
                    });
                }
            }
        }
        arrumar(&mut origens, 0);
        MapaDeOrigens { origens }
    }

    pub(crate) fn vazio(&self) -> bool {
        self.origens.is_empty()
    }

    /// Chama `f` para cada origem em cima de `p` (a tolerância é a de `p`), em qualquer ordem.
    pub(crate) fn em_cima_de(&self, p: Ponto2D, mut f: impl FnMut(&Origem)) {
        if !(p.x.is_finite() && p.y.is_finite()) {
            return;
        }
        let tol = tolerancia_associacao(p);
        Self::faixa(&self.origens, 0, p, tol, &mut f);
    }

    fn faixa(v: &[Origem], eixo: usize, p: Ponto2D, tol: f64, f: &mut impl FnMut(&Origem)) {
        if v.is_empty() {
            return;
        }
        let meio = v.len() / 2;
        let o = &v[meio];
        let alvo = if eixo == 0 { p.x } else { p.y };
        // A diferença é monótona em `coordenada`: a conta é a mesma da comparação final.
        let dc = coordenada(o, eixo) - alvo;
        if dc >= -tol {
            Self::faixa(&v[..meio], 1 - eixo, p, tol, f);
        }
        if (o.x - p.x).hypot(o.y - p.y) <= tol {
            f(o);
        }
        if dc <= tol {
            Self::faixa(&v[meio + 1..], 1 - eixo, p, tol, f);
        }
    }

    /// Para cada cota do mapa (pela posição na lista), as posições das entidades que têm **as
    /// duas** origens em pontos delas (as donas da cota). Sem cota entre as donas.
    pub(crate) fn donas(&self, lista: &[Entidade2D]) -> HashMap<usize, Vec<usize>> {
        let mut donas: HashMap<usize, Vec<usize>> =
            self.origens.iter().map(|o| (o.cota, Vec::new())).collect();
        let mut pontos: Vec<Ponto2D> = Vec::new();
        let mut achadas: Vec<(usize, u8)> = Vec::new();
        for (j, f) in lista.iter().enumerate() {
            if matches!(f.forma, Forma2D::Cota(_)) {
                continue;
            }
            pontos.clear();
            pontos.extend(pontos_da_entidade(&f.forma));
            achadas.clear();
            for &p in &pontos {
                self.em_cima_de(p, |o| achadas.push((o.cota, o.ponta)));
            }
            achadas.sort_unstable();
            achadas.dedup();
            for par in achadas.windows(2) {
                if par[0].0 == par[1].0
                    && par[0].1 == 0
                    && par[1].1 == 1
                    && let Some(v) = donas.get_mut(&par[0].0)
                {
                    v.push(j);
                }
            }
        }
        donas
    }
}
