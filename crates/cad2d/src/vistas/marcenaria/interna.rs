//! Conteúdo de marcenaria: a interna do móvel por trecho (D8, M2). O trecho visto de frente, sem as
//! portas: as linhas que ficam visíveis, o contorno, as frentes de gaveta (tracejadas), os tubos do
//! cabideiro e as cadeias de cotas (vãos, divisórias, prateleiras e gavetas), com a soma fechando no
//! papel. Medida lida das chapas gravadas (`trecho.rs`); a soma se faz em micrômetros.

use std::collections::{BTreeMap, BTreeSet};

use modelo::{ConteudoDaMarcenaria, Id, IdQualquer, LigacaoObjeto, Movel, Papel, Projeto, Uuid};

use super::super::avaliador::{Avaliador, Ponto3, ProjecaoDaVista};
use super::super::construtor::{Construtor, camadas};
use super::super::cotagem::{Classe, PASSO, RECUO, Referencia, Sentido};
use super::super::geo::P;
use super::super::planta::vista_vazia;
use super::super::{CodigoDeAviso, Vista};
use super::baloes::{self, FOLGA_VISIVEL, Folgas, Visao};
use super::cadeia::{cotar_cadeia, cotar_total};
use super::pecas::{Peca, pecas_do_movel};
use super::projecao::{
    ORCAMENTO_DE_COMPARACOES, PlanoDeVista, Quadro, contorno_geral, linhas_visiveis,
};
use super::trecho::{
    Caixa, Ressalvas, caixa, caixa_de, colunas, e_frente, e_horizontal, e_vertical, fora_das_cotas,
    limites_na_altura, limites_na_coluna, pontas, projetar_no_trecho, titulo_do_trecho, tubos, um,
};

/// O desenho da interna do trecho: as linhas, as frentes de gaveta, os tubos, as cotas (com
/// `cotas` ligado) e o título. Sem chapas com corpo no trecho, a vista sai vazia com o aviso.
pub(super) fn gerar(
    mut c: Construtor<'_>,
    projeto: &Projeto,
    movel: Id<Movel>,
    trecho: u8,
) -> Vista {
    let todas = pecas_do_movel(projeto, movel, Some(trecho));
    let puladas = todas.puladas;
    // As frentes (portas e gavetas) não tapam nem cotam; ficam fora de `pecas`.
    let (frentes, pecas): (Vec<Peca>, Vec<Peca>) = todas
        .pecas
        .into_iter()
        .partition(|p| e_frente(&p.chapa.papel));
    let Some(cx) = caixa(&pecas) else {
        c.aviso(
            CodigoDeAviso::MovelSemChapas,
            Some(IdQualquer::de(movel)),
            format!(
                "O trecho {} do móvel não tem chapas com corpo para desenhar.",
                modelo::nome_do_trecho(usize::from(trecho))
            ),
        );
        return vista_vazia(c);
    };
    let lim = caixa_de(pecas.iter()).unwrap_or(cx);
    let base = movel.uuid();
    let escala = c.p.escala_valida();
    let q = Quadro::no_trecho(PlanoDeVista::Frontal);
    // O orçamento é da vista inteira: contorno e linhas gastam do mesmo.
    let mut trabalho = ORCAMENTO_DE_COMPARACOES;
    let mut r = Ressalvas {
        puladas,
        ..Ressalvas::default()
    };

    let (contorno, completo) = contorno_geral(&pecas, &q, &mut trabalho);
    r.estourou |= !completo;
    for (k, (a, b)) in contorno.iter().enumerate() {
        let id = c.id(base, "interna.contorno", k as u32);
        c.linha(id, camadas::MOVEL, *a, *b);
    }
    let linhas = linhas_visiveis(&pecas, &q, &mut trabalho);
    r.estourou |= linhas.orcamento_estourado;
    r.sem_tapar = linhas.sem_tapar.len();
    for (peca, segmentos) in pecas.iter().zip(&linhas.segmentos) {
        for (k, (a, b)) in segmentos.iter().enumerate() {
            let id = c.id(peca.id.uuid(), "interna", k as u32);
            c.linha(id, camadas::CHAPA, *a, *b);
        }
    }
    // A frente de gaveta é o retângulo inteiro (sem tapar), tracejado.
    for f in frentes
        .iter()
        .filter(|f| f.chapa.papel == Papel::FrenteGaveta)
    {
        let (x0, x1, z0, z1) = (f.min[0], f.max[0], f.min[2], f.max[2]);
        let id = c.id(f.id.uuid(), "interna.gaveta", 0);
        c.polilinha(
            id,
            camadas::MOVEL_ACIMA,
            &[(x0, z0), (x1, z0), (x1, z1), (x0, z1)],
            true,
        );
    }
    let (tubos_do_trecho, sem_dado) = tubos(projeto, movel, trecho);
    r.tubos = sem_dado;
    for t in &tubos_do_trecho {
        let id = c.id(t.id.uuid(), "interna.tubo", 0);
        c.polilinha(
            id,
            camadas::CHAPA,
            &[
                (t.min[0], t.min[2]),
                (t.max[0], t.min[2]),
                (t.max[0], t.max[2]),
                (t.min[0], t.max[2]),
            ],
            true,
        );
    }

    // A linha de cota mais funda de baixo, para pôr o título abaixo dela.
    let mut mais_fundo_de_baixo = None;
    if c.p.cotas {
        // Frente de gaveta inclinada também fica sem cota; a porta do canto diagonal não conta.
        r.inclinadas = pecas.iter().filter(|p| fora_das_cotas(p)).count()
            + frentes
                .iter()
                .filter(|f| f.chapa.papel == Papel::FrenteGaveta && !f.alinhada())
                .count();
        let mut av = Avaliador::novo(projeto, c.p);
        let medidas = Medidas {
            q: &q,
            proj: ProjecaoDaVista::DetalheDeMarcenaria {
                movel,
                conteudo: ConteudoDaMarcenaria::Interna { trecho },
            },
            base,
            pecas: &pecas,
            frentes: &frentes,
            caixa: cx,
            lim,
            esc: escala,
        };
        mais_fundo_de_baixo = cotar_embaixo(&mut c, &mut av, &medidas, &mut r);
        cotar_nas_laterais(&mut c, &mut av, &medidas, &mut r);
    }

    // Título abaixo da última linha de cota de baixo (sem cotas: abaixo da peça mais baixa).
    // Com `titulo` desligado, a prancha escreve o nome da janela (decisão 13).
    if c.p.titulo {
        let alt = 2.5 * escala;
        let z0 = em_mm(lim.min[2]);
        let linha_de_baixo = match mais_fundo_de_baixo {
            Some(faixa) => z0 - (RECUO + faixa as f64 * PASSO) * escala,
            None => z0,
        };
        let meio = (f64::from(cx.min[0]) + f64::from(cx.max[0])) / 2000.0;
        let id = c.id(base, "titulo", 0);
        let titulo = titulo_do_trecho(projeto, movel, trecho, "INTERNA");
        c.texto(
            id,
            (meio, linha_de_baixo - 3.0 * alt),
            alt,
            &titulo,
            0.0,
            (1, 0),
        );
    }

    r.avisar(&mut c, movel, "vista interna");
    let cotas = c.fechar_cotas();
    // Os balões saem depois do fechamento das cotas: o que eles evitam já está no desenho.
    let visoes = [Visao::Pecas {
        pecas: &pecas,
        q: &q,
    }];
    let folgas = Folgas {
        tapam: FOLGA_VISIVEL,
        silhueta: FOLGA_VISIVEL,
    };
    let origens = baloes::escrever(&mut c, movel, "vista interna", folgas, &visoes);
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

/// O que as cotas da interna leem: o quadro, a projeção, as peças do trecho (sem as frentes), as
/// caixas (a do trecho e a com os fechamentos) e a escala. Cada função de cota pega daqui.
struct Medidas<'a, 'p> {
    q: &'a Quadro,
    proj: ProjecaoDaVista,
    base: Uuid,
    pecas: &'a [Peca<'p>],
    frentes: &'a [Peca<'p>],
    /// A caixa do trecho: as pontas do total e os vãos a contam.
    caixa: Caixa,
    /// A caixa com os fechamentos: as referências das cadeias ficam fora dela.
    lim: Caixa,
    esc: f64,
}

/// Micrômetros para milímetros.
fn em_mm(v: i32) -> f64 {
    f64::from(v) / 1000.0
}

/// A coordenada Z de baixo do desenho (mm).
fn z0(m: &Medidas) -> f64 {
    em_mm(m.lim.min[2])
}

/// Peças que não dividem a coluna quando cruzam o meio dela: rodapé, base, tampo, travessas e
/// tamponamento. Uma coluna que só elas cruzam ainda é vão.
fn divide_a_coluna(papel: &Papel) -> bool {
    !matches!(
        papel,
        Papel::Rodape
            | Papel::Base
            | Papel::Tampo
            | Papel::TravessaFrontal
            | Papel::TravessaTraseira
            | Papel::Tamponamento
    )
}

/// A peça cruza o meio do vão em X (estrito, como em `limites_na_coluna`). `x_dobro` é o dobro do
/// meio, em µm.
fn cruza_em_x(p: &Peca, x_dobro: i64) -> bool {
    let (a, b) = (i64::from(um(p.min[0])), i64::from(um(p.max[0])));
    2 * a < x_dobro && x_dobro < 2 * b
}

/// Um vão de X (coluna) do trecho, com os valores de Z dos seus cortes e se ele é cheio.
struct Coluna {
    indice: usize,
    a: i32,
    b: i32,
    pontos: Vec<i32>,
    cheia: bool,
}

/// As cadeias de baixo, o total e o arremate lateral, todos na faixa do total. Devolve a faixa mais
/// funda de baixo que saiu (a linha de cota mais baixa), se saiu alguma.
fn cotar_embaixo(
    c: &mut Construtor<'_>,
    av: &mut Avaliador<'_>,
    m: &Medidas,
    r: &mut Ressalvas,
) -> Option<usize> {
    let referencia = Referencia {
        origem: (0.0, z0(m)),
        dir: (1.0, 0.0),
        normal: (0.0, -1.0),
    };
    let verticais: Vec<&Peca> = m.pecas.iter().filter(|p| e_vertical(p)).collect();
    let todas: Vec<&Peca> = m.pecas.iter().collect();
    let listas: [&[&Peca]; 2] = [verticais.as_slice(), todas.as_slice()];
    let mut mais_fundo = None;
    let (cadeias, muitas) = cadeias_horizontais(m.pecas, &m.caixa);
    if muitas {
        r.incompletas = true;
    }
    let mut saiu = 0usize;
    for pontos in &cadeias {
        let Some(extremos) = pontas(av, &m.proj, m.q, &listas, 0, pontos, z0(m)) else {
            r.incompletas = true;
            continue;
        };
        let n = cotar_cadeia(
            c,
            &referencia,
            &extremos,
            Sentido::Horizontal,
            &format!("interna.h.{saiu}"),
            m.base,
            saiu,
            Classe::Detalhe,
        );
        if n > 0 {
            mais_fundo = Some(saiu);
        }
        saiu += 1;
    }
    // O total só com as duas pontas da caixa (as casas são as dele), na faixa seguinte às cadeias.
    match pontas(
        av,
        &m.proj,
        m.q,
        &listas,
        0,
        &[m.caixa.min[0], m.caixa.max[0]],
        z0(m),
    ) {
        Some(extremos) => {
            if cotar_total(
                c,
                &referencia,
                &extremos,
                Sentido::Horizontal,
                "interna.h.total",
                m.base,
                saiu,
                Classe::Total,
            ) > 0
            {
                mais_fundo = Some(saiu);
            }
        }
        None => r.incompletas = true,
    }
    // Arremate lateral: a largura de cada fechamento que está fora da caixa, na faixa do total.
    let fechamentos: Vec<&Peca> = m
        .pecas
        .iter()
        .filter(|p| {
            p.chapa.papel == Papel::Fechamento
                && p.alinhada()
                && p.eixo_da_espessura() == Some(1)
                && (um(p.max[0]) <= m.caixa.min[0] || um(p.min[0]) >= m.caixa.max[0])
        })
        .collect();
    let mut vistos = BTreeSet::new();
    let unicos: Vec<&Peca> = fechamentos
        .into_iter()
        .filter(|p| vistos.insert((um(p.min[0]), um(p.max[0]))))
        .collect();
    for (k, f) in unicos.iter().enumerate() {
        let lista = [*f];
        let listas_f: [&[&Peca]; 1] = [&lista];
        let valores = [um(f.min[0]), um(f.max[0])];
        match pontas(av, &m.proj, m.q, &listas_f, 0, &valores, z0(m)) {
            Some(extremos) => {
                if cotar_cadeia(
                    c,
                    &referencia,
                    &extremos,
                    Sentido::Horizontal,
                    &format!("interna.arremate.{k}"),
                    m.base,
                    saiu,
                    Classe::Total,
                ) > 0
                {
                    mais_fundo = Some(saiu);
                }
            }
            None => r.incompletas = true,
        }
    }
    mais_fundo
}

/// As cadeias horizontais de baixo: uma por par de alturas vizinhas das peças verticais. Sem as de
/// menos de 3 pontos, as iguais a uma anterior e as que são parte estrita de outra. Se sobram mais
/// de 4, ficam as 4 com mais pontos (empate: a mais baixa). Devolve as cadeias de baixo para cima e
/// se sobraram mais de 4.
fn cadeias_horizontais(pecas: &[Peca], cx: &Caixa) -> (Vec<Vec<i32>>, bool) {
    let mut alturas: Vec<i32> = pecas
        .iter()
        .filter(|p| e_vertical(p))
        .flat_map(|p| [um(p.min[2]), um(p.max[2])])
        .collect();
    alturas.sort_unstable();
    alturas.dedup();
    let mut unicas: Vec<Vec<i32>> = Vec::new();
    for par in alturas.windows(2) {
        let pontos = limites_na_altura(pecas, cx, i64::from(par[0]) + i64::from(par[1]));
        if pontos.len() < 3 || unicas.contains(&pontos) {
            continue;
        }
        unicas.push(pontos);
    }
    let mut finais: Vec<Vec<i32>> = Vec::new();
    for (i, a) in unicas.iter().enumerate() {
        let parte_de_outra = unicas
            .iter()
            .enumerate()
            .any(|(j, b)| j != i && a.len() < b.len() && a.iter().all(|x| b.contains(x)));
        if !parte_de_outra {
            finais.push(a.clone());
        }
    }
    if finais.len() <= 4 {
        return (finais, false);
    }
    let mut ordem: Vec<usize> = (0..finais.len()).collect();
    ordem.sort_by_key(|&i| (std::cmp::Reverse(finais[i].len()), i));
    ordem.truncate(4);
    ordem.sort_unstable();
    (ordem.into_iter().map(|i| finais[i].clone()).collect(), true)
}

/// As cotas de um lado: colunas (vãos) à esquerda, à direita e dentro; as gavetas; a altura total e
/// o arremate de cima. Cada cota de fora pega a próxima faixa livre do seu lado; o total vai na
/// faixa seguinte à última da esquerda.
fn cotar_nas_laterais(
    c: &mut Construtor<'_>,
    av: &mut Avaliador<'_>,
    m: &Medidas,
    r: &mut Ressalvas,
) {
    let esc = m.esc;
    let (x0, x1) = (em_mm(m.lim.min[0]), em_mm(m.lim.max[0]));
    let esquerda = Referencia {
        origem: (x0, 0.0),
        dir: (0.0, 1.0),
        normal: (-1.0, 0.0),
    };
    let direita = Referencia {
        origem: (x1, 0.0),
        dir: (0.0, 1.0),
        normal: (1.0, 0.0),
    };
    let mut fora_esq = 0usize;
    let mut fora_dir = 0usize;

    // Colunas: as que saem, e onde saem (ver a regra da coluna cheia em `colunas_que_saem`).
    let vaos = colunas(m.pecas, &m.caixa);
    let infos: Vec<Coluna> = vaos
        .iter()
        .enumerate()
        .map(|(indice, &(a, b))| {
            let x_dobro = i64::from(a) + i64::from(b);
            Coluna {
                indice,
                a,
                b,
                pontos: limites_na_coluna(m.pecas, &m.caixa, x_dobro),
                cheia: m.pecas.iter().any(|p| {
                    e_horizontal(p) && divide_a_coluna(&p.chapa.papel) && cruza_em_x(p, x_dobro)
                }),
            }
        })
        .collect();
    let escolhidas = colunas_que_saem(&infos);
    // Face de peça horizontal que nenhuma cadeia mostra (vão picado em pedaços de até 50 mm, por
    // exemplo). A conta é pelo valor de Z, não pela peça: a mesma altura cotada noutra coluna basta.
    let cotadas: BTreeSet<i32> = escolhidas
        .iter()
        .flat_map(|col| col.pontos.iter().copied())
        .chain([m.caixa.min[2], m.caixa.max[2]])
        .collect();
    if m.pecas
        .iter()
        .filter(|p| e_horizontal(p))
        .flat_map(|p| [um(p.min[2]), um(p.max[2])])
        .any(|z| !cotadas.contains(&z))
    {
        r.incompletas = true;
    }
    let n = escolhidas.len();
    for (k, col) in escolhidas.iter().enumerate() {
        let largura_mm = (i64::from(col.b) - i64::from(col.a)) as f64 / 1000.0;
        if n > 1 && k + 1 == n {
            // Última coluna, com outras antes: fora, à direita.
            let referencia = direita;
            if cota_de_coluna(c, av, m, col, &referencia, x1, fora_dir) {
                fora_dir += 1;
            } else {
                r.incompletas = true;
            }
        } else if k == 0 || largura_mm < 12.0 * esc {
            // Primeira coluna, ou coluna estreita: fora, à esquerda.
            let referencia = esquerda;
            if cota_de_coluna(c, av, m, col, &referencia, x0, fora_esq) {
                fora_esq += 1;
            } else {
                r.incompletas = true;
            }
        } else {
            // Coluna do meio: dentro, com a linha a 5 mm de papel da face esquerda da coluna.
            let xl = em_mm(col.a) + 5.0 * esc;
            let referencia = Referencia {
                origem: (xl + RECUO * esc, 0.0),
                dir: (0.0, 1.0),
                normal: (-1.0, 0.0),
            };
            if !cota_de_coluna(c, av, m, col, &referencia, xl, 0) {
                r.incompletas = true;
            }
        }
    }

    // Gavetas: as frentes alinhadas de mesmo vão em X formam um grupo; cada grupo é uma cadeia.
    let mut grupos: BTreeMap<(i32, i32), Vec<&Peca>> = BTreeMap::new();
    for f in m
        .frentes
        .iter()
        .filter(|f| f.chapa.papel == Papel::FrenteGaveta && f.alinhada())
    {
        grupos
            .entry((um(f.min[0]), um(f.max[0])))
            .or_default()
            .push(f);
    }
    let centro_da_caixa = i64::from(m.caixa.min[0]) + i64::from(m.caixa.max[0]);
    for (k, ((a, b), grupo)) in grupos.iter().enumerate() {
        // Esquerda se o centro do grupo está à esquerda do centro da caixa (igual: direita).
        let a_esquerda = i64::from(*a) + i64::from(*b) < centro_da_caixa;
        let (referencia, alvo) = if a_esquerda {
            (&esquerda, x0)
        } else {
            (&direita, x1)
        };
        let faixa = if a_esquerda {
            &mut fora_esq
        } else {
            &mut fora_dir
        };
        let mut valores: Vec<i32> = grupo
            .iter()
            .flat_map(|p| [um(p.min[2]), um(p.max[2])])
            .collect();
        valores.sort_unstable();
        valores.dedup();
        let lista: Vec<&Peca> = grupo.clone();
        let listas: [&[&Peca]; 1] = [lista.as_slice()];
        match pontas(av, &m.proj, m.q, &listas, 2, &valores, alvo) {
            None => r.incompletas = true,
            Some(extremos) => {
                let papel = format!("interna.gavetas.{k}");
                cotar_cadeia(
                    c,
                    referencia,
                    &extremos,
                    Sentido::Vertical,
                    &papel,
                    m.base,
                    *faixa,
                    Classe::Detalhe,
                );
                let mut usadas = 1;
                if grupo.len() > 1 {
                    cotar_total(
                        c,
                        referencia,
                        &extremos,
                        Sentido::Vertical,
                        &format!("{papel}.total"),
                        m.base,
                        *faixa + 1,
                        Classe::Intermediario,
                    );
                    usadas = 2;
                }
                *faixa += usadas;
            }
        }
    }

    // Altura total: só com as pontas da caixa, na faixa seguinte às da esquerda.
    let horizontais: Vec<&Peca> = m.pecas.iter().filter(|p| e_horizontal(p)).collect();
    let todas: Vec<&Peca> = m.pecas.iter().collect();
    let listas: [&[&Peca]; 2] = [horizontais.as_slice(), todas.as_slice()];
    match pontas(
        av,
        &m.proj,
        m.q,
        &listas,
        2,
        &[m.caixa.min[2], m.caixa.max[2]],
        x0,
    ) {
        Some(extremos) => {
            cotar_total(
                c,
                &esquerda,
                &extremos,
                Sentido::Vertical,
                "interna.v.total",
                m.base,
                fora_esq,
                Classe::Total,
            );
        }
        None => r.incompletas = true,
    }

    // Arremate de cima: a altura de cada fechamento acima da caixa, na faixa da altura total.
    let mut vistos = BTreeSet::new();
    let topos: Vec<&Peca> = m
        .pecas
        .iter()
        .filter(|p| {
            p.chapa.papel == Papel::Fechamento
                && p.alinhada()
                && p.eixo_da_espessura() == Some(1)
                && um(p.min[2]) >= m.caixa.max[2]
        })
        .collect();
    let unicos: Vec<&Peca> = topos
        .into_iter()
        .filter(|p| vistos.insert((um(p.min[2]), um(p.max[2]))))
        .collect();
    for (k, f) in unicos.iter().enumerate() {
        let lista = [*f];
        let listas_f: [&[&Peca]; 1] = [&lista];
        let valores = [um(f.min[2]), um(f.max[2])];
        match pontas(av, &m.proj, m.q, &listas_f, 2, &valores, x0) {
            Some(extremos) => {
                cotar_cadeia(
                    c,
                    &esquerda,
                    &extremos,
                    Sentido::Vertical,
                    &format!("interna.arremate.cima.{k}"),
                    m.base,
                    fora_esq,
                    Classe::Total,
                );
            }
            None => r.incompletas = true,
        }
    }
}

/// As colunas que saem (§5.2 do contrato): com menos de 3 pontos, não. Se alguma coluna é cheia (uma
/// horizontal cruza o meio dela), só saem as cheias. Igual a uma já escolhida antes, não sai.
fn colunas_que_saem(infos: &[Coluna]) -> Vec<&Coluna> {
    let alguma_cheia = infos.iter().any(|c| c.cheia);
    let mut escolhidas: Vec<&Coluna> = Vec::new();
    for col in infos {
        if col.pontos.len() < 3 || (alguma_cheia && !col.cheia) {
            continue;
        }
        if escolhidas.iter().any(|e| e.pontos == col.pontos) {
            continue;
        }
        escolhidas.push(col);
    }
    escolhidas
}

/// A cota de uma coluna na referência e na faixa dadas. `false` se não deu ponta (a cota não sai).
fn cota_de_coluna(
    c: &mut Construtor<'_>,
    av: &mut Avaliador<'_>,
    m: &Medidas,
    col: &Coluna,
    referencia: &Referencia,
    alvo: f64,
    faixa: usize,
) -> bool {
    // Primeiro a peça horizontal da própria coluna (a ponta fica presa nela), depois as outras.
    let da_coluna: Vec<&Peca> = m
        .pecas
        .iter()
        .filter(|p| e_horizontal(p) && cruza_em_x(p, i64::from(col.a) + i64::from(col.b)))
        .collect();
    let horizontais: Vec<&Peca> = m.pecas.iter().filter(|p| e_horizontal(p)).collect();
    let todas: Vec<&Peca> = m.pecas.iter().collect();
    let listas: [&[&Peca]; 3] = [
        da_coluna.as_slice(),
        horizontais.as_slice(),
        todas.as_slice(),
    ];
    let Some(extremos) = pontas(av, &m.proj, m.q, &listas, 2, &col.pontos, alvo) else {
        return false;
    };
    cotar_cadeia(
        c,
        referencia,
        &extremos,
        Sentido::Vertical,
        &format!("interna.v.{}", col.indice),
        m.base,
        faixa,
        Classe::Detalhe,
    );
    true
}

/// O desenho da projeção de uma ligação de cota na interna: só chapa projeta (no quadro reto do
/// trecho); o móvel e as outras tabelas ficam sem ponto e a ligação é mantida.
pub(super) fn projetar(
    av: &mut Avaliador<'_>,
    movel: Id<Movel>,
    trecho: u8,
    l: &LigacaoObjeto,
    p: &Ponto3,
) -> Option<P> {
    projetar_no_trecho(av, movel, trecho, PlanoDeVista::Frontal, l, p)
}
