//! Hachura: contornos com ilhas e as linhas do padrão recortadas por eles.
//!
//! # Regras
//!
//! - **Contornos** (em coordenadas da hachura): polilinha com bojo (sempre fechada), linha, arco,
//!   elipse e spline. As pontas vizinhas que quase coincidem viram o mesmo ponto (tolerância
//!   relativa ao tamanho, `1e-9`), e a borda gravada ao contrário é virada. As curvas viram
//!   retas pela tolerância das opções (ver [`OpcoesExibicao::tolerancia_mm`](super::OpcoesExibicao)).
//! - **Ilhas** pelo estilo do grupo 75: 0 todos os contornos; 1 só os dois níveis de fora; 2 só o
//!   de fora. O **nível** de um contorno é em quantos outros ele está (pela geometria, não pelas
//!   marcas do arquivo); contorno que encosta na borda de outro é contado dentro; contornos
//!   iguais: o de depois fica dentro do de antes.
//! - **Sólida**: um polígono cheio com todos os contornos que valem como anéis (par-ímpar).
//! - **Padrão**: cada linha do padrão (ângulo, origem, deslocamento, traços) corta os contornos,
//!   e entre cada par de cruzamentos (regra par-ímpar) entra o trecho com os traços do padrão. A
//!   reta do padrão que corre sobre um trecho reto do contorno não é desenhada (como o AutoCAD).
//!   No máximo `teto` linhas por hachura, com aviso ("padrão denso demais").
//!
//! # Tempo
//!
//! O programa original levava 12 s com 100 ilhas (antes de ser consertado) e o teste dele exige
//! menos de 2 s para 500 ilhas e menos de 8 s para 1000. Aqui o aninhamento pára de contar quando
//! o contorno já passou do nível que importa (estilos 1 e 2), cada par de contornos olha primeiro
//! a caixa de cada um, e a votação "dentro ou fora" termina quando três votos de diferença decidem
//! (nos contornos que não se cruzam todos os votos são iguais), e cada ponto é conferido contra o
//! outro contorno numa só passada (borda e dentro juntos).
//!
//! As retas do padrão **varrem** os pedaços do contorno: cada pedaço tem o intervalo que alcança
//! na direção da normal da família, e as retas (que vêm em ordem de `k`, logo de `Nr.P`) só olham
//! os pedaços cujo intervalo as contém. O tempo é (retas + pedaços) x log + cruzamentos, e não
//! retas x pedaços (50 mil lados com espaçamento 0,01 levavam 14,5 s em release e levam 6 ms).
//! Há ainda um teto de trabalho ([`TETO_DE_TRABALHO_DE_HACHURA`]) e outro, da montagem inteira,
//! que também conta o preparo dos contornos, o aninhamento das ilhas e o preparo de cada família de
//! linhas ([`TETO_DE_TRABALHO_DA_MONTAGEM`]). O intervalo de uma cônica na normal é o do arco (as
//! pontas e, se o extremo cai dentro do arco, o do círculo): um bojo minúsculo não faz toda reta
//! visitar todos os pedaços. Os números medidos estão em `docs/cad2d-rastreio.md`.
//!
//! # Memória
//!
//! Os contornos em retas têm um teto de pontos por hachura ([`LimitesHachura::pontos`]): passando
//! dele as curvas perdem lados (nunca abaixo de
//! [`LADOS_MINIMOS_POR_VOLTA`](super::LADOS_MINIMOS_POR_VOLTA) por volta) e, se nem isso cabe, o
//! contorno é cortado, sempre com aviso.

use modelo::{BordaHachura, ContornoHachura, Hachura, Ponto2D};

use super::TETO_DE_PONTOS_POR_ENTIDADE;
use super::geometria::{OrcamentoDeLados, caixa_dos_pontos, lados_do_arco, lados_minimos};

/// Máximo de linhas (traços e pontos) desenhadas por hachura. Acima disso, aviso.
pub const TETO_LINHAS_HACHURA: usize = 50_000;

/// Máximo de pedaços de contorno por hachura (as splines viram 512 retas por trecho): acima
/// disso o contorno é cortado, com aviso. Cada pedaço ocupa cerca de 130 bytes (26 MB no teto).
const MAXIMO_DE_PEDACOS: usize = 200_000;

/// Máximo de visitas do padrão de **uma** hachura: soma, por reta do padrão, dos pedaços de
/// contorno que a reta cruza (mais pares de cruzamento x trechos sobre a borda). Medido em
/// release, uma visita (com a criação do traço) custa menos de 0,2 microssegundo: 1 milhão de
/// visitas com 500 mil traços criados levam 0,2 s. Acima dele as retas que faltam não são feitas,
/// com aviso. (O teto de linhas, 50 mil, já limita quase todos os casos antes: cada visita que
/// cruza gera meio traço.) O que a montagem inteira pode gastar com hachuras, contornos e ilhas
/// incluídos, é o [`TETO_DE_TRABALHO_DA_MONTAGEM`], menor que este.
pub const TETO_DE_TRABALHO_DE_HACHURA: usize = 20_000_000;

/// Máximo de trabalho de **todas as hachuras de uma montagem** (a unidade é a mesma do
/// [`TETO_DE_TRABALHO_DE_HACHURA`]: uma visita de reta do padrão; medido em release, de 25 a 30 ns
/// por unidade). O que cada hachura gasta:
///
/// - preparo dos contornos: 2 por pedaço e 1 por 4 pontos;
/// - aninhamento das ilhas (estilos 1 e 2): 1/4 por par de contornos e 1/8 por lado do contorno
///   de fora a cada ponto conferido dentro da caixa dele;
/// - cada família de linhas do padrão: 1 por pedaço, mais `log2(pedaços) / 16` por pedaço, mais 1
///   por 16 pontos (a faixa, a lista de pedaços e a ordenação);
/// - cada reta do padrão: 1 por pedaço que ela alcança, mais 1 por par de cruzamentos contra
///   trecho sobre a borda.
///
/// A mesma hachura inserida muitas vezes é calculada **uma vez** por montagem. Passando do teto, a
/// hachura que estourou não é desenhada (ou só parte das linhas, se foi no padrão) e as seguintes
/// também não, sempre com aviso. Medido em release: 900 cópias de uma hachura de 100 mil lados em
/// 0,02 s (eram 6,7 s), 20 mil anéis concêntricos com ilhas em 0,3 s (eram 4 s).
pub const TETO_DE_TRABALHO_DA_MONTAGEM: usize = 10_000_000;

/// O gasto de trabalho de uma hachura: o total (contornos, ilhas, famílias e visitas) contra o que
/// a montagem ainda pode gastar, e só as visitas da varredura contra o teto da hachura.
struct Gasto {
    gasto: usize,
    teto: usize,
    visitas: usize,
    teto_visitas: usize,
}

impl Gasto {
    fn novo(teto: usize, teto_visitas: usize) -> Self {
        Gasto {
            gasto: 0,
            teto,
            visitas: 0,
            teto_visitas,
        }
    }

    /// Gasta `n` do total; `false` se passou do teto.
    fn gastar(&mut self, n: usize) -> bool {
        self.gasto = self.gasto.saturating_add(n);
        self.gasto <= self.teto
    }

    /// Gasta `n` em visitas da varredura (contam também no total); `false` se passou de algum
    /// dos dois tetos.
    fn visitar(&mut self, n: usize) -> bool {
        self.visitas = self.visitas.saturating_add(n);
        self.gastar(n) && self.visitas <= self.teto_visitas
    }

    fn estourou(&self) -> bool {
        self.gasto > self.teto
    }
}

/// Grau máximo de spline aceito (o AutoCAD vai até 25).
const GRAU_MAXIMO: i32 = 25;

/// Pedaço de um contorno: segmento (`ini` a `fim`) ou cônica `P(t) = C + U cos t + V sin t` com
/// `t` de `t0` a `t1` (radianos, `t1 > t0`). `ini` e `fim` são as pontas na ordem do contorno;
/// `invertido`: o contorno anda de `t1` para `t0`. Segmento de spline: `spline` aponta a borda e
/// `s0`, `s1` são os parâmetros de `ini` e `fim` (o cruzamento é refinado na curva).
#[derive(Clone, Copy)]
struct Pedaco<'a> {
    conica: bool,
    invertido: bool,
    ini: Ponto2D,
    fim: Ponto2D,
    c: Ponto2D,
    u: Ponto2D,
    v: Ponto2D,
    t0: f64,
    t1: f64,
    spline: Option<&'a BordaHachura>,
    s0: f64,
    s1: f64,
}

impl<'a> Pedaco<'a> {
    fn reto(a: Ponto2D, b: Ponto2D) -> Self {
        Pedaco {
            conica: false,
            invertido: false,
            ini: a,
            fim: b,
            c: Ponto2D::default(),
            u: Ponto2D::default(),
            v: Ponto2D::default(),
            t0: 0.0,
            t1: 0.0,
            spline: None,
            s0: 0.0,
            s1: 0.0,
        }
    }

    fn conico(c: Ponto2D, u: Ponto2D, v: Ponto2D, t0: f64, t1: f64, horario: bool) -> Self {
        let mut p = Pedaco {
            conica: true,
            invertido: horario,
            c,
            u,
            v,
            t0,
            t1,
            ..Pedaco::reto(Ponto2D::default(), Ponto2D::default())
        };
        if horario {
            p.ini = p.ponto(t1);
            p.fim = p.ponto(t0);
        } else {
            p.ini = p.ponto(t0);
            p.fim = p.ponto(t1);
        }
        p
    }

    fn ponto(&self, t: f64) -> Ponto2D {
        let (s, co) = t.sin_cos();
        Ponto2D::novo(
            self.c.x + self.u.x * co + self.v.x * s,
            self.c.y + self.u.y * co + self.v.y * s,
        )
    }
}

/// Um contorno de hachura: os pedaços e o contorno em pontos (cônicas e splines em retas), para
/// o sólido e para o nível.
struct Laco<'a> {
    pedacos: Vec<Pedaco<'a>>,
    poligono: Vec<Ponto2D>,
    caixa: Caixa,
}

#[derive(Clone, Copy)]
struct Caixa {
    x0: f64,
    y0: f64,
    x1: f64,
    y1: f64,
}

fn caixa_do_poligono(p: &[Ponto2D]) -> Caixa {
    match caixa_dos_pontos(p) {
        Some((mn, mx)) => Caixa {
            x0: mn.x,
            y0: mn.y,
            x1: mx.x,
            y1: mx.y,
        },
        None => Caixa {
            x0: 0.0,
            y0: 0.0,
            x1: 0.0,
            y1: 0.0,
        },
    }
}

/// Ponto da spline (de Boor, racional se tem pesos) no parâmetro `t`. A borda já passou por
/// [`spline_valida`].
fn ponto_da_spline(b: &BordaHachura, t: f64) -> Ponto2D {
    let BordaHachura::Spline {
        grau,
        nos,
        controle,
        pesos,
        ..
    } = b
    else {
        return Ponto2D::default();
    };
    let p = (*grau).max(0) as usize;
    let n = controle.len();
    let mut k = p;
    while k + 1 < n && t >= nos[k + 1] {
        k += 1;
    }
    let racional = pesos.len() == n;
    let mut x = vec![0.0; p + 1];
    let mut y = vec![0.0; p + 1];
    let mut w = vec![0.0; p + 1];
    for j in 0..=p {
        let ic = j + k - p;
        w[j] = if racional { pesos[ic] } else { 1.0 };
        x[j] = controle[ic].x * w[j];
        y[j] = controle[ic].y * w[j];
    }
    for r in 1..=p {
        for j in (r..=p).rev() {
            let den = nos[j + 1 + k - r] - nos[j + k - p];
            let alfa = if den == 0.0 {
                0.0
            } else {
                (t - nos[j + k - p]) / den
            };
            x[j] = (1.0 - alfa) * x[j - 1] + alfa * x[j];
            y[j] = (1.0 - alfa) * y[j - 1] + alfa * y[j];
            w[j] = (1.0 - alfa) * w[j - 1] + alfa * w[j];
        }
    }
    if w[p] == 0.0 {
        w[p] = 1.0;
    }
    Ponto2D::novo(x[p] / w[p], y[p] / w[p])
}

/// Os dados da spline fecham (grau entre 1 e 25, mais pontos que o grau, nós = pontos + grau + 1,
/// pesos sem número ruim)?
fn spline_valida(b: &BordaHachura) -> bool {
    let BordaHachura::Spline {
        grau,
        nos,
        controle,
        pesos,
        ..
    } = b
    else {
        return false;
    };
    let n = controle.len() as i64;
    (1..=GRAU_MAXIMO).contains(grau)
        && n > i64::from(*grau)
        && nos.len() as i64 == n + i64::from(*grau) + 1
        && (pesos.is_empty() || pesos.len() as i64 == n)
        && nos.windows(2).all(|w| w[0] <= w[1])
}

/// A spline em segmentos: 512 por trecho entre nós.
fn spline_em_pedacos<'a>(b: &'a BordaHachura, saida: &mut Vec<Pedaco<'a>>, limite: usize) {
    const POR_TRECHO: usize = 512;
    if !spline_valida(b) {
        return;
    }
    let BordaHachura::Spline {
        grau,
        nos,
        controle,
        ..
    } = b
    else {
        return;
    };
    let g = *grau as usize;
    let mut t0 = nos[g];
    let mut q0 = ponto_da_spline(b, t0);
    for i in g..controle.len() {
        let (ta, tb) = (nos[i], nos[i + 1]);
        if tb <= ta {
            continue;
        }
        for j in 1..=POR_TRECHO {
            if saida.len() >= limite {
                return;
            }
            let t = if j == POR_TRECHO {
                tb
            } else {
                ta + (tb - ta) * j as f64 / POR_TRECHO as f64
            };
            let q1 = ponto_da_spline(b, t);
            let mut p = Pedaco::reto(q0, q1);
            p.spline = Some(b);
            p.s0 = t0;
            p.s1 = t;
            saida.push(p);
            q0 = q1;
            t0 = t;
        }
    }
}

/// Os pedaços de um contorno (retas e cônicas), com as pontas já emendadas. `cortado` sobe se o
/// limite de pedaços foi atingido.
fn pedacos_do_contorno<'a>(
    ct: &'a ContornoHachura,
    orcamento: &mut usize,
    cortado: &mut bool,
) -> Vec<Pedaco<'a>> {
    let mut l: Vec<Pedaco<'a>> = Vec::new();
    let limite = (*orcamento).min(MAXIMO_DE_PEDACOS);
    if ct.e_polilinha() {
        let n = ct.vertices.len();
        for j in 0..n {
            if l.len() >= limite {
                *cortado = true;
                break;
            }
            let va = ct.vertices[j];
            let vb = ct.vertices[(j + 1) % n];
            let (dx, dy) = (vb.x - va.x, vb.y - va.y);
            let comp = dx.hypot(dy);
            if comp == 0.0 {
                continue;
            }
            let (pa, pb) = (Ponto2D::novo(va.x, va.y), Ponto2D::novo(vb.x, vb.y));
            if va.bojo == 0.0 {
                l.push(Pedaco::reto(pa, pb));
                continue;
            }
            // A mesma conta do bojo da polilinha.
            let teta = 4.0 * va.bojo.atan();
            let r = comp * (1.0 + va.bojo * va.bojo) / (4.0 * va.bojo.abs());
            let cen = Ponto2D::novo(
                (va.x + vb.x) / 2.0 - dy * (1.0 - va.bojo * va.bojo) / (4.0 * va.bojo),
                (va.y + vb.y) / 2.0 + dx * (1.0 - va.bojo * va.bojo) / (4.0 * va.bojo),
            );
            let a1 = (va.y - cen.y).atan2(va.x - cen.x);
            let u = Ponto2D::novo(r, 0.0);
            let v = Ponto2D::novo(0.0, r);
            let mut p = if teta > 0.0 {
                Pedaco::conico(cen, u, v, a1, a1 + teta, false)
            } else {
                Pedaco::conico(cen, u, v, a1 + teta, a1, true)
            };
            // Pontas exatas: os vértices.
            p.ini = pa;
            p.fim = pb;
            l.push(p);
        }
    } else {
        for b in &ct.bordas {
            if l.len() >= limite {
                *cortado = true;
                break;
            }
            match b {
                BordaHachura::Linha { inicio, fim } => {
                    if inicio.x != fim.x || inicio.y != fim.y {
                        l.push(Pedaco::reto(*inicio, *fim));
                    }
                }
                BordaHachura::Arco {
                    centro,
                    raio,
                    angulo_inicio,
                    angulo_fim,
                    anti_horario,
                } => {
                    if !(*raio > 0.0) {
                        continue;
                    }
                    let u = Ponto2D::novo(*raio, 0.0);
                    let v = Ponto2D::novo(0.0, *raio);
                    l.push(pedaco_de_borda_conica(
                        *centro,
                        u,
                        v,
                        *angulo_inicio,
                        *angulo_fim,
                        *anti_horario,
                    ));
                }
                BordaHachura::Elipse {
                    centro,
                    eixo_maior,
                    razao,
                    angulo_inicio,
                    angulo_fim,
                    anti_horario,
                } => {
                    let u = *eixo_maior;
                    if u.x == 0.0 && u.y == 0.0 {
                        continue;
                    }
                    let v = Ponto2D::novo(-u.y * razao, u.x * razao);
                    l.push(pedaco_de_borda_conica(
                        *centro,
                        u,
                        v,
                        *angulo_inicio,
                        *angulo_fim,
                        *anti_horario,
                    ));
                }
                BordaHachura::Spline { .. } => spline_em_pedacos(b, &mut l, limite),
            }
        }
    }
    *orcamento = orcamento.saturating_sub(l.len());
    if l.is_empty() {
        return l;
    }
    // Tolerância de emenda: relativa ao tamanho do contorno.
    let mut tam = 0.0_f64;
    for p in &l {
        tam = tam
            .max(p.ini.x.abs())
            .max(p.ini.y.abs())
            .max(p.fim.x.abs())
            .max(p.fim.y.abs());
    }
    let tol_emenda = 1e-9 * tam.max(1.0);
    let perto =
        |a: Ponto2D, b: Ponto2D| (a.x - b.x).abs() <= tol_emenda && (a.y - b.y).abs() <= tol_emenda;
    let n = l.len();
    for j in 0..n {
        let q = (j + n - 1) % n;
        let fim_anterior = l[q].fim;
        let mut p = l[j];
        if perto(fim_anterior, p.ini) {
            p.ini = fim_anterior;
        } else if perto(fim_anterior, p.fim) && !perto(p.ini, p.fim) {
            // Borda gravada no sentido contrário: vira.
            std::mem::swap(&mut p.ini, &mut p.fim);
            std::mem::swap(&mut p.s0, &mut p.s1);
            p.invertido = !p.invertido;
            p.ini = fim_anterior;
        }
        l[j] = p;
    }
    l
}

/// Lados ideais de uma cônica (a flecha não passa de `tol`) e o mínimo que ela guarda ao ser
/// simplificada; um pedaço reto vale um ponto.
fn lados_do_pedaco(p: &Pedaco<'_>, tol: f64) -> (usize, usize) {
    if !p.conica {
        return (1, 1);
    }
    let raio = p.u.x.hypot(p.u.y).max(p.v.x.hypot(p.v.y));
    let varre = p.t1 - p.t0;
    let ideal = lados_do_arco(raio, varre, tol).max(2);
    (ideal, lados_minimos(varre).min(ideal))
}

/// Os contornos em pontos: cada cônica em lados que não se afastam mais que `tol`, dentro do
/// orçamento de pontos da hachura (`pontos`, todos os contornos juntos). Faltando orçamento, as
/// cônicas perdem lados (nunca abaixo de [`LADOS_MINIMOS_POR_VOLTA`](super::LADOS_MINIMOS_POR_VOLTA) por volta, `simplificado`);
/// faltando até para o mínimo, o contorno é cortado nesse pedaço (`cortado`).
fn lacos_em_pontos<'a>(
    todos: Vec<Vec<Pedaco<'a>>>,
    tol: f64,
    pontos: usize,
    cortado: &mut bool,
    simplificado: &mut bool,
) -> Vec<Laco<'a>> {
    let (mut retos, mut curvos) = (0usize, 0usize);
    for p in todos.iter().flatten() {
        if p.conica {
            curvos += 1;
        } else {
            retos += 1;
        }
    }
    // Os pontos dos pedaços retos entram primeiro na conta; o resto se reparte entre as cônicas.
    let mut orc = OrcamentoDeLados::novo(pontos.saturating_sub(retos), curvos);
    let mut saida = Vec::with_capacity(todos.len());
    for mut l in todos {
        if l.is_empty() {
            continue;
        }
        let mut poligono: Vec<Ponto2D> = Vec::new();
        let mut mantidos = l.len();
        for (j, p) in l.iter().enumerate() {
            let (ideal, minimo) = lados_do_pedaco(p, tol);
            let n = if p.conica {
                orc.pedir(ideal, minimo, 1)
            } else {
                Some(1)
            };
            let Some(n) = n else {
                mantidos = j;
                break;
            };
            poligono.push(p.ini);
            if p.conica {
                for k in 1..n {
                    let f = k as f64 / n as f64;
                    let t = if p.invertido {
                        p.t1 - (p.t1 - p.t0) * f
                    } else {
                        p.t0 + (p.t1 - p.t0) * f
                    };
                    poligono.push(p.ponto(t));
                }
            }
        }
        if mantidos < l.len() {
            *cortado = true;
            l.truncate(mantidos);
        }
        saida.push(Laco {
            caixa: caixa_do_poligono(&poligono),
            pedacos: l,
            poligono,
        });
    }
    *simplificado |= orc.reduzido;
    saida
}

/// Pedaço cônico de uma borda de arco ou elipse. Horário (`anti_horario` falso): os ângulos
/// gravados são os do arco espelhado; o arco anda de `-início` a `-fim` no sentido horário
/// (conferido com o AutoCAD 2020, `cad12`).
fn pedaco_de_borda_conica<'a>(
    centro: Ponto2D,
    u: Ponto2D,
    v: Ponto2D,
    inicio: f64,
    fim: f64,
    anti_horario: bool,
) -> Pedaco<'a> {
    let (a0, a2) = if anti_horario {
        (inicio, fim)
    } else {
        (-fim, -inicio)
    };
    let mut varre = a2 - a0;
    if varre.abs() >= 360.0 - 1e-9 {
        varre = 360.0;
    } else {
        varre -= 360.0 * (varre / 360.0).floor();
        if varre == 0.0 {
            varre = 360.0;
        }
    }
    Pedaco::conico(
        centro,
        u,
        v,
        a0.to_radians(),
        (a0 + varre).to_radians(),
        !anti_horario,
    )
}

// ---------------------------------------------------------------------------------------
// Ilhas
// ---------------------------------------------------------------------------------------

/// Ponto contra um contorno, numa só passada: está na borda (a menos de `tol`), dentro (regra
/// par-ímpar) ou fora?
#[derive(PartialEq)]
enum Posicao {
    Borda,
    Dentro,
    Fora,
}

fn posicao_do_ponto(
    q: Ponto2D,
    pol: &[Ponto2D],
    c: &Caixa,
    tol: f64,
    custo: &mut usize,
) -> Posicao {
    if q.x < c.x0 - tol || q.x > c.x1 + tol || q.y < c.y0 - tol || q.y > c.y1 + tol {
        return Posicao::Fora;
    }
    // Um passo por lado do contorno (`custo` conta em oitavos de unidade de trabalho).
    *custo = custo.saturating_add(pol.len());
    let tol2 = tol * tol;
    let mut dentro = false;
    let Some(mut j) = pol.len().checked_sub(1) else {
        return Posicao::Fora;
    };
    for i in 0..pol.len() {
        let (a, b) = (pol[j], pol[i]);
        // Distância ao segmento.
        let (dx, dy) = (b.x - a.x, b.y - a.y);
        let l2 = dx * dx + dy * dy;
        let (px, py) = (q.x - a.x, q.y - a.y);
        let d2 = if l2 <= 0.0 {
            px * px + py * py
        } else {
            let t = ((px * dx + py * dy) / l2).clamp(0.0, 1.0);
            let (ex, ey) = (px - t * dx, py - t * dy);
            ex * ex + ey * ey
        };
        if d2 <= tol2 {
            return Posicao::Borda;
        }
        if (b.y > q.y) != (a.y > q.y) && q.x < a.x + (b.x - a.x) * (q.y - a.y) / (b.y - a.y) {
            dentro = !dentro;
        }
        j = i;
    }
    if dentro {
        Posicao::Dentro
    } else {
        Posicao::Fora
    }
}

fn area_do_poligono(p: &[Ponto2D]) -> f64 {
    let Some(mut j) = p.len().checked_sub(1) else {
        return 0.0;
    };
    let mut s = 0.0;
    for i in 0..p.len() {
        s += p[j].x * p[i].y - p[i].x * p[j].y;
        j = i;
    }
    s.abs() / 2.0
}

/// O contorno A fica dentro do contorno B? (`custo` soma o trabalho em oitavos de unidade.) Vota com os vértices de A e os meios entre eles; o
/// ponto na borda de B (contornos que se tocam) não vota. A votação pára quando a maioria já
/// está decidida, ou quando um lado tem três votos a mais (contornos que não se cruzam votam
/// todos igual). Todos na borda (contornos iguais ou um sobre o outro): o de área menor fica
/// dentro; com áreas iguais, o que vem depois (`ia > ib`).
fn laco_dentro_de(
    a: &Laco<'_>,
    b: &Laco<'_>,
    ia: usize,
    ib: usize,
    tol: f64,
    custo: &mut usize,
) -> bool {
    let (ca, cb) = (&a.caixa, &b.caixa);
    let (pa, pb) = (&a.poligono, &b.poligono);
    // O par custa 2 oitavos de unidade; cada voto dentro da caixa, 1 oitavo por lado do contorno
    // de fora.
    *custo = custo.saturating_add(2);
    // Caixas separadas: tudo fora.
    if !pa.is_empty()
        && (ca.x1 + tol < cb.x0
            || ca.x0 - tol > cb.x1
            || ca.y1 + tol < cb.y0
            || ca.y0 - tol > cb.y1)
    {
        return false;
    }
    let (mut dentro, mut fora) = (0_i64, 0_i64);
    let mut faltam = 2 * pa.len() as i64;
    let mut decidido = false;
    for k in 0..pa.len() {
        let q = pa[(k + 1) % pa.len()];
        let meio = Ponto2D::novo((pa[k].x + q.x) / 2.0, (pa[k].y + q.y) / 2.0);
        for ponto in [pa[k], meio] {
            faltam -= 1;
            match posicao_do_ponto(ponto, pb, cb, tol, custo) {
                Posicao::Borda => {}
                Posicao::Dentro => dentro += 1,
                Posicao::Fora => fora += 1,
            }
        }
        if dentro + fora > 0
            && (dentro > fora + faltam || fora >= dentro + faltam || (dentro - fora).abs() >= 3)
        {
            decidido = true;
            break;
        }
    }
    if decidido || dentro + fora > 0 {
        return dentro > fora;
    }
    let (aa, ab) = (area_do_poligono(pa), area_do_poligono(pb));
    if (aa - ab).abs() > tol * tol {
        aa < ab
    } else {
        ia > ib
    }
}

/// Quantos pedaços e quantos pontos os contornos têm.
fn totais(lacos: &[Laco<'_>]) -> (usize, usize) {
    lacos.iter().fold((0usize, 0usize), |(a, b), l| {
        (a + l.pedacos.len(), b + l.poligono.len())
    })
}

/// Os contornos que valem pelo estilo de ilha (grupo 75): 0 todos, 1 níveis 0 e 1, 2 só o nível
/// 0. O nível é a contagem de contornos em que o contorno está.
fn lacos_pelo_estilo<'a>(
    h: &'a Hachura,
    tol: f64,
    pontos: usize,
    gasto: &mut Gasto,
    cortado: &mut bool,
    simplificado: &mut bool,
) -> Vec<Laco<'a>> {
    let mut orcamento = MAXIMO_DE_PEDACOS;
    let pedacos: Vec<Vec<Pedaco<'a>>> = h
        .contornos
        .iter()
        .map(|ct| pedacos_do_contorno(ct, &mut orcamento, cortado))
        .collect();
    let todos: Vec<Laco<'a>> = lacos_em_pontos(pedacos, tol, pontos, cortado, simplificado)
        .into_iter()
        .filter(|l| l.poligono.len() >= 2)
        .collect();
    // O preparo: 2 por pedaço, 1 por 4 pontos.
    let (n_pedacos, n_pontos) = totais(&todos);
    if !gasto.gastar(n_pedacos.saturating_mul(2).saturating_add(n_pontos / 4)) {
        return Vec::new();
    }
    let maximo = match h.estilo {
        1 => 1,
        2 => 0,
        _ => usize::MAX,
    };
    if maximo == usize::MAX {
        return todos;
    }
    // Tolerância da borda: um milionésimo da diagonal da hachura.
    let mut tol_borda = 1e-6;
    if let Some((x0, y0, x1, y1)) =
        todos
            .iter()
            .fold(None, |acc: Option<(f64, f64, f64, f64)>, l| {
                Some(match acc {
                    None => (l.caixa.x0, l.caixa.y0, l.caixa.x1, l.caixa.y1),
                    Some((a, b, c, d)) => (
                        a.min(l.caixa.x0),
                        b.min(l.caixa.y0),
                        c.max(l.caixa.x1),
                        d.max(l.caixa.y1),
                    ),
                })
            })
    {
        tol_borda = (1e-6 * (x1 - x0).hypot(y1 - y0)).max(1e-9);
    }
    let mut valem = Vec::with_capacity(todos.len());
    for (i, a) in todos.iter().enumerate() {
        let mut nivel = 0;
        let mut custo = 0usize;
        for (j, b) in todos.iter().enumerate() {
            if j != i && b.poligono.len() >= 3 && laco_dentro_de(a, b, i, j, tol_borda, &mut custo)
            {
                nivel += 1;
                if nivel > maximo {
                    break;
                }
            }
        }
        if !gasto.gastar(custo / 8) {
            // Trabalho demais nas ilhas: sem o nível de cada contorno a hachura não vale.
            return Vec::new();
        }
        valem.push(nivel <= maximo);
    }
    todos
        .into_iter()
        .zip(valem)
        .filter_map(|(l, v)| v.then_some(l))
        .collect()
}

// ---------------------------------------------------------------------------------------
// Linhas do padrão
// ---------------------------------------------------------------------------------------

/// Cruzamentos de uma reta do padrão com um pedaço de contorno. A reta é `h(P) = Nr.P - Hk = 0` e
/// a posição ao longo dela é `Ur.P`. Lado: `h > 0` "dentro", `h <= 0` "fora"; cada troca de lado
/// entre pontas e meios conta uma vez (vértice tocado conta duas, ou nenhuma).
fn cruzar_pedaco(
    p: &Pedaco<'_>,
    nr: Ponto2D,
    ur: Ponto2D,
    hk: f64,
    tol: f64,
    ts: &mut Vec<f64>,
    sobre: &mut Vec<f64>,
) {
    let h = |q: Ponto2D| nr.x * q.x + nr.y * q.y - hk;
    let pos = |q: Ponto2D| ur.x * q.x + ur.y * q.y;
    let dois = std::f64::consts::TAU;
    if !p.conica {
        let (ha, hb) = (h(p.ini), h(p.fim));
        if ha.abs() <= tol && hb.abs() <= tol {
            // Reta do padrão em cima do contorno: o trecho não é desenhado (AutoCAD, cad12).
            sobre.push(pos(p.ini));
            sobre.push(pos(p.fim));
        }
        if (ha > 0.0) != (hb > 0.0) {
            let x = if let Some(spline) = p.spline {
                // Refina na curva (a corda erra alguns milésimos).
                let (mut lo, mut hi) = (p.s0, p.s1);
                for _ in 0..60 {
                    let mid = (lo + hi) / 2.0;
                    if (h(ponto_da_spline(spline, mid)) > 0.0) == (ha > 0.0) {
                        lo = mid;
                    } else {
                        hi = mid;
                    }
                }
                ponto_da_spline(spline, (lo + hi) / 2.0)
            } else {
                Ponto2D::novo(
                    p.ini.x + (p.fim.x - p.ini.x) * ha / (ha - hb),
                    p.ini.y + (p.fim.y - p.ini.y) * ha / (ha - hb),
                )
            };
            ts.push(pos(x));
        }
        return;
    }
    // Cônica: h(t) = Kc + Ac cos t + Bc sin t = Kc + Rc cos(t - Fi).
    let (e0, e1) = if p.invertido {
        (p.fim, p.ini)
    } else {
        (p.ini, p.fim)
    };
    let kc = h(p.c);
    let ac = nr.x * p.u.x + nr.y * p.u.y;
    let bc = nr.x * p.v.x + nr.y * p.v.y;
    let rc = ac.hypot(bc);
    let mut raizes = [0.0_f64; 4];
    let mut n_raiz = 0usize;
    let raiz = |c: f64, raizes: &mut [f64; 4], n_raiz: &mut usize| {
        let mut r = c + dois * ((p.t0 - c) / dois).ceil();
        // No máximo uma volta e meia; ângulo enorme não pode travar.
        for _ in 0..3 {
            if !(r < p.t1) {
                break;
            }
            if r > p.t0 + 1e-12 && r < p.t1 - 1e-12 && *n_raiz < 4 {
                raizes[*n_raiz] = r;
                *n_raiz += 1;
            }
            r += dois;
        }
    };
    if rc > 0.0 && kc.abs() <= rc {
        let fi = bc.atan2(ac);
        let de = (-kc / rc).clamp(-1.0, 1.0).acos();
        raiz(fi - de, &mut raizes, &mut n_raiz);
        if de > 1e-12 {
            raiz(fi + de, &mut raizes, &mut n_raiz);
        }
    }
    raizes[..n_raiz].sort_by(f64::total_cmp);
    // Lados: ponta t0, meios entre as raízes, ponta t1.
    let mut lados = [false; 8];
    let mut locais = [Ponto2D::default(); 7];
    lados[0] = h(e0) > 0.0;
    locais[0] = e0;
    for i in 0..=n_raiz {
        let ha = if i == 0 { p.t0 } else { raizes[i - 1] };
        let hb = if i == n_raiz { p.t1 } else { raizes[i] };
        lados[i + 1] = h(p.ponto((ha + hb) / 2.0)) > 0.0;
        if i < n_raiz {
            locais[i + 1] = p.ponto(raizes[i]);
        }
    }
    lados[n_raiz + 2] = h(e1) > 0.0;
    locais[n_raiz + 1] = e1;
    for i in 0..=n_raiz + 1 {
        if lados[i] != lados[i + 1] {
            ts.push(pos(locais[i]));
        }
    }
}

/// Uma reta de traço (A a B) ou ponto (A = B), em coordenadas da hachura.
pub type Traco = (Ponto2D, Ponto2D);

/// Um pedaço de contorno para a varredura das retas de uma família: `[lo, hi]` é o intervalo de
/// `Nr.P` que o pedaço alcança (já alargado pela tolerância) e `la`/`pe` o acham nos laços.
struct Item {
    lo: f64,
    hi: f64,
    la: usize,
    pe: usize,
}

/// O intervalo de `Nr.P` que uma cônica alcança: as duas pontas e, só se o ângulo do extremo cai
/// dentro de `[t0, t1]`, o de `c + r` (máximo) e o de `c - r` (mínimo). Antes valia sempre o do
/// círculo inteiro, e um bojo minúsculo (arco quase reto, de raio enorme) fazia toda reta visitar
/// todos os pedaços.
fn intervalo_da_conica(p: &Pedaco<'_>, nr: Ponto2D) -> (f64, f64) {
    let c = nr.x * p.c.x + nr.y * p.c.y;
    let a = nr.x * p.u.x + nr.y * p.u.y;
    let b = nr.x * p.v.x + nr.y * p.v.y;
    let r = a.hypot(b);
    let fi = b.atan2(a);
    if !(p.t0.is_finite() && p.t1.is_finite() && fi.is_finite() && r.is_finite()) {
        return (c - r, c + r);
    }
    let (wa, wb) = (
        nr.x * p.ini.x + nr.y * p.ini.y,
        nr.x * p.fim.x + nr.y * p.fim.y,
    );
    let (mut lo, mut hi) = (wa.min(wb), wa.max(wb));
    // O ângulo `x` (ou `x` mais voltas) está em `[t0, t1]`?
    let dentro = |x: f64| {
        let dois = std::f64::consts::TAU;
        p.t1 - p.t0 >= dois || x + dois * ((p.t0 - x) / dois).ceil() <= p.t1
    };
    if dentro(fi) {
        hi = hi.max(c + r);
    }
    if dentro(fi + std::f64::consts::PI) {
        lo = lo.min(c - r);
    }
    (lo, hi)
}

/// Os pedaços de todos os laços com o intervalo que cada um alcança na direção da normal `nr`: a
/// reta de `Nr.P = hk` só pode cruzar (ou correr sobre) o pedaço se `hk` está no intervalo. Reta
/// e spline (cruzamento medido pela corda): as duas pontas; cônica: o centro mais ou menos o raio.
fn itens_da_familia(lacos: &[Laco<'_>], nr: Ponto2D, tol: f64) -> Vec<Item> {
    let mut itens = Vec::new();
    for (la, laco) in lacos.iter().enumerate() {
        for (pe, p) in laco.pedacos.iter().enumerate() {
            let (lo, hi) = if p.conica {
                intervalo_da_conica(p, nr)
            } else {
                let (wa, wb) = (
                    nr.x * p.ini.x + nr.y * p.ini.y,
                    nr.x * p.fim.x + nr.y * p.fim.y,
                );
                (wa.min(wb), wa.max(wb))
            };
            itens.push(Item {
                lo: lo - tol,
                hi: hi + tol,
                la,
                pe,
            });
        }
    }
    itens
}

/// As linhas do padrão recortadas pelos contornos. Devolve os traços, se chegou ao teto de
/// linhas e se chegou ao teto de trabalho (retas x pedaços visitados, `limites.trabalho`).
fn tracos_da_hachura(
    h: &Hachura,
    lacos: &[Laco<'_>],
    limites: &LimitesHachura,
    gasto: &mut Gasto,
    avisos: &mut Vec<String>,
) -> (Vec<Traco>, bool, bool) {
    let teto = limites.linhas;
    let mut saida: Vec<Traco> = Vec::new();
    let mut limitada = false;
    let mut trabalho_cortado = false;
    // O preparo de cada família: a faixa sobre os pontos, a lista dos pedaços e a ordenação.
    let (n_pedacos, n_pontos) = totais(lacos);
    let preparo = n_pedacos
        .saturating_add(n_pedacos.saturating_mul(n_pedacos.max(2).ilog2() as usize) / 16)
        .saturating_add(n_pontos / 16)
        .saturating_add(1);
    let mut ts: Vec<f64> = Vec::new();
    let mut sobre: Vec<f64> = Vec::new();
    for lp in &h.linhas {
        if limitada || trabalho_cortado {
            break;
        }
        let ang = lp.angulo.to_radians();
        let ur = Ponto2D::novo(ang.cos(), ang.sin());
        let nr = Ponto2D::novo(-ur.y, ur.x);
        // Distância entre as retas da família.
        let s = nr.x * lp.deslocamento.x + nr.y * lp.deslocamento.y;
        if !(s.abs() >= 1e-9) {
            avisar(
                avisos,
                "Linha de padrão de hachura sem espaçamento não desenhada.",
            );
            continue;
        }
        let periodo: f64 = lp.tracos.iter().map(|d| d.abs()).sum();
        let so_espaco = lp.tracos.iter().all(|d| *d < 0.0);
        if !lp.tracos.is_empty() && (so_espaco || periodo < 1e-9 || !periodo.is_finite()) {
            avisar(
                avisos,
                if so_espaco {
                    "Linha de padrão de hachura só com espaços não desenhada."
                } else {
                    "Linha de padrão de hachura com traços de comprimento zero não desenhada."
                },
            );
            continue;
        }
        if !gasto.gastar(preparo) {
            trabalho_cortado = true;
            break;
        }
        // Faixa de retas que passam pelos contornos.
        let base_n = nr.x * lp.base.x + nr.y * lp.base.y;
        let mut faixa: Option<(f64, f64)> = None;
        for la in lacos {
            for q in &la.poligono {
                let w = nr.x * (q.x - lp.base.x) + nr.y * (q.y - lp.base.y);
                faixa = Some(match faixa {
                    None => (w, w),
                    Some((a, b)) => (a.min(w), b.max(w)),
                });
            }
        }
        let Some((wmin, wmax)) = faixa else { continue };
        // Tolerância de reta sobre o contorno: relativa ao tamanho.
        let tol_h = 1e-9 * (1.0_f64).max(wmin.abs().max(wmax.abs()) + base_n.abs());
        let (mut a, mut b) = (wmin / s, wmax / s);
        if a > b {
            std::mem::swap(&mut a, &mut b);
        }
        if !(a.is_finite() && b.is_finite()) {
            continue;
        }
        if b - a > 4.0 * teto as f64 {
            // Retas demais: desenha as primeiras até o teto.
            b = a + 4.0 * teto as f64;
            limitada = true;
        }
        let kmin = (a.floor() as i64).saturating_sub(1);
        let kmax = (b.ceil() as i64).saturating_add(1);
        // Varredura: as retas da família vêm em ordem de `k`, então `hk` só cresce (s > 0) ou só
        // diminui (s < 0). Em `g = sinal * hk` ele sempre cresce: cada pedaço entra na lista de
        // ativos quando `g` alcança o começo do intervalo dele e sai quando passa do fim, e cada
        // reta só olha os ativos (e não todos os pedaços do contorno).
        let sinal = if s > 0.0 { 1.0 } else { -1.0 };
        let mut itens = itens_da_familia(lacos, nr, tol_h);
        for it in &mut itens {
            if sinal < 0.0 {
                (it.lo, it.hi) = (-it.hi, -it.lo);
            }
        }
        let mut ordem: Vec<usize> = (0..itens.len()).collect();
        ordem.sort_by(|&p, &q| itens[p].lo.total_cmp(&itens[q].lo));
        let mut proximo_item = 0usize;
        let mut ativos: Vec<usize> = Vec::new();
        let mut k = kmin;
        while k <= kmax && saida.len() < teto {
            let hk = base_n + k as f64 * s;
            ts.clear();
            sobre.clear();
            let g = sinal * hk;
            while proximo_item < ordem.len() && itens[ordem[proximo_item]].lo <= g {
                ativos.push(ordem[proximo_item]);
                proximo_item += 1;
            }
            ativos.retain(|&i| itens[i].hi >= g);
            if !gasto.visitar(ativos.len() + 1) {
                trabalho_cortado = true;
                break;
            }
            for &i in &ativos {
                let it = &itens[i];
                cruzar_pedaco(
                    &lacos[it.la].pedacos[it.pe],
                    nr,
                    ur,
                    hk,
                    tol_h,
                    &mut ts,
                    &mut sobre,
                );
            }
            ts.sort_by(f64::total_cmp);
            // Cada par de cruzamentos é recortado por cada trecho em que a reta corre sobre a
            // borda: também conta como trabalho.
            if !gasto.visitar((ts.len() / 2).saturating_mul(sobre.len() / 2)) {
                trabalho_cortado = true;
                break;
            }
            // Origem dos traços: base + k * deslocamento.
            let t0k = ur.x * (lp.base.x + k as f64 * lp.deslocamento.x)
                + ur.y * (lp.base.y + k as f64 * lp.deslocamento.y);
            let mut partes: Vec<(f64, f64)> = Vec::new();
            for par in ts.as_chunks::<2>().0 {
                // O trecho dentro do contorno sem os pedaços em que a reta corre sobre a borda
                // (esses não são desenhados, como o AutoCAD).
                partes.clear();
                partes.push((par[0], par[1]));
                for c in sobre.as_chunks::<2>().0 {
                    let (s0, s1) = (c[0].min(c[1]), c[0].max(c[1]));
                    let mut novas: Vec<(f64, f64)> = Vec::with_capacity(partes.len() + 1);
                    for &(a, b) in &partes {
                        if s1 <= a || s0 >= b {
                            novas.push((a, b));
                            continue;
                        }
                        if s0 > a {
                            novas.push((a, s0));
                        }
                        if s1 < b {
                            novas.push((s1, b));
                        }
                    }
                    partes = novas;
                }
                for &(ta, tb) in &partes {
                    let folga = 1e-9 * (1.0_f64).max(ta.abs().max(tb.abs()));
                    if tb - ta <= folga {
                        continue;
                    }
                    let por = |t1: f64, t2: f64, saida: &mut Vec<Traco>, limitada: &mut bool| {
                        if saida.len() >= teto {
                            *limitada = true;
                            return;
                        }
                        saida.push((
                            Ponto2D::novo(t1 * ur.x + hk * nr.x, t1 * ur.y + hk * nr.y),
                            Ponto2D::novo(t2 * ur.x + hk * nr.x, t2 * ur.y + hk * nr.y),
                        ));
                    };
                    if lp.tracos.is_empty() {
                        por(ta, tb, &mut saida, &mut limitada);
                        continue;
                    }
                    let mut ini = t0k + periodo * ((ta - t0k) / periodo).floor();
                    let mut voltas = 0usize;
                    while ini <= tb + folga && !limitada {
                        let mut pos = ini;
                        for &d in &lp.tracos {
                            if d > 0.0 {
                                if pos + d > ta + folga && pos < tb - folga {
                                    por(pos.max(ta), (pos + d).min(tb), &mut saida, &mut limitada);
                                }
                            } else if d == 0.0 && pos >= ta - folga && pos <= tb + folga {
                                por(pos, pos, &mut saida, &mut limitada);
                            }
                            pos += d.abs();
                        }
                        ini += periodo;
                        voltas += 1;
                        if voltas > 4 * teto {
                            limitada = true;
                            break;
                        }
                    }
                }
            }
            // `kmax` pode ser `i64::MAX` com escala minúscula: não deixa o contador estourar.
            let Some(proximo) = k.checked_add(1) else {
                break;
            };
            k = proximo;
        }
        if saida.len() >= teto {
            limitada = true;
        }
    }
    (saida, limitada, trabalho_cortado)
}

fn avisar(avisos: &mut Vec<String>, texto: &str) {
    if !avisos.iter().any(|a| a == texto) {
        avisos.push(texto.to_owned());
    }
}

/// Os tetos de uma hachura (cada um com aviso quando corta).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LimitesHachura {
    /// Máximo de linhas (traços e pontos) do padrão.
    pub linhas: usize,
    /// Máximo de pontos dos contornos em retas (todos os contornos da hachura juntos).
    pub pontos: usize,
    /// Máximo de visitas do padrão de uma hachura: soma, por reta, dos pedaços de contorno que ela
    /// alcança (padrão: [`TETO_DE_TRABALHO_DE_HACHURA`]).
    pub trabalho: usize,
    /// Máximo de trabalho total da hachura, com o preparo dos contornos, as ilhas e as famílias de
    /// linhas (padrão: [`TETO_DE_TRABALHO_DA_MONTAGEM`]; a montagem passa o que ainda sobra dele).
    pub trabalho_total: usize,
}

impl Default for LimitesHachura {
    fn default() -> Self {
        LimitesHachura {
            linhas: TETO_LINHAS_HACHURA,
            pontos: TETO_DE_PONTOS_POR_ENTIDADE,
            trabalho: TETO_DE_TRABALHO_DE_HACHURA,
            trabalho_total: TETO_DE_TRABALHO_DA_MONTAGEM,
        }
    }
}

/// O que a hachura vira, em coordenadas da hachura.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct HachuraCalculada {
    /// Sem contorno que valha: nada a desenhar.
    pub sem_contorno: bool,
    /// Hachura sólida: os anéis (o par-ímpar pinta o que está dentro de um número ímpar deles).
    pub aneis: Vec<Vec<Ponto2D>>,
    /// Hachura de padrão: as retas recortadas.
    pub tracos: Vec<Traco>,
    /// Chegou ao teto de linhas.
    pub limitada: bool,
    /// Chegou ao teto de trabalho: as retas que faltavam não foram feitas.
    pub trabalho_cortado: bool,
    /// O trabalho dos contornos e das ilhas passou do teto antes de a hachura ficar pronta: nada
    /// foi calculado (`sem_contorno` também sobe).
    pub sem_trabalho: bool,
    /// O trabalho gasto (ver [`TETO_DE_TRABALHO_DA_MONTAGEM`]).
    pub trabalho: usize,
    /// Contorno complexo demais, cortado.
    pub contorno_cortado: bool,
    /// Os contornos não cabiam no teto de pontos: as curvas ficaram com menos lados que a
    /// tolerância pedia (nunca menos que [`LADOS_MINIMOS_POR_VOLTA`](super::LADOS_MINIMOS_POR_VOLTA) por volta).
    pub simplificada: bool,
    pub avisos: Vec<String>,
}

/// Calcula a hachura: os anéis (sólida) ou os traços (padrão), com as ilhas pelo estilo.
/// `tolerancia` é a flecha máxima das curvas, na unidade da hachura; `teto` o máximo de linhas.
/// Os outros limites são os padrões ([`LimitesHachura::default`]).
pub fn calcular(h: &Hachura, tolerancia: f64, teto: usize) -> HachuraCalculada {
    calcular_com_limites(
        h,
        tolerancia,
        &LimitesHachura {
            linhas: teto,
            ..LimitesHachura::default()
        },
    )
}

/// [`calcular`] com todos os limites.
pub fn calcular_com_limites(
    h: &Hachura,
    tolerancia: f64,
    limites: &LimitesHachura,
) -> HachuraCalculada {
    let mut r = HachuraCalculada::default();
    let mut gasto = Gasto::novo(limites.trabalho_total, limites.trabalho);
    let lacos = lacos_pelo_estilo(
        h,
        tolerancia,
        limites.pontos,
        &mut gasto,
        &mut r.contorno_cortado,
        &mut r.simplificada,
    );
    r.trabalho = gasto.gasto;
    if gasto.estourou() {
        r.sem_contorno = true;
        r.sem_trabalho = true;
        return r;
    }
    if lacos.is_empty() {
        r.sem_contorno = true;
        return r;
    }
    if h.solida {
        r.aneis = lacos.into_iter().map(|l| l.poligono).collect();
        return r;
    }
    if h.linhas.is_empty() {
        return r;
    }
    let (tracos, limitada, trabalho_cortado) =
        tracos_da_hachura(h, &lacos, limites, &mut gasto, &mut r.avisos);
    r.tracos = tracos;
    r.limitada = limitada;
    r.trabalho_cortado = trabalho_cortado;
    r.trabalho = gasto.gasto;
    r
}

impl HachuraCalculada {
    /// Quanto o resultado pesa na memória, em pontos (um traço vale dois).
    pub fn peso(&self) -> usize {
        self.aneis
            .iter()
            .map(Vec::len)
            .sum::<usize>()
            .saturating_add(self.tracos.len().saturating_mul(2))
    }
}

/// Só os anéis que valem pelo estilo de ilha (a solida e o nível), em pontos.
pub fn aneis_do_estilo(h: &Hachura, tolerancia: f64) -> Vec<Vec<Ponto2D>> {
    let (mut cortado, mut simplificado) = (false, false);
    lacos_pelo_estilo(
        h,
        tolerancia,
        TETO_DE_PONTOS_POR_ENTIDADE,
        &mut Gasto::novo(usize::MAX, usize::MAX),
        &mut cortado,
        &mut simplificado,
    )
    .into_iter()
    .map(|l| l.poligono)
    .collect()
}
