//! Conteúdo de marcenaria: o corte do móvel (D8, M3). O móvel cortado de lado no plano `posicao`
//! (ou no meio do primeiro vão): as chapas cortadas com a seção hachurada, o fundo e o que fica
//! atrás do plano, os tubos que o plano cruza e as cotas de profundidade e de altura. O sistema é o
//! reto do trecho: h = -y (a frente fica à direita), v = z. O plano é X constante e olha para +X.
//! A profundidade cotada é a da seção desenhada, não a da caixa da chapa (decisão 12).

use modelo::{
    ConteudoDaMarcenaria, Face, Id, IdQualquer, LigacaoObjeto, Medida, Movel, Papel, Ponto2,
    Projeto, Usinagem, Uuid,
};

use super::super::avaliador::{Avaliador, Ponto3, ProjecaoDaVista, limpar};
use super::super::construtor::{Construtor, Padrao, camadas};
use super::super::cotagem::{Classe, Extremo, PASSO, RECUO, Referencia, Sentido};
use super::super::geo::{
    P, Poligono, TOL, caixa_dos_pontos, contorno_da_uniao, juntar_na_mesma_reta,
};
use super::super::planta::vista_vazia;
use super::super::{CodigoDeAviso, Vista};
use super::baloes::{self, FOLGA_NO_CORTE, Folgas, Visao};
use super::cadeia::{cotar_cadeia, cotar_total};
use super::pecas::{Peca, pecas_do_movel};
use super::projecao::{
    CELULA_DA_GRADE, ORCAMENTO_DE_COMPARACOES, PlanoDeVista, Quadro, fecho_convexo,
    linhas_visiveis_com,
};
use super::trecho::{
    Caixa, Ressalvas, caixa, caixa_de, colunas, e_frente, limites_na_coluna, ponta, pontas,
    projetar_no_trecho, titulo_do_trecho, tubos, um,
};

/// A folga do plano quando a posição é vazia: 5 mm (5 000 µm) para dentro da frente (decisão 2).
const FOLGA_DO_PLANO_UM: i32 = 5_000;

/// Quanto um eixo pode desviar de 0 ou de 1 e ainda contar como paralelo (mm).
const TOL_EIXO: f64 = 1e-6;

/// O desenho do corte: as seções, o que fica atrás, os tubos, as cotas e o título.
pub(super) fn gerar(
    mut c: Construtor<'_>,
    projeto: &Projeto,
    movel: Id<Movel>,
    trecho: u8,
    posicao: Option<Medida>,
) -> Vista {
    let letra = modelo::nome_do_trecho(usize::from(trecho));
    let todas = pecas_do_movel(projeto, movel, Some(trecho));
    let puladas = todas.puladas;
    let pecas = todas.pecas;
    // 1. Onde passa o plano.
    let Some(cx) = caixa(&pecas) else {
        c.aviso(
            CodigoDeAviso::MovelSemChapas,
            Some(IdQualquer::de(movel)),
            format!("O trecho {letra} do móvel não tem chapas com corpo para desenhar."),
        );
        return vista_vazia(c);
    };
    let plano = posicao.map_or_else(|| plano_padrao(&pecas, &cx), |m| m.um());
    let tudo = caixa_de(pecas.iter()).unwrap_or(cx);
    if plano <= tudo.min[0] || plano >= tudo.max[0] {
        c.aviso(
            CodigoDeAviso::VistaInvalida,
            Some(IdQualquer::de(movel)),
            format!("O plano do corte passa fora do trecho {letra} do móvel."),
        );
        return vista_vazia(c);
    }
    // Três grupos: cortadas, atrás do plano e antes dele (que não se desenham). Conta o corpo da
    // chapa, não a caixa: o recorte pode deixar o plano passar no vazio.
    let plano_mm = f64::from(plano) / 1000.0;
    let esc = c.p.escala_valida();
    let mut partes = Partes::default();
    // As que ficam para lá do plano, para desenhar: o resto da cortada (a aba do L) e as de trás.
    let mut alem: Vec<Peca> = Vec::new();
    // Os polígonos que tapam o que está atrás.
    let mut tapam: Vec<Poligono> = Vec::new();
    let mut simplificadas = 0;
    for p in pecas {
        let (a, b) = extensao_em_x(&p);
        if a >= plano {
            partes.atras.push(p);
            continue;
        }
        if b <= plano {
            partes.antes.push(p);
            continue;
        }
        let cheia = secao_cheia(&p, plano_mm);
        let resto = resto_alem_do_plano(&p, &cheia, plano_mm);
        if cheia.is_empty() {
            alem.extend(resto);
            partes.antes.push(p);
            continue;
        }
        let mut simplificou = false;
        let secao = entalhar(&p, &cheia, plano_mm, &mut simplificou);
        simplificadas += usize::from(simplificou);
        // Com aba, tapa a seção cheia: senão a boca do rasgo sairia riscada pela própria aba.
        tapam.extend(if resto.is_some() {
            cheia
        } else {
            secao.clone()
        });
        alem.extend(resto);
        partes.cortadas.push(p);
        partes.secoes.push(secao);
    }
    let mut trabalho = ORCAMENTO_DE_COMPARACOES;
    let mut estourou = false;
    for (p, sec) in partes.cortadas.iter().zip(&partes.secoes) {
        // 2. O contorno de cada cortada e uma hachura por peça.
        let (contorno, completo) = contorno_da_uniao(sec, &mut trabalho, CELULA_DA_GRADE);
        estourou |= !completo;
        let mut lados: Vec<(P, P)> = contorno.iter().map(|pedaco| (pedaco.a, pedaco.b)).collect();
        if p.chapa.tem_contorno_livre() {
            lados = juntar_na_mesma_reta(lados);
        }
        for (k, (a, b)) in lados.into_iter().enumerate() {
            let id = c.id(p.id.uuid(), "corte.secao", k as u32);
            c.linha(id, camadas::MOVEL, a, b);
        }
        let poligonos: Vec<Vec<P>> = sec.iter().map(|s| s.pts.clone()).collect();
        let padrao = padrao_da_hachura(sec, esc, p.eixo_da_espessura());
        let id = c.id(p.id.uuid(), "corte.hachura", 0);
        c.hachura(id, camadas::HACHURA, &poligonos, padrao);
    }
    // 3. Para lá do plano: as linhas que as seções não tapam. As abas vêm antes das de trás.
    let abas = alem.len();
    alem.append(&mut partes.atras);
    let q = Quadro::no_trecho(PlanoDeVista::Lateral);
    let linhas = linhas_visiveis_com(&alem, &q, &tapam, &mut trabalho);
    estourou |= linhas.orcamento_estourado;
    let sem_tapar = linhas.sem_tapar.len();
    for (i, (p, segmentos)) in alem.iter().zip(&linhas.segmentos).enumerate() {
        let papel = if i < abas { "corte.aba" } else { "corte.atras" };
        for (k, (a, b)) in segmentos.iter().enumerate() {
            let id = c.id(p.id.uuid(), papel, k as u32);
            c.linha(id, camadas::CHAPA, *a, *b);
        }
    }
    // Tubos: só o que o plano cruza.
    let (lista_de_tubos, tubos_nao_desenhados) = tubos(projeto, movel, trecho);
    for t in &lista_de_tubos {
        if t.min[0] < plano_mm && plano_mm < t.max[0] {
            let contorno = [
                (-t.max[1], t.min[2]),
                (-t.min[1], t.min[2]),
                (-t.min[1], t.max[2]),
                (-t.max[1], t.max[2]),
            ];
            let id = c.id(t.id.uuid(), "corte.tubo", 0);
            c.polilinha(id, camadas::MOVEL, &contorno, true);
        }
    }
    // Limites do que se desenha de chapa (em mm de h e v).
    let lim = limites_do_desenho(&partes.secoes, &alem, &cx);
    partes.atras = alem.split_off(abas);
    // 4. Cotas.
    let cena = Cena {
        movel,
        trecho,
        posicao,
        plano,
        cx,
        lim,
    };
    let cotas_do_corte = if c.p.cotas {
        cotar_corte(&mut c, projeto, &cena, &partes)
    } else {
        Cotas::default()
    };
    // 5. Título e avisos.
    let alt = 2.5 * esc;
    let y_titulo = cotas_do_corte.linha_de_baixo.unwrap_or(lim.z0) - 3.0 * alt;
    if c.p.titulo {
        let titulo = titulo_do_trecho(projeto, movel, trecho, "CORTE");
        let id = c.id(movel.uuid(), "titulo", 0);
        c.texto(
            id,
            ((lim.hmin + lim.hmax) / 2.0, y_titulo),
            alt,
            &titulo,
            0.0,
            (1, 0),
        );
    }
    let ressalvas = Ressalvas {
        puladas,
        tubos: tubos_nao_desenhados,
        sem_tapar,
        estourou,
        inclinadas: partes.cortadas.iter().filter(|p| !p.alinhada()).count(),
        incompletas: cotas_do_corte.incompletas,
        simplificadas,
    };
    ressalvas.avisar(&mut c, movel, "vista do corte");
    let cotas = c.fechar_cotas();
    // As seções desenhadas são as partes dos balões: nenhum movimento as mudou desde a hachura.
    let visoes = [Visao::Secoes {
        cortadas: &partes.cortadas,
        secoes: &partes.secoes,
    }];
    // Nada tapa a seção, então a folga é só contra a própria silhueta.
    let folgas = Folgas {
        tapam: FOLGA_NO_CORTE,
        silhueta: FOLGA_NO_CORTE,
    };
    let origens = baloes::escrever(&mut c, movel, "vista do corte", folgas, &visoes);
    Vista {
        documento: c.doc,
        avisos: c.avisos,
        paredes: 0,
        aberturas: 0,
        moveis: 1,
        cotas,
        origens,
    }
}

/// A projeção de uma ligação de cota neste conteúdo: a ponta de chapa do trecho, no quadro de lado.
pub(super) fn projetar(
    av: &mut Avaliador<'_>,
    movel: Id<Movel>,
    trecho: u8,
    l: &LigacaoObjeto,
    p: &Ponto3,
) -> Option<P> {
    projetar_no_trecho(av, movel, trecho, PlanoDeVista::Lateral, l, p)
}

/// As peças do corte em três grupos: as cortadas, as que ficam atrás do plano e as que ficam antes
/// dele. As antes não se desenham: servem só de ponta de cota. `secoes` anda com `cortadas`, na
/// mesma ordem, e nenhuma é vazia: peça que o plano só cruza no vazio do recorte fica em `antes`.
#[derive(Default)]
struct Partes<'p> {
    cortadas: Vec<Peca<'p>>,
    secoes: Vec<Vec<Poligono>>,
    atras: Vec<Peca<'p>>,
    antes: Vec<Peca<'p>>,
}

/// Uma cortada alinhada com a seção dela e o intervalo em Y (µm) dessa seção: o que se cota.
#[derive(Clone, Copy)]
struct Corte<'a, 'p> {
    peca: &'a Peca<'p>,
    secao: &'a [Poligono],
    y: (i32, i32),
}

impl<'p> Partes<'p> {
    /// As cortadas que entram nas cotas de profundidade: as alinhadas, na ordem das chapas.
    fn cotaveis(&self) -> Vec<Corte<'_, 'p>> {
        self.cortadas
            .iter()
            .zip(&self.secoes)
            .filter(|(p, _)| p.alinhada())
            .map(|(peca, secao)| Corte {
                peca,
                secao,
                y: intervalo_em_y(secao),
            })
            .collect()
    }
}

/// Os limites do desenho em mm: `hmin`/`hmax` no eixo h, `z0`/`z1` na altura.
#[derive(Clone, Copy)]
struct Limites {
    hmin: f64,
    hmax: f64,
    z0: f64,
    z1: f64,
}

/// O que as cotas precisam saber do corte, além das partes.
struct Cena {
    movel: Id<Movel>,
    trecho: u8,
    posicao: Option<Medida>,
    plano: i32,
    cx: Caixa,
    lim: Limites,
}

/// O que as cotas deixam para o título e os avisos: se alguma medida não coube, e a altura (mm) da
/// linha mais baixa de baixo, que o título segue.
#[derive(Default)]
struct Cotas {
    incompletas: bool,
    linha_de_baixo: Option<f64>,
}

/// O intervalo em Y (µm) de uma seção (h = -y).
fn intervalo_em_y(secao: &[Poligono]) -> (i32, i32) {
    secao.iter().fold((i32::MAX, i32::MIN), |(a, b), s| {
        (a.min(um(-s.caixa[2])), b.max(um(-s.caixa[0])))
    })
}

/// Do menor ao maior X do corpo da chapa (µm), pelas partes dela. A caixa pode ser maior: o
/// recorte tira a ponta.
fn extensao_em_x(p: &Peca<'_>) -> (i32, i32) {
    let espessura = p.chapa.espessura.mm();
    let (mut a, mut b) = (f64::INFINITY, f64::NEG_INFINITY);
    for q in p.partes.iter().flatten() {
        for z in [0.0, espessura] {
            let x = limpar(p.posicao.aplicar([q.x.mm(), q.y.mm(), z])[0]);
            (a, b) = (a.min(x), b.max(x));
        }
    }
    (um(a), um(b))
}

/// Os limites (mm) das seções e das peças para lá do plano. Sem nada desenhado, os da caixa.
fn limites_do_desenho(secoes: &[Vec<Poligono>], alem: &[Peca], cx: &Caixa) -> Limites {
    let mm = |v: f64| f64::from(um(v)) / 1000.0;
    let mut pontos: Vec<P> = secoes
        .iter()
        .flatten()
        .flat_map(|s| s.pts.clone())
        .collect();
    for p in alem {
        pontos.push((mm(-p.max[1]), mm(p.min[2])));
        pontos.push((mm(-p.min[1]), mm(p.max[2])));
    }
    if pontos.is_empty() {
        let [_, y0, z0] = cx.min.map(|v| f64::from(v) / 1000.0);
        let [_, y1, z1] = cx.max.map(|v| f64::from(v) / 1000.0);
        pontos = vec![(-y1, z0), (-y0, z1)];
    }
    let [hmin, z0, hmax, z1] = caixa_dos_pontos(&pontos);
    Limites { hmin, hmax, z0, z1 }
}

/// O plano da posição vazia: o meio do primeiro vão, ajustado para cortar uma frente. Sem vão, o
/// meio da caixa.
fn plano_padrao(pecas: &[Peca], cx: &Caixa) -> i32 {
    match colunas(pecas, cx).first() {
        Some(&(a, b)) => ajustar_ao_vao(pecas, meio(a, b), b),
        None => meio(cx.min[0], cx.max[0]),
    }
}

/// O meio de um vão (µm), sem estourar i32.
fn meio(a: i32, b: i32) -> i32 {
    (i64::from(a) + (i64::from(b) - i64::from(a)) / 2) as i32
}

/// A posição vazia (decisão 2): se o meio do vão não corta frente nenhuma e há frente à direita no
/// mesmo vão, o plano entra 5 mm nela. Frente = peça de frente, alinhada, com espessura em Y, pela
/// borda da chapa gravada. Nenhuma serve: o plano fica no meio.
fn ajustar_ao_vao(pecas: &[Peca], plano: i32, fim_do_vao: i32) -> i32 {
    let frentes: Vec<(i32, i32)> = pecas
        .iter()
        .filter(|p| e_frente(&p.chapa.papel) && p.alinhada() && p.eixo_da_espessura() == Some(1))
        .map(|p| (um(p.min[0]), um(p.max[0])))
        .collect();
    if frentes.iter().any(|&(a, b)| a < plano && plano < b) {
        return plano;
    }
    let alvo = frentes
        .iter()
        .filter(|&&(a, b)| {
            a >= plano
                && i64::from(a) + i64::from(FOLGA_DO_PLANO_UM) < i64::from(fim_do_vao)
                && i64::from(a) + i64::from(FOLGA_DO_PLANO_UM) < i64::from(b)
        })
        .min_by_key(|&&(a, _)| a);
    match alvo {
        Some(&(a, _)) => a + FOLGA_DO_PLANO_UM,
        None => plano,
    }
}

/// As cortadas que passam no filtro, na ordem delas (cópia).
fn do_filtro<'a, 'p>(
    cortes: &[Corte<'a, 'p>],
    filtro: impl Fn(&Peca) -> bool,
) -> Vec<Corte<'a, 'p>> {
    cortes.iter().filter(|k| filtro(k.peca)).copied().collect()
}

/// As bordas em Y (µm) das seções dadas: sem repetição, em ordem.
fn bordas_y(cortes: &[Corte]) -> Vec<i32> {
    let mut valores: Vec<i32> = cortes.iter().flat_map(|k| [k.y.0, k.y.1]).collect();
    valores.sort_unstable();
    valores.dedup();
    valores
}

/// Arredonda ao micrômetro (mm, 3 casas).
fn arredonda_um(v: f64) -> f64 {
    (v * 1000.0).round() / 1000.0
}

/// O ponto de uma face da chapa, no sistema local, à profundidade `pr` (a conta de
/// `Face::ponto_local`, em f64 para não arredondar o meio décimo). `dims` é (comprimento, largura,
/// espessura).
fn local_da_face(face: Face, dims: (f64, f64, f64), x: f64, y: f64, pr: f64) -> [f64; 3] {
    let (c, l, e) = dims;
    match face {
        Face::Principal => [x, y, e - pr],
        Face::Verso => [x, y, pr],
        Face::C1 => [x, pr, y],
        Face::C2 => [x, l - pr, y],
        Face::L1 => [pr, x, y],
        Face::L2 => [c - pr, x, y],
    }
}

/// O retângulo de um rasgo reto, na face: `[x0, y0, x1, y1]`. Largura centrada no eixo. Rasgo
/// inclinado não tem retângulo.
fn retangulo_do_rasgo(de: Ponto2, ate: Ponto2, largura: Medida) -> Option<[f64; 4]> {
    let meia = largura.mm() / 2.0;
    let (xa, xb) = (de.x.mm().min(ate.x.mm()), de.x.mm().max(ate.x.mm()));
    let (ya, yb) = (de.y.mm().min(ate.y.mm()), de.y.mm().max(ate.y.mm()));
    if de.y == ate.y {
        Some([xa, de.y.mm() - meia, xb, de.y.mm() + meia])
    } else if de.x == ate.x {
        Some([de.x.mm() - meia, ya, de.x.mm() + meia, yb])
    } else {
        None
    }
}

/// O retângulo de um rebaixo de 4 pontos que são os cantos de um retângulo alinhado. Outra forma
/// não tem retângulo.
fn retangulo_do_contorno(pontos: &[Ponto2]) -> Option<[f64; 4]> {
    let (mut x0, mut x1, mut y0, mut y1) = (i32::MAX, i32::MIN, i32::MAX, i32::MIN);
    for p in pontos {
        x0 = x0.min(p.x.um());
        x1 = x1.max(p.x.um());
        y0 = y0.min(p.y.um());
        y1 = y1.max(p.y.um());
    }
    if pontos.len() != 4 || x0 >= x1 || y0 >= y1 {
        return None;
    }
    let mut cantos: Vec<(bool, bool)> = Vec::with_capacity(4);
    for p in pontos {
        let (px, py) = (p.x.um(), p.y.um());
        if (px != x0 && px != x1) || (py != y0 && py != y1) {
            return None;
        }
        cantos.push((px == x1, py == y1));
    }
    cantos.sort_unstable();
    cantos.dedup();
    if cantos.len() != 4 {
        return None;
    }
    Some([
        f64::from(x0) / 1000.0,
        f64::from(y0) / 1000.0,
        f64::from(x1) / 1000.0,
        f64::from(y1) / 1000.0,
    ])
}

/// O entalhe (rasgo ou rebaixo) no corte, em (h, v): a seção dele no plano, se o plano o cruza
/// estritamente. A caixa sai dos dois cantos opostos (profundidade 0 e total) levados pela posição
/// da chapa.
fn corte_do_entalhe(
    p: &Peca<'_>,
    face: Face,
    r: [f64; 4],
    pr: f64,
    plano: f64,
) -> Option<[f64; 4]> {
    let dims = (
        p.chapa.comprimento.mm(),
        p.chapa.largura.mm(),
        p.chapa.espessura.mm(),
    );
    let a = p
        .posicao
        .aplicar(local_da_face(face, dims, r[0], r[1], 0.0));
    let b = p.posicao.aplicar(local_da_face(face, dims, r[2], r[3], pr));
    let (x0, x1) = (a[0].min(b[0]), a[0].max(b[0]));
    if !(x0 < plano && plano < x1) {
        return None;
    }
    let (y0, y1) = (a[1].min(b[1]), a[1].max(b[1]));
    let (z0, z1) = (a[2].min(b[2]), a[2].max(b[2]));
    Some([-y1, z0, -y0, z1])
}

/// O retângulo `r` (h0, v0, h1, v1) sem o retângulo `n` que o corta: até quatro pedaços (abaixo e
/// acima com a largura toda; à esquerda e à direita só na altura do corte). Sem sobreposição, `r`
/// fica inteiro.
fn retirar(r: [f64; 4], n: [f64; 4]) -> Vec<[f64; 4]> {
    let (h0, h1) = (r[0].max(n[0]), r[2].min(n[2]));
    let (v0, v1) = (r[1].max(n[1]), r[3].min(n[3]));
    if h0 >= h1 || v0 >= v1 {
        return vec![r];
    }
    let mut saida = Vec::new();
    if v0 > r[1] {
        saida.push([r[0], r[1], r[2], v0]);
    }
    if v1 < r[3] {
        saida.push([r[0], v1, r[2], r[3]]);
    }
    if h0 > r[0] {
        saida.push([r[0], v0, h0, v1]);
    }
    if h1 < r[2] {
        saida.push([h1, v0, r[2], v1]);
    }
    saida
}

/// Um polígono é retângulo no desenho: 4 vértices e todo lado paralelo a um eixo.
fn e_retangular(pontos: &[P]) -> bool {
    pontos.len() == 4
        && (0..4).all(|k| {
            let (a, b) = (pontos[k], pontos[(k + 1) % 4]);
            (a.0 - b.0).abs() <= TOL_EIXO || (a.1 - b.1).abs() <= TOL_EIXO
        })
}

/// A seção de uma peça no plano (mm), em (h, v), sem descontar rasgo nem rebaixo. Cada parte vira o
/// fecho convexo dos pontos onde as arestas do prisma cruzam o plano.
fn secao_cheia(p: &Peca<'_>, plano: f64) -> Vec<Poligono> {
    let espessura = p.chapa.espessura.mm();
    let mut saida: Vec<Poligono> = Vec::new();
    for parte in &p.partes {
        let n = parte.len();
        let [fundo, topo] = [0.0, espessura].map(|z| -> Vec<[f64; 3]> {
            parte
                .iter()
                .map(|q| p.posicao.aplicar([q.x.mm(), q.y.mm(), z]))
                .collect()
        });
        let mut pontos: Vec<P> = Vec::new();
        for i in 0..n {
            let j = (i + 1) % n;
            for (a, b) in [
                (fundo[i], fundo[j]),
                (topo[i], topo[j]),
                (fundo[i], topo[i]),
            ] {
                if (a[0] < plano) != (b[0] < plano) {
                    let (da, db) = (a[0] - plano, b[0] - plano);
                    let t = da / (da - db);
                    let x = [0, 1, 2].map(|k| a[k] + (b[k] - a[k]) * t);
                    pontos.push((arredonda_um(limpar(-x[1])), arredonda_um(limpar(x[2]))));
                }
            }
        }
        if let Some(s) = Poligono::novo(fecho_convexo(pontos)) {
            saida.push(s);
        }
    }
    saida
}

/// O pedaço da parte (convexa) que fica para lá do plano, no sistema da chapa. Só para chapa
/// alinhada com a espessura fora do eixo X: o X do ponto não depende da face, então basta z = 0.
fn parte_alem_do_plano(p: &Peca<'_>, parte: &[Ponto2], plano: f64) -> Option<Vec<Ponto2>> {
    let falta = |q: &Ponto2| p.posicao.aplicar([q.x.mm(), q.y.mm(), 0.0])[0] - plano;
    let mut sobra: Vec<Ponto2> = Vec::new();
    for (k, a) in parte.iter().enumerate() {
        let b = &parte[(k + 1) % parte.len()];
        let (da, db) = (falta(a), falta(b));
        if da >= 0.0 {
            sobra.push(*a);
        }
        if (da < 0.0 && db > 0.0) || (da > 0.0 && db < 0.0) {
            let t = da / (da - db);
            let em = |u: f64, v: f64| Medida::de_mm(u + (v - u) * t);
            sobra.push(Ponto2::novo(
                em(a.x.mm(), b.x.mm())?,
                em(a.y.mm(), b.y.mm())?,
            ));
        }
    }
    (sobra.len() >= 3).then_some(sobra)
}

/// Se a seção sai em pedaços com fresta maior que `TOL` entre eles, no eixo da chapa que não é a
/// espessura: h se a espessura é em Z, v se é em Y. Pedaços que só se encostam não são fresta. Em X
/// não há o que ordenar.
fn tem_fresta(cheia: &[Poligono], espessura: Option<usize>) -> bool {
    let (a, b) = match espessura {
        Some(2) => (0, 2),
        Some(1) => (1, 3),
        _ => return false,
    };
    let mut faixas: Vec<(f64, f64)> = cheia.iter().map(|s| (s.caixa[a], s.caixa[b])).collect();
    faixas.sort_by(|x, y| x.0.total_cmp(&y.0));
    // O maior fim já visto: um pedaço que começa depois dele, com fresta, é a fresta.
    let mut maior_fim: Option<f64> = None;
    for (inicio, fim) in faixas {
        if maior_fim.is_some_and(|f| inicio > f + TOL) {
            return true;
        }
        maior_fim = Some(maior_fim.map_or(fim, |f| f.max(fim)));
    }
    false
}

/// O resto da peça para lá do plano, quando ele passa da seção (a aba do L, o lado aberto do
/// chanfro) ou quando a seção sai em pedaços com fresta entre eles: sai desenhado como peça de
/// trás. `None` se a seção cobre tudo sem fresta, se a espessura está em X (a seção já é a
/// silhueta) ou se a peça é inclinada (limite registrado).
fn resto_alem_do_plano<'p>(p: &Peca<'p>, cheia: &[Poligono], plano: f64) -> Option<Peca<'p>> {
    if !p.alinhada() || p.eixo_da_espessura() == Some(0) {
        return None;
    }
    let partes: Vec<Vec<Ponto2>> = p
        .partes
        .iter()
        .filter_map(|parte| parte_alem_do_plano(p, parte, plano))
        .collect();
    let espessura = p.chapa.espessura.mm();
    let mut min = [f64::INFINITY; 3];
    let mut max = [f64::NEG_INFINITY; 3];
    for q in partes.iter().flatten() {
        for z in [0.0, espessura] {
            let ponto = p.posicao.aplicar([q.x.mm(), q.y.mm(), z]).map(limpar);
            for i in 0..3 {
                min[i] = min[i].min(ponto[i]);
                max[i] = max[i].max(ponto[i]);
            }
        }
    }
    let secao = caixa_dos_pontos(
        &cheia
            .iter()
            .flat_map(|s| s.pts.iter().copied())
            .collect::<Vec<P>>(),
    );
    let passa = -max[1] < secao[0] - TOL
        || -min[1] > secao[2] + TOL
        || min[2] < secao[1] - TOL
        || max[2] > secao[3] + TOL
        || tem_fresta(cheia, p.eixo_da_espessura());
    (!partes.is_empty() && passa).then_some(Peca {
        id: p.id,
        chapa: p.chapa,
        posicao: p.posicao,
        min,
        max,
        partes,
        recorte_ignorado: p.recorte_ignorado,
    })
}

/// A seção sem o rasgo e o rebaixo. Só a peça alinhada, sem recorte ignorado e com seções
/// retangulares os perde. Peça que tem entalhe e não pode perdê-lo com essa conta sai sem ele:
/// `simplificou` marca. Furo é ignorado, sem aviso.
fn entalhar(p: &Peca<'_>, cheia: &[Poligono], plano: f64, simplificou: &mut bool) -> Vec<Poligono> {
    let tem_entalhe = p
        .chapa
        .usinagens
        .iter()
        .any(|u| matches!(u, Usinagem::Rasgo { .. } | Usinagem::Rebaixo { .. }));
    let aplicar = p.alinhada() && !p.recorte_ignorado && cheia.iter().all(|s| e_retangular(&s.pts));
    let mut forma_fora = false;
    let mut recortes: Vec<[f64; 4]> = Vec::new();
    for u in &p.chapa.usinagens {
        let (face, r, pr) = match u {
            Usinagem::Rasgo {
                face,
                de,
                ate,
                largura,
                profundidade,
                ..
            } => match retangulo_do_rasgo(*de, *ate, *largura) {
                Some(r) => (*face, r, profundidade.mm()),
                None => {
                    forma_fora = true;
                    continue;
                }
            },
            Usinagem::Rebaixo {
                face,
                contorno,
                profundidade,
                ..
            } => match retangulo_do_contorno(contorno) {
                Some(r) => (*face, r, profundidade.mm()),
                None => {
                    forma_fora = true;
                    continue;
                }
            },
            _ => continue,
        };
        if aplicar && let Some(n) = corte_do_entalhe(p, face, r, pr, plano) {
            recortes.push(n);
        }
    }
    if p.recorte_ignorado || (tem_entalhe && (!aplicar || forma_fora)) {
        *simplificou = true;
    }
    if !aplicar || recortes.is_empty() {
        return cheia.to_vec();
    }
    let mut finais = Vec::new();
    for s in cheia {
        let [x0, y0, x1, y1] = caixa_dos_pontos(&s.pts);
        let mut pedacos = vec![[x0, y0, x1, y1]];
        for n in &recortes {
            pedacos = pedacos.iter().flat_map(|r| retirar(*r, *n)).collect();
        }
        for [h0, v0, h1, v1] in pedacos {
            if let Some(pol) = Poligono::novo(vec![(h0, v0), (h1, v0), (h1, v1), (h0, v1)]) {
                finais.push(pol);
            }
        }
    }
    finais
}

/// A hachura de uma peça: sólida quando a menor medida da seção inteira fica abaixo de 1 mm de
/// papel; senão diagonal, a 45 graus se a espessura é em Z e a 135 nas demais.
fn padrao_da_hachura(secoes: &[Poligono], esc: f64, eixo: Option<usize>) -> Padrao {
    let mut caixa = [
        f64::INFINITY,
        f64::INFINITY,
        f64::NEG_INFINITY,
        f64::NEG_INFINITY,
    ];
    for s in secoes {
        for &(h, v) in &s.pts {
            caixa[0] = caixa[0].min(h);
            caixa[1] = caixa[1].min(v);
            caixa[2] = caixa[2].max(h);
            caixa[3] = caixa[3].max(v);
        }
    }
    let menor = (caixa[2] - caixa[0]).min(caixa[3] - caixa[1]);
    if menor / esc < 1.0 {
        Padrao::Solido
    } else {
        Padrao::Diagonal {
            angulo: if eixo == Some(2) { 45.0 } else { 135.0 },
            espacamento: esc,
        }
    }
}

/// Uma cadeia (3 pontos ou mais) na faixa `faixa` e o total na faixa seguinte. Sem cadeia, o total
/// fica na própria `faixa`. Devolve a faixa do total.
fn cadeia_com_total(
    c: &mut Construtor<'_>,
    refe: &Referencia,
    pontos: &[Extremo],
    sentido: Sentido,
    nome: &str,
    base: Uuid,
    faixa: usize,
) -> usize {
    let com_cadeia = pontos.len() >= 3;
    if com_cadeia {
        cotar_cadeia(c, refe, pontos, sentido, nome, base, faixa, Classe::Detalhe);
    }
    let total = faixa + usize::from(com_cadeia);
    cotar_total(
        c,
        refe,
        pontos,
        sentido,
        &format!("{nome}.total"),
        base,
        total,
        Classe::Total,
    );
    total
}

/// A borda de seção nesse Y (µm) que está mais perto da linha de cota (`alvo`, em mm de v), sem
/// ligação: serve onde a borda não é canto de chapa (degrau do L, chanfro). A cota fica parada ao
/// religar, até regerar (decisão 12).
fn borda_solta(cortes: &[Corte], valor: i32, alvo: f64) -> Option<Extremo> {
    cortes
        .iter()
        .flat_map(|k| k.secao)
        .flat_map(|s| &s.pts)
        .filter(|p| um(-p.0) == valor)
        .min_by(|a, b| (a.1 - alvo).abs().total_cmp(&(b.1 - alvo).abs()))
        .map(|&p| Extremo { p, lig: None })
}

/// As ferramentas de achar as pontas das cotas de profundidade.
struct Pontas<'a, 'p> {
    proj: ProjecaoDaVista,
    q: Quadro,
    /// Onde procurar o canto de chapa, nesta ordem: cortadas, atrás e antes.
    listas: [Vec<&'a Peca<'p>>; 3],
    cortes: Vec<Corte<'a, 'p>>,
}

impl Pontas<'_, '_> {
    /// As pontas de uma cadeia de profundidade: em cada valor (Y, em µm) o canto de chapa, ou a
    /// borda solta da seção. Nas bordas da `propria` (a prateleira) só vale ela: o canto de outra
    /// chapa no mesmo Y seria coincidência. Fora dela, só valem as `donas`, as chapas que entraram
    /// nesta cadeia: uma chapa que não entrou na cadeia tem borda no mesmo Y e não dá a ponta (a
    /// cota seguiria a chapa errada ao religar). Por isso `self.cortes` não entra aqui.
    fn em_y(
        &self,
        av: &mut Avaliador<'_>,
        donas: &[Corte],
        propria: Option<Corte>,
        valores: &[i32],
        alvo: f64,
    ) -> Option<Vec<Extremo>> {
        valores
            .iter()
            .map(|&valor| {
                if let Some(k) = propria.filter(|k| k.y.0 == valor || k.y.1 == valor) {
                    return ponta(av, &self.proj, &self.q, &[k.peca], 1, valor, alvo)
                        .or_else(|| borda_solta(&[k], valor, alvo));
                }
                let no_valor: Vec<&Peca> = donas
                    .iter()
                    .filter(|k| k.y.0 == valor || k.y.1 == valor)
                    .map(|k| k.peca)
                    .collect();
                ponta(av, &self.proj, &self.q, &no_valor, 1, valor, alvo)
                    .or_else(|| borda_solta(donas, valor, alvo))
            })
            .collect()
    }

    /// As pontas de uma cadeia de altura (Z, em µm): sempre canto de chapa.
    fn em_z(&self, av: &mut Avaliador<'_>, valores: &[i32], alvo: f64) -> Option<Vec<Extremo>> {
        let listas = self.listas.each_ref().map(Vec::as_slice);
        pontas(av, &self.proj, &self.q, &listas, 2, valores, alvo)
    }
}

/// As cotas do corte: em cima, embaixo, prateleiras, gavetas e à esquerda (seção 4 do contrato).
fn cotar_corte(
    c: &mut Construtor<'_>,
    projeto: &Projeto,
    cena: &Cena,
    partes: &Partes<'_>,
) -> Cotas {
    let mut av = Avaliador::novo(projeto, c.p);
    let proj = ProjecaoDaVista::DetalheDeMarcenaria {
        movel: cena.movel,
        conteudo: ConteudoDaMarcenaria::Corte {
            trecho: cena.trecho,
            posicao: cena.posicao,
        },
    };
    let ferramentas = Pontas {
        proj,
        q: Quadro::no_trecho(PlanoDeVista::Lateral),
        listas: [&partes.cortadas, &partes.atras, &partes.antes].map(|l| l.iter().collect()),
        cortes: partes.cotaveis(),
    };
    let cortes = &ferramentas.cortes;
    let esc = c.p.escala_valida();
    let base = cena.movel.uuid();
    let lim = cena.lim;
    let mut out = Cotas::default();
    let antes_das_cotas = c.doc.modelo.len();

    // a) Em cima: frentes, fundo, base, tampo e tamponamento com a espessura em Z.
    let donas_cima = do_filtro(cortes, |p| {
        e_frente(&p.chapa.papel)
            || p.chapa.papel == Papel::Fundo
            || (matches!(
                p.chapa.papel,
                Papel::Base | Papel::Tampo | Papel::Tamponamento
            ) && p.eixo_da_espessura() == Some(2))
    });
    let em_cima = bordas_y(&donas_cima);
    if em_cima.len() >= 2 {
        match ferramentas.em_y(&mut av, &donas_cima, None, &em_cima, lim.z1) {
            Some(pts) => {
                let refe = Referencia {
                    origem: (0.0, lim.z1),
                    dir: (1.0, 0.0),
                    normal: (0.0, 1.0),
                };
                cadeia_com_total(c, &refe, &pts, Sentido::Horizontal, "corte.cima", base, 0);
            }
            None => out.incompletas = true,
        }
    }

    // b) Embaixo: base, tampo e travessas dão f e t; o rodapé entra na cadeia.
    let no_ext = |p: &Peca| {
        matches!(
            p.chapa.papel,
            Papel::Base | Papel::Tampo | Papel::TravessaFrontal | Papel::TravessaTraseira
        )
    };
    let ext = bordas_y(&do_filtro(cortes, no_ext));
    if let (Some(&f), Some(&t)) = (ext.first(), ext.last()) {
        let donas_baixo = do_filtro(cortes, |p| no_ext(p) || p.chapa.papel == Papel::Rodape);
        let mut valores = bordas_y(&do_filtro(cortes, |p| p.chapa.papel == Papel::Rodape));
        valores.push(f);
        valores.push(t);
        valores.sort_unstable();
        valores.dedup();
        match ferramentas.em_y(&mut av, &donas_baixo, None, &valores, lim.z0) {
            Some(pts) => {
                let refe = Referencia {
                    origem: (0.0, lim.z0),
                    dir: (1.0, 0.0),
                    normal: (0.0, -1.0),
                };
                let faixa_total =
                    cadeia_com_total(c, &refe, &pts, Sentido::Horizontal, "corte.baixo", base, 0);
                if valores.len() >= 2 {
                    out.linha_de_baixo = Some(lim.z0 - (RECUO + faixa_total as f64 * PASSO) * esc);
                }
            }
            None => out.incompletas = true,
        }
    }

    // c) Prateleiras: uma por intervalo de y, de baixo para cima, até 3.
    let fim = cortes
        .iter()
        .filter(|k| k.peca.chapa.papel == Papel::Fundo)
        .map(|k| k.y.0)
        .min();
    let deitada = |k: &&Corte| k.peca.eixo_da_espessura() == Some(2);
    let mut prateleiras: Vec<Corte> = cortes
        .iter()
        .filter(deitada)
        .filter(|k| {
            k.peca.chapa.e_prateleira()
                || matches!(k.peca.chapa.papel, Papel::Divisoria | Papel::Outro(_))
        })
        .copied()
        .collect();
    prateleiras.sort_by_key(|k| um(k.peca.min[2]));
    // As donas da prateleira: o que monta a cadeia de baixo, mais o fundo. A própria fica em `propria`.
    let donas_prateleira = do_filtro(cortes, |p| no_ext(p) || p.chapa.papel == Papel::Fundo);
    let mut feitas: Vec<(i32, i32)> = Vec::new();
    for prateleira in prateleiras {
        if feitas.contains(&prateleira.y) {
            continue;
        }
        if feitas.len() == 3 {
            out.incompletas = true;
            break;
        }
        let k = feitas.len();
        feitas.push(prateleira.y);
        let (Some(&f), Some(&t)) = (ext.first(), ext.last()) else {
            out.incompletas = true;
            break;
        };
        // Pontas: f, as bordas da prateleira e o fim (o fundo cortado, ou t sem fundo). Sem t fixo:
        // com fundo, a cota acaba na face dele.
        let mut valores = vec![f, prateleira.y.0, prateleira.y.1, fim.unwrap_or(t)];
        valores.sort_unstable();
        valores.dedup();
        // A linha fica 5 mm de papel acima da prateleira, sem passar do meio do vão até a chapa
        // deitada de cima.
        let topo = prateleira.peca.max[2];
        let teto = cortes
            .iter()
            .filter(deitada)
            .filter(|o| um(o.peca.min[2]) > um(topo))
            .map(|o| o.peca.min[2])
            .fold(f64::INFINITY, f64::min);
        let y = topo + (5.0 * esc).min((teto - topo) / 2.0);
        let refe = Referencia {
            origem: (0.0, y - RECUO * esc),
            dir: (1.0, 0.0),
            normal: (0.0, 1.0),
        };
        match ferramentas.em_y(&mut av, &donas_prateleira, Some(prateleira), &valores, y) {
            Some(pts) => {
                cotar_cadeia(
                    c,
                    &refe,
                    &pts,
                    Sentido::Horizontal,
                    &format!("corte.prateleira.{k}"),
                    base,
                    0,
                    Classe::Detalhe,
                );
            }
            None => out.incompletas = true,
        }
    }

    // d) Gavetas: contrafrente e traseira do mesmo nó e índice, uma por par de valores, até 3.
    let mut contrafrentes: Vec<&Corte> = cortes
        .iter()
        .filter(|k| k.peca.chapa.papel == Papel::ContrafrenteGaveta)
        .collect();
    contrafrentes.sort_by_key(|k| (std::cmp::Reverse(um(k.peca.max[2])), um(k.peca.min[2])));
    let mut gavetas: Vec<(i32, i32)> = Vec::new();
    for con in contrafrentes {
        let gaveta = |k: &Corte| k.peca.chapa.chave().map(|c| (c.no, c.indice));
        let traseira = cortes.iter().find(|t| {
            t.peca.chapa.papel == Papel::TraseiraGaveta
                && gaveta(t).is_some()
                && gaveta(t) == gaveta(con)
        });
        // Sem a traseira no plano (ou sem chave, na chapa à mão) não há o que medir: avisa.
        let Some(tr) = traseira else {
            out.incompletas = true;
            continue;
        };
        let par = (con.y.0, tr.y.1);
        if gavetas.contains(&par) {
            continue;
        }
        if gavetas.len() == 3 {
            out.incompletas = true;
            break;
        }
        let k = gavetas.len();
        gavetas.push(par);
        let meio_z = (con.peca.min[2] + con.peca.max[2]) / 2.0;
        let refe = Referencia {
            origem: (0.0, meio_z - RECUO * esc),
            dir: (1.0, 0.0),
            normal: (0.0, 1.0),
        };
        match ferramentas.em_y(&mut av, &[*con, *tr], None, &[par.0, par.1], meio_z) {
            Some(pts) => {
                cotar_total(
                    c,
                    &refe,
                    &pts,
                    Sentido::Horizontal,
                    &format!("corte.gaveta.{k}"),
                    base,
                    0,
                    Classe::Detalhe,
                );
            }
            None => out.incompletas = true,
        }
    }
    // Cortou peça e não saiu nenhuma medida de profundidade (o plano dentro da régua): avisa.
    if !partes.cortadas.is_empty() && c.doc.modelo.len() == antes_das_cotas {
        out.incompletas = true;
    }

    // e) À esquerda: a altura, pelas faces em Z das horizontais que cruzam a coluna do plano.
    let valores_e = limites_na_coluna(&partes.cortadas, &cena.cx, 2 * i64::from(cena.plano));
    let refe_e = Referencia {
        origem: (lim.hmin, 0.0),
        dir: (0.0, 1.0),
        normal: (-1.0, 0.0),
    };
    let mut faixa_total_e = 0;
    if valores_e.len() >= 2 {
        match ferramentas.em_z(&mut av, &valores_e, lim.hmin) {
            Some(pts) => {
                faixa_total_e =
                    cadeia_com_total(c, &refe_e, &pts, Sentido::Vertical, "corte.v", base, 0);
            }
            None => out.incompletas = true,
        }
    }
    // Arremate: fechamento cortado, acima do móvel, com a própria altura; um por intervalo z.
    let mut arremates: Vec<(i32, i32)> = Vec::new();
    for p in partes.cortadas.iter().filter(|p| {
        p.alinhada()
            && p.chapa.papel == Papel::Fechamento
            && p.eixo_da_espessura() == Some(1)
            && um(p.min[2]) >= cena.cx.max[2]
    }) {
        let intervalo = (um(p.min[2]), um(p.max[2]));
        if arremates.contains(&intervalo) {
            continue;
        }
        let k = arremates.len();
        arremates.push(intervalo);
        match ferramentas.em_z(&mut av, &[intervalo.0, intervalo.1], lim.hmin) {
            Some(pts) => {
                // `cotar_cadeia`: o texto que não cabe sai centrado no trecho (decisão 14).
                cotar_cadeia(
                    c,
                    &refe_e,
                    &pts,
                    Sentido::Vertical,
                    &format!("corte.arremate.{k}"),
                    base,
                    faixa_total_e,
                    Classe::Detalhe,
                );
            }
            None => out.incompletas = true,
        }
    }
    out
}

#[cfg(test)]
mod testes {
    use super::super::apoio_de_teste::*;
    use super::*;

    /// O plano da posição vazia de uma caixa de `largura` com laterais de 18 e uma porta em cada
    /// intervalo de X dado (µm no resultado).
    fn plano_com_portas(largura: f64, portas: &[(f64, f64)]) -> i32 {
        let (mut p, m, mat) = movel_vazio();
        for x in [18.0, largura] {
            let papel = if x == 18.0 {
                Papel::LateralEsquerda
            } else {
                Papel::LateralDireita
            };
            let medidas = (800.0, 600.0, 18.0);
            inserir(
                &mut p,
                chapa(m, mat, papel, medidas, LATERAL, [x, 0.0, 0.0]),
            );
        }
        for &(a, b) in portas {
            let medidas = (b - a, 800.0, 18.0);
            inserir(
                &mut p,
                chapa(m, mat, Papel::Porta, medidas, DE_FRENTE, [a, 0.0, 0.0]),
            );
        }
        let pecas = pecas_do_movel(&p, m, Some(0)).pecas;
        plano_padrao(&pecas, &caixa(&pecas).expect("caixa"))
    }

    #[test]
    fn plano_padrao_entra_5_mm_na_frente_da_direita_so_quando_o_meio_nao_corta_nenhuma() {
        // Balcão de 800: o meio (400) cai na folga entre as duas portas.
        let balcao = [(1.5, 398.5), (401.5, 798.5)];
        assert_eq!(plano_com_portas(800.0, &balcao), 406_500);
        // Caixa de 900, meio 450: porta só à direita, a 50 mm; só à esquerda; nenhuma; inteira.
        assert_eq!(plano_com_portas(900.0, &[(500.0, 900.0)]), 505_000);
        assert_eq!(plano_com_portas(900.0, &[(0.0, 400.0)]), 450_000);
        assert_eq!(plano_com_portas(900.0, &[]), 450_000);
        assert_eq!(plano_com_portas(900.0, &[(0.0, 900.0)]), 450_000);
        // Duas à direita: vale a mais perto, mesmo inserida depois.
        let duas = [(700.0, 900.0), (500.0, 690.0)];
        assert_eq!(plano_com_portas(900.0, &duas), 505_000);
        // Porta que começa no próprio plano: o plano na face não a corta, então entra nela.
        assert_eq!(plano_com_portas(900.0, &[(450.0, 900.0)]), 455_000);
    }

    #[test]
    fn plano_padrao_nao_entra_em_frente_estreita_nem_no_fim_do_vao() {
        // Porta de 5 mm exatos: 5 mm para dentro já é a outra borda. Com 5,001 entra.
        assert_eq!(plano_com_portas(900.0, &[(500.0, 505.0)]), 450_000);
        assert_eq!(plano_com_portas(900.0, &[(500.0, 505.001)]), 505_000);
        // O vão acaba em 882: a porta que começa em 877 poria o plano na face da lateral.
        assert_eq!(plano_com_portas(900.0, &[(877.0, 900.0)]), 450_000);
        assert_eq!(plano_com_portas(900.0, &[(876.999, 900.0)]), 881_999);
    }

    #[test]
    fn meio_do_vao_nao_estoura_e_fica_no_meio() {
        assert_eq!(meio(0, 900_000), 450_000);
        assert_eq!(meio(-1_000, 1_000), 0);
    }

    #[test]
    fn retirar_tira_o_entalhe_de_dentro_e_deixa_quatro_pedacos() {
        // Caixa 10 x 10 com um furo no meio: quatro pedaços que se encostam em volta.
        let pedacos = retirar([0.0, 0.0, 10.0, 10.0], [4.0, 4.0, 6.0, 6.0]);
        assert_eq!(pedacos.len(), 4);
        let area: f64 = pedacos.iter().map(|r| (r[2] - r[0]) * (r[3] - r[1])).sum();
        assert!((area - 96.0).abs() < 1e-9, "{area}");
    }

    #[test]
    fn retirar_sem_sobreposicao_deixa_o_retangulo_inteiro() {
        let r = [0.0, 0.0, 10.0, 10.0];
        assert_eq!(retirar(r, [20.0, 0.0, 30.0, 10.0]), vec![r]);
        // Encostado na borda não sobrepõe.
        assert_eq!(retirar(r, [10.0, 0.0, 12.0, 10.0]), vec![r]);
    }

    #[test]
    fn retangulo_de_rebaixo_so_com_quatro_cantos_distintos() {
        let p = |x: f64, y: f64| Ponto2::novo(Medida::de_mm(x).unwrap(), Medida::de_mm(y).unwrap());
        let ok = [p(0.0, 0.0), p(10.0, 0.0), p(10.0, 5.0), p(0.0, 5.0)];
        assert_eq!(retangulo_do_contorno(&ok), Some([0.0, 0.0, 10.0, 5.0]));
        // Um vértice repetido e o outro canto de fora não são retângulo.
        let torto = [p(0.0, 0.0), p(10.0, 0.0), p(10.0, 0.0), p(0.0, 5.0)];
        assert_eq!(retangulo_do_contorno(&torto), None);
        let cinco = [
            p(0.0, 0.0),
            p(10.0, 0.0),
            p(10.0, 5.0),
            p(0.0, 5.0),
            p(5.0, 2.0),
        ];
        assert_eq!(retangulo_do_contorno(&cinco), None);
    }

    #[test]
    fn rasgo_reto_e_centrado_e_rasgo_inclinado_nao_tem_retangulo() {
        let p = |x: f64, y: f64| Ponto2::novo(Medida::de_mm(x).unwrap(), Medida::de_mm(y).unwrap());
        let largura = Medida::de_mm(6.5).unwrap();
        let r = retangulo_do_rasgo(p(0.0, 580.0), p(900.0, 580.0), largura).unwrap();
        assert_eq!(r, [0.0, 576.75, 900.0, 583.25]);
        assert!(retangulo_do_rasgo(p(0.0, 0.0), p(10.0, 10.0), largura).is_none());
    }

    #[test]
    fn padrao_solido_abaixo_de_um_mm_de_papel() {
        let quadrado = Poligono::novo(vec![(0.0, 0.0), (18.0, 0.0), (18.0, 600.0), (0.0, 600.0)])
            .expect("quadrado");
        // 1:20 (esc 20): 18 mm reais dão 0,9 mm de papel: sólida.
        assert!(matches!(
            padrao_da_hachura(std::slice::from_ref(&quadrado), 20.0, Some(2)),
            Padrao::Solido
        ));
        // 1:10 (esc 10): 1,8 mm de papel: diagonal, 45 graus se a espessura é em Z.
        match padrao_da_hachura(std::slice::from_ref(&quadrado), 10.0, Some(2)) {
            Padrao::Diagonal {
                angulo,
                espacamento,
            } => {
                assert_eq!(angulo, 45.0);
                assert_eq!(espacamento, 10.0);
            }
            outro => panic!("{outro:?}"),
        }
        match padrao_da_hachura(std::slice::from_ref(&quadrado), 10.0, Some(1)) {
            Padrao::Diagonal { angulo, .. } => assert_eq!(angulo, 135.0),
            outro => panic!("{outro:?}"),
        }
    }

    #[test]
    fn fresta_so_conta_entre_pedacos_e_so_acima_de_tol() {
        // Em h (espessura em Z): pedaços de 18 de altura, de h `a` a `b`.
        let em_h = |a: f64, b: f64| {
            Poligono::novo(vec![(a, 0.0), (b, 0.0), (b, 18.0), (a, 18.0)]).expect("faixa")
        };
        // Em v (espessura em Y): faixas de h 0 a 18 de v `a` a `b`.
        let em_v = |a: f64, b: f64| {
            Poligono::novo(vec![(0.0, a), (18.0, a), (18.0, b), (0.0, b)]).expect("faixa")
        };
        // Pedaços que se encostam não são fresta; com 0,5 mm de vão, são.
        assert!(!tem_fresta(
            &[em_h(-200.0, 0.0), em_h(-580.0, -200.0)],
            Some(2)
        ));
        assert!(tem_fresta(
            &[em_h(-200.0, 0.0), em_h(-580.0, -200.5)],
            Some(2)
        ));
        // Vão menor que TOL não é fresta.
        assert!(!tem_fresta(
            &[em_h(-200.0, 0.0), em_h(-580.0, -200.0 - TOL / 2.0)],
            Some(2)
        ));
        // Um pedaço dentro de outro não abre vão.
        assert!(!tem_fresta(
            &[em_h(0.0, 100.0), em_h(10.0, 20.0), em_h(50.0, 60.0)],
            Some(2)
        ));
        // A espessura em Y ordena por v; em X não se ordena nada.
        assert!(tem_fresta(&[em_v(0.0, 300.0), em_v(400.0, 418.0)], Some(1)));
        assert!(!tem_fresta(
            &[em_v(0.0, 300.0), em_v(400.0, 418.0)],
            Some(0)
        ));
        assert!(!tem_fresta(&[em_v(0.0, 300.0), em_v(400.0, 418.0)], None));
    }
}
