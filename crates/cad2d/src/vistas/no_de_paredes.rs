//! A conta do nó de três ou mais paredes: três ou mais pontas que se encontram no mesmo ponto
//! (a até `TOLERANCIA_DE_JUNCAO`).
//!
//! Cada face para no lugar do encontro com a face da parede vizinha: em linha e opostas, a face
//! para no nó; senão, a mesma conta da esquadria, face a face. O miolo do nó fica coberto por um
//! triângulo por ponta (ver `parede::pecas_da_parede`), e cada degrau (o par em linha com os cantos
//! afastados) tem um triângulo, que é de uma das duas pontas (o dono). O miolo é, primeiro, o centro
//! de área do polígono dos encontros; se as fatias não fecham, tenta-se o centro do núcleo. Se nenhum
//! fecha, o nó volta ao código de antes e sai um aviso. Quem escolhe entre os dois é
//! `parede::juntar_com`.

use std::collections::HashMap;
use std::f64::consts::TAU;

use super::geo::{
    Grade, P, TOL, area_com_sinal, cruz, dist, dot, mul, ponto_a_segmento, soma, sub,
};
use super::parede::{
    ParedeGeo, TOLERANCIA_DE_JUNCAO, face_do_lado, fatias_da_ponta, s_da_face, t_da_face,
};

/// Uma ponta de parede: `(índice da parede, ponta final?)`.
pub(super) type Ponta = (usize, bool);

/// O miolo de uma ponta de nó bom. `degrau` são os dois cantos (esquerdo de `a`, direito de `b`) de
/// um degrau cujo triângulo é desta ponta (o dono); nas outras pontas, e quando não há degrau, é
/// `None`.
#[derive(Clone, Copy, Debug)]
pub(crate) struct MioloDaPonta {
    pub ponto: P,
    pub degrau: Option<[P; 2]>,
}

/// Um nó que a conta fecha: o `s` de cada ponta (por face) e o miolo de cada ponta.
pub(super) struct NoBom {
    pub s: Vec<(Ponta, [f64; 2])>,
    pub miolos: Vec<(Ponta, MioloDaPonta)>,
}

/// Um nó de três ou mais pontas. `bom` é `None` quando a conta falha.
pub(super) struct NoCandidato {
    pub pontas: Vec<Ponta>,
    /// A parede de menor índice do nó: é onde sai o aviso se o nó falha.
    pub parede_menor: usize,
    pub bom: Option<NoBom>,
}

/// A direção que sai do nó pela ponta: `u` na inicial, `-u` na final.
fn direcao(g: &ParedeGeo, fim: bool) -> P {
    if fim { mul(g.u, -1.0) } else { g.u }
}

/// Os nós de três ou mais pontas. Cada candidato sai com a conta feita: `bom` é `None` quando ela
/// falha (a parede de menor índice fica para o aviso).
pub(super) fn achar_nos(v: &[ParedeGeo]) -> Vec<NoCandidato> {
    // Índice da ponta: `2 * parede + (ponta final ? 1 : 0)`.
    let pontas: Vec<P> = v
        .iter()
        .flat_map(|g| [g.inicio, g.ponto(g.comprimento, 0.0)])
        .collect();
    let caixas_pontas: Vec<[f64; 4]> = pontas.iter().map(|e| [e.0, e.1, e.0, e.1]).collect();
    let grade_pontas = Grade::nova(&caixas_pontas, 2000.0);
    let caixas_paredes: Vec<[f64; 4]> = v
        .iter()
        .map(|g| {
            let f = g.ponto(g.comprimento, 0.0);
            [
                g.inicio.0.min(f.0),
                g.inicio.1.min(f.1),
                g.inicio.0.max(f.0),
                g.inicio.1.max(f.1),
            ]
        })
        .collect();
    let grade_paredes = Grade::nova(&caixas_paredes, 2000.0);

    // Para cada ponta, as pontas a até a tolerância (ela incluída), em ordem crescente.
    let mut cand: Vec<u32> = Vec::new();
    let mut listas: Vec<Vec<usize>> = Vec::with_capacity(pontas.len());
    for (p, e) in pontas.iter().enumerate() {
        grade_pontas.candidatos(&caixas_pontas[p], TOLERANCIA_DE_JUNCAO, &mut cand);
        listas.push(
            cand.iter()
                .map(|&q| q as usize)
                .filter(|&q| dist(*e, pontas[q]) <= TOLERANCIA_DE_JUNCAO)
                .collect(),
        );
    }

    let mut nos = Vec::new();
    for (p, lista) in listas.iter().enumerate() {
        // Passo 1: nó novo se a lista tem 3 ou mais pontas, todas com a mesma lista, nenhuma
        // parede repetida e nenhuma outra parede passando pelo ponto. Cada nó sai uma vez, pela
        // ponta de menor índice.
        if lista.len() < 3 || lista[0] != p || !lista.iter().all(|&q| listas[q] == *lista) {
            continue;
        }
        let mut distintas: Vec<usize> = lista.iter().map(|&q| q / 2).collect();
        distintas.sort_unstable();
        distintas.dedup();
        if distintas.len() != lista.len() {
            continue;
        }
        if outra_parede_pelo_meio(v, &grade_paredes, pontas[p], &distintas) {
            continue;
        }
        let pontas_do_no: Vec<Ponta> = lista.iter().map(|&q| (q / 2, q % 2 == 1)).collect();
        let bom = resolver(v, &pontas_do_no, pontas[p]);
        nos.push(NoCandidato {
            pontas: pontas_do_no,
            parede_menor: distintas[0],
            bom,
        });
    }
    nos
}

/// Se uma parede fora do nó passa pelo ponto pelo meio (o caso de T): então não é nó.
fn outra_parede_pelo_meio(v: &[ParedeGeo], grade: &Grade, e: P, do_no: &[usize]) -> bool {
    let mut cand: Vec<u32> = Vec::new();
    grade.candidatos(&[e.0, e.1, e.0, e.1], TOLERANCIA_DE_JUNCAO, &mut cand);
    cand.iter().any(|&w| {
        let w = w as usize;
        if do_no.contains(&w) {
            return false;
        }
        let g = &v[w];
        let (d, t) = ponto_a_segmento(e, g.inicio, g.ponto(g.comprimento, 0.0));
        d <= TOLERANCIA_DE_JUNCAO
            && t * g.comprimento > TOLERANCIA_DE_JUNCAO
            && (1.0 - t) * g.comprimento > TOLERANCIA_DE_JUNCAO
    })
}

/// Seno de 15 graus. Entre duas pontas opostas, com `|cruz|` abaixo disso e `t` maior que a espessura,
/// o par é em linha. Um canto de verdade (90 ou 120 graus) com a parede referida pelo lado tem
/// `t = e / sen(ângulo)`, maior que a espessura, e não pode cair aqui.
const SENO_QUASE_EM_LINHA: f64 = 0.258_819;

/// Os `s` das faces `ka` de `a` e `kb` de `b`, duas pontas vizinhas.
/// Paralelas no mesmo sentido (`dot >= 0` e `|cruz| <= 1e-6`): `None`, a conta falha. Com `dot >= 0`,
/// a conta da esquadria (com o limite de 20 espessuras). Opostas (`dot < 0`): se o encontro não é
/// finito, ou se elas estão a menos de 15 graus da linha reta e ele passa da maior das duas
/// espessuras, as duas faces param no ponto do nó (`s` = a projeção dele no eixo). É uma decisão
/// só, para os dois lados.
fn par_de_encontro(
    v: &[ParedeGeo],
    a: Ponta,
    ka: usize,
    b: Ponta,
    kb: usize,
    ponto_do_no: P,
) -> Option<(f64, f64)> {
    let (ga, gb) = (&v[a.0], &v[b.0]);
    let (da, db) = (direcao(ga, a.1), direcao(gb, b.1));
    if dot(da, db) >= 0.0 {
        if cruz(da, db).abs() <= 1e-6 {
            return None;
        }
        let sa = s_da_face(ga, a.1, ka, gb, b.1, kb)?;
        let sb = s_da_face(gb, b.1, kb, ga, a.1, ka)?;
        return Some((sa, sb));
    }
    let espessura = ga.espessura.max(gb.espessura);
    let seno = cruz(da, db).abs();
    let encontro = if seno <= 1e-6 {
        None
    } else {
        match (
            t_da_face(ga, a.1, ka, gb, b.1, kb),
            t_da_face(gb, b.1, kb, ga, a.1, ka),
        ) {
            // Quase em linha, com `t` maior que a espessura: o par é em linha. Canto de verdade
            // (acima de 15 graus) fica com o `t`, mesmo que passe da espessura.
            (Some(ta), Some(tb))
                if !(seno < SENO_QUASE_EM_LINHA && ta.abs().max(tb.abs()) > espessura) =>
            {
                Some((ta, tb))
            }
            _ => None,
        }
    };
    match encontro {
        Some((ta, tb)) => {
            let sa = if a.1 { ga.comprimento - ta } else { ta };
            let sb = if b.1 { gb.comprimento - tb } else { tb };
            Some((sa, sb))
        }
        None => {
            let sa = dot(sub(ponto_do_no, ga.inicio), ga.u);
            let sb = dot(sub(ponto_do_no, gb.inicio), gb.u);
            Some((sa, sb))
        }
    }
}

/// O canto da face `k` da ponta, com o `s` dela.
fn canto(v: &[ParedeGeo], (w, _fim): Ponta, s: [f64; 2], k: usize) -> P {
    let g = &v[w];
    g.ponto(s[k], g.f[k])
}

/// O centro de área do polígono `pts` (de área com sinal `area`).
fn centroide(pts: &[P], area: f64) -> P {
    let o = pts[0];
    let n = pts.len();
    let (mut cx, mut cy) = (0.0, 0.0);
    for i in 0..n {
        let p = sub(pts[i], o);
        let q = sub(pts[(i + 1) % n], o);
        let c = cruz(p, q);
        cx += (p.0 + q.0) * c;
        cy += (p.1 + q.1) * c;
    }
    soma(o, (cx / (6.0 * area), cy / (6.0 * area)))
}

/// Um meio-plano por vez (Sutherland-Hodgman): o polígono recortado pelo lado de dentro da aresta
/// `p -> q` (o da esquerda: `cruz(q - p, x - p) >= 0`).
fn recorta(poli: &[P], p: P, q: P) -> Vec<P> {
    let dir = sub(q, p);
    let lado = |x: P| cruz(dir, sub(x, p));
    let n = poli.len();
    let mut saida = Vec::with_capacity(n + 1);
    for i in 0..n {
        let (a, b) = (poli[i], poli[(i + 1) % n]);
        let (da, db) = (lado(a), lado(b));
        if da >= 0.0 {
            saida.push(a);
        }
        if (da >= 0.0) != (db >= 0.0) {
            let t = da / (da - db);
            saida.push(soma(a, mul(sub(b, a), t)));
        }
    }
    saida
}

/// O centro de área do núcleo do polígono dos encontros, a segunda candidata de miolo. O núcleo é o
/// quadrado de 200 m centrado no nó, recortado pelo lado de dentro de cada aresta de mais de `TOL`.
/// As contas são relativas ao nó. `None` se sobram menos de 3 vértices ou menos de 1e-3 mm².
fn nucleo(pts: &[P], o: P) -> Option<P> {
    const METADE: f64 = 100_000.0; // 200 m de lado, em mm
    let rel: Vec<P> = pts.iter().map(|&p| sub(p, o)).collect();
    let mut poli = vec![
        (-METADE, -METADE),
        (METADE, -METADE),
        (METADE, METADE),
        (-METADE, METADE),
    ];
    let n = rel.len();
    for i in 0..n {
        let (p, q) = (rel[i], rel[(i + 1) % n]);
        if dist(p, q) <= TOL {
            continue;
        }
        poli = recorta(&poli, p, q);
        if poli.len() < 3 {
            return None;
        }
    }
    let area = area_com_sinal(&poli);
    if area.is_nan() || area < 1e-3 {
        return None;
    }
    Some(soma(o, centroide(&poli, area)))
}

/// Os passos 5 e 6 para um miolo dado. As fatias das pontas têm área com sinal > 1e-6; os triângulos
/// dos degraus têm área com sinal >= -1e-6; a soma dos ângulos vistos do miolo, degraus incluídos, é
/// 2π (ângulos com sinal, em (-π, π]). Cada degrau de área > 1e-6 vai para o dono: a ponta cujo canto
/// está mais longe do nó (empate: a parede de menor índice). `None` se algo não fecha.
fn tentar(
    ord: &[Ponta],
    cr: &[P],
    cl: &[P],
    miolo: P,
    ponto_do_no: P,
) -> Option<Vec<(Ponta, MioloDaPonta)>> {
    let m = ord.len();
    let mut soma_dos_angulos = 0.0;
    let mut donos: Vec<Option<[P; 2]>> = vec![None; m];
    for k in 0..m {
        let r = sub(cr[k], miolo);
        let l = sub(cl[k], miolo);
        let c = cruz(r, l);
        if c.is_nan() || c / 2.0 <= 1e-6 {
            return None;
        }
        soma_dos_angulos += c.atan2(dot(r, l));
        let prox = (k + 1) % m;
        if dist(cl[k], cr[prox]) <= TOL {
            continue;
        }
        // Degrau: o triângulo (miolo, canto esquerdo de `a`, canto direito de `b`). Área negativa
        // (inclusive a de uma sobreposição) não fecha o nó.
        let (r2, l2) = (sub(cl[k], miolo), sub(cr[prox], miolo));
        let c2 = cruz(r2, l2);
        if c2.is_nan() || c2 / 2.0 < -1e-6 {
            return None;
        }
        soma_dos_angulos += c2.atan2(dot(r2, l2));
        if c2 / 2.0 > 1e-6 {
            let da = dist(cl[k], ponto_do_no);
            let db = dist(cr[prox], ponto_do_no);
            let dono = if (da - db).abs() > TOL {
                if da > db { k } else { prox }
            } else if ord[k].0 <= ord[prox].0 {
                k
            } else {
                prox
            };
            // Uma ponta só guarda um degrau: dois na mesma ponta fazem a conta falhar.
            if donos[dono].is_some() {
                return None;
            }
            donos[dono] = Some([cl[k], cr[prox]]);
        }
    }
    let erro = (soma_dos_angulos - TAU).abs();
    if erro.is_nan() || erro > 1e-6 {
        return None;
    }
    Some(
        ord.iter()
            .enumerate()
            .map(|(k, &p)| {
                (
                    p,
                    MioloDaPonta {
                        ponto: miolo,
                        degrau: donos[k],
                    },
                )
            })
            .collect(),
    )
}

/// A conta do nó (passos 2 a 6 do contrato): a ordem, o encontro das faces, o miolo e as fatias.
/// `None` se a conta falha. `ponto_do_no` é um ponto do nó.
fn resolver(v: &[ParedeGeo], pontas: &[Ponta], ponto_do_no: P) -> Option<NoBom> {
    let m = pontas.len();

    // Passo 2: anti-horário pelo ângulo da direção que sai do nó (empate: índice da parede).
    let mut ord: Vec<Ponta> = pontas.to_vec();
    ord.sort_by(|a, b| {
        let (da, db) = (direcao(&v[a.0], a.1), direcao(&v[b.0], b.1));
        da.1.atan2(da.0)
            .total_cmp(&db.1.atan2(db.0))
            .then(a.0.cmp(&b.0))
    });

    // Passo 3: cada par de vizinhas (`a` e a próxima `b`) dá a face esquerda de `a` e a direita de
    // `b`. `sn[k][face]` é o `s` da face `face` da ponta `k` da ordem.
    let mut sn: Vec<[f64; 2]> = vec![[0.0; 2]; m];
    for k in 0..m {
        let a = ord[k];
        let b = ord[(k + 1) % m];
        let (ka, kb) = (face_do_lado(a.1, true), face_do_lado(b.1, false));
        let (sa, sb) = par_de_encontro(v, a, ka, b, kb, ponto_do_no)?;
        sn[k][ka] = sa;
        sn[(k + 1) % m][kb] = sb;
    }
    let cr: Vec<P> = (0..m)
        .map(|k| canto(v, ord[k], sn[k], face_do_lado(ord[k].1, false)))
        .collect();
    let cl: Vec<P> = (0..m)
        .map(|k| canto(v, ord[k], sn[k], face_do_lado(ord[k].1, true)))
        .collect();

    // Passo 4: o polígono dos encontros (direito e depois esquerdo de cada ponta), sem vértice
    // repetido. Área fraca: o nó falha.
    let mut pts: Vec<P> = Vec::with_capacity(2 * m);
    for k in 0..m {
        for q in [cr[k], cl[k]] {
            if pts.last().is_none_or(|&l| dist(l, q) > TOL) {
                pts.push(q);
            }
        }
    }
    while pts.len() > 1 && dist(pts[0], pts[pts.len() - 1]) <= TOL {
        pts.pop();
    }
    if pts.len() < 3 {
        return None;
    }
    let area = area_com_sinal(&pts);
    if area.is_nan() || area <= 1e-6 {
        return None;
    }

    let s: Vec<(Ponta, [f64; 2])> = ord.iter().enumerate().map(|(k, &p)| (p, sn[k])).collect();
    // Primeira candidata: o centro de área. Segunda, se as fatias não fecham: o centro do núcleo.
    let centro = centroide(&pts, area);
    if let Some(miolos) = tentar(&ord, &cr, &cl, centro, ponto_do_no) {
        return Some(NoBom { s, miolos });
    }
    let segundo = nucleo(&pts, ponto_do_no)?;
    let miolos = tentar(&ord, &cr, &cl, segundo, ponto_do_no)?;
    Some(NoBom { s, miolos })
}

/// As paredes desenhadas (as que `desenha` aceita), na mesma ordem, com as fatias de nó das paredes
/// de fora. A fatia de uma ponta de parede de fora vai para a parede desenhada de menor índice do
/// mesmo nó: dois pontos são do mesmo nó quando têm o miolo com os mesmos bits e a mesma `cota_base`.
/// A fatia sai com a fase, a hachura e a altura da parede que a recebe (a desenhada), não com as da
/// parede de fora de onde ela veio.
pub(crate) fn so_as_desenhadas(
    todas: &[ParedeGeo],
    desenha: impl Fn(&ParedeGeo) -> bool,
) -> Vec<ParedeGeo> {
    type Chave = (u64, u64, u64);
    let chave =
        |ponto: P, cota: f64| -> Chave { (ponto.0.to_bits(), ponto.1.to_bits(), cota.to_bits()) };
    let mut saida: Vec<ParedeGeo> = todas.iter().filter(|g| desenha(g)).cloned().collect();
    // A parede desenhada de menor índice de cada nó (o índice é o de `saida`).
    let mut dona: HashMap<Chave, usize> = HashMap::new();
    for (i, g) in saida.iter().enumerate() {
        for mio in g.miolo.iter().flatten() {
            dona.entry(chave(mio.ponto, g.cota_base)).or_insert(i);
        }
    }
    for g in todas.iter().filter(|g| !desenha(g)) {
        for ponta in 0..2 {
            let Some(mio) = g.miolo[ponta] else {
                continue;
            };
            if let Some(&i) = dona.get(&chave(mio.ponto, g.cota_base)) {
                saida[i].fatias_de_fora.extend(fatias_da_ponta(g, ponta));
            }
        }
    }
    saida
}
