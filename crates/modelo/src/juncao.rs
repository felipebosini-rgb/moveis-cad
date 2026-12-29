//! A junção de paredes, no `modelo`: as faces de cada parede (`ParedeGeo`), as junções em canto
//! (esquadria) e em T (encosto), o nó de três ou mais paredes e a divisão da parede em peças entre
//! os vãos. A planta (`cad2d`) e o 3D (`vista3d`) usam a mesma conta.
//!
//! # Convenção (a mesma do pacote `quantitativos` e do IFC)
//!
//! `u` é a direção do eixo (do início para o fim) e `n = (-u.y, u.x)` a normal à esquerda. As
//! duas faces ficam em `f[0] < f[1]` ao longo de `n`: `centro` dá `-e/2` e `+e/2`; `esquerdo`
//! (o eixo é a face esquerda, a parede cresce para a direita) dá `-e` e `0`; `direito` dá `0` e
//! `+e`. Um ponto da parede é `inicio + u s + n f`.
//!
//! # Junções
//!
//! Só as paredes do **mesmo nível** se juntam (parede de outro nível não se encosta nesta).
//! Duas pontas a até [`TOLERANCIA_DE_JUNCAO`] uma da outra formam um **canto** (esquadria: cada
//! face encontra a face do mesmo lado da outra parede); uma ponta sobre o meio do eixo de outra
//! parede forma um **T** (a ponta termina na face da outra parede que está do seu lado). Mais de
//! uma candidata na mesma ponta: vale a primeira por `Id` (as outras sobrepõem-se e o contorno da
//! união resolve). Três ou mais pontas no mesmo ponto formam um nó, resolvido à parte em
//! `juncao::no`: cada face para no encontro e o miolo do nó ganha um triângulo por ponta; se a
//! conta não fecha, o nó volta ao código de antes, com aviso. Esquadria que passa de 20
//! espessuras (ângulo agudo demais) ou que consome a parede curta fica sem ajuste, com aviso.

use crate::{Ambiente, COORDENADA_MAXIMA, Fase, Id, LadoReferencia, Parede};

use self::geo::{Grade, P, TOL, area_com_sinal, cruz, dist, dot, mul, ponto_a_segmento, soma, sub};
use self::no::MioloDaPonta;

#[doc(hidden)]
pub mod geo;
pub mod no;

/// Aviso da junção: a parede e o texto. O `cad2d` o leva para a vista como `JuncaoAguda`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AvisoDaJuncao {
    /// A parede a que o aviso se refere.
    pub parede: Id<Parede>,
    pub mensagem: String,
}

/// Distância, em mm, até a qual duas pontas (ou uma ponta e um eixo) se juntam.
pub const TOLERANCIA_DE_JUNCAO: f64 = 1.0;

/// Uma parede com corpo na planta.
#[derive(Clone, Debug)]
pub struct ParedeGeo {
    pub id: Id<Parede>,
    pub ambiente: Id<Ambiente>,
    pub inicio: P,
    pub u: P,
    pub n: P,
    pub comprimento: f64,
    pub espessura: f64,
    pub altura: f64,
    /// Cota do piso do nível da parede (0 nas vistas de um nível; a cota absoluta no corte do
    /// prédio, formato 22).
    pub cota_base: f64,
    /// As duas faces ao longo de `n`, `f[0] < f[1]` (ou iguais, sem corpo).
    pub f: [f64; 2],
    /// Onde cada face começa e termina ao longo do eixo (o padrão é `0` e `comprimento`; a junção
    /// desloca).
    pub s_ini: [f64; 2],
    pub s_fim: [f64; 2],
    pub fase: Fase,
    pub lado_referencia: LadoReferencia,
    /// O miolo de um nó de três ou mais paredes, por ponta (0 = inicial, 1 = final). `None` fora
    /// de nó bom.
    pub miolo: [Option<MioloDaPonta>; 2],
    /// As fatias de nó que esta parede leva de paredes de fora da planta (do mesmo nó), anti-horárias.
    /// Vazio por padrão; `no::so_as_desenhadas` as põe na parede desenhada.
    pub fatias_de_fora: Vec<[P; 3]>,
}

impl ParedeGeo {
    /// O ponto `inicio + u s + n f`.
    pub fn ponto(&self, s: f64, f: f64) -> P {
        soma(self.inicio, soma(mul(self.u, s), mul(self.n, f)))
    }

    /// O lado `+n` é o lado de referência da parede (convenção das aberturas: `esquerdo` e
    /// `centro` valem `+n`; `direito`, `-n`).
    pub fn referencia_positiva(&self) -> bool {
        !matches!(self.lado_referencia, LadoReferencia::Direito)
    }
}

/// Por que uma parede não tem corpo ou não serve. A ordem é a da conta: vale o primeiro que
/// acontecer.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DefeitoDaParede {
    /// Coordenada, espessura ou altura que não é finita (NaN ou infinito).
    NumeroNaoFinito,
    /// Medida acima do limite de 1.000 km.
    MedidaGrande,
    /// As duas pontas no mesmo ponto.
    ComprimentoZero,
    /// Espessura menor ou igual à tolerância.
    EspessuraZero,
}

impl DefeitoDaParede {
    /// O texto do motivo (o mesmo que a planta mostra no aviso).
    pub fn motivo(self) -> &'static str {
        match self {
            Self::NumeroNaoFinito => "tem número que não é finito (NaN ou infinito)",
            Self::MedidaGrande => "tem medida acima de 1.000 km",
            Self::ComprimentoZero => "tem comprimento zero",
            Self::EspessuraZero => "tem espessura zero",
        }
    }
}

/// Por que uma parede não tem corpo (ou não serve), ou `None` se ela tem corpo.
pub fn defeito_da_parede(p: &Parede) -> Option<DefeitoDaParede> {
    let numeros = [
        p.inicio.x,
        p.inicio.y,
        p.fim.x,
        p.fim.y,
        p.espessura,
        p.altura,
    ];
    if !numeros.iter().all(|v| v.is_finite()) {
        return Some(DefeitoDaParede::NumeroNaoFinito);
    }
    if [p.inicio.x, p.inicio.y, p.fim.x, p.fim.y]
        .iter()
        .any(|v| v.abs() > COORDENADA_MAXIMA)
        || p.espessura > COORDENADA_MAXIMA
        || p.altura > COORDENADA_MAXIMA
    {
        return Some(DefeitoDaParede::MedidaGrande);
    }
    if (p.fim.x - p.inicio.x).hypot(p.fim.y - p.inicio.y) <= TOL {
        return Some(DefeitoDaParede::ComprimentoZero);
    }
    if p.espessura <= TOL {
        return Some(DefeitoDaParede::EspessuraZero);
    }
    None
}

impl ParedeGeo {
    /// A parede com corpo, sem junção: o `s` de cada face é o trecho inteiro (`0` e `comprimento`),
    /// e `cota_base` é 0. Parede sem corpo ou com número ruim devolve o motivo.
    pub fn nova(id: Id<Parede>, p: &Parede) -> Result<ParedeGeo, DefeitoDaParede> {
        if let Some(motivo) = defeito_da_parede(p) {
            return Err(motivo);
        }
        let (dx, dy) = (p.fim.x - p.inicio.x, p.fim.y - p.inicio.y);
        let c = dx.hypot(dy);
        let u = (dx / c, dy / c);
        let e = p.espessura;
        let f = match p.lado_referencia {
            LadoReferencia::Centro => [-e / 2.0, e / 2.0],
            LadoReferencia::Esquerdo => [-e, 0.0],
            LadoReferencia::Direito => [0.0, e],
        };
        Ok(ParedeGeo {
            id,
            ambiente: p.ambiente,
            inicio: (p.inicio.x, p.inicio.y),
            u,
            n: (-u.1, u.0),
            comprimento: c,
            espessura: e,
            altura: p.altura,
            cota_base: 0.0,
            f,
            s_ini: [0.0, 0.0],
            s_fim: [c, c],
            fase: p.fase,
            lado_referencia: p.lado_referencia,
            miolo: [None, None],
            fatias_de_fora: Vec::new(),
        })
    }
}

/// Uma ponta de parede: `(índice da parede, ponta final?)`.
type Ponta = (usize, bool);

enum Juncao {
    /// Esquadria com a ponta `outra` de outra parede.
    Canto { outra: Ponta },
    /// Encosto no meio do eixo da parede `outra`.
    T { outra: usize },
}

/// Acha, para cada ponta de parede, a junção (a primeira por índice) e aplica os deslocamentos.
pub fn juntar(v: &mut [ParedeGeo], avisos: &mut Vec<AvisoDaJuncao>) {
    juntar_com(v, avisos, true);
}

/// Uma ponta com o que o código de antes acha para ela: `desloc` é o `s` das duas faces, ou
/// `None` quando a junção não fecha (sai o aviso de ângulo agudo).
struct PontaDeHoje {
    i: usize,
    fim: bool,
    desloc: Option<[f64; 2]>,
}

/// A junção com ou sem a conta de nó (`usar_nos = false` é o código de antes, para os testes
/// compararem). Nó bom: as pontas dele recebem o `s` e o miolo da conta, e os avisos de antes
/// delas não saem. Nó que falha, ou que deixa parede curta demais: volta ao código de antes e sai
/// um aviso por nó.
#[doc(hidden)]
pub fn juntar_com(v: &mut [ParedeGeo], avisos: &mut Vec<AvisoDaJuncao>, usar_nos: bool) {
    if v.len() < 2 {
        return;
    }
    let hoje = pontas_de_hoje(v);
    let nos = if usar_nos {
        no::achar_nos(v)
    } else {
        Vec::new()
    };
    // O nó de cada ponta, se ela está num nó candidato: `[ponta inicial, ponta final]` por parede.
    let mut no_da_ponta: Vec<[Option<usize>; 2]> = vec![[None, None]; v.len()];
    for (n, no) in nos.iter().enumerate() {
        for &(w, fim) in &no.pontas {
            no_da_ponta[w][usize::from(fim)] = Some(n);
        }
    }
    let padrao: Vec<([f64; 2], [f64; 2])> = v.iter().map(|g| (g.s_ini, g.s_fim)).collect();
    let mut ativo: Vec<bool> = nos.iter().map(|no| no.bom.is_some()).collect();
    let (estado, avisos_da_conta) = loop {
        let (estado, avs) = passada(&padrao, v, &hoje, &nos, &ativo, &no_da_ponta);
        // Nó bom cuja parede ficou curta demais falha e volta ao código de antes; repete até
        // estabilizar.
        let mut mudou = false;
        for (n, no) in nos.iter().enumerate() {
            let curta = no
                .pontas
                .iter()
                .any(|&(w, _)| (0..2).any(|k| estado[w].1[k] - estado[w].0[k] <= TOL));
            if ativo[n] && curta {
                ativo[n] = false;
                mudou = true;
            }
        }
        if !mudou {
            break (estado, avs);
        }
    };
    for (g, (s_ini, s_fim)) in v.iter_mut().zip(estado) {
        g.s_ini = s_ini;
        g.s_fim = s_fim;
    }
    avisos.extend(avisos_da_conta);
    for (n, no) in nos.iter().enumerate() {
        match &no.bom {
            Some(bom) if ativo[n] => {
                for &((w, fim), mio) in &bom.miolos {
                    v[w].miolo[usize::from(fim)] = Some(mio);
                }
            }
            _ => avisos.push(AvisoDaJuncao {
                parede: v[no.parede_menor].id,
                mensagem: "Encontro de três ou mais paredes sem ajuste exato: confira a junção no \
                           desenho."
                    .to_owned(),
            }),
        }
    }
}

/// O `s` de cada parede: `(s_ini, s_fim)`, cada um com o valor das duas faces.
type Estados = Vec<([f64; 2], [f64; 2])>;

/// Uma passada da junção: o `s` de cada face de cada parede (`(s_ini, s_fim)`), com os nós bons
/// ativos e o código de antes nas pontas fora deles, e os avisos dessa passada (primeiro os de
/// ângulo agudo, depois os de parede curta).
fn passada(
    padrao: &[([f64; 2], [f64; 2])],
    v: &[ParedeGeo],
    hoje: &[PontaDeHoje],
    nos: &[no::NoCandidato],
    ativo: &[bool],
    no_da_ponta: &[[Option<usize>; 2]],
) -> (Estados, Vec<AvisoDaJuncao>) {
    let mut estado = padrao.to_vec();
    for (n, no) in nos.iter().enumerate() {
        if let (true, Some(bom)) = (ativo[n], &no.bom) {
            for &((w, fim), s) in &bom.s {
                if fim {
                    estado[w].1 = s;
                } else {
                    estado[w].0 = s;
                }
            }
        }
    }
    let mut agudas = Vec::new();
    let mut curtas = Vec::new();
    for p in hoje {
        if no_da_ponta[p.i][usize::from(p.fim)].is_some_and(|n| ativo[n]) {
            continue;
        }
        match p.desloc {
            None => agudas.push(AvisoDaJuncao {
                parede: v[p.i].id,
                mensagem: "Junção de ângulo agudo demais (ou paralela): a ponta da parede \
                           ficou sem ajuste."
                    .to_owned(),
            }),
            Some(s) => {
                let antes = estado[p.i];
                if p.fim {
                    estado[p.i].1 = s;
                } else {
                    estado[p.i].0 = s;
                }
                // Parede curta demais para a junção: volta ao que era.
                if (0..2).any(|k| estado[p.i].1[k] - estado[p.i].0[k] <= TOL) {
                    estado[p.i] = antes;
                    curtas.push(AvisoDaJuncao {
                        parede: v[p.i].id,
                        mensagem: "Parede curta demais para a junção: a ponta ficou sem ajuste."
                            .to_owned(),
                    });
                }
            }
        }
    }
    agudas.extend(curtas);
    (estado, agudas)
}

/// O que o código de antes acha para cada ponta (a primeira candidata por índice). Não aplica nada.
fn pontas_de_hoje(v: &[ParedeGeo]) -> Vec<PontaDeHoje> {
    let caixas: Vec<[f64; 4]> = v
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
    let grade = Grade::nova(&caixas, 2000.0);
    let mut cand: Vec<u32> = Vec::new();
    let mut hoje: Vec<PontaDeHoje> = Vec::new();
    for i in 0..v.len() {
        for fim in [false, true] {
            let e = if fim {
                v[i].ponto(v[i].comprimento, 0.0)
            } else {
                v[i].inicio
            };
            let caixa = [e.0, e.1, e.0, e.1];
            grade.candidatos(&caixa, TOLERANCIA_DE_JUNCAO, &mut cand);
            let mut escolhida: Option<Juncao> = None;
            for &j in &cand {
                let j = j as usize;
                if j == i {
                    continue;
                }
                let o = &v[j];
                let (ini, fimo) = (o.inicio, o.ponto(o.comprimento, 0.0));
                if dist(e, ini) <= TOLERANCIA_DE_JUNCAO || dist(e, fimo) <= TOLERANCIA_DE_JUNCAO {
                    let outra_fim = dist(e, fimo) < dist(e, ini);
                    // Ponta contra ponta no mesmo eixo (continuação) não muda nada.
                    if cruz(v[i].u, o.u).abs() > 1e-6 {
                        escolhida = Some(Juncao::Canto {
                            outra: (j, outra_fim),
                        });
                        break;
                    }
                    continue;
                }
                let (d, t) = ponto_a_segmento(e, ini, fimo);
                if d <= TOLERANCIA_DE_JUNCAO
                    && t * o.comprimento > TOLERANCIA_DE_JUNCAO
                    && (1.0 - t) * o.comprimento > TOLERANCIA_DE_JUNCAO
                    && escolhida.is_none()
                {
                    escolhida = Some(Juncao::T { outra: j });
                    // Continua: um canto (ponta com ponta) tem prioridade sobre o T.
                }
            }
            let Some(j) = escolhida else { continue };
            let desloc = match j {
                Juncao::Canto { outra } => esquadria(&v[i], fim, &v[outra.0], outra.1),
                Juncao::T { outra } => encosto(&v[i], fim, &v[outra]),
            };
            hoje.push(PontaDeHoje { i, fim, desloc });
        }
    }
    hoje
}

/// O lado (0 = face de menor `f`, 1 = a outra) da parede `g` que fica à esquerda ou à direita da
/// direção `d` que sai da junção para dentro da parede.
fn face_do_lado(fim: bool, esquerda: bool) -> usize {
    // Início: `d = u`, a esquerda é `+n` (face 1). Fim: `d = -u`, a esquerda é `-n` (face 0).
    match (fim, esquerda) {
        (false, true) | (true, false) => 1,
        (false, false) | (true, true) => 0,
    }
}

/// O `s` (na ponta `fim` de `a`) da face `k` de `a` quando ela encontra a face `kb` de `b`, na
/// ponta `b_fim`. `None` se as direções são paralelas ou se o encontro passa de 20 espessuras.
fn s_da_face(
    a: &ParedeGeo,
    fim: bool,
    k: usize,
    b: &ParedeGeo,
    b_fim: bool,
    kb: usize,
) -> Option<f64> {
    let t = t_da_face(a, fim, k, b, b_fim, kb)?;
    if t.abs() > 20.0 * a.espessura.max(b.espessura) {
        return None;
    }
    Some(if fim { a.comprimento - t } else { t })
}

/// A distância `t`, ao longo de `a` a partir da ponta `fim`, até o encontro da face `k` de `a` com a
/// face `kb` de `b`. `None` se as direções são paralelas ou se `t` não é finito. Sem limite.
fn t_da_face(
    a: &ParedeGeo,
    fim: bool,
    k: usize,
    b: &ParedeGeo,
    b_fim: bool,
    kb: usize,
) -> Option<f64> {
    let ponto_a = if fim {
        a.ponto(a.comprimento, 0.0)
    } else {
        a.inicio
    };
    let ponto_b = if b_fim {
        b.ponto(b.comprimento, 0.0)
    } else {
        b.inicio
    };
    let da = if fim { mul(a.u, -1.0) } else { a.u };
    let db = if b_fim { mul(b.u, -1.0) } else { b.u };
    let den = cruz(da, db);
    if den.abs() <= 1e-6 {
        return None;
    }
    let p = soma(ponto_a, mul(a.n, a.f[k]));
    let r = soma(ponto_b, mul(b.n, b.f[kb]));
    let t = cruz(sub(r, p), db) / den;
    t.is_finite().then_some(t)
}

/// Os `s` novos (por face) da ponta `fim` de `a` numa esquadria com a ponta `b_fim` de `b`.
fn esquadria(a: &ParedeGeo, fim: bool, b: &ParedeGeo, b_fim: bool) -> Option<[f64; 2]> {
    let mut s = if fim { a.s_fim } else { a.s_ini };
    for (k, sk) in s.iter_mut().enumerate() {
        // A face `k` de `a` está à esquerda (ou à direita) de `da`; ela encontra a face de `b`
        // do lado oposto em relação a `db`.
        let esquerda = face_do_lado(fim, true) == k;
        let face_b = face_do_lado(b_fim, !esquerda);
        *sk = s_da_face(a, fim, k, b, b_fim, face_b)?;
    }
    Some(s)
}

/// Os `s` novos da ponta `fim` de `a` encostando na face de `b` que está do lado de `a`.
fn encosto(a: &ParedeGeo, fim: bool, b: &ParedeGeo) -> Option<[f64; 2]> {
    let da = if fim { mul(a.u, -1.0) } else { a.u };
    let sentido = dot(da, b.n);
    if sentido.abs() <= 1e-6 {
        return None;
    }
    let face_b = usize::from(sentido > 0.0);
    let ponto_a = if fim {
        a.ponto(a.comprimento, 0.0)
    } else {
        a.inicio
    };
    let limite = 20.0 * a.espessura.max(b.espessura);
    let mut s = if fim { a.s_fim } else { a.s_ini };
    for (k, sk) in s.iter_mut().enumerate() {
        let p = soma(ponto_a, mul(a.n, a.f[k]));
        let t = (dot(sub(b.inicio, p), b.n) + b.f[face_b]) / sentido;
        if !t.is_finite() || t.abs() > limite {
            return None;
        }
        *sk = if fim { a.comprimento - t } else { t };
    }
    Some(s)
}

/// As peças da parede entre os vãos, como polígonos anti-horários na planta. A primeira peça
/// começa na ponta da parede (com a junção) e a última acaba na outra ponta.
pub fn pecas_da_parede(g: &ParedeGeo, vaos: &[(f64, f64)]) -> Vec<Vec<P>> {
    let mut limites: Vec<(Option<f64>, Option<f64>)> = Vec::new();
    let mut a: Option<f64> = None;
    for &(s0, s1) in vaos {
        limites.push((a, Some(s0)));
        a = Some(s1);
    }
    limites.push((a, None));
    let mut pecas = Vec::new();
    for (a, b) in limites {
        let mut lo = [0.0; 2];
        let mut hi = [0.0; 2];
        for k in 0..2 {
            lo[k] = a.map_or(g.s_ini[k], |a| a.max(g.s_ini[k]));
            hi[k] = b.map_or(g.s_fim[k], |b| b.min(g.s_fim[k]));
        }
        // Uma face sem extensão deixa um triângulo; as duas, nada.
        if (0..2).all(|k| hi[k] - lo[k] <= TOL) {
            continue;
        }
        let pts = vec![
            g.ponto(lo[0], g.f[0]),
            g.ponto(hi[0].max(lo[0]), g.f[0]),
            g.ponto(hi[1].max(lo[1]), g.f[1]),
            g.ponto(lo[1], g.f[1]),
        ];
        pecas.push(pts);
    }
    // O miolo de cada ponta de nó bom: um triângulo à parte (o contorno da união só serve a
    // polígono convexo, e o triângulo é convexo). Sai mesmo que uma abertura coma a ponta.
    for ponta in 0..2 {
        for tri in fatias_da_ponta(g, ponta) {
            pecas.push(tri.to_vec());
        }
    }
    // As fatias que vêm de paredes de fora da planta (do mesmo nó), no fim.
    for tri in &g.fatias_de_fora {
        pecas.push(tri.to_vec());
    }
    pecas
}

/// As fatias de nó de uma ponta com miolo: o triângulo (miolo, canto direito, canto esquerdo) e, se a
/// ponta é dona de um degrau, o triângulo (miolo, canto de `a`, canto de `b`). Anti-horárias. Vazio
/// fora de nó bom.
/// (Pública para a malha 3D, que monta os mesmos triângulos de miolo que a planta.)
pub fn fatias_da_ponta(g: &ParedeGeo, ponta: usize) -> Vec<[P; 3]> {
    let Some(mio) = g.miolo[ponta] else {
        return Vec::new();
    };
    let s = if ponta == 0 { g.s_ini } else { g.s_fim };
    let mut fatias = vec![anti_horario([
        mio.ponto,
        g.ponto(s[0], g.f[0]),
        g.ponto(s[1], g.f[1]),
    ])];
    if let Some([a, b]) = mio.degrau {
        fatias.push(anti_horario([mio.ponto, a, b]));
    }
    fatias
}

/// O triângulo com os vértices no sentido anti-horário (a mesma figura, a ordem só muda).
fn anti_horario(mut tri: [P; 3]) -> [P; 3] {
    if area_com_sinal(&tri) < 0.0 {
        tri.swap(1, 2);
    }
    tri
}
