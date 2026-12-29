//! Juntar, sorteio com prova independente (contrato 2E-4b): S1 duas caixas, S2 caixa com furo passante, S3 três caixas
//! em sequência e S4 caixa girada. Nas S1 a S3 a prova é uma grade de cubinhos de 0,05 m, feita aqui sem nada do
//! `juntar`. Medidas inventadas. Unidade do sorteio: o cubinho, 0,05 m.

use std::collections::{BTreeMap, BTreeSet};
use std::time::{Duration, Instant};

use glam::{DMat4, DVec3};
use modelo_livre::desenho;
use modelo_livre::juntar::{ErroJuntar, chamadas_da_nova, zerar_chamadas_da_nova};
use modelo_livre::peca_fechada::{area_pelo_contorno, conferir};
use modelo_livre::puxar::puxar;
use modelo_livre::transformar::transformar;
use modelo_livre::{AlvoRef, ModeloLivre};
use sketchcraft::model::Id;

#[path = "comum/nos_dois_caminhos.rs"]
mod nos_dois_caminhos;

use nos_dois_caminhos::{juntar, juntar_ate_com_a_nova};

/// Lado do cubinho (m): todo lado e toda posição do sorteio é múltiplo dele.
const PASSO_M: f64 = 0.05;
/// Volume (m³) de um cubinho.
const CUBINHO_M3: f64 = 0.000125;
/// A quantidade de casos de cada prova não depende do relógio: 500 em debug e 10 mil em release.
const PARES: usize = if cfg!(debug_assertions) { 500 } else { 10_000 };

const SEMENTE_S1: u64 = 0x2E4_0001;
const SEMENTE_S2: u64 = 0x2E4_0002;
const SEMENTE_S3: u64 = 0x2E4_0003;
const SEMENTE_S4: u64 = 0x2E4_0004;

/// Gerador xorshift64, com semente fixa (o mesmo de `puxar.rs`).
struct Sorte(u64);

impl Sorte {
    fn nova(semente: u64) -> Self {
        let mut s = Sorte(semente);
        // os primeiros números de uma semente pequena são fracos: descarta alguns
        for _ in 0..16 {
            s.prox();
        }
        s
    }

    fn prox(&mut self) -> u64 {
        let mut x = self.0;
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        self.0 = x;
        x
    }

    /// Número em [0, n).
    fn ate(&mut self, n: u64) -> u64 {
        self.prox() % n
    }
}

/// Uma caixa na grade: canto mínimo `o` e lados `l`, em cubinhos. Com `furo`, tira o miolo central de X e Y (passante).
#[derive(Clone, Copy, Debug)]
struct Caixa {
    o: [i64; 3],
    l: [i64; 3],
    furo: bool,
}

/// Um cubinho da grade, pelo canto mínimo.
type Cubo = [i64; 3];

fn p(x: f64, y: f64, z: f64) -> DVec3 {
    DVec3::new(x, y, z)
}

fn metros(u: i64) -> f64 {
    u as f64 * PASSO_M
}

fn descreve(caixas: &[Caixa]) -> String {
    let partes: Vec<String> = caixas
        .iter()
        .map(|c| {
            let furo = if c.furo { ", com furo" } else { "" };
            format!("caixa o={:?} l={:?}{furo}", c.o, c.l)
        })
        .collect();
    format!("{} (unidade 0,05 m)", partes.join("; "))
}

/// Caixa com lados de 1 a 6 cubinhos (0,05 a 0,30 m) e canto de 0 a 7 cubinhos (0 a 0,35 m).
fn caixa_sorteada(r: &mut Sorte) -> Caixa {
    let o = [0, 1, 2].map(|_| r.ate(8) as i64);
    let l = [0, 1, 2].map(|_| 1 + r.ate(6) as i64);
    Caixa { o, l, furo: false }
}

fn gera_s1(r: &mut Sorte) -> Vec<Caixa> {
    vec![caixa_sorteada(r), caixa_sorteada(r)]
}

/// S2: a primeira caixa tem 0,2 ou 0,4 em X e Y, e furo passante com a metade central desses lados.
fn gera_s2(r: &mut Sorte) -> Vec<Caixa> {
    let mut a = caixa_sorteada(r);
    a.l[0] = if r.ate(2) == 0 { 4 } else { 8 };
    a.l[1] = if r.ate(2) == 0 { 4 } else { 8 };
    a.furo = true;
    vec![a, caixa_sorteada(r)]
}

/// S3: três caixas em sequência; cada uma encosta por face na anterior, de um lado ou do outro, com o resto sorteado.
fn gera_s3(r: &mut Sorte) -> Vec<Caixa> {
    let mut v = vec![caixa_sorteada(r)];
    for _ in 0..2 {
        let anterior = v[v.len() - 1];
        let mut nova = caixa_sorteada(r);
        let eixo = r.ate(3) as usize;
        nova.o[eixo] = if r.ate(2) == 0 {
            anterior.o[eixo] + anterior.l[eixo]
        } else {
            anterior.o[eixo] - nova.l[eixo]
        };
        v.push(nova);
    }
    v
}

/// Cubinhos ocupados por uma caixa (sem o miolo do furo).
fn cubinhos(c: &Caixa) -> Vec<Cubo> {
    let mut v = Vec::new();
    for x in c.o[0]..c.o[0] + c.l[0] {
        for y in c.o[1]..c.o[1] + c.l[1] {
            if c.furo && no_miolo(c, x, y) {
                continue;
            }
            for z in c.o[2]..c.o[2] + c.l[2] {
                v.push([x, y, z]);
            }
        }
    }
    v
}

/// O miolo do furo: a metade central de X e Y, em toda a altura (passante).
fn no_miolo(c: &Caixa, x: i64, y: i64) -> bool {
    let (x0, x1) = (c.o[0] + c.l[0] / 4, c.o[0] + 3 * c.l[0] / 4);
    let (y0, y1) = (c.o[1] + c.l[1] / 4, c.o[1] + 3 * c.l[1] / 4);
    (x0..x1).contains(&x) && (y0..y1).contains(&y)
}

fn uniao(caixas: &[Caixa]) -> BTreeSet<Cubo> {
    caixas.iter().flat_map(cubinhos).collect()
}

fn vizinhos_por_face(c: Cubo) -> [Cubo; 6] {
    let [x, y, z] = c;
    [
        [x - 1, y, z],
        [x + 1, y, z],
        [x, y - 1, z],
        [x, y + 1, z],
        [x, y, z - 1],
        [x, y, z + 1],
    ]
}

/// Quantos grupos o conjunto tem, ligados por face (dentro do próprio conjunto).
fn grupos_por_face(s: &BTreeSet<Cubo>) -> usize {
    let mut vistos: BTreeSet<Cubo> = BTreeSet::new();
    let mut grupos = 0;
    for &inicio in s {
        if !vistos.insert(inicio) {
            continue;
        }
        grupos += 1;
        let mut pilha = vec![inicio];
        while let Some(atual) = pilha.pop() {
            for v in vizinhos_por_face(atual) {
                if s.contains(&v) && vistos.insert(v) {
                    pilha.push(v);
                }
            }
        }
    }
    grupos
}

/// Os 8 cubinhos em volta de um vértice da grade (`p` é o canto de todos).
fn bloco_do_vertice(p: Cubo) -> Vec<Cubo> {
    let mut v = Vec::with_capacity(8);
    for a in 0..2 {
        for b in 0..2 {
            for c in 0..2 {
                v.push([p[0] - 1 + a, p[1] - 1 + b, p[2] - 1 + c]);
            }
        }
    }
    v
}

/// O que a grade diz da união: ligada por face, se há contato ruim (só por aresta ou só por canto), e se há uma face
/// que se toca num canto (o limite do modelo, contrato 2E-4c).
#[derive(Debug)]
struct Grade {
    ligada: bool,
    aresta_ruim: bool,
    canto_ruim: bool,
    toca_canto: bool,
}

impl Grade {
    fn boa(&self) -> bool {
        self.ligada && !self.aresta_ruim && !self.canto_ruim
    }
}

/// Avalia a união na grade. Só os vértices e as arestas que tocam um cubinho marcado precisam de conta: o resto é vazio
/// e sempre bom.
fn avalia(m: &BTreeSet<Cubo>) -> Grade {
    let ligada = grupos_por_face(m) == 1;
    let mut pontos: BTreeSet<Cubo> = BTreeSet::new();
    for c in m {
        for a in 0..2 {
            for b in 0..2 {
                for d in 0..2 {
                    pontos.insert([c[0] + a, c[1] + b, c[2] + d]);
                }
            }
        }
    }
    let mut aresta_ruim = false;
    let mut canto_ruim = false;
    let mut toca_canto = false;
    for ponto in pontos {
        if toca_num_canto(m, ponto) {
            toca_canto = true;
        }
        let bloco = bloco_do_vertice(ponto);
        let marcados: BTreeSet<Cubo> = bloco.iter().copied().filter(|c| m.contains(c)).collect();
        let vazios: BTreeSet<Cubo> = bloco.iter().copied().filter(|c| !m.contains(c)).collect();
        if grupos_por_face(&marcados) > 1 || grupos_por_face(&vazios) > 1 {
            canto_ruim = true;
        }
        // as arestas que saem do vértice: em cada eixo `d`, os 4 cubinhos em volta da aresta
        for d in 0..3 {
            let (e, f) = ((d + 1) % 3, (d + 2) % 3);
            let cubo = |de: i64, df: i64| {
                let mut c = ponto;
                c[e] = ponto[e] - 1 + de;
                c[f] = ponto[f] - 1 + df;
                c
            };
            let (a00, a11) = (m.contains(&cubo(0, 0)), m.contains(&cubo(1, 1)));
            let (a10, a01) = (m.contains(&cubo(1, 0)), m.contains(&cubo(0, 1)));
            if (a00 && a11 && !a10 && !a01) || (!a00 && !a11 && a10 && a01) {
                aresta_ruim = true;
            }
        }
    }
    Grade {
        ligada,
        aresta_ruim,
        canto_ruim,
        toca_canto,
    }
}

/// Face que se toca num canto (contrato 2E-4c): em algum vértice e em algum dos três planos que passam por ele, dos
/// quatro quadradinhos em volta expostos para o mesmo lado, só os dois opostos na diagonal estão expostos. A face
/// passa duas vezes pelo vértice; o juntar recusa com `SemPecaFechada`, e isso é o limite do modelo, não defeito.
fn toca_num_canto(m: &BTreeSet<Cubo>, ponto: Cubo) -> bool {
    for d in 0..3 {
        let (e, f) = ((d + 1) % 3, (d + 2) % 3);
        for alto in [true, false] {
            let mut expostos: Vec<(i64, i64)> = Vec::new();
            for de in 0..2 {
                for df in 0..2 {
                    let cubo = |k: i64| {
                        let mut c = ponto;
                        c[d] = ponto[d] - 1 + k;
                        c[e] = ponto[e] - 1 + de;
                        c[f] = ponto[f] - 1 + df;
                        c
                    };
                    // o quadradinho é a face entre os dois cubinhos do eixo `d`; exposto para o lado `alto` se
                    // o de dentro está marcado e o de fora não
                    let (dentro, fora) = if alto {
                        (cubo(0), cubo(1))
                    } else {
                        (cubo(1), cubo(0))
                    };
                    if m.contains(&dentro) && !m.contains(&fora) {
                        expostos.push((de, df));
                    }
                }
            }
            // duas faces expostas e opostas na diagonal: nem na mesma linha, nem na mesma coluna
            if expostos.len() == 2
                && expostos[0].0 != expostos[1].0
                && expostos[0].1 != expostos[1].1
            {
                return true;
            }
        }
    }
    false
}

/// A recusa que o contrato 2E-4c aceita para a face que se toca num canto: `SemPecaFechada`, com ou sem ligação. Com a
/// grade boa, `SoCanto` também (J38): o mesmo vértice aparece como canto partido.
fn recusa_de_canto(g: &Grade, erro: &ErroJuntar) -> bool {
    g.toca_canto
        && (matches!(erro, ErroJuntar::SemPecaFechada)
            || (g.boa() && matches!(erro, ErroJuntar::SoCanto)))
}

/// As recusas que o contrato 2E-4b aceita para uma união que a grade não aprova: sem ligação por face, `NaoEncosta`,
/// `SoAresta` ou `SoCanto`; ligada por face mas com contato só por aresta ou canto, `SoAresta` ou `SoCanto`. Mais a
/// da face que se toca num canto (2E-4c), ver `recusa_de_canto`.
fn recusa_aceita(g: &Grade, erro: &ErroJuntar) -> bool {
    if recusa_de_canto(g, erro) {
        return true;
    }
    if g.ligada {
        matches!(erro, ErroJuntar::SoAresta | ErroJuntar::SoCanto)
    } else {
        matches!(
            erro,
            ErroJuntar::NaoEncosta | ErroJuntar::SoAresta | ErroJuntar::SoCanto
        )
    }
}

fn ids(m: &ModeloLivre) -> BTreeSet<Id> {
    m.modelo().faces.keys().copied().collect()
}

/// Faces do grupo `gid` e dos grupos dentro dele.
fn faces_do(m: &ModeloLivre, gid: Id) -> BTreeSet<Id> {
    let mut grupos = m.modelo().subtree(gid);
    grupos.insert(gid);
    m.modelo()
        .faces
        .iter()
        .filter(|(_, f)| f.group.is_some_and(|g| grupos.contains(&g)))
        .map(|(id, _)| *id)
        .collect()
}

/// Puxa a face para o lado da normal (como nas provas do `juntar`).
fn puxa(m: &mut ModeloLivre, face: Id, h: f64) {
    let s = if m.modelo().normal(face).z > 0.0 {
        h
    } else {
        -h
    };
    puxar(m, face, s, None).expect("puxar");
}

/// Põe as faces novas (criadas depois de `antes`) num grupo próprio.
fn agrupa(m: &mut ModeloLivre, antes: &BTreeSet<Id>) -> Id {
    let novas: Vec<Id> = m
        .modelo()
        .faces
        .keys()
        .copied()
        .filter(|f| !antes.contains(f))
        .collect();
    let mut gid = 0;
    m.operar(None, |x| {
        gid = x.group(&novas, "Peca".into())?;
        Ok(())
    })
    .expect("agrupar");
    gid
}

/// Monta a caixa em grupo próprio. Com `furo`, a caixa sai com o furo passante do miolo, como em `peca_fechada.rs`.
fn monta(m: &mut ModeloLivre, c: &Caixa) -> Id {
    let antes = ids(m);
    let o = p(metros(c.o[0]), metros(c.o[1]), metros(c.o[2]));
    let l = [metros(c.l[0]), metros(c.l[1]), metros(c.l[2])];
    let base = [
        o,
        o + p(l[0], 0.0, 0.0),
        o + p(l[0], l[1], 0.0),
        o + p(0.0, l[1], 0.0),
    ];
    let d = desenho::desenhar_retangulo(m, None, base, None).expect("retângulo da caixa");
    puxa(m, d.faces[0], l[2]);
    if c.furo {
        let x0 = metros(c.o[0] + c.l[0] / 4);
        let x1 = metros(c.o[0] + 3 * c.l[0] / 4);
        let y0 = metros(c.o[1] + c.l[1] / 4);
        let y1 = metros(c.o[1] + 3 * c.l[1] / 4);
        let z = o.z + l[2];
        let furo = [p(x0, y0, z), p(x1, y0, z), p(x1, y1, z), p(x0, y1, z)];
        let d = desenho::desenhar_retangulo(m, None, furo, None).expect("retângulo do furo");
        puxa(m, d.faces[0], -l[2]);
    }
    agrupa(m, &antes)
}

/// A primeira face do grupo, como alvo do juntar.
fn primeira(m: &ModeloLivre, gid: Id) -> AlvoRef {
    AlvoRef::Face(*faces_do(m, gid).iter().next().expect("alguma face"))
}

/// O modelo inteiro em JSON: para provar que uma recusa não mexeu em nada.
fn fotografia(m: &ModeloLivre) -> String {
    serde_json::to_string(m.modelo()).expect("json do modelo")
}

/// Pontos (em cubinhos) de um laço da face, projetados nos dois eixos que não são o da normal.
fn laco_em_cubinhos(m: &ModeloLivre, laco: &[Id], outros: [usize; 2]) -> Vec<[f64; 2]> {
    laco.iter()
        .map(|v| {
            let p = m.modelo().vertices[v].p;
            [p[outros[0]] / PASSO_M, p[outros[1]] / PASSO_M]
        })
        .collect()
}

/// Ponto dentro de um polígono (regra de cruzamento de raio, em 2D).
fn dentro_do_laco(laco: &[[f64; 2]], p: [f64; 2]) -> bool {
    let mut dentro = false;
    for i in 0..laco.len() {
        let (a, b) = (laco[i], laco[(i + 1) % laco.len()]);
        if (a[1] > p[1]) != (b[1] > p[1]) {
            let x = a[0] + (p[1] - a[1]) * (b[0] - a[0]) / (b[1] - a[1]);
            if p[0] < x {
                dentro = !dentro;
            }
        }
    }
    dentro
}

/// A grade depois de puxar a face 0,05 m (um cubinho) para o lado da normal, antes de o `puxar` rodar: cada cubinho
/// marcado com o lado exposto no plano da face, cujo quadradinho tem o centro dentro do contorno da face e fora dos
/// furos, leva o vizinho de fora. Conta independente do `puxar`.
fn grade_depois_do_puxar(m: &ModeloLivre, face: Id, antes: &BTreeSet<Cubo>) -> BTreeSet<Cubo> {
    let modelo = m.modelo();
    let f = &modelo.faces[&face];
    let n = modelo.normal(face);
    let eixo = (0..3)
        .max_by(|&a, &b| n[a].abs().total_cmp(&n[b].abs()))
        .expect("três eixos");
    let sinal: i64 = if n[eixo] > 0.0 { 1 } else { -1 };
    let outros = [(eixo + 1) % 3, (eixo + 2) % 3];
    let plano = (modelo.vertices[&f.outer[0]].p[eixo] / PASSO_M).round() as i64;
    // o cubinho que tem o lado no plano: o de baixo para a normal +, o de cima para a normal -
    let lado_no_plano = if sinal > 0 { plano - 1 } else { plano };
    let contorno = laco_em_cubinhos(m, &f.outer, outros);
    let furos: Vec<Vec<[f64; 2]>> = f
        .holes
        .iter()
        .map(|h| laco_em_cubinhos(m, h, outros))
        .collect();
    let mut depois = antes.clone();
    for c in antes {
        if c[eixo] != lado_no_plano {
            continue;
        }
        let mut fora = *c;
        fora[eixo] += sinal;
        if antes.contains(&fora) {
            continue;
        }
        let centro = [c[outros[0]] as f64 + 0.5, c[outros[1]] as f64 + 0.5];
        if dentro_do_laco(&contorno, centro) && !furos.iter().any(|h| dentro_do_laco(h, centro)) {
            depois.insert(fora);
        }
    }
    depois
}

/// Uma prova de S1 a S3: o juntar dá Ok quando a grade diz que a união é boa, e recusa aceita quando não é.
fn prova_de_grade(nome: &str, semente: u64, gera: fn(&mut Sorte) -> Vec<Caixa>) {
    let mut r = Sorte::nova(semente);
    let inicio = Instant::now();
    let (mut pares, mut oks, mut puxadas) = (0usize, 0usize, 0usize);
    // puxar Ok que a grade nova não aprova (ou que se toca num canto): o resultado não é conferido, só se conta
    let mut puxados_sem_conferir = 0usize;
    // face que se toca num canto (2E-4c): quantas uniões Ok e quantas recusas de canto
    let (mut no_canto_ok, mut no_canto_recusa) = (0usize, 0usize);
    let mut recusas: BTreeMap<String, usize> = BTreeMap::new();
    while pares < PARES {
        let caixas = gera(&mut r);
        let caso = descreve(&caixas);
        let mut m = ModeloLivre::novo();
        let grupos: Vec<Id> = caixas.iter().map(|c| monta(&mut m, c)).collect();
        let alvos: Vec<AlvoRef> = grupos.iter().map(|g| primeira(&m, *g)).collect();
        let cubos = uniao(&caixas);
        let grade = avalia(&cubos);
        let antes = fotografia(&m);
        let resultado = juntar(&mut m, &alvos, Some(Duration::from_secs(5)));
        pares += 1;
        let onde = format!("{nome}, semente {semente:#x}, par {pares}: {caso}, grade {grade:?}");
        match resultado {
            Ok(j) if grade.boa() => {
                let esperado = cubos.len() as f64 * CUBINHO_M3;
                assert!(
                    (j.volume_m3 - esperado).abs() <= 1e-9,
                    "{onde}: volume {} em vez de {esperado}",
                    j.volume_m3
                );
                assert!(
                    conferir(m.modelo(), &faces_do(&m, j.grupo)).is_ok(),
                    "{onde}: a união não é peça fechada"
                );
                oks += 1;
                if grade.toca_canto {
                    no_canto_ok += 1;
                }
                // em 1 de cada 10 uniões Ok, puxa uma face de 0,05 m: sólido fechado, ou recusa com o modelo igual
                if oks % 10 == 1 {
                    puxadas += 1;
                    let faces: Vec<Id> = faces_do(&m, j.grupo).into_iter().collect();
                    let face = faces[r.ate(faces.len() as u64) as usize];
                    let antes_do_puxar = fotografia(&m);
                    let previsto = grade_depois_do_puxar(&m, face, &cubos);
                    let grade_nova = avalia(&previsto);
                    match puxar(&mut m, face, PASSO_M, None) {
                        Ok(_) if grade_nova.boa() && !grade_nova.toca_canto => {
                            let pf = conferir(m.modelo(), &faces_do(&m, j.grupo)).unwrap_or_else(|e| {
                                panic!("{onde}, face {face}: o puxar de +0,05 deixou o sólido aberto com a grade boa: {e:?}")
                            });
                            let esperado = previsto.len() as f64 * CUBINHO_M3;
                            assert!(
                                (pf.volume_m3 - esperado).abs() <= 1e-9,
                                "{onde}, face {face}: volume {} em vez de {esperado} depois do puxar",
                                pf.volume_m3
                            );
                        }
                        Ok(_) => puxados_sem_conferir += 1,
                        Err(_) => assert_eq!(
                            fotografia(&m),
                            antes_do_puxar,
                            "{onde}: o puxar recusou e mudou o modelo"
                        ),
                    }
                }
            }
            Ok(j) => panic!(
                "{onde}: a grade diz que a união não é boa, e o juntar uniu (volume {})",
                j.volume_m3
            ),
            Err(e) if grade.boa() && !recusa_de_canto(&grade, &e) => {
                panic!("{onde}: a grade diz que a união é boa, e o juntar recusou: {e}")
            }
            Err(e) => {
                assert!(
                    recusa_aceita(&grade, &e),
                    "{onde}: recusa {e:?} fora das aceitas"
                );
                assert_eq!(fotografia(&m), antes, "{onde}: a recusa mudou o modelo");
                if recusa_de_canto(&grade, &e) {
                    no_canto_recusa += 1;
                }
                *recusas.entry(format!("{e:?}")).or_insert(0) += 1;
            }
        }
    }
    eprintln!(
        "{nome}: semente {semente:#x}, pares {pares}, Ok {oks}, puxadas {puxadas} (sem conferir {puxados_sem_conferir}), recusas {recusas:?}, face que se toca num canto: Ok {no_canto_ok}, recusa de canto {no_canto_recusa} (SemPecaFechada, ou SoCanto com a grade boa), tempo {:.1} s",
        inicio.elapsed().as_secs_f64()
    );
}

#[test]
fn s1_duas_caixas_contra_a_grade() {
    prova_de_grade("S1", SEMENTE_S1, gera_s1);
}

#[test]
fn s2_caixa_com_furo_contra_a_grade() {
    prova_de_grade("S2", SEMENTE_S2, gera_s2);
}

#[test]
fn s3_tres_em_sequencia_contra_a_grade() {
    prova_de_grade("S3", SEMENTE_S3, gera_s3);
}

/// Área (m²) da união, pelo contorno: a mesma conta que o `juntar` usa para a tolerância.
fn area_da_uniao(m: &ModeloLivre, faces: &BTreeSet<Id>) -> f64 {
    faces
        .iter()
        .filter_map(|f| m.modelo().faces.get(f))
        .map(|f| area_pelo_contorno(m.modelo(), f))
        .sum()
}

/// Pares de S4 (uma união em cada ordem) que a conta nova junta e a de hoje não: em release, um par, duas ordens. Mais
/// que isso quer dizer que a conta de hoje piorou e a nova escondeu. Em debug, o máximo é zero (contrato 5d).
const PELA_NOVA_MAX: usize = if cfg!(debug_assertions) { 0 } else { 2 };

/// S4: a segunda caixa girada, levada ao lugar. Sem grade: se o juntar uniu, a ordem trocada dá o mesmo volume, a menos
/// da tolerância do `juntar` (25 µm na união, `25e-6 × área ÷ 3`), e a peça é fechada; se recusou, o modelo fica igual.
#[test]
fn s4_caixa_girada_ordem_trocada_da_o_mesmo_volume() {
    let mut r = Sorte::nova(SEMENTE_S4);
    let inicio = Instant::now();
    let (mut pares, mut oks, mut asimetricos) = (0usize, 0usize, 0usize);
    // uniões Ok que só a conta nova juntou (a de hoje recusou), contadas por ordem
    let mut pela_nova = 0usize;
    let mut maior_diferenca = 0.0f64;
    let mut recusas: BTreeMap<String, usize> = BTreeMap::new();
    while pares < PARES {
        let a = caixa_sorteada(&mut r);
        let b = caixa_sorteada(&mut r);
        // 5 a 85 graus em Z; em metade dos casos, 0,3 rad em X antes
        let graus = 5 + r.ate(81) as i64;
        let tomba = if r.ate(2) == 0 { Some(0.3) } else { None };
        pares += 1;
        let caso = format!(
            "S4, semente {SEMENTE_S4:#x}, par {pares}: A {}, B {}, {graus} graus em Z, tombo {tomba:?} rad em X",
            descreve(&[a]),
            descreve(&[b])
        );
        let (mut ab, ga, gb) = monta_girada(&a, &b, graus, tomba);
        let mut ba = ab.clone();
        let antes_ab = fotografia(&ab);
        let antes_ba = fotografia(&ba);
        let alvos_ab = [primeira(&ab, ga), primeira(&ab, gb)];
        let alvos_ba = [primeira(&ba, gb), primeira(&ba, ga)];
        zerar_chamadas_da_nova();
        let r_ab = juntar_ate_com_a_nova(&mut ab, &alvos_ab, Some(Duration::from_secs(5)));
        if r_ab.is_ok() && chamadas_da_nova() > 0 {
            pela_nova += 1;
        }
        zerar_chamadas_da_nova();
        let r_ba = juntar_ate_com_a_nova(&mut ba, &alvos_ba, Some(Duration::from_secs(5)));
        if r_ba.is_ok() && chamadas_da_nova() > 0 {
            pela_nova += 1;
        }
        match (r_ab, r_ba) {
            (Ok(j1), Ok(j2)) => {
                assert!(
                    conferir(ab.modelo(), &faces_do(&ab, j1.grupo)).is_ok(),
                    "{caso}: a união não é peça fechada"
                );
                assert!(
                    conferir(ba.modelo(), &faces_do(&ba, j2.grupo)).is_ok(),
                    "{caso}: a união com a ordem trocada não é peça fechada"
                );
                // a solda do núcleo move pontos até 25 µm: a mesma tolerância do juntar (área da união)
                let tol = (25e-6 * area_da_uniao(&ab, &faces_do(&ab, j1.grupo)) / 3.0).max(1e-9);
                let diferenca = (j1.volume_m3 - j2.volume_m3).abs();
                maior_diferenca = maior_diferenca.max(diferenca);
                assert!(
                    diferenca <= tol,
                    "{caso}: volume {} e {} com a ordem trocada, diferença {diferenca:e} acima de {tol:e}",
                    j1.volume_m3,
                    j2.volume_m3
                );
                oks += 1;
            }
            (Ok(j1), Err(e)) => panic!(
                "{caso}: a ordem A,B uniu (volume {}) e a ordem B,A recusou: {e}",
                j1.volume_m3
            ),
            (Err(e), Err(f)) => {
                assert_eq!(
                    fotografia(&ab),
                    antes_ab,
                    "{caso}: a recusa {e} mudou o modelo"
                );
                assert_eq!(
                    fotografia(&ba),
                    antes_ba,
                    "{caso}: a recusa {f} mudou o modelo"
                );
                *recusas.entry(format!("{e:?}")).or_insert(0) += 1;
            }
            (Err(e), Ok(_)) => {
                // o contrato não manda nada aqui: conta e informa
                assert_eq!(
                    fotografia(&ab),
                    antes_ab,
                    "{caso}: a recusa {e} mudou o modelo"
                );
                asimetricos += 1;
                *recusas
                    .entry(format!("{e:?} (ordem B,A uniu)"))
                    .or_insert(0) += 1;
            }
        }
    }
    eprintln!(
        "S4: semente {SEMENTE_S4:#x}, pares {pares}, Ok {oks}, maior diferença entre as ordens {maior_diferenca:e} m³, ordem assimétrica {asimetricos}, pela conta nova {pela_nova}, recusas {recusas:?}, tempo {:.1} s",
        inicio.elapsed().as_secs_f64()
    );
    // com o caminho escolhido à mão pela variável, a contagem não é a do programa: não confere
    if std::env::var_os("AXIORDOS_JUNTAR_CAMINHO").is_none() {
        assert!(
            (0..=PELA_NOVA_MAX).contains(&pela_nova),
            "S4: {pela_nova} uniões só a conta nova juntou (máximo {PELA_NOVA_MAX}): a conta de hoje piorou e a nova escondeu"
        );
    }
}

/// S4: monta a caixa B em (0;0;0), gira (Z depois de X, se `tomba`) e leva ao canto `b.o`; depois monta a caixa A.
fn monta_girada(a: &Caixa, b: &Caixa, graus: i64, tomba: Option<f64>) -> (ModeloLivre, Id, Id) {
    let mut m = ModeloLivre::novo();
    let gb = monta(
        &mut m,
        &Caixa {
            o: [0, 0, 0],
            l: b.l,
            furo: false,
        },
    );
    let faces: Vec<AlvoRef> = faces_do(&m, gb).into_iter().map(AlvoRef::Face).collect();
    let mut giro = DMat4::from_rotation_z((graus as f64).to_radians());
    if let Some(rad) = tomba {
        giro *= DMat4::from_rotation_x(rad);
    }
    let leva = DMat4::from_translation(p(metros(b.o[0]), metros(b.o[1]), metros(b.o[2])));
    transformar(&mut m, &faces, leva * giro, None).expect("girar a caixa");
    let ga = monta(&mut m, a);
    (m, ga, gb)
}
