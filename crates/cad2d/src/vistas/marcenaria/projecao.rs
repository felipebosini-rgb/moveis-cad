//! Projeção das peças nos três quadros da externa (M1b): a silhueta de cada chapa, as linhas que
//! ficam visíveis (com a regra de tapar) e o contorno geral do móvel. A posição no quadro é a do
//! detalhe (`avaliador::posicao_no_detalhe`), então a externa cai onde cai a vista `Detalhe`.

use super::super::avaliador::{limpar, posicao_no_detalhe};
use super::super::geo::{
    P, Pedaco, Poligono, TOL, caixa_dos_pontos, caixas_se_tocam, contorno_da_uniao, cruz, dist,
    finito, intervalos_no_poligono, juntar_na_mesma_reta, sub,
};
use super::super::movel::CaixaDoMovel;
use super::pecas::Peca;
use modelo::{Medida, Ponto2};
use std::borrow::Cow;

/// Comparações que uma vista pode gastar (cada teste de caixa conta 1, cada aresta que um polígono
/// testa conta 1). Acabou: a partir daí nada mais é escondido, e a vista avisa.
pub(super) const ORCAMENTO_DE_COMPARACOES: u64 = 4_000_000;

/// Tamanho da célula da grade do contorno, em mm. Só mexe na velocidade, não no resultado.
pub(super) const CELULA_DA_GRADE: f64 = 250.0;

/// Um dos três quadros da externa, na ordem do detalhe: frontal (vista 0), superior (1) e lateral
/// esquerda (2).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum PlanoDeVista {
    Frontal,
    Superior,
    Lateral,
}

impl PlanoDeVista {
    /// Os três quadros, na ordem da vista.
    pub(super) const TODOS: [PlanoDeVista; 3] = [
        PlanoDeVista::Frontal,
        PlanoDeVista::Superior,
        PlanoDeVista::Lateral,
    ];

    /// O número da vista no detalhe (o `vista` da ligação de cota).
    pub(super) fn indice(self) -> u8 {
        match self {
            PlanoDeVista::Frontal => 0,
            PlanoDeVista::Superior => 1,
            PlanoDeVista::Lateral => 2,
        }
    }

    /// O nome do quadro, no id das entidades.
    pub(super) fn nome(self) -> &'static str {
        match self {
            PlanoDeVista::Frontal => "frontal",
            PlanoDeVista::Superior => "superior",
            PlanoDeVista::Lateral => "lateral",
        }
    }

    /// A profundidade de um ponto do sistema do móvel: menor é mais perto de quem olha. Frontal
    /// olha de `y` = 0 para `+y`; superior de cima (`+z`); lateral esquerda de `-x` para `+x`.
    pub(super) fn profundidade(self, p: [f64; 3]) -> f64 {
        match self {
            PlanoDeVista::Frontal => p[1],
            PlanoDeVista::Superior => -p[2],
            PlanoDeVista::Lateral => p[0],
        }
    }

    /// O eixo (0, 1 ou 2) em que a profundidade cresce. Peça vista de face tem a espessura nele.
    pub(super) fn eixo_da_profundidade(self) -> usize {
        match self {
            PlanoDeVista::Frontal => 1,
            PlanoDeVista::Superior => 2,
            PlanoDeVista::Lateral => 0,
        }
    }
}

/// Um quadro com a caixa do móvel e a folga do detalhe: leva um ponto do sistema do móvel ao
/// desenho, na mesma conta da vista `Detalhe`.
pub(super) struct Quadro {
    pub(super) plano: PlanoDeVista,
    pub(super) caixa: CaixaDoMovel,
    pub(super) folga: f64,
}

impl Quadro {
    /// O quadro do trecho: a caixa zerada e folga 0, então `ponto` dá as coordenadas retas do
    /// sistema do trecho (frontal `(x, z)`, lateral `(-y, z)`), sem somar a caixa do móvel.
    pub(super) fn no_trecho(plano: PlanoDeVista) -> Quadro {
        Quadro {
            plano,
            caixa: CaixaDoMovel {
                min: [0.0; 3],
                max: [0.0; 3],
            },
            folga: 0.0,
        }
    }

    /// O ponto no quadro, em mm (já limpo). `None` se não é finito.
    pub(super) fn ponto(&self, p: [f64; 3]) -> Option<P> {
        let (h, v) = posicao_no_detalhe(&self.caixa, self.plano.indice(), self.folga, p)?;
        let ponto = (limpar(h), limpar(v));
        finito(ponto).then_some(ponto)
    }
}

/// O que a regra de tapar precisa de uma peça num quadro.
struct Visto {
    /// Uma silhueta por parte (as partes sem silhueta ficam fora dos vetores).
    silhuetas: Vec<Poligono>,
    /// Por silhueta, na mesma ordem: a menor profundidade da parte.
    frentes: Vec<f64>,
    /// Por silhueta, na mesma ordem: a profundidade a partir da qual a peça de trás fica tapada.
    /// `INFINITY` quando a parte não tapa.
    tapa_depois_de: Vec<f64>,
    /// Partes vistas de topo que tapam pelo próprio chanfro: (índice em `peca.partes`, profundidade
    /// mínima, máxima). Entram no recorte do pedaço da frente (5b).
    chanfradas: Vec<(usize, f64, f64)>,
    /// Caixa 2D de todas as silhuetas.
    caixa: [f64; 4],
    /// Faixa de profundidade da caixa da peça (mínima, máxima).
    prof: (f64, f64),
    /// Se a peça pode tapar o que está atrás: alinhada e sem recorte que `partes_poligonais` ignora.
    tapa: bool,
}

/// Se a parte é um retângulo no sistema da chapa: 4 vértices e todo lado paralelo a um eixo. A base
/// de um canto diagonal também tem 4 vértices, mas não é retângulo.
fn e_retangular(parte: &[Ponto2]) -> bool {
    parte.len() == 4
        && (0..4).all(|k| {
            let (a, b) = (&parte[k], &parte[(k + 1) % 4]);
            a.x == b.x || a.y == b.y
        })
}

/// A silhueta de uma parte no quadro: o fecho convexo dos pontos dela nas duas faces (z = 0 e
/// z = espessura), com a faixa de profundidade da parte (mínima e máxima). `None` se algum ponto
/// não é finito ou se sobram menos de 3 vértices.
fn silhueta_da_parte(peca: &Peca, parte: &[Ponto2], q: &Quadro) -> Option<(Poligono, (f64, f64))> {
    let espessura = peca.chapa.espessura.mm();
    let mut pontos = Vec::with_capacity(parte.len() * 2);
    let mut prof = (f64::INFINITY, f64::NEG_INFINITY);
    for ponto in parte {
        for z in [0.0, espessura] {
            let no_movel = peca.posicao.aplicar([ponto.x.mm(), ponto.y.mm(), z]);
            pontos.push(q.ponto(no_movel)?);
            let d = limpar(q.plano.profundidade(no_movel));
            prof = (prof.0.min(d), prof.1.max(d));
        }
    }
    Poligono::novo(fecho_convexo(pontos)).map(|s| (s, prof))
}

/// As silhuetas da peça no quadro, uma por parte. Parte que some de perfil sai da lista.
pub(super) fn silhueta(peca: &Peca, q: &Quadro) -> Vec<Poligono> {
    peca.partes
        .iter()
        .filter_map(|parte| silhueta_da_parte(peca, parte, q).map(|(s, _)| s))
        .collect()
}

/// O pedaço da parte com profundidade até `limite` (recorte de polígono convexo por um meio-plano),
/// já como silhueta. `None` se não sobra área. Só para parte vista de topo: a profundidade não
/// depende da face, então basta z = 0.
fn frente_da_parte(peca: &Peca, parte: &[Ponto2], q: &Quadro, limite: f64) -> Option<Poligono> {
    let prof = |p: &Ponto2| {
        limpar(
            q.plano
                .profundidade(peca.posicao.aplicar([p.x.mm(), p.y.mm(), 0.0])),
        ) - limite
    };
    let mut sobra: Vec<Ponto2> = Vec::new();
    for (k, a) in parte.iter().enumerate() {
        let b = &parte[(k + 1) % parte.len()];
        let (da, db) = (prof(a), prof(b));
        if da <= 0.0 {
            sobra.push(*a);
        }
        if (da < 0.0 && db > 0.0) || (da > 0.0 && db < 0.0) {
            let t = da / (da - db);
            let em = |u: f64, v: f64| Medida::de_mm(u + (v - u) * t);
            // Medida fora da faixa: não tapa.
            sobra.push(Ponto2::novo(
                em(a.x.mm(), b.x.mm())?,
                em(a.y.mm(), b.y.mm())?,
            ));
        }
    }
    silhueta_da_parte(peca, &sobra, q).map(|(s, _)| s)
}

/// O fecho convexo (cadeia monotônica de Andrew), sem os pontos repetidos.
pub(super) fn fecho_convexo(mut pontos: Vec<P>) -> Vec<P> {
    pontos.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.total_cmp(&b.1)));
    pontos.dedup_by(|a, b| dist(*a, *b) <= TOL);
    if pontos.len() < 3 {
        return pontos;
    }
    let curva = |o: P, a: P, b: P| cruz(sub(a, o), sub(b, o));
    let cadeia = |ordem: &mut dyn Iterator<Item = &P>| {
        let mut c: Vec<P> = Vec::new();
        for &p in ordem {
            while c.len() >= 2 && curva(c[c.len() - 2], c[c.len() - 1], p) <= 0.0 {
                c.pop();
            }
            c.push(p);
        }
        c.pop();
        c
    };
    let mut fecho = cadeia(&mut pontos.iter());
    fecho.extend(cadeia(&mut pontos.iter().rev()));
    fecho
}

fn preparar(peca: &Peca, q: &Quadro) -> Option<Visto> {
    let tapa = peca.alinhada() && !peca.recorte_ignorado;
    // Peça de face: a espessura dela é o eixo da profundidade do quadro, então a silhueta inteira
    // está na frente (ou atrás) da peça.
    let de_face = peca.eixo_da_espessura() == Some(q.plano.eixo_da_profundidade());
    let mut silhuetas = Vec::new();
    let mut frentes = Vec::new();
    let mut tapa_depois_de = Vec::new();
    let mut chanfradas = Vec::new();
    for (idx, parte) in peca.partes.iter().enumerate() {
        let Some((silhueta, prof_da_parte)) = silhueta_da_parte(peca, parte, q) else {
            continue;
        };
        let corte = if !tapa {
            f64::INFINITY
        } else if de_face || e_retangular(parte) {
            // A silhueta inteira está na frente da parte: basta a outra peça começar atrás dela,
            // mesmo encaixada no corpo (o fundo no rasgo).
            prof_da_parte.0 + TOL
        } else {
            // Chanfro visto de topo: um pedaço da silhueta está mais para trás. Se a peça está
            // atrás da parte inteira, tapa com ela toda; senão, só com o pedaço da frente.
            chanfradas.push((idx, prof_da_parte.0, prof_da_parte.1));
            prof_da_parte.1 - TOL
        };
        silhuetas.push(silhueta);
        frentes.push(prof_da_parte.0);
        tapa_depois_de.push(corte);
    }
    if silhuetas.is_empty() {
        return None;
    }
    let pontos: Vec<P> = silhuetas
        .iter()
        .flat_map(|s| s.pts.iter().copied())
        .collect();
    let caixa = caixa_dos_pontos(&pontos);
    let mut prof = (f64::INFINITY, f64::NEG_INFINITY);
    for x in [peca.min[0], peca.max[0]] {
        for y in [peca.min[1], peca.max[1]] {
            for z in [peca.min[2], peca.max[2]] {
                let d = q.plano.profundidade([x, y, z]);
                prof = (prof.0.min(d), prof.1.max(d));
            }
        }
    }
    Some(Visto {
        silhuetas,
        frentes,
        tapa_depois_de,
        chanfradas,
        caixa,
        prof,
        tapa,
    })
}

/// O que a vista precisa saber das linhas visíveis de cada peça, num quadro.
pub(super) struct LinhasDaVista {
    /// Por peça (na ordem de `pecas`): os segmentos visíveis do contorno dela, em mm no quadro.
    pub(super) segmentos: Vec<Vec<(P, P)>>,
    /// Peças (índices) que não podem tapar e têm peça atrás com caixa sobreposta: geram o aviso.
    pub(super) sem_tapar: Vec<usize>,
    /// O orçamento acabou: a partir daí nada mais foi escondido.
    pub(super) orcamento_estourado: bool,
}

/// As linhas visíveis de cada peça no quadro: o contorno da união das partes dela (a emenda entre
/// partes não aparece), menos o que as peças à frente tapam.
///
/// A regra de tapar é por parte da peça que está à frente (`Peca::partes`). Peça alinhada, sem
/// recorte ignorado, tapa a silhueta de uma parte que está mais na frente que o pedaço da peça de
/// trás (profundidade mínima da parte + `TOL` menor que a mínima da de trás): a parte retangular
/// ou vista de face tapa assim, mesmo encaixada no corpo (o fundo no rasgo não é riscado pela
/// lateral). Parte com chanfro vista de topo tapa só se a de trás está atrás dela toda; senão tapa
/// só com o pedaço da frente (5b). Peça inclinada ou com recorte ignorado não tapa. A fronteira
/// conta como tapada, e pedaço menor que `TOL` some. Na dúvida a aresta fica visível.
///
/// A peça de trás também conta por parte: cada pedaço do contorno dela tem a menor profundidade
/// entre as partes que o contêm (`profundidade_do_pedaco`). Sem isso a aba de uma prateleira em
/// L, que vem à frente da folha da porta, deixava a prateleira inteira riscada por cima da folha.
pub(super) fn linhas_visiveis(pecas: &[Peca], q: &Quadro, trabalho: &mut u64) -> LinhasDaVista {
    linhas_visiveis_com(pecas, q, &[], trabalho)
}

/// [`linhas_visiveis`] com `extras`: polígonos que tapam TODAS as peças, sem olhar profundidade
/// (as seções cortadas do M3). Entram no fim da lista de tapadores de cada peça e gastam o mesmo
/// orçamento. Sem extras, é exatamente a regra de `linhas_visiveis`.
pub(super) fn linhas_visiveis_com(
    pecas: &[Peca],
    q: &Quadro,
    extras_fixos: &[Poligono],
    trabalho: &mut u64,
) -> LinhasDaVista {
    let vistos: Vec<Option<Visto>> = pecas.iter().map(|p| preparar(p, q)).collect();
    let mut estourado = false;
    let mut segmentos = Vec::with_capacity(pecas.len());
    for (i, visto) in vistos.iter().enumerate() {
        let Some(vi) = visto else {
            segmentos.push(Vec::new());
            continue;
        };
        let (contorno, completo) = contorno_da_uniao(&vi.silhuetas, trabalho, CELULA_DA_GRADE);
        if !completo {
            estourado = true;
        }
        // Os tapadores mudam só com a profundidade do pedaço: montados uma vez por valor.
        let mut por_profundidade: Vec<(f64, Vec<Grupo>)> = Vec::new();
        let mut linhas = Vec::new();
        for Pedaco { a, b, .. } in contorno {
            let comp = dist(a, b);
            let prof = profundidade_do_pedaco(a, b, vi, trabalho, &mut estourado);
            let k = match por_profundidade.iter().position(|(p, _)| *p == prof) {
                Some(k) => k,
                None => {
                    let mut grupos =
                        tapadores_de(i, prof, pecas, &vistos, q, trabalho, &mut estourado);
                    grupos.extend(Grupo::de(extras_fixos.iter().map(Cow::Borrowed).collect()));
                    por_profundidade.push((prof, grupos));
                    por_profundidade.len() - 1
                }
            };
            let grupos = &por_profundidade[k].1;
            for (t0, t1) in visiveis_no_segmento(a, b, grupos, trabalho, &mut estourado) {
                if (t1 - t0) * comp < TOL {
                    continue;
                }
                linhas.push((lerp(a, b, t0), lerp(a, b, t1)));
            }
        }
        // Peça de contorno livre: as linhas de cada reta viram uma só (depois de tapar).
        if pecas[i].chapa.tem_contorno_livre() {
            segmentos.push(juntar_na_mesma_reta(linhas));
        } else {
            segmentos.push(linhas);
        }
    }
    let mut sem_tapar = Vec::new();
    for (i, vi) in vistos.iter().enumerate() {
        let Some(vi) = vi else { continue };
        if vi.tapa {
            continue;
        }
        let mut tem_atras = false;
        for (j, v) in vistos.iter().enumerate() {
            if j == i {
                continue;
            }
            let Some(v) = v else { continue };
            // A comparação de caixa é o custo desta parte: conta no mesmo orçamento.
            *trabalho = trabalho.saturating_sub(1);
            if v.prof.0 > vi.prof.0 + TOL && caixas_se_tocam(&vi.caixa, &v.caixa, TOL) {
                tem_atras = true;
                break;
            }
        }
        if tem_atras {
            sem_tapar.push(i);
        }
    }
    LinhasDaVista {
        segmentos,
        sem_tapar,
        orcamento_estourado: estourado,
    }
}

/// Uma parte da peça no quadro, para o balão (M4b): a silhueta e o que a tapa.
pub(super) struct ParteVisivel {
    pub(super) silhueta: Poligono,
    pub(super) tapam: Vec<Poligono>,
}

/// As peças de um quadro já preparadas para a regra de tapar (`preparar`, feito uma vez por quadro).
pub(super) struct Vistos(Vec<Option<Visto>>);

/// Prepara as peças (na ordem de `pecas`) de um quadro, para `partes_visiveis_da_peca`.
pub(super) fn vistos_do_quadro(pecas: &[Peca], q: &Quadro) -> Vistos {
    Vistos(pecas.iter().map(|p| preparar(p, q)).collect())
}

/// As partes visíveis da peça `i` no quadro, com o que está à frente de cada uma. É a mesma regra das
/// linhas (`preparar` e `tapadores_de`), sem escrever outra; só entra em `tapam` o polígono cuja caixa
/// toca a da silhueta. Gasta do `trabalho` só o que `tapadores_de` gasta (o chanfro). `None` se a conta
/// acabou nessa peça: a visibilidade dela sairia errada, então ela não é avaliada.
pub(super) fn partes_visiveis_da_peca(
    i: usize,
    pecas: &[Peca],
    vistos: &Vistos,
    q: &Quadro,
    trabalho: &mut u64,
) -> Option<Vec<ParteVisivel>> {
    let Some(vi) = &vistos.0[i] else {
        return Some(Vec::new());
    };
    let mut estourado = false;
    let mut partes = Vec::with_capacity(vi.silhuetas.len());
    for (silhueta, frente) in vi.silhuetas.iter().zip(&vi.frentes) {
        let tapam: Vec<Poligono> =
            tapadores_de(i, *frente, pecas, &vistos.0, q, trabalho, &mut estourado)
                .into_iter()
                .flat_map(|g| g.polis)
                .filter(|t| caixas_se_tocam(&t.caixa, &silhueta.caixa, TOL))
                .map(|t| t.into_owned())
                .collect();
        partes.push(ParteVisivel {
            silhueta: silhueta.clone(),
            tapam,
        });
    }
    // Saldo zero também conta como estouro: sem saldo para o próximo pedaço, não dá para saber se
    // faltou algum.
    (!estourado && *trabalho > 0).then_some(partes)
}

/// A profundidade do pedaço `a`-`b` do contorno da peça: a menor entre as partes cuja silhueta
/// contém o meio dele (nenhuma: a menor da peça). O meio basta porque `contorno_da_uniao` já corta
/// a aresta onde outra parte começa ou acaba. Uma parte só, todas na mesma frente ou orçamento no
/// fim: a menor da peça.
///
/// Gasto medido (vista externa, discos com furo de 100 mm lado a lado, `dez_discos_com_furo...`
/// e a medição de 20 discos): o orçamento do trabalho aguenta 10 discos sem aviso; com 20, a vista
/// passa do limite de cálculo e avisa `LimiteDeTrabalho`.
fn profundidade_do_pedaco(a: P, b: P, vi: &Visto, trabalho: &mut u64, estourado: &mut bool) -> f64 {
    if vi.frentes.len() < 2 || vi.frentes.iter().all(|f| *f <= vi.prof.0 + TOL) {
        return vi.prof.0;
    }
    let custo: u64 = vi.silhuetas.iter().map(|s| s.pts.len() as u64).sum();
    if *estourado || *trabalho <= custo {
        *trabalho = 0;
        *estourado = true;
        return vi.prof.0;
    }
    *trabalho -= custo;
    vi.silhuetas
        .iter()
        .zip(&vi.frentes)
        .filter(|(s, _)| {
            intervalos_no_poligono(a, b, s)
                .iter()
                .any(|&(u, v)| u <= 0.5 && 0.5 <= v)
        })
        .map(|(_, f)| *f)
        .min_by(f64::total_cmp)
        .unwrap_or(vi.prof.0)
}

/// Um grupo de tapadores: os polígonos de uma peça (ou dos extras) que podem tapar um pedaço, com a
/// caixa que envolve todos eles. `visiveis_no_segmento` testa a caixa primeiro e só entra no grupo se
/// ela toca a caixa do segmento.
struct Grupo<'a> {
    caixa: [f64; 4],
    polis: Vec<Cow<'a, Poligono>>,
}

impl<'a> Grupo<'a> {
    /// O grupo dos polígonos dados; `None` se não há nenhum (um grupo vazio não tapa nada).
    fn de(polis: Vec<Cow<'a, Poligono>>) -> Option<Self> {
        let caixa = polis.iter().map(|p| p.caixa).reduce(|a, b| {
            [
                a[0].min(b[0]),
                a[1].min(b[1]),
                a[2].max(b[2]),
                a[3].max(b[3]),
            ]
        })?;
        Some(Grupo { caixa, polis })
    }
}

/// Os tapadores de um pedaço do contorno da peça `i` na profundidade `prof`, um grupo por peça: os
/// polígonos das outras peças que estão à frente dele e, das partes com chanfro em que ele começa no
/// meio, só o que fica à frente (5b). Os extras entram depois, em `linhas_visiveis_com`.
fn tapadores_de<'a>(
    i: usize,
    prof: f64,
    pecas: &[Peca],
    vistos: &'a [Option<Visto>],
    q: &Quadro,
    trabalho: &mut u64,
    estourado: &mut bool,
) -> Vec<Grupo<'a>> {
    let outras = || {
        vistos
            .iter()
            .enumerate()
            .filter(|(j, _)| *j != i)
            .filter_map(|(j, v)| v.as_ref().map(|v| (j, v)))
    };
    let mut grupos = Vec::new();
    for (j, v) in outras() {
        let mut polis: Vec<Cow<Poligono>> = v
            .silhuetas
            .iter()
            .zip(&v.tapa_depois_de)
            .filter(|(_, depois)| prof > **depois)
            .map(|(s, _)| Cow::Borrowed(s))
            .collect();
        for &(idx, min, max) in &v.chanfradas {
            if !(min + TOL < prof && prof <= max - TOL) {
                continue;
            }
            let parte = &pecas[j].partes[idx];
            if *trabalho == 0 {
                *estourado = true;
                continue;
            }
            *trabalho = trabalho.saturating_sub(parte.len() as u64);
            polis.extend(frente_da_parte(&pecas[j], parte, q, prof - TOL).map(Cow::Owned));
        }
        grupos.extend(Grupo::de(polis));
    }
    grupos
}

/// Os trechos do segmento `a`-`b` que as peças à frente não tapam, como parâmetros `(t0, t1)`. Grupo
/// que não toca a caixa do segmento custa 1 e nenhum polígono dele é testado (nenhum tocaria). Grupo
/// que toca paga os polígonos como antes.
fn visiveis_no_segmento(
    a: P,
    b: P,
    grupos: &[Grupo],
    trabalho: &mut u64,
    estourado: &mut bool,
) -> Vec<(f64, f64)> {
    let inteiro = vec![(0.0, 1.0)];
    if *estourado || *trabalho == 0 {
        *estourado = true;
        return inteiro;
    }
    let caixa_do_segmento = caixa_dos_pontos(&[a, b]);
    let mut cobertos: Vec<(f64, f64)> = Vec::new();
    for grupo in grupos {
        if !caixas_se_tocam(&caixa_do_segmento, &grupo.caixa, TOL) {
            *trabalho = trabalho.saturating_sub(1);
            continue;
        }
        for pol in &grupo.polis {
            *trabalho = trabalho.saturating_sub(1);
            if !caixas_se_tocam(&caixa_do_segmento, &pol.caixa, TOL) {
                continue;
            }
            *trabalho = trabalho.saturating_sub(pol.pts.len() as u64);
            if *trabalho == 0 {
                *estourado = true;
                return inteiro;
            }
            cobertos.extend(intervalos_no_poligono(a, b, pol));
        }
    }
    complemento(cobertos)
}

/// O que sobra de `[0, 1]` depois de tirar os intervalos cobertos.
fn complemento(mut cobertos: Vec<(f64, f64)>) -> Vec<(f64, f64)> {
    cobertos.sort_by(|x, y| x.0.total_cmp(&y.0));
    let mut sobra = Vec::new();
    let mut cursor = 0.0;
    for (inicio, fim) in cobertos {
        if inicio > cursor {
            sobra.push((cursor, inicio));
        }
        if fim > cursor {
            cursor = fim;
        }
    }
    if cursor < 1.0 {
        sobra.push((cursor, 1.0));
    }
    sobra
}

fn lerp(a: P, b: P, t: f64) -> P {
    (a.0 + (b.0 - a.0) * t, a.1 + (b.1 - a.1) * t)
}

/// O contorno da união de todas as silhuetas do quadro (o contorno geral do móvel). Devolve os
/// segmentos e se o orçamento aguentou. Sem o orçamento, o contorno sai como os quatro lados da
/// caixa de todas as silhuetas (com `false`), em vez de arestas soltas.
pub(super) fn contorno_geral(
    pecas: &[Peca],
    q: &Quadro,
    trabalho: &mut u64,
) -> (Vec<(P, P)>, bool) {
    let todas: Vec<Poligono> = pecas.iter().flat_map(|p| silhueta(p, q)).collect();
    let (pedacos, completo) = contorno_da_uniao(&todas, trabalho, CELULA_DA_GRADE);
    if completo {
        let segmentos: Vec<(P, P)> = pedacos.iter().map(|pd| (pd.a, pd.b)).collect();
        // Peça de contorno livre: o contorno da união vem em pedaços de uma mesma reta (no disco
        // com furo deitado, 584 segmentos viram 296 com a junção). Junta-se aqui, como em
        // `linhas_visiveis`.
        if pecas.iter().any(|p| p.chapa.tem_contorno_livre()) {
            return (juntar_na_mesma_reta(segmentos), true);
        }
        return (segmentos, true);
    }
    let pontos: Vec<P> = todas.iter().flat_map(|s| s.pts.iter().copied()).collect();
    if pontos.is_empty() {
        return (Vec::new(), false);
    }
    let [x0, y0, x1, y1] = caixa_dos_pontos(&pontos);
    let (a, b, c, d) = ((x0, y0), (x1, y0), (x1, y1), (x0, y1));
    (vec![(a, b), (b, c), (c, d), (d, a)], false)
}

/// A cena da régua (M4b): uma base de 900 x 600 x 18 deitada em z = 100, com `recorte` (ou sem), e uma
/// régua de `medidas` de face em `pos`. É a cena dos testes desta vista e dos testes dos balões, que a
/// dividem sem copiar. Só existe em teste.
#[cfg(test)]
pub(super) fn cena_da_regua(
    recorte: Option<Usinagem>,
    medidas: (f64, f64, f64),
    pos: [f64; 3],
) -> (Projeto, Id<Movel>) {
    let (mut p, m, mat) = movel_vazio();
    let mut base = chapa(
        m,
        mat,
        Papel::Base,
        (900.0, 600.0, 18.0),
        DEITADA,
        [0.0, 0.0, 100.0],
    );
    if let Some(r) = recorte {
        base.usinagens.push(r);
    }
    inserir(&mut p, base);
    inserir(
        &mut p,
        chapa(m, mat, Papel::PrateleiraFixa, medidas, DE_FRENTE, pos),
    );
    (p, m)
}

#[cfg(test)]
use super::apoio_de_teste::{DE_FRENTE, DEITADA, chapa, inserir, movel_vazio};
#[cfg(test)]
use modelo::{Id, Movel, Papel, Projeto, Usinagem};

#[cfg(test)]
mod testes {
    use super::super::apoio_de_teste::*;
    use super::super::pecas::{Peca, pecas_do_movel};
    use super::*;
    use modelo::{Id, Movel, OrigemUsinagem, Papel, Ponto2, Projeto, Usinagem};

    /// O quadro da frontal com a caixa zerada e folga 0: o desenho é o do sistema do móvel.
    fn frontal() -> Quadro {
        Quadro {
            plano: PlanoDeVista::Frontal,
            caixa: CaixaDoMovel {
                min: [0.0; 3],
                max: [0.0; 3],
            },
            folga: 0.0,
        }
    }

    /// Os segmentos, com cada ponta em µm e a menor primeiro, ordenados: compara conjuntos exatos.
    fn lados(segs: &[(P, P)]) -> Vec<[i64; 4]> {
        let um = |v: f64| (v * 1000.0).round() as i64;
        let mut saida: Vec<[i64; 4]> = segs
            .iter()
            .map(|&(a, b)| {
                let ka = [um(a.0), um(a.1)];
                let kb = [um(b.0), um(b.1)];
                if ka <= kb {
                    [ka[0], ka[1], kb[0], kb[1]]
                } else {
                    [kb[0], kb[1], ka[0], ka[1]]
                }
            })
            .collect();
        saida.sort();
        saida
    }

    fn indice_do_papel(pecas: &[Peca<'_>], papel: Papel) -> usize {
        pecas
            .iter()
            .position(|p| p.chapa.papel == papel)
            .expect("peça do papel")
    }

    /// Base de 900 x 600 x 18 deitada e porta de 900 x 800 de face, as duas na origem.
    fn base_e_porta() -> (Projeto, Id<Movel>) {
        let (mut p, m, mat) = movel_vazio();
        inserir(
            &mut p,
            chapa(m, mat, Papel::Base, (900.0, 600.0, 18.0), DEITADA, [0.0; 3]),
        );
        inserir(
            &mut p,
            chapa(
                m,
                mat,
                Papel::Porta,
                (900.0, 800.0, 18.0),
                DE_FRENTE,
                [0.0; 3],
            ),
        );
        (p, m)
    }

    /// Um recorte de contorno `pontos` (em mm), do tipo que o chanfro e o L usam.
    fn recorte(pontos: &[(f64, f64)]) -> Usinagem {
        Usinagem::Recorte {
            contorno: pontos
                .iter()
                .map(|&(x, y)| Ponto2::novo(mm(x), mm(y)))
                .collect(),
            origem: OrigemUsinagem::Manual,
            fita: None,
        }
    }

    #[test]
    fn orcamento_zerado_mostra_tudo_e_avisa() {
        let (p, m) = base_e_porta();
        let pecas = pecas_do_movel(&p, m, None);
        let base = indice_do_papel(&pecas.pecas, Papel::Base);
        let porta = indice_do_papel(&pecas.pecas, Papel::Porta);
        let q = frontal();
        let mut cheio = ORCAMENTO_DE_COMPARACOES;
        let com = linhas_visiveis(&pecas.pecas, &q, &mut cheio);
        assert_eq!(com.segmentos[base].len(), 0, "a porta tapa a base");
        assert_eq!(com.segmentos[porta].len(), 4);
        assert!(!com.orcamento_estourado);
        let mut zero = 0;
        let sem = linhas_visiveis(&pecas.pecas, &q, &mut zero);
        assert_eq!(sem.segmentos[base].len(), 4);
        assert_eq!(sem.segmentos[porta].len(), 4);
        assert!(sem.orcamento_estourado);
    }

    #[test]
    fn contorno_sem_orcamento_e_a_caixa_inteira_e_avisa() {
        let (p, m) = base_e_porta();
        let pecas = pecas_do_movel(&p, m, None);
        let mut zero = 0;
        let (contorno, completo) = contorno_geral(&pecas.pecas, &frontal(), &mut zero);
        assert!(!completo);
        assert_eq!(
            lados(&contorno),
            lados(&[
                ((0.0, 0.0), (900.0, 0.0)),
                ((900.0, 0.0), (900.0, 800.0)),
                ((900.0, 800.0), (0.0, 800.0)),
                ((0.0, 800.0), (0.0, 0.0)),
            ])
        );
    }

    /// Os segmentos visíveis de uma régua de `medidas` de face em `pos`, atrás ou dentro de uma
    /// base de 900 x 600 x 18 em z = 100 com `recorte` (ou sem recorte). Orçamento cheio.
    fn segmentos_da_regua(
        recorte: Option<Usinagem>,
        medidas: (f64, f64, f64),
        pos: [f64; 3],
    ) -> Vec<(P, P)> {
        let (p, m) = cena_da_regua(recorte, medidas, pos);
        let pecas = pecas_do_movel(&p, m, None);
        let regua = indice_do_papel(&pecas.pecas, Papel::PrateleiraFixa);
        let mut cheio = ORCAMENTO_DE_COMPARACOES;
        linhas_visiveis(&pecas.pecas, &frontal(), &mut cheio).segmentos[regua].clone()
    }

    /// O chanfro da base: a parte sem o triângulo (600, 0), (900, 0), (900, 300).
    fn chanfro() -> Option<Usinagem> {
        Some(recorte(&[(600.0, 0.0), (900.0, 0.0), (900.0, 300.0)]))
    }

    #[test]
    fn regua_no_vazio_do_chanfro_aparece_inteira() {
        // No vazio do chanfro a base não tapa a régua: as 4 linhas saem.
        let segs = segmentos_da_regua(chanfro(), (50.0, 10.0, 18.0), [800.0, 118.0, 104.0]);
        assert_eq!(segs.len(), 4, "{segs:?}");
    }

    #[test]
    fn regua_atras_da_base_inteira_some() {
        let segs = segmentos_da_regua(chanfro(), (50.0, 10.0, 18.0), [700.0, 618.0, 104.0]);
        assert_eq!(segs.len(), 0, "{segs:?}");
    }

    #[test]
    fn regua_dentro_da_base_e_fora_do_chanfro_some_so_com_o_recorte_do_pedaco_da_frente() {
        // Dentro da base, fora do chanfro: só o pedaço da frente da base (5b) a tapa.
        let segs = segmentos_da_regua(chanfro(), (50.0, 10.0, 18.0), [100.0, 318.0, 104.0]);
        assert_eq!(segs.len(), 0, "{segs:?}");
    }

    #[test]
    fn regua_encaixada_logo_atras_do_chanfro_some() {
        let segs = segmentos_da_regua(chanfro(), (50.0, 10.0, 18.0), [850.0, 318.0, 104.0]);
        assert_eq!(segs.len(), 0, "{segs:?}");
    }

    #[test]
    fn regua_que_cruza_a_linha_do_chanfro_sai_so_do_lado_de_fora() {
        // A régua tem a frente em y = 100, onde a linha do chanfro está em x = 700: as linhas saem
        // de 700 a 850 e nada antes do chanfro.
        let segs = segmentos_da_regua(chanfro(), (200.0, 10.0, 18.0), [650.0, 118.0, 104.0]);
        assert!(!segs.is_empty());
        for (a, b) in &segs {
            assert!(
                a.0.min(b.0) >= 700.0 - 0.01,
                "linha antes do chanfro: {a:?} {b:?}"
            );
        }
        let menor = segs
            .iter()
            .map(|(a, b)| a.0.min(b.0))
            .fold(f64::INFINITY, f64::min);
        let maior = segs
            .iter()
            .map(|(a, b)| a.0.max(b.0))
            .fold(f64::NEG_INFINITY, f64::max);
        assert!((menor - 700.0).abs() <= 0.01, "começa em {menor}");
        assert!((maior - 850.0).abs() <= 0.01, "termina em {maior}");
    }

    #[test]
    fn prateleira_em_l_vista_de_topo_segue_a_mesma_regra() {
        // Recorte retangular (600, 0) a (900, 300): o vazio é a esquerda do degrau.
        let l = || {
            Some(recorte(&[
                (600.0, 0.0),
                (900.0, 0.0),
                (900.0, 300.0),
                (600.0, 300.0),
            ]))
        };
        let fora = segmentos_da_regua(l(), (50.0, 10.0, 18.0), [800.0, 118.0, 104.0]);
        assert_eq!(fora.len(), 4, "{fora:?}");
        let dentro = segmentos_da_regua(l(), (50.0, 10.0, 18.0), [100.0, 118.0, 104.0]);
        assert_eq!(dentro.len(), 0, "{dentro:?}");
        let atras = segmentos_da_regua(l(), (50.0, 10.0, 18.0), [700.0, 418.0, 104.0]);
        assert_eq!(atras.len(), 0, "{atras:?}");
    }

    /// O recorte reto do teste do L: o canto (600, 0) a (900, 300).
    fn recorte_em_l() -> Usinagem {
        recorte(&[(600.0, 0.0), (900.0, 0.0), (900.0, 300.0), (600.0, 300.0)])
    }

    /// As linhas da base em L (900 x 600 x 18 em z = 100, sem o canto (600, 0) a (900, 300)) com um
    /// painel de face de `x0` a `x1`, y de 100 a 118 e z de 50 a 150.
    fn base_em_l_com_painel(x0: f64, x1: f64) -> Vec<(P, P)> {
        let (mut p, m, mat) = movel_vazio();
        let mut base = chapa(
            m,
            mat,
            Papel::Base,
            (900.0, 600.0, 18.0),
            DEITADA,
            [0.0, 0.0, 100.0],
        );
        base.usinagens.push(recorte_em_l());
        inserir(&mut p, base);
        let painel = (x1 - x0, 100.0, 18.0);
        inserir(
            &mut p,
            chapa(m, mat, Papel::Porta, painel, DE_FRENTE, [x0, 118.0, 50.0]),
        );
        let pecas = pecas_do_movel(&p, m, None);
        let base = indice_do_papel(&pecas.pecas, Papel::Base);
        let mut cheio = ORCAMENTO_DE_COMPARACOES;
        linhas_visiveis(&pecas.pecas, &frontal(), &mut cheio).segmentos[base].clone()
    }

    /// Os lados esperados da base em L vista de frente: as duas pontas e, em z = 100 e 118, os
    /// trechos `xs`. A linha é partida em x = 600, onde uma parte acaba e a outra começa.
    fn base_nos_trechos(xs: &[(f64, f64)]) -> Vec<[i64; 4]> {
        let mut esperadas = vec![
            ((0.0, 100.0), (0.0, 118.0)),
            ((900.0, 100.0), (900.0, 118.0)),
        ];
        for z in [100.0, 118.0] {
            esperadas.extend(xs.iter().map(|&(x0, x1)| ((x0, z), (x1, z))));
        }
        lados(&esperadas)
    }

    #[test]
    fn painel_no_vazio_do_l_tapa_a_parte_recuada_da_base() {
        // De x 600 a 900 a base só começa em y = 300, atrás do painel (y 100 a 118): some de 650
        // a 850, e só ali.
        assert_eq!(
            lados(&base_em_l_com_painel(650.0, 850.0)),
            base_nos_trechos(&[(0.0, 600.0), (600.0, 650.0), (850.0, 900.0)])
        );
    }

    #[test]
    fn painel_dentro_da_aba_do_l_nao_tapa_a_base() {
        // De x 0 a 600 a base começa em y = 0, à frente do painel: nada some.
        assert_eq!(
            lados(&base_em_l_com_painel(100.0, 300.0)),
            base_nos_trechos(&[(0.0, 600.0), (600.0, 900.0)])
        );
    }

    #[test]
    fn painel_que_cruza_o_degrau_do_l_tapa_so_o_lado_recuado() {
        // Painel de x 500 a 700: some de 600 a 700, não de 500 a 600.
        assert_eq!(
            lados(&base_em_l_com_painel(500.0, 700.0)),
            base_nos_trechos(&[(0.0, 600.0), (700.0, 900.0)])
        );
    }

    #[test]
    fn profundidade_do_pedaco_e_a_da_parte_e_gasta_do_orcamento() {
        // A base em L na origem: até x = 600 a frente é y = 0; depois, y = 300. As duas partes de 4
        // lados custam 8: com 8 o orçamento acaba e vale a menor da peça.
        let (mut p, m, mat) = movel_vazio();
        let mut base = chapa(m, mat, Papel::Base, (900.0, 600.0, 18.0), DEITADA, [0.0; 3]);
        base.usinagens.push(recorte_em_l());
        inserir(&mut p, base);
        let pecas = pecas_do_movel(&p, m, None);
        let vi = preparar(&pecas.pecas[0], &frontal()).expect("a base aparece");
        for (x0, x1, orcamento, esperada, sobra) in [
            (0.0, 600.0, 9, 0.0, 1),
            (600.0, 900.0, 9, 300.0, 1),
            (600.0, 900.0, 8, 0.0, 0),
        ] {
            let (mut trabalho, mut estourado) = (orcamento, false);
            let prof =
                profundidade_do_pedaco((x0, 18.0), (x1, 18.0), &vi, &mut trabalho, &mut estourado);
            assert_eq!(prof, esperada, "de {x0} a {x1} com {orcamento}");
            assert_eq!((trabalho, estourado), (sobra, sobra == 0));
        }
    }

    #[test]
    fn complemento_tira_os_cobertos_e_mantem_a_ordem() {
        assert_eq!(complemento(vec![]), vec![(0.0, 1.0)]);
        assert_eq!(complemento(vec![(0.0, 1.0)]), vec![]);
        assert_eq!(
            complemento(vec![(0.6, 0.8), (0.2, 0.4), (0.3, 0.5)]),
            vec![(0.0, 0.2), (0.5, 0.6), (0.8, 1.0)]
        );
    }

    #[test]
    fn fecho_convexo_de_quadrado_com_pontos_do_meio() {
        let pontos = vec![
            (0.0, 0.0),
            (1.0, 0.0),
            (1.0, 1.0),
            (0.0, 1.0),
            (0.5, 0.0),
            (0.5, 1.0),
        ];
        let fecho = fecho_convexo(pontos);
        assert_eq!(fecho.len(), 4, "{fecho:?}");
        // Pontos colineares do meio da aresta ficam de fora.
        assert!(fecho.iter().all(|p| p.0 == 0.0 || p.0 == 1.0));
    }

    #[test]
    fn profundidade_segue_a_frente_de_cada_quadro() {
        // Frontal: o que tem menor y (a frente) é o mais perto.
        assert!(
            PlanoDeVista::Frontal.profundidade([0.0, 0.0, 0.0])
                < PlanoDeVista::Frontal.profundidade([0.0, 18.0, 0.0])
        );
        // Superior: o que tem maior z é o mais perto.
        assert!(
            PlanoDeVista::Superior.profundidade([0.0, 0.0, 900.0])
                < PlanoDeVista::Superior.profundidade([0.0, 0.0, 0.0])
        );
        // Lateral esquerda: o que tem menor x é o mais perto.
        assert!(
            PlanoDeVista::Lateral.profundidade([0.0, 0.0, 0.0])
                < PlanoDeVista::Lateral.profundidade([600.0, 0.0, 0.0])
        );
    }

    #[test]
    fn quadro_do_trecho_e_reto_sem_caixa_nem_folga() {
        // Frontal leva (x, z); lateral leva (-y, z), como a conta do detalhe com a caixa zerada.
        assert_eq!(
            Quadro::no_trecho(PlanoDeVista::Frontal).ponto([10.0, 20.0, 30.0]),
            Some((10.0, 30.0))
        );
        assert_eq!(
            Quadro::no_trecho(PlanoDeVista::Lateral).ponto([10.0, 20.0, 30.0]),
            Some((-20.0, 30.0))
        );
    }

    #[test]
    fn extras_tapam_todas_as_pecas_e_sem_extras_e_igual_a_linhas_visiveis() {
        let (mut p, m, mat) = movel_vazio();
        inserir(
            &mut p,
            chapa(m, mat, Papel::Base, (900.0, 600.0, 18.0), DEITADA, [0.0; 3]),
        );
        let pecas = pecas_do_movel(&p, m, None).pecas;
        let q = Quadro::no_trecho(PlanoDeVista::Frontal);
        let mut t1: u64 = 1_000_000;
        let mut t2: u64 = 1_000_000;
        let sem = linhas_visiveis(&pecas, &q, &mut t1);
        let vazio = linhas_visiveis_com(&pecas, &q, &[], &mut t2);
        assert_eq!(sem.segmentos, vazio.segmentos);
        // Um quadrado de x 100 a 200 e z -10 a 30 cobre a base nesse vão, em cima e embaixo: 200 mm
        // de contorno saem.
        let quadrado = Poligono::novo(vec![
            (100.0, -10.0),
            (200.0, -10.0),
            (200.0, 30.0),
            (100.0, 30.0),
        ])
        .expect("quadrado");
        let mut t3: u64 = 1_000_000;
        let com = linhas_visiveis_com(&pecas, &q, std::slice::from_ref(&quadrado), &mut t3);
        let comprimento = |l: &LinhasDaVista| -> f64 {
            l.segmentos
                .iter()
                .flatten()
                .map(|(a, b)| dist(*a, *b))
                .sum()
        };
        assert!(
            (comprimento(&sem) - comprimento(&com) - 200.0).abs() < 1e-6,
            "{} e {}",
            comprimento(&sem),
            comprimento(&com)
        );
        assert!(!com.orcamento_estourado);
    }
}
