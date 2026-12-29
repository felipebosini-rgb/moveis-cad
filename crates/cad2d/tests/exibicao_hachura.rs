//! Hachura na exibição (etapa 2, parte B): padrão e sólida com ilhas, as linhas do AutoCAD
//! (`cad12` explodido), o teto de densidade, as ilhas que encostam na borda e o tempo de
//! muitas ilhas. Portado de `TTesteExibicao` do original em Pascal (base 4bdf0eb).

mod comum;

use std::time::Instant;

use cad2d::documento::{
    BordaHachura, ContornoHachura, Documento2D, Entidade2D, Forma2D, Hachura, Polilinha, Ponto2D,
    VerticePoli,
};
use cad2d::exibicao::{
    Exibicao, FormaPrimitiva, OpcoesExibicao, TETO_DE_TRABALHO_DE_HACHURA, TETO_LINHAS_HACHURA,
    TipoPrimitiva,
};
use comum::vista::*;
use comum::*;

fn hachura_em(d: &mut Documento2D, h: Hachura) {
    d.modelo.push(Entidade2D::nova(Forma2D::Hachura(h)));
}

fn quadrado(x0: f64, y0: f64, x1: f64, y1: f64) -> Polilinha {
    let mut p = Polilinha::default();
    p.acrescentar(x0, y0, 0.0);
    p.acrescentar(x1, y0, 0.0);
    p.acrescentar(x1, y1, 0.0);
    p.acrescentar(x0, y1, 0.0);
    p.fechada = true;
    p
}

fn area_do_anel(p: &[Ponto2D]) -> f64 {
    let mut s = 0.0;
    for i in 0..p.len() {
        let j = (i + 1) % p.len();
        s += p[i].x * p[j].y - p[j].x * p[i].y;
    }
    s.abs() / 2.0
}

/// Quantos anéis tem o polígono da hachura sólida na tela e a soma das áreas deles.
fn aneis_da_solida(estilo: i32, quadrados: &[&[f64]]) -> (usize, f64) {
    let mut h = Hachura::default();
    h.definir_solida();
    h.estilo = estilo;
    for (k, q) in quadrados.iter().enumerate() {
        let mut pl = Polilinha::default();
        for par in q.as_chunks::<2>().0 {
            pl.acrescentar(par[0], par[1], 0.0);
        }
        pl.fechada = true;
        h.acrescentar_polilinha(&pl, k == 0);
    }
    let mut d = Documento2D::novo();
    hachura_em(&mut d, h);
    let x = montar(&d);
    let mut aneis = 0;
    let mut area = 0.0;
    for p in &x.primitivas {
        if let FormaPrimitiva::Poligono {
            pontos,
            inicio_aneis,
        } = &p.forma
        {
            let inicios: Vec<usize> = if inicio_aneis.is_empty() {
                vec![0]
            } else {
                inicio_aneis.clone()
            };
            aneis = inicios.len();
            for (a, &i0) in inicios.iter().enumerate() {
                let i1 = inicios.get(a + 1).copied().unwrap_or(pontos.len());
                area += area_do_anel(&pontos[i0..i1]);
            }
        }
    }
    (aneis, area)
}

// Pascal: TTesteExibicao.HachurasDoAutoCadCad12
// Hachuras do cad12 (AutoCAD 2020): as linhas do programa contra as que o próprio AutoCAD gerou
// ao explodir as hachuras (EXPLODE), pontas a 0,001 mm. Cada linha de um lado precisa achar a
// sua do outro.
#[test]
fn hachuras_do_autocad_cad12() {
    const TOL_PONTA: f64 = 0.001;
    let d = doc("autocad-2020-cad12-r2018.dxf");
    let exp = doc("autocad-2020-cad12-explodido-r2018.dxf");
    let x = montar(&d);
    let mut prog: Vec<(Ponto2D, Ponto2D)> = Vec::new();
    for p in &x.primitivas {
        if let FormaPrimitiva::Segmento { a, b } = &p.forma
            && &*p.camada == "HACH"
        {
            prog.push((*a, *b));
        }
    }
    let mut acad: Vec<(Ponto2D, Ponto2D)> = Vec::new();
    for e in &exp.modelo {
        if let Forma2D::Linha(l) = &e.forma
            && e.comuns.camada == "HACH"
        {
            acad.push((
                Ponto2D::novo(l.inicio.x, l.inicio.y),
                Ponto2D::novo(l.fim.x, l.fim.y),
            ));
        }
    }
    assert!(acad.len() > 2000, "linhas do AutoCAD: {}", acad.len());
    let perto = |p: Ponto2D, q: Ponto2D| perto_tol(p, q.x, q.y, TOL_PONTA);
    let igual = |a: &(Ponto2D, Ponto2D), b: &(Ponto2D, Ponto2D)| {
        (perto(a.0, b.0) && perto(a.1, b.1)) || (perto(a.0, b.1) && perto(a.1, b.0))
    };
    let mut usado_p = vec![false; prog.len()];
    let mut usado_a = vec![false; acad.len()];
    let mut achadas = 0;
    for (j, a) in acad.iter().enumerate() {
        if let Some(k) = (0..prog.len()).find(|&k| !usado_p[k] && igual(&prog[k], a)) {
            usado_p[k] = true;
            usado_a[j] = true;
            achadas += 1;
        }
    }
    let txt =
        |(a, b): &(Ponto2D, Ponto2D)| format!("({:.4},{:.4})-({:.4},{:.4}) ", a.x, a.y, b.x, b.y);
    let faltam: Vec<String> = (0..acad.len())
        .filter(|&j| !usado_a[j])
        .take(12)
        .map(|j| txt(&acad[j]))
        .collect();
    let sobram: Vec<String> = (0..prog.len())
        .filter(|&k| !usado_p[k])
        .take(12)
        .map(|k| txt(&prog[k]))
        .collect();
    assert_eq!(
        achadas,
        acad.len(),
        "AutoCAD {}, programa {}; faltam {}: {faltam:?}; sobram {}: {sobram:?}",
        acad.len(),
        prog.len(),
        acad.len() - achadas,
        prog.len() - achadas
    );
    assert!(sobram.is_empty(), "sobras: {sobram:?}");
    // A sólida (SOLID, estilo normal, 3 contornos) vira um polígono de 3 anéis.
    let solidas: Vec<_> = x
        .primitivas
        .iter()
        .filter(|p| matches!(p.forma, FormaPrimitiva::Poligono { .. }) && &*p.camada == "HACH")
        .collect();
    assert_eq!(solidas.len(), 1, "uma sólida");
    let FormaPrimitiva::Poligono { inicio_aneis, .. } = &solidas[0].forma else {
        unreachable!()
    };
    assert_eq!(inicio_aneis.len(), 3, "anéis");
}

// Pascal: TTesteExibicao.HachuraDensaDemaisTemTeto
// Padrão do usuário com espaçamento 0,01 num quadrado de 100 m: seriam 10 milhões de linhas.
// Desenha no máximo o teto e avisa.
#[test]
fn hachura_densa_demais_tem_teto() {
    let mut d = Documento2D::novo();
    let mut h = Hachura::default();
    h.definir_usuario(0.0, 0.01, false);
    h.acrescentar_polilinha(&quadrado(0.0, 0.0, 100_000.0, 100_000.0), true);
    hachura_em(&mut d, h);
    let t0 = Instant::now();
    let x = montar(&d);
    assert!(x.quantidade() > 0, "alguma linha");
    assert!(x.quantidade() <= TETO_LINHAS_HACHURA, "no máximo o teto");
    assert!(
        x.avisos.iter().any(|a| a.contains("denso demais")),
        "aviso de denso demais: {:?}",
        x.avisos
    );
    assert!(t0.elapsed().as_secs() < 20, "o teto também limita o tempo");
}

// Pascal: TTesteExibicao.IlhaQueEncostaNaBorda
// Ilha encostada na borda de fora, com o 1º pedaço sobre ela: o ponto do meio desse pedaço cai
// na borda e a regra antiga dava "fora" (nível 0). Pela contagem de aninhamento a ilha é nível
// 1. Estilo 2 (ignorar ilhas): só o de fora. Estilo 0: os dois. Ilhas soltas continuam como
// antes.
#[test]
fn ilha_que_encosta_na_borda() {
    let fora = [0.0, 0.0, 10.0, 0.0, 10.0, 10.0, 0.0, 10.0];
    let encostada = [10.0, 0.0, 10.0, 5.0, 5.0, 5.0, 5.0, 0.0];
    let solta = [2.0, 6.0, 4.0, 6.0, 4.0, 8.0, 2.0, 8.0];
    let (n, area) = aneis_da_solida(2, &[&fora, &encostada]);
    assert_eq!(n, 1, "estilo 2: a encostada é ilha");
    // A regra antiga também dava 1 anel, mas o errado: o meio do 1º pedaço do de fora, (5, 0),
    // cai no canto da encostada e contava "dentro"; ficava a encostada (área 25) no lugar do de
    // fora (100).
    perto(100.0, area, 1e-6); // estilo 2: fica o de fora
    assert_eq!(
        aneis_da_solida(0, &[&fora, &encostada]).0,
        2,
        "estilo 0: todos"
    );
    assert_eq!(
        aneis_da_solida(2, &[&fora, &solta]).0,
        1,
        "estilo 2 com ilha solta"
    );
    assert_eq!(
        aneis_da_solida(1, &[&fora, &solta]).0,
        2,
        "estilo 1 com ilha solta"
    );
    // Ordem trocada (a ilha antes): a contagem não depende da ordem.
    let (n, area) = aneis_da_solida(2, &[&encostada, &fora]);
    assert_eq!(n, 1, "estilo 2, ilha primeiro");
    perto(100.0, area, 1e-6); // estilo 2, ilha primeiro: fica o de fora
}

// Pascal: TTesteExibicao.IlhaDeNivelDoisQueEncosta
// Três níveis com estilo 1 (externo: nível 0 e 1). A de nível 2 encosta na borda das outras duas
// pelo 1º pedaço (x = 10): a regra antiga a punha no nível 0 e desenhava 3 anéis; agora fica
// fora, 2 anéis.
#[test]
fn ilha_de_nivel_dois_que_encosta() {
    let fora = [0.0, 0.0, 10.0, 0.0, 10.0, 10.0, 0.0, 10.0];
    let meio = [10.0, 0.0, 10.0, 5.0, 5.0, 5.0, 5.0, 0.0];
    let dentro = [10.0, 1.0, 10.0, 2.0, 8.0, 2.0, 8.0, 1.0];
    assert_eq!(
        aneis_da_solida(1, &[&fora, &meio, &dentro]).0,
        2,
        "estilo 1: nível 0 e 1"
    );
    assert_eq!(
        aneis_da_solida(2, &[&fora, &meio, &dentro]).0,
        1,
        "estilo 2: só o de fora"
    );
    assert_eq!(
        aneis_da_solida(0, &[&fora, &meio, &dentro]).0,
        3,
        "estilo 0: todos"
    );
    // Dois contornos iguais: o de depois fica dentro do de antes (desempate).
    assert_eq!(aneis_da_solida(2, &[&fora, &fora]).0, 1, "iguais, estilo 2");
}

/// Hachura sólida com o contorno de fora e `n` círculos soltos; `(anéis, milissegundos)`.
fn montar_ilhas_circulares(n: usize, estilo: i32) -> (usize, f64) {
    let mut h = Hachura::default();
    h.definir_solida();
    h.estilo = estilo;
    h.acrescentar_polilinha(&quadrado(-10.0, -10.0, 1000.0, 1000.0), true);
    for k in 0..n {
        h.acrescentar_circulo(
            Ponto2D::novo(10.0 + 20.0 * (k % 45) as f64, 10.0 + 20.0 * (k / 45) as f64),
            5.0,
            false,
        );
    }
    let mut d = Documento2D::novo();
    hachura_em(&mut d, h);
    let t0 = Instant::now();
    let x = montar(&d);
    let ms = t0.elapsed().as_secs_f64() * 1000.0;
    let aneis = x
        .primitivas
        .iter()
        .filter_map(|p| match &p.forma {
            FormaPrimitiva::Poligono { inicio_aneis, .. } => Some(inicio_aneis.len().max(1)),
            _ => None,
        })
        .max()
        .unwrap_or(0);
    (aneis, ms)
}

// Pascal: TTesteExibicao.MuitasIlhasCirculares
// Revisão da etapa 13: muitas ilhas soltas não podem travar a montagem (cada par de contornos
// testava todos os pontos contra todos os lados: 100 ilhas levavam 12 s e 500 não terminavam em
// 3 min). Estilo 1 (nível 0 e 1) com o contorno de fora e N círculos soltos: N + 1 anéis;
// estilo 2: 1 anel. Os limites são os do Pascal (2 s para 500, 8 s para 100 e 1000), folgados
// para não falhar em máquina lenta nem em compilação sem otimização; os tempos reais saem no
// relatório (`docs/cad2d-rastreio.md`). O Pascal media (compilado, máquina do
// desenvolvimento) 0 a 15 ms com 100, 16 a 32 ms com 500 e 62 ms com 1000.
#[test]
fn muitas_ilhas_circulares() {
    for n in [100usize, 500, 1000] {
        let (aneis, ms) = montar_ilhas_circulares(n, 1);
        assert_eq!(aneis, n + 1, "{n} ilhas, estilo 1: anéis");
        eprintln!("  [tempo] {n} ilhas circulares, estilo 1: {ms:.2} ms");
        let limite = if n == 500 { 2000.0 } else { 8000.0 };
        assert!(
            ms < limite,
            "{n} ilhas montam em menos de {limite} ms (levou {ms} ms)"
        );
    }
    assert_eq!(
        montar_ilhas_circulares(500, 2).0,
        1,
        "500 ilhas, estilo 2: só o de fora"
    );
    assert_eq!(
        montar_ilhas_circulares(500, 0).0,
        501,
        "500 ilhas, estilo 0: todos"
    );
}

/// `n` círculos concêntricos (raio de 10 em 10), cada um um contorno da hachura sólida.
fn aneis_concentricos(n: usize, estilo: i32) -> (usize, f64) {
    let mut h = Hachura::default();
    h.definir_solida();
    h.estilo = estilo;
    for k in 0..n {
        h.acrescentar_circulo(Ponto2D::novo(0.0, 0.0), 10.0 * (n - k) as f64, k == 0);
    }
    let mut d = Documento2D::novo();
    hachura_em(&mut d, h);
    let t0 = Instant::now();
    let x = montar(&d);
    let ms = t0.elapsed().as_secs_f64() * 1000.0;
    let aneis = x
        .primitivas
        .iter()
        .filter_map(|p| match &p.forma {
            FormaPrimitiva::Poligono { inicio_aneis, .. } => Some(inicio_aneis.len().max(1)),
            _ => None,
        })
        .max()
        .unwrap_or(0);
    (aneis, ms)
}

// Anéis concêntricos (a conta de aninhamento mais cara: cada contorno está dentro de todos os de
// fora; círculos de raio 10 a 5000 com a tolerância padrão têm até 1750 lados). Estilo 1: só os dois de fora; estilo 2: só o de fora; estilo 0: todos (sem conta de
// nível). O Pascal não tinha medida para este caso (sem compilador à mão): o limite é o mesmo
// folgado das ilhas.
#[test]
fn aneis_concentricos_tem_tempo_razoavel() {
    for n in [100usize, 300, 500] {
        let (aneis, ms) = aneis_concentricos(n, 1);
        assert_eq!(aneis, 2, "{n} anéis concêntricos, estilo 1");
        eprintln!("  [tempo] {n} anéis concêntricos (círculos), estilo 1: {ms:.2} ms");
        assert!(ms < 8000.0, "{n} anéis: {ms:.2} ms");
        let (aneis, ms) = aneis_concentricos(n, 2);
        assert_eq!(aneis, 1, "{n} anéis concêntricos, estilo 2");
        eprintln!("  [tempo] {n} anéis concêntricos (círculos), estilo 2: {ms:.2} ms");
        assert!(ms < 8000.0, "{n} anéis: {ms:.2} ms");
        assert_eq!(aneis_concentricos(n, 0).0, n, "estilo 0: todos");
    }
}

// ---- Padrões (o original só os conferia contra o AutoCAD, no cad12) ----

fn tracos_da(d: &Documento2D) -> Vec<(Ponto2D, Ponto2D)> {
    segmentos(&montar(d))
}

#[test]
fn padrao_do_usuario_horizontal_num_quadrado() {
    let mut d = Documento2D::novo();
    let mut h = Hachura::default();
    h.definir_usuario(0.0, 1.0, false);
    h.acrescentar_polilinha(&quadrado(0.0, 0.0, 10.0, 10.0), true);
    hachura_em(&mut d, h);
    let t = tracos_da(&d);
    // As retas de y = 0 e y = 10 correm sobre a borda e não são desenhadas (como o AutoCAD):
    // restam as de 1 a 9.
    assert_eq!(t.len(), 9, "{t:?}");
    for (a, b) in &t {
        perto(a.y, b.y, 1e-9);
        perto(10.0, (b.x - a.x).abs(), 1e-9);
    }
}

#[test]
fn ilha_do_padrao_parte_a_linha() {
    let mut d = Documento2D::novo();
    let mut h = Hachura::default();
    h.definir_usuario(0.0, 1.0, false);
    h.acrescentar_polilinha(&quadrado(0.0, 0.0, 10.0, 10.0), true);
    h.acrescentar_polilinha(&quadrado(4.0, 4.0, 6.0, 6.0), false);
    hachura_em(&mut d, h);
    let t = tracos_da(&d);
    // A ilha (4 a 6) corta a linha em y = 5 em dois trechos: 0..4 e 6..10. As linhas em y = 4 e
    // y = 6 correm sobre a borda da ilha: o trecho dentro da ilha não é desenhado e o de fora
    // (0..4 e 6..10) fica. Total: 9 retas, a de y = 5 dividida (+1), as de y = 4 e 6 divididas
    // (+2).
    let em = |y: f64| t.iter().filter(|(a, _)| (a.y - y).abs() < 1e-9).count();
    assert_eq!(em(5.0), 2, "{t:?}");
    assert_eq!(em(3.0), 1);
    assert_eq!(em(7.0), 1);
    assert_eq!(em(4.0), 2, "{t:?}");
    assert_eq!(em(6.0), 2, "{t:?}");
}

#[test]
fn padrao_cruzado_e_inclinado() {
    let mut d = Documento2D::novo();
    let mut h = Hachura::default();
    h.definir_usuario(45.0, 2.0, true);
    h.acrescentar_polilinha(&quadrado(0.0, 0.0, 20.0, 20.0), true);
    hachura_em(&mut d, h);
    let t = tracos_da(&d);
    assert!(t.len() > 10, "{}", t.len());
    // Todas as retas têm 45 ou 135 graus (ou -45).
    for (a, b) in &t {
        let ang = (b.y - a.y).atan2(b.x - a.x).to_degrees().rem_euclid(180.0);
        assert!(
            (ang - 45.0).abs() < 1e-6 || (ang - 135.0).abs() < 1e-6,
            "ângulo {ang}"
        );
        // Dentro do quadrado.
        for p in [a, b] {
            assert!(p.x >= -1e-9 && p.x <= 20.0 + 1e-9 && p.y >= -1e-9 && p.y <= 20.0 + 1e-9);
        }
    }
}

#[test]
fn contorno_circular_recorta_o_padrao() {
    let mut d = Documento2D::novo();
    let mut h = Hachura::default();
    h.definir_usuario(0.0, 1.0, false);
    h.acrescentar_circulo(Ponto2D::novo(0.0, 0.0), 10.0, true);
    hachura_em(&mut d, h);
    let t = tracos_da(&d);
    // Retas de y = -9 a 9 (as de ±10 tangenciam o círculo e não têm comprimento).
    assert!(t.len() >= 19, "{}", t.len());
    for (a, b) in &t {
        let meio = Ponto2D::novo((a.x + b.x) / 2.0, (a.y + b.y) / 2.0);
        assert!(meio.x.hypot(meio.y) <= 10.0 + 1e-6);
        // As pontas estão no círculo.
        perto(10.0, a.x.hypot(a.y), 1e-6);
        perto(10.0, b.x.hypot(b.y), 1e-6);
    }
}

#[test]
fn contorno_de_arco_com_bojo_e_borda_de_linha() {
    // Meio círculo: bordas de arco e de linha (não polilinha).
    let mut h = Hachura::default();
    h.definir_usuario(0.0, 1.0, false);
    h.contornos.push(ContornoHachura {
        flags: 1,
        vertices: Vec::new(),
        fechado: false,
        bordas: vec![
            BordaHachura::Arco {
                centro: Ponto2D::novo(0.0, 0.0),
                raio: 10.0,
                angulo_inicio: 0.0,
                angulo_fim: 180.0,
                anti_horario: true,
            },
            BordaHachura::Linha {
                inicio: Ponto2D::novo(-10.0, 0.0),
                fim: Ponto2D::novo(10.0, 0.0),
            },
        ],
    });
    let mut d = Documento2D::novo();
    hachura_em(&mut d, h);
    let t = tracos_da(&d);
    assert_eq!(
        t.len(),
        9,
        "retas de 1 a 9 (a de 0 corre sobre a borda): {}",
        t.len()
    );
    for (a, b) in &t {
        assert!(a.y > 0.5 && (a.y - b.y).abs() < 1e-9);
    }
    // Polilinha com bojo (meia lua).
    let mut pl = Polilinha::default();
    pl.vertices.push(VerticePoli::novo(-10.0, 0.0, -1.0));
    pl.vertices.push(VerticePoli::novo(10.0, 0.0, 0.0));
    pl.fechada = true;
    let mut h = Hachura::default();
    h.definir_usuario(0.0, 1.0, false);
    h.acrescentar_polilinha(&pl, true);
    let mut d = Documento2D::novo();
    hachura_em(&mut d, h);
    let t = tracos_da(&d);
    assert_eq!(t.len(), 9, "meia lua do bojo: {}", t.len());
}

#[test]
fn padrao_com_tracos_e_pontos() {
    use cad2d::documento::LinhaPadrao;
    let mut h = Hachura {
        solida: false,
        nome_padrao: "TRACEJADO".into(),
        linhas: vec![LinhaPadrao {
            angulo: 0.0,
            base: Ponto2D::novo(0.0, 0.0),
            deslocamento: Ponto2D::novo(0.0, 5.0),
            tracos: vec![2.0, -1.0, 0.0, -1.0],
        }],
        ..Hachura::default()
    };
    h.acrescentar_polilinha(&quadrado(0.0, 0.0, 12.0, 8.0), true);
    let mut d = Documento2D::novo();
    hachura_em(&mut d, h);
    let t = tracos_da(&d);
    // Uma reta (y = 5; a de y = 0 e y = 10 caem fora ou sobre a borda): período 4 = traço 2,
    // espaço 1, ponto, espaço 1. Em 12: 3 períodos = 3 traços e 3 pontos.
    let traços = t.iter().filter(|(a, b)| a != b).count();
    let pontos = t.iter().filter(|(a, b)| a == b).count();
    assert_eq!(traços, 3, "{t:?}");
    assert_eq!(pontos, 3, "{t:?}");
}

#[test]
fn espacamento_zero_e_so_espaco_nao_desenham_e_avisam() {
    use cad2d::documento::LinhaPadrao;
    for (desloc, tracos, texto) in [
        (Ponto2D::novo(0.0, 0.0), vec![], "sem espaçamento"),
        (Ponto2D::novo(0.0, 1.0), vec![-2.0], "só com espaços"),
        (Ponto2D::novo(0.0, 1.0), vec![0.0, 0.0], "comprimento zero"),
    ] {
        let mut h = Hachura {
            solida: false,
            linhas: vec![LinhaPadrao {
                angulo: 0.0,
                base: Ponto2D::default(),
                deslocamento: desloc,
                tracos,
            }],
            ..Hachura::default()
        };
        h.acrescentar_polilinha(&quadrado(0.0, 0.0, 10.0, 10.0), true);
        let mut d = Documento2D::novo();
        hachura_em(&mut d, h);
        let x = montar(&d);
        assert_eq!(x.quantos(TipoPrimitiva::Segmento), 0, "{texto}");
        assert!(
            x.avisos.iter().any(|a| a.contains(texto)),
            "{texto}: {:?}",
            x.avisos
        );
    }
}

#[test]
fn hachura_degenerada_nao_trava() {
    // Contornos de um ponto, de dois, com NaN, raio zero, sem linhas.
    let mut d = Documento2D::novo();
    let mut h = Hachura::default();
    h.definir_usuario(30.0, 1.0, true);
    let mut p1 = Polilinha::default();
    p1.acrescentar(1.0, 1.0, 0.0);
    h.acrescentar_polilinha(&p1, true);
    let mut p2 = Polilinha::default();
    p2.acrescentar(0.0, 0.0, 0.0);
    p2.acrescentar(5.0, 0.0, 0.0);
    h.acrescentar_polilinha(&p2, false);
    h.acrescentar_circulo(Ponto2D::new_zero(), 0.0, false);
    hachura_em(&mut d, h);
    let x = montar(&d);
    assert_eq!(x.quantos(TipoPrimitiva::Poligono), 0);
    let _ = OpcoesExibicao::default();
    let _ = Exibicao::nova();
}

trait Zero {
    fn new_zero() -> Ponto2D;
}

impl Zero for Ponto2D {
    fn new_zero() -> Ponto2D {
        Ponto2D::novo(0.0, 0.0)
    }
}

// ---------------------------------------------------------------------------------------
// Revisão do PR 32, achado I4: o tempo do padrão era (retas x pedaços do contorno). Cada reta
// olhava todos os pedaços do laço que ela alcançava: 10 mil lados com espaçamento 0,01 levavam
// 1 s e 50 mil lados 14,5 s em release (sonda s12). Agora as retas da família varrem os pedaços
// em ordem (cada reta só olha os que ela cruza) e há um teto de trabalho.
// ---------------------------------------------------------------------------------------

/// Polilinha fechada de `n` lados num círculo de raio `r` (centro na origem).
fn poligono_regular(n: usize, r: f64) -> Polilinha {
    let mut p = Polilinha {
        fechada: true,
        ..Polilinha::default()
    };
    for k in 0..n {
        let a = std::f64::consts::TAU * k as f64 / n as f64;
        p.acrescentar(r * a.cos(), r * a.sin(), 0.0);
    }
    p
}

fn limite_de_tempo(release_s: u64, debug_s: u64) -> std::time::Duration {
    std::time::Duration::from_secs(if cfg!(debug_assertions) {
        debug_s
    } else {
        release_s
    })
}

#[test]
fn padrao_denso_em_contorno_de_muitos_lados_nao_e_linhas_vezes_pedacos() {
    for n in [10_000usize, 50_000] {
        let mut h = Hachura::default();
        h.definir_usuario(0.0, 0.01, false);
        h.acrescentar_polilinha(&poligono_regular(n, 1000.0), true);
        let mut d = Documento2D::novo();
        hachura_em(&mut d, h);
        let t0 = Instant::now();
        let x = montar(&d);
        let decorrido = t0.elapsed();
        // Chega ao teto de linhas (200 mil retas caberiam no contorno) e avisa.
        assert_eq!(x.quantidade(), TETO_LINHAS_HACHURA, "{n} lados");
        assert!(
            x.avisos.iter().any(|a| a.contains("denso demais")),
            "{n} lados: {:?}",
            x.avisos
        );
        eprintln!("  [tempo] padrão 0,01 em {n} lados: {decorrido:?}");
        // Antes: 1 s (10 mil lados) e 14,5 s (50 mil) em release.
        assert!(
            decorrido < limite_de_tempo(3, 30),
            "{n} lados: {decorrido:?}"
        );
    }
}

// O mesmo contorno com espaçamento negativo (as retas vêm em ordem decrescente) dá as mesmas
// retas: a varredura vale nos dois sentidos.
#[test]
fn padrao_com_espacamento_negativo_da_as_mesmas_retas() {
    let comprimento = |esp: f64| {
        let mut h = Hachura::default();
        h.definir_usuario(30.0, esp, false);
        h.acrescentar_polilinha(&poligono_regular(500, 100.0), true);
        h.acrescentar_circulo(Ponto2D::novo(10.0, 5.0), 30.0, false);
        let mut d = Documento2D::novo();
        hachura_em(&mut d, h);
        let x = montar(&d);
        let total: f64 = segmentos(&x)
            .iter()
            .map(|(a, b)| (b.x - a.x).hypot(b.y - a.y))
            .sum();
        (x.quantidade(), total)
    };
    let (n_mais, c_mais) = comprimento(5.0);
    let (n_menos, c_menos) = comprimento(-5.0);
    assert!(n_mais > 30, "{n_mais}");
    assert_eq!(n_mais, n_menos);
    assert!(
        (c_mais - c_menos).abs() < 1e-6 * c_mais,
        "{c_mais} {c_menos}"
    );
}

// Teto de trabalho: passando dele, as retas que faltam não são feitas e há aviso (nunca laço
// longo). Aqui com o teto baixo para o corte acontecer; o padrão está em
// `TETO_DE_TRABALHO_DE_HACHURA` (20 milhões de visitas).
#[test]
fn padrao_com_trabalho_demais_corta_com_aviso() {
    assert_eq!(TETO_DE_TRABALHO_DE_HACHURA, 20_000_000);
    let mut h = Hachura::default();
    h.definir_usuario(0.0, 1.0, false);
    h.acrescentar_polilinha(&poligono_regular(2_000, 1000.0), true);
    let mut d = Documento2D::novo();
    hachura_em(&mut d, h);
    let completo = montar(&d);
    assert!(completo.quantidade() > 1_000, "{}", completo.quantidade());
    assert!(
        !completo
            .avisos
            .iter()
            .any(|a| a.contains("trabalho demais")),
        "{:?}",
        completo.avisos
    );
    let o = OpcoesExibicao {
        teto_de_trabalho_de_hachura: 300,
        ..OpcoesExibicao::default()
    };
    let t0 = Instant::now();
    let x = Exibicao::montar(&d, &o);
    assert!(t0.elapsed() < limite_de_tempo(2, 10));
    assert!(
        x.quantidade() > 10 && x.quantidade() < completo.quantidade() / 2,
        "{} de {}",
        x.quantidade(),
        completo.quantidade()
    );
    assert!(
        x.avisos.iter().any(|a| a.contains("trabalho demais")),
        "{:?}",
        x.avisos
    );
}
