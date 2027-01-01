//! Fita métrica: atração (snap) e o comando de medir.
//!
//! A lógica é pura: recebe a cena (`vista3d::CenaVista`, em `f64`), a câmera, o tamanho da
//! imagem em pixels e a posição do cursor, e devolve o ponto atraído. Nada de GPU nem de
//! janela.
//!
//! # Atração
//!
//! Candidatos dentro da tolerância em pixels (distância na tela até o cursor), em ordem de
//! prioridade (a menor distância em pixels desempata):
//!
//! 1. **Ponto final**: vértice de chapa ou de malha;
//! 2. **Ponto médio** de uma aresta;
//! 3. **Aresta**: o ponto da aresta mais perto do raio sob o cursor;
//! 4. **Eixo** X, Y ou Z a partir do ponto inicial da medida (só depois do primeiro clique);
//! 5. **Face**: onde o raio sob o cursor bate na primeira face;
//! 6. **Piso**: sem nada, o plano Z = 0 (para poder medir no vazio).
//!
//! Pontos e arestas **escondidos** são ignorados: cada candidato leva um teste de oclusão (um
//! raio do olho até ele contra a geometria, com tolerância pequena e relativa), em ordem de
//! prioridade, de modo que só os candidatos que concorrem pagam o custo.
//! Objetos cuja caixa projetada não chega perto do cursor são descartados antes de olhar
//! vértice por vértice. Limitação: numa malha importada muito grande, o custo é linear no
//! número de vértices dos objetos sob o cursor.
//!
//! # Comando
//!
//! [`Fita`] guarda o estado: ponto inicial, o último ponto atraído e o texto digitado.
//! Clicar duas vezes dá uma [`Medicao`]; digitar um valor e apertar Enter depois do primeiro
//! clique cria o ponto final na direção do cursor, à distância digitada.

use vista3d::matematica::{V3, cruz, distancia, dot, escalar, lerp, normalizar, somar, subtrair};
use vista3d::{CameraVista, CenaVista, Linha3d, ObjetoVista, PlanoDeCorte, Raio};

use crate::indice_da_malha::{
    Caixa, IndiceDaMalha, IndicesDaCena, cantos_da, cantos_perto_do_cursor, entrada_do_raio,
    faixas_de, indice_do_objeto,
};
use crate::medida::{ErroMedida, formatar_mm, ler_medida};

/// Tolerância padrão de atração, em pixels **lógicos** (a sessão multiplica pela escala da
/// tela para chegar aos pixels físicos da imagem).
pub const TOLERANCIA_PADRAO_PX: f64 = 12.0;

/// Folga da barra no teste raio-triângulo (adimensional). Aceita o raio que cai numa aresta compartilhada por dois
/// triângulos: sem ela, de 5% a 10% dos raios sintéticos mirados exatamente na aresta comum não acertavam nenhum dos
/// dois (a diagonal de uma face retangular, onde cai o centro dela). Em comprimento, é 1e-9 da aresta.
pub(crate) const FOLGA_DA_BARRA: f64 = 1e-9;

/// Eixo coordenado do mundo.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EixoMundo {
    X,
    Y,
    Z,
}

impl EixoMundo {
    pub const TODOS: [EixoMundo; 3] = [EixoMundo::X, EixoMundo::Y, EixoMundo::Z];

    pub fn direcao(self) -> V3 {
        match self {
            EixoMundo::X => [1.0, 0.0, 0.0],
            EixoMundo::Y => [0.0, 1.0, 0.0],
            EixoMundo::Z => [0.0, 0.0, 1.0],
        }
    }

    /// Cor RGBA da linha do eixo (vermelho, verde, azul, como nos programas de CAD).
    pub fn cor(self) -> [u8; 4] {
        match self {
            EixoMundo::X => [220, 40, 40, 255],
            EixoMundo::Y => [40, 170, 40, 255],
            EixoMundo::Z => [40, 80, 230, 255],
        }
    }
}

/// O que foi atraído.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TipoSnap {
    PontoFinal,
    PontoMedio,
    Aresta,
    Eixo(EixoMundo),
    Face,
    Piso,
}

impl TipoSnap {
    /// Prioridade: menor vence.
    pub fn prioridade(self) -> u8 {
        match self {
            TipoSnap::PontoFinal => 0,
            TipoSnap::PontoMedio => 1,
            TipoSnap::Aresta => 2,
            TipoSnap::Eixo(_) => 3,
            TipoSnap::Face => 4,
            TipoSnap::Piso => 5,
        }
    }

    /// Texto da dica ao lado do cursor.
    pub fn nome(self) -> &'static str {
        match self {
            TipoSnap::PontoFinal => "Ponto final",
            TipoSnap::PontoMedio => "Ponto médio",
            TipoSnap::Aresta => "Na aresta",
            TipoSnap::Eixo(EixoMundo::X) => "No eixo X",
            TipoSnap::Eixo(EixoMundo::Y) => "No eixo Y",
            TipoSnap::Eixo(EixoMundo::Z) => "No eixo Z",
            TipoSnap::Face => "Na face",
            TipoSnap::Piso => "No piso",
        }
    }
}

/// Um ponto atraído.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Snap {
    pub ponto: V3,
    pub tipo: TipoSnap,
    /// Distância na tela, em pixels, do cursor até o ponto.
    pub distancia_px: f64,
}

/// Tudo de que a atração precisa.
#[derive(Clone, Copy)]
pub struct ContextoSnap<'a> {
    pub cena: &'a CenaVista,
    pub camera: &'a CameraVista,
    /// Tamanho da imagem em pixels.
    pub largura: f64,
    pub altura: f64,
    pub tolerancia_px: f64,
    /// Ponto inicial da medida: origem das linhas de eixo (sem ele, não há atração a eixos).
    pub origem_eixos: Option<V3>,
    /// Plano de corte da vista 3D: o que está do lado retirado não atrai nem esconde nada.
    pub corte: Option<PlanoDeCorte>,
}

/// `true` se o ponto está do lado retirado do plano de corte (então não se vê).
pub(crate) fn retirado(corte: &Option<PlanoDeCorte>, p: V3) -> bool {
    corte.is_some_and(|c| !c.fica(p))
}

// ---------------------------------------------------------------- geometria de raios

/// Distância ao longo do raio até a caixa, se ele a atravessa (método das lâminas).
pub(crate) fn raio_caixa(r: &Raio, min: V3, max: V3) -> Option<f64> {
    let (mut t0, mut t1) = (0.0f64, f64::INFINITY);
    for i in 0..3 {
        if r.direcao[i].abs() < 1e-12 {
            if r.origem[i] < min[i] || r.origem[i] > max[i] {
                return None;
            }
        } else {
            let inv = 1.0 / r.direcao[i];
            let (mut a, mut b) = ((min[i] - r.origem[i]) * inv, (max[i] - r.origem[i]) * inv);
            if a > b {
                std::mem::swap(&mut a, &mut b);
            }
            t0 = t0.max(a);
            t1 = t1.min(b);
            if t0 > t1 {
                return None;
            }
        }
    }
    Some(t0)
}

/// Möller–Trumbore, dos dois lados. Devolve a distância ao longo do raio. As bordas do triângulo valem com a
/// [`FOLGA_DA_BARRA`] (o raio que cai numa aresta comum acerta um dos dois triângulos).
pub(crate) fn raio_triangulo(r: &Raio, v: &[V3; 3]) -> Option<f64> {
    let (e1, e2) = (subtrair(v[1], v[0]), subtrair(v[2], v[0]));
    let p = cruz(r.direcao, e2);
    let det = dot(e1, p);
    if det.abs() < 1e-14 {
        return None;
    }
    let inv = 1.0 / det;
    let s = subtrair(r.origem, v[0]);
    let u = dot(s, p) * inv;
    if !(-FOLGA_DA_BARRA..=1.0 + FOLGA_DA_BARRA).contains(&u) {
        return None;
    }
    let q = cruz(s, e1);
    let w = dot(r.direcao, q) * inv;
    if w < -FOLGA_DA_BARRA || u + w > 1.0 + FOLGA_DA_BARRA {
        return None;
    }
    let t = dot(e2, q) * inv;
    (t > 0.0).then_some(t)
}

/// Ponto do segmento `a..b` mais perto do raio: devolve (ponto, u em 0..1).
pub(crate) fn raio_segmento(r: &Raio, a: V3, b: V3) -> (V3, f64) {
    let e = subtrair(b, a);
    let w0 = subtrair(r.origem, a);
    let (bb, cc) = (dot(r.direcao, e), dot(e, e));
    let (dd, ee) = (dot(r.direcao, w0), dot(e, w0));
    let denom = cc - bb * bb;
    let mut u = if denom > 1e-12 * cc.max(1e-12) {
        (ee - bb * dd) / denom
    } else {
        // Paralelos: qualquer ponto serve; usa o mais perto da origem do raio.
        if cc > 0.0 { ee / cc } else { 0.0 }
    };
    u = u.clamp(0.0, 1.0);
    // Com u fixo, o raio não volta atrás da origem: se s < 0, o mais perto é a origem.
    let q = lerp(a, b, u);
    if dot(r.direcao, subtrair(q, r.origem)) < 0.0 {
        u = if cc > 0.0 {
            (-dot(e, w0) / cc).clamp(0.0, 1.0)
        } else {
            0.0
        };
    }
    (lerp(a, b, u), u)
}

/// Interseção de um raio com o plano horizontal `z = altura_z` à frente da origem.
pub(crate) fn raio_plano_z(raio: &Raio, altura_z: f64) -> Option<V3> {
    if raio.direcao[2].abs() <= 1e-9 {
        return None;
    }
    let t = (altura_z - raio.origem[2]) / raio.direcao[2];
    (t > 0.0 && t.is_finite()).then(|| somar(raio.origem, escalar(raio.direcao, t)))
}

/// Ponto onde o raio do cursor (em pixels, origem no canto superior esquerdo) cruza o plano
/// horizontal `z = altura_z`. Reaproveita a mesma projeção de raio da fita métrica.
pub fn ponto_no_plano_horizontal(
    camera: &CameraVista,
    cursor: (f64, f64),
    largura: f64,
    altura: f64,
    altura_z: f64,
) -> Option<V3> {
    let raio = camera.raio_do_pixel(cursor.0, cursor.1, largura, altura)?;
    raio_plano_z(&raio, altura_z)
}

/// Ponto da reta `o + s·d` (qualquer `s`) mais perto do raio; `None` se são quase paralelos
/// ou o ponto está atrás da câmera.
pub(crate) fn raio_reta(r: &Raio, o: V3, d: V3) -> Option<V3> {
    let w0 = subtrair(r.origem, o);
    let b = dot(r.direcao, d);
    let (dd, ee) = (dot(r.direcao, w0), dot(d, w0));
    let denom = 1.0 - b * b;
    if denom < 1e-9 {
        return None;
    }
    let s_raio = (b * ee - dd) / denom;
    let u = (ee - b * dd) / denom;
    (s_raio > 0.0).then(|| somar(o, escalar(d, u)))
}

// ---------------------------------------------------------------- atração

pub(crate) struct Projetor<'a> {
    pub(crate) ctx: &'a ContextoSnap<'a>,
    pub(crate) vp: vista3d::Mat4,
}

impl Projetor<'_> {
    pub(crate) fn px(&self, p: V3) -> Option<(f64, f64)> {
        vista3d::projetar_com(&self.vp, p, self.ctx.largura, self.ctx.altura)
            .map(|(x, y, _)| (x, y))
    }
}

pub(crate) fn dist2(a: (f64, f64), b: (f64, f64)) -> f64 {
    ((a.0 - b.0).powi(2) + (a.1 - b.1).powi(2)).sqrt()
}

pub(crate) fn caixa_perto_do_cursor(
    proj: &Projetor,
    o: &ObjetoVista,
    cursor: (f64, f64),
    tol: f64,
) -> bool {
    cantos_perto_do_cursor(proj, o.caixa.cantos(), cursor, tol)
}

/// Se há geometria entre o olho e o ponto `p` (só a dos objetos que `aceita` deixa; o resto não
/// esconde nada). Na projeção paralela, entre o plano próximo e `p`, ao longo da direção de visão. A
/// tolerância é pequena e relativa: 0,01 mm mais 1e-7 da distância, só para a face que contém o
/// próprio ponto não o esconder.
pub(crate) fn escondido_em(
    ctx: &ContextoSnap,
    p: V3,
    aceita: &dyn Fn(&ObjetoVista) -> bool,
    indices: &IndicesDaCena,
) -> bool {
    let Some((raio, limite, folga)) = raio_ate(ctx.camera, p) else {
        return false;
    };
    ctx.cena.objetos.iter().filter(|o| aceita(o)).any(|o| {
        atinge_objeto(
            ctx,
            &raio,
            limite,
            folga,
            o,
            indice_do_objeto(indices, o.id),
        )
    })
}

/// O raio da câmera até `p`, o limite de `t` (antes de `p`, com a folga) e a folga. `None` quando `p` está no olho
/// (perspectiva) ou não está à frente do plano próximo (paralela). Parte da oclusão, usada também pelo modo.
pub(crate) fn raio_ate(camera: &CameraVista, p: V3) -> Option<(Raio, f64, f64)> {
    let (origem, direcao, dist) = match camera.projecao {
        modelo::Projecao::Perspectiva { .. } => {
            let v = subtrair(p, camera.olho);
            let d = dot(v, v).sqrt();
            if d < 1e-9 {
                return None;
            }
            (camera.olho, escalar(v, 1.0 / d), d)
        }
        modelo::Projecao::Ortogonal { .. } => {
            let frente = camera.direcao_de_visao();
            let d = dot(subtrair(p, camera.olho), frente) - camera.perto;
            if d <= 0.0 {
                return None;
            }
            (subtrair(p, escalar(frente, d)), frente, d)
        }
    };
    let folga = 0.01 + 1e-7 * dist;
    Some((Raio { origem, direcao }, dist - folga, folga))
}

/// O triângulo (mm, mundo) está virado para longe do raio: é o avesso, a face de trás que o corte deixa ver como tampa.
/// A mesma conta do sombreador (`de_tras`): a normal no mesmo sentido do raio.
pub(crate) fn e_avesso(tri: &[V3; 3], raio: &Raio) -> bool {
    dot(
        cruz(subtrair(tri[1], tri[0]), subtrair(tri[2], tri[0])),
        raio.direcao,
    ) > 0.0
}

/// O raio atinge a malha de `o` antes de `limite`, por um triângulo que o corte não retira. A caixa do objeto (com a
/// folga) só poda: a conta é a do triângulo.
pub(crate) fn atinge_objeto(
    ctx: &ContextoSnap,
    raio: &Raio,
    limite: f64,
    folga: f64,
    o: &ObjetoVista,
    indice: Option<&IndiceDaMalha>,
) -> bool {
    let (min, max) = (
        subtrair(o.caixa.min, [folga; 3]),
        somar(o.caixa.max, [folga; 3]),
    );
    let faixas = faixas_de(
        indice.map(IndiceDaMalha::triangulos),
        o.malha.triangulos.len(),
        |c| entrada_do_raio(raio, c, folga).is_some_and(|t| t < limite),
    );
    raio_caixa(raio, min, max).is_some_and(|t| t < limite)
        && faixas.into_iter().flatten().any(|i| {
            let v = o.malha.vertices_do_triangulo(i);
            !v.iter().all(|q| retirado(&ctx.corte, *q))
                && raio_triangulo(raio, &v).is_some_and(|t| {
                    t < limite
                        && !retirado(&ctx.corte, somar(raio.origem, escalar(raio.direcao, t)))
                })
        })
}

/// Profundidade de um ponto ao longo da direção de visão (menor = mais perto da câmera).
pub(crate) fn profundidade(ctx: &ContextoSnap, p: V3) -> f64 {
    dot(subtrair(p, ctx.camera.olho), ctx.camera.direcao_de_visao())
}

/// Candidatos de vértice, ponto médio e aresta de **um** objeto da cena, dentro da tolerância, com o teste de
/// oclusão que a atração pede (`verificar`). É o passo 2 de [`achar_snap`], por objeto, para a inferência 3D usar
/// o mesmo código nos outros objetos da cena. Cada candidato leva a profundidade para desempatar.
pub(crate) fn candidatos_do_objeto(
    ctx: &ContextoSnap,
    proj: &Projetor,
    raio: &Raio,
    o: &ObjetoVista,
    indice: Option<&IndiceDaMalha>,
    cursor: (f64, f64),
    candidatos: &mut Vec<(Snap, f64, bool)>,
) {
    let tol = ctx.tolerancia_px;
    if !caixa_perto_do_cursor(proj, o, cursor, tol) {
        return;
    }
    let perto = |c: &Caixa| cantos_perto_do_cursor(proj, cantos_da(c), cursor, tol);
    let mut oferecer = |ponto: V3, tipo: TipoSnap, px: (f64, f64)| {
        let d = dist2(px, cursor);
        if d <= tol {
            candidatos.push((
                Snap {
                    ponto,
                    tipo,
                    distancia_px: d,
                },
                profundidade(ctx, ponto),
                true,
            ));
        }
    };
    let m = &o.malha;
    for faixa in faixas_de(indice.map(IndiceDaMalha::posicoes), m.posicoes.len(), perto) {
        for p in &m.posicoes[faixa] {
            if retirado(&ctx.corte, *p) {
                continue;
            }
            if let Some(px) = proj.px(*p) {
                oferecer(*p, TipoSnap::PontoFinal, px);
            }
        }
    }
    let arestas = faixas_de(indice.map(IndiceDaMalha::arestas), m.arestas.len(), perto);
    for a in arestas.flat_map(|f| &m.arestas[f]) {
        let (pa, pb) = (m.posicoes[a[0] as usize], m.posicoes[a[1] as usize]);
        // Aresta inteira do lado retirado não atrai; uma que cruza o plano atrai pelo lado que fica.
        if retirado(&ctx.corte, pa) && retirado(&ctx.corte, pb) {
            continue;
        }
        let meio = lerp(pa, pb, 0.5);
        if !retirado(&ctx.corte, meio)
            && let Some(px) = proj.px(meio)
        {
            oferecer(meio, TipoSnap::PontoMedio, px);
        }
        let (q, _) = raio_segmento(raio, pa, pb);
        if !retirado(&ctx.corte, q)
            && let Some(px) = proj.px(q)
        {
            oferecer(q, TipoSnap::Aresta, px);
        }
    }
}

/// Acha o ponto atraído sob o cursor (`cursor` em pixels, origem no canto superior esquerdo).
pub fn achar_snap(ctx: &ContextoSnap, cursor: (f64, f64)) -> Option<Snap> {
    achar_snap_em(ctx, cursor, &|_| true, &IndicesDaCena::new())
}

/// A [`achar_snap`] só com os objetos que `aceita` deixa: os outros não dão face, vértice, aresta
/// e nem escondem o que está atrás deles. `indices` (ver `indice_da_malha`) só poda os testes: o
/// resultado é o mesmo com ele ou sem ele.
pub(crate) fn achar_snap_em(
    ctx: &ContextoSnap,
    cursor: (f64, f64),
    aceita: &dyn Fn(&ObjetoVista) -> bool,
    indices: &IndicesDaCena,
) -> Option<Snap> {
    let raio = ctx
        .camera
        .raio_do_pixel(cursor.0, cursor.1, ctx.largura, ctx.altura)?;
    let proj = Projetor {
        ctx,
        vp: ctx.camera.matriz_visao_projecao(ctx.largura / ctx.altura),
    };
    let frente = ctx.camera.direcao_de_visao();
    let profundidade = |p: V3| dot(subtrair(p, ctx.camera.olho), frente);
    let tol = ctx.tolerancia_px;

    // 1. A primeira face sob o cursor.
    let mut acerto: Option<(f64, V3)> = None;
    let mut acerto_avesso = false;
    // O melhor t até agora: a caixa que o raio só atinge depois dele não tem face que vença.
    let melhor_t = std::cell::Cell::new(f64::INFINITY);
    for o in ctx.cena.objetos.iter().filter(|o| aceita(o)) {
        if raio_caixa(&raio, o.caixa.min, o.caixa.max).is_none() {
            continue;
        }
        let faixas = faixas_de(
            indice_do_objeto(indices, o.id).map(IndiceDaMalha::triangulos),
            o.malha.triangulos.len(),
            |c: &Caixa| entrada_do_raio(&raio, c, 0.0).is_some_and(|t| t <= melhor_t.get()),
        );
        for i in faixas.flatten() {
            let v = o.malha.vertices_do_triangulo(i);
            if v.iter().all(|q| retirado(&ctx.corte, *q)) {
                continue;
            }
            if let Some(t) = raio_triangulo(&raio, &v) {
                let ponto = somar(raio.origem, escalar(raio.direcao, t));
                // O pedaço que o corte retirou não é a face sob o cursor.
                if !retirado(&ctx.corte, ponto) && acerto.is_none_or(|(m, _)| t < m) {
                    acerto = Some((t, ponto));
                    melhor_t.set(t);
                    acerto_avesso = e_avesso(&v, &raio);
                }
            }
        }
    }
    // A tampa (o avesso que o corte deixa ver) não é a face sob o cursor, e o que está atrás dela não aparece.
    let sobre_a_tampa = acerto.is_some() && ctx.corte.is_some() && acerto_avesso;
    let acerto = acerto.filter(|_| !sobre_a_tampa);
    // (candidato, profundidade, precisa de teste de oclusão). Na mesma posição da tela vence o
    // mais perto da câmera. O teste de oclusão (raio do olho até o candidato) só roda nos
    // candidatos que concorrem, do melhor para o pior (ver abaixo).
    let mut candidatos: Vec<(Snap, f64, bool)> = Vec::new();
    // 2. Vértices, pontos médios e arestas.
    for o in ctx.cena.objetos.iter().filter(|o| aceita(o)) {
        let indice = indice_do_objeto(indices, o.id);
        candidatos_do_objeto(ctx, &proj, &raio, o, indice, cursor, &mut candidatos);
    }

    // 3. Eixos a partir do ponto inicial.
    if let Some(origem) = ctx.origem_eixos {
        for eixo in EixoMundo::TODOS {
            if let Some(q) = raio_reta(&raio, origem, eixo.direcao())
                && let Some(px) = proj.px(q)
            {
                let d = dist2(px, cursor);
                if d <= tol {
                    candidatos.push((
                        Snap {
                            ponto: q,
                            tipo: TipoSnap::Eixo(eixo),
                            distancia_px: d,
                        },
                        profundidade(q),
                        false,
                    ));
                }
            }
        }
    }

    // 4. Face e piso.
    if let Some((_, p)) = acerto {
        candidatos.push((
            Snap {
                ponto: p,
                tipo: TipoSnap::Face,
                distancia_px: 0.0,
            },
            0.0,
            false,
        ));
    } else if !sobre_a_tampa && let Some(ponto) = raio_plano_z(&raio, 0.0) {
        candidatos.push((
            Snap {
                ponto,
                tipo: TipoSnap::Piso,
                distancia_px: 0.0,
            },
            0.0,
            false,
        ));
    }

    candidatos.sort_by(|(a, pa, _), (b, pb, _)| {
        a.tipo
            .prioridade()
            .cmp(&b.tipo.prioridade())
            // Centésimos de pixel: abaixo disso é empate e vale a profundidade.
            .then(
                ((a.distancia_px * 100.0).round() as i64)
                    .cmp(&((b.distancia_px * 100.0).round() as i64)),
            )
            .then(pa.total_cmp(pb))
    });
    // O melhor que não está escondido atrás de geometria.
    candidatos
        .into_iter()
        .find(|(s, _, verificar)| !*verificar || !escondido_em(ctx, s.ponto, aceita, indices))
        .map(|(s, _, _)| s)
}

// ---------------------------------------------------------------- comando

/// Uma medida (ou linha-guia) guardada.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Medicao {
    pub inicio: V3,
    pub fim: V3,
    /// Distância em mm.
    pub distancia: f64,
    /// Se veio do valor digitado (e não de dois cliques).
    pub digitada: bool,
}

impl Medicao {
    fn nova(inicio: V3, fim: V3, digitada: bool) -> Self {
        Medicao {
            inicio,
            fim,
            distancia: distancia(inicio, fim),
            digitada,
        }
    }

    pub fn texto(&self) -> String {
        formatar_mm(self.distancia)
    }

    /// A linha para desenhar na vista (azul).
    pub fn linha(&self) -> Linha3d {
        Linha3d {
            a: self.inicio,
            b: self.fim,
            cor: [20, 90, 220, 255],
        }
    }
}

/// Por que um Enter com medida digitada não deu resultado.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ErroFita {
    /// Ainda não há ponto inicial: clique primeiro.
    SemPontoInicial,
    /// Não há direção: mova o cursor para longe do ponto inicial.
    SemDirecao,
    Medida(ErroMedida),
}

impl std::fmt::Display for ErroFita {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            ErroFita::SemPontoInicial => {
                write!(f, "Clique no ponto inicial antes de digitar a medida.")
            }
            ErroFita::SemDirecao => {
                write!(f, "Mova o cursor para indicar a direção da medida.")
            }
            ErroFita::Medida(e) => e.fmt(f),
        }
    }
}

impl std::error::Error for ErroFita {}

/// O estado do comando da fita métrica.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Fita {
    ativa: bool,
    inicio: Option<V3>,
    ultimo: Option<Snap>,
    digitado: String,
}

impl Fita {
    pub fn ativa(&self) -> bool {
        self.ativa
    }

    pub fn ativar(&mut self) {
        self.ativa = true;
        self.inicio = None;
        self.ultimo = None;
        self.digitado.clear();
    }

    pub fn desativar(&mut self) {
        *self = Fita::default();
    }

    /// Esc: cancela a medida em andamento; sem medida em andamento, sai do comando.
    pub fn cancelar(&mut self) {
        if self.inicio.is_some() || !self.digitado.is_empty() {
            self.inicio = None;
            self.digitado.clear();
        } else {
            self.desativar();
        }
    }

    pub fn ponto_inicial(&self) -> Option<V3> {
        self.inicio
    }

    pub fn ultimo_snap(&self) -> Option<Snap> {
        self.ultimo
    }

    /// O cursor andou: guarda o ponto atraído (ou nenhum).
    pub fn mover(&mut self, snap: Option<Snap>) {
        if self.ativa {
            self.ultimo = snap;
        }
    }

    /// Clique: o primeiro marca o ponto inicial; o segundo termina e devolve a medida.
    pub fn clicar(&mut self) -> Option<Medicao> {
        if !self.ativa {
            return None;
        }
        let ponto = self.ultimo?.ponto;
        match self.inicio.take() {
            None => {
                self.inicio = Some(ponto);
                self.digitado.clear();
                None
            }
            Some(inicio) => {
                self.digitado.clear();
                Some(Medicao::nova(inicio, ponto, false))
            }
        }
    }

    /// Texto digitado na barra de status.
    pub fn texto_digitado(&self) -> &str {
        &self.digitado
    }

    /// Substitui o texto digitado (a caixa de medida da barra de status).
    pub fn definir_texto(&mut self, texto: &str) {
        self.digitado = texto.to_string();
    }

    pub fn digitar(&mut self, c: char) {
        if self.ativa && (c.is_ascii_alphanumeric() || matches!(c, ',' | '.' | ' ' | '-' | '+')) {
            self.digitado.push(c);
        }
    }

    pub fn apagar(&mut self) {
        self.digitado.pop();
    }

    /// Enter com o valor digitado: cria o ponto final a essa distância do ponto inicial, na
    /// direção do cursor. Em caso de erro nada muda (a medida em andamento continua).
    pub fn confirmar_digitado(&mut self) -> Result<Medicao, ErroFita> {
        let valor = ler_medida(&self.digitado).map_err(ErroFita::Medida)?;
        let inicio = self.inicio.ok_or(ErroFita::SemPontoInicial)?;
        let alvo = self.ultimo.ok_or(ErroFita::SemDirecao)?.ponto;
        let dir = subtrair(alvo, inicio);
        if distancia(alvo, inicio) < 1e-9 {
            return Err(ErroFita::SemDirecao);
        }
        let fim = somar(inicio, escalar(normalizar(dir), valor));
        self.inicio = None;
        self.digitado.clear();
        Ok(Medicao::nova(inicio, fim, true))
    }

    /// Texto da barra de status enquanto o comando está ativo.
    pub fn status(&self) -> String {
        if !self.ativa {
            return String::new();
        }
        match (self.inicio, self.ultimo) {
            (None, _) => "Fita métrica: clique no ponto inicial.".to_string(),
            (Some(i), Some(u)) => format!(
                "Distância: {}. Digite uma medida e Enter, ou clique no ponto final.",
                formatar_mm(distancia(i, u.ponto))
            ),
            (Some(_), None) => "Clique no ponto final.".to_string(),
        }
    }

    /// A linha elástica do ponto inicial até o cursor.
    pub fn linha_provisoria(&self) -> Option<Linha3d> {
        let (i, u) = (self.inicio?, self.ultimo?);
        Some(Linha3d {
            a: i,
            b: u.ponto,
            cor: [20, 90, 220, 255],
        })
    }
}

#[cfg(test)]
mod testes {
    use super::*;
    use modelo::{Id, Transformacao};
    use vista3d::{MalhaMundo, Projecao, ReferenciaObjeto};

    const L: f64 = 1000.0;
    const A: f64 = 800.0;

    /// Caixa 600 × 400 × 18 com o canto em (0,0,0), vista de cima (ortogonal) com 1 px = 2 mm.
    fn cena() -> CenaVista {
        let mut c = CenaVista::vazia();
        c.adicionar(
            ReferenciaObjeto::Decoracao { malha: Id::novo() },
            "caixa".into(),
            MalhaMundo::caixa_orientada(&Transformacao::identidade(), 600.0, 400.0, 18.0, [0; 4]),
        );
        c
    }

    fn camera_de_cima() -> CameraVista {
        CameraVista {
            olho: [300.0, 200.0, 5000.0],
            alvo: [300.0, 200.0, 0.0],
            cima: [0.0, 1.0, 0.0],
            projecao: Projecao::Ortogonal { altura: A * 2.0 },
            perto: -100.0,
            longe: 20_000.0,
        }
    }

    fn ctx<'a>(c: &'a CenaVista, cam: &'a CameraVista, origem: Option<V3>) -> ContextoSnap<'a> {
        ContextoSnap {
            cena: c,
            camera: cam,
            largura: L,
            altura: A,
            tolerancia_px: 10.0,
            origem_eixos: origem,
            corte: None,
        }
    }

    fn px_de(cam: &CameraVista, p: V3) -> (f64, f64) {
        let (x, y, _) = cam.projetar(p, L, A).unwrap();
        (x, y)
    }

    #[test]
    fn corte_que_retira_tudo_tira_o_atrativo_da_geometria() {
        let (c, cam) = (cena(), camera_de_cima());
        let alvo = px_de(&cam, [600.0, 400.0, 18.0]);
        let cursor = (alvo.0 + 3.0, alvo.1 - 2.0);
        assert!(achar_snap(&ctx(&c, &cam, None), cursor).is_some());
        // Plano horizontal em z = -1e9 com o lado que fica para baixo: tudo está do lado retirado.
        let mut contexto = ctx(&c, &cam, None);
        contexto.corte = PlanoDeCorte::novo([0.0, 0.0, -1.0], [0.0, 0.0, -1.0e9]);
        // Sobra só o piso (plano de construção em z = 0), que não é geometria.
        let achado = achar_snap(&contexto, cursor);
        assert!(
            achado.is_none_or(|s| s.tipo == TipoSnap::Piso),
            "{:?}",
            achado.map(|s| (s.tipo, s.ponto))
        );
    }

    #[test]
    fn atrai_ao_ponto_final_do_canto() {
        let (c, cam) = (cena(), camera_de_cima());
        let alvo = px_de(&cam, [600.0, 400.0, 18.0]);
        let s = achar_snap(&ctx(&c, &cam, None), (alvo.0 + 3.0, alvo.1 - 2.0)).unwrap();
        assert_eq!(s.tipo, TipoSnap::PontoFinal);
        assert!(distancia(s.ponto, [600.0, 400.0, 18.0]) < 1e-6);
        assert!(s.distancia_px < 5.0);
    }

    #[test]
    fn atrai_ao_ponto_medio_da_aresta() {
        let (c, cam) = (cena(), camera_de_cima());
        let meio = px_de(&cam, [300.0, 0.0, 18.0]);
        let s = achar_snap(&ctx(&c, &cam, None), (meio.0 + 2.0, meio.1 + 2.0)).unwrap();
        assert_eq!(s.tipo, TipoSnap::PontoMedio);
        assert!(distancia(s.ponto, [300.0, 0.0, 18.0]) < 1e-6);
    }

    #[test]
    fn atrai_a_aresta_fora_do_meio_e_dos_cantos() {
        let (c, cam) = (cena(), camera_de_cima());
        // A 1/4 da aresta y = 0 (x = 150): longe de canto e de meio (150 mm = 75 px).
        let p = px_de(&cam, [150.0, 0.0, 18.0]);
        let s = achar_snap(&ctx(&c, &cam, None), (p.0, p.1 + 4.0)).unwrap();
        assert_eq!(s.tipo, TipoSnap::Aresta);
        assert!((s.ponto[0] - 150.0).abs() < 3.0, "{:?}", s.ponto);
        assert!(s.ponto[1].abs() < 1e-6 && (s.ponto[2] - 18.0).abs() < 1e-6);
    }

    #[test]
    fn atrai_a_face_no_meio_dela() {
        let (c, cam) = (cena(), camera_de_cima());
        let p = px_de(&cam, [200.0, 150.0, 18.0]);
        let s = achar_snap(&ctx(&c, &cam, None), p).unwrap();
        assert_eq!(s.tipo, TipoSnap::Face);
        assert!(distancia(s.ponto, [200.0, 150.0, 18.0]) < 1e-6);
    }

    #[test]
    fn sem_nada_cai_no_piso() {
        let (c, cam) = (cena(), camera_de_cima());
        let p = px_de(&cam, [-400.0, -300.0, 0.0]);
        let s = achar_snap(&ctx(&c, &cam, None), p).unwrap();
        assert_eq!(s.tipo, TipoSnap::Piso);
        assert!(distancia(s.ponto, [-400.0, -300.0, 0.0]) < 1e-6);
    }

    #[test]
    fn ponto_final_vence_aresta_e_face() {
        let (c, cam) = (cena(), camera_de_cima());
        let canto = px_de(&cam, [0.0, 0.0, 18.0]);
        let s = achar_snap(&ctx(&c, &cam, None), (canto.0 + 1.0, canto.1 + 1.0)).unwrap();
        assert_eq!(s.tipo, TipoSnap::PontoFinal);
    }

    #[test]
    fn prioridade_ordena_os_tipos() {
        let ordem = [
            TipoSnap::PontoFinal,
            TipoSnap::PontoMedio,
            TipoSnap::Aresta,
            TipoSnap::Eixo(EixoMundo::X),
            TipoSnap::Face,
            TipoSnap::Piso,
        ];
        assert!(
            ordem
                .windows(2)
                .all(|w| w[0].prioridade() < w[1].prioridade())
        );
    }

    #[test]
    fn tolerancia_em_pixels_decide() {
        let (c, cam) = (cena(), camera_de_cima());
        let canto = px_de(&cam, [0.0, 0.0, 18.0]);
        // 15 px do canto (para dentro da face): fora da tolerância de 10 px.
        let longe = (canto.0 + 15.0, canto.1 - 15.0);
        let s = achar_snap(&ctx(&c, &cam, None), longe).unwrap();
        assert_ne!(s.tipo, TipoSnap::PontoFinal);
        // Com tolerância de 30 px, atrai.
        let mut contexto = ctx(&c, &cam, None);
        contexto.tolerancia_px = 30.0;
        let s = achar_snap(&contexto, longe).unwrap();
        assert_eq!(s.tipo, TipoSnap::PontoFinal);
    }

    #[test]
    fn atrai_ao_eixo_a_partir_do_ponto_inicial() {
        let (c, cam) = (cena(), camera_de_cima());
        // Do ponto inicial (-400, -300, 0) fora da caixa, o eixo X passa em y = -300.
        let origem = [-400.0, -300.0, 0.0];
        let alvo = px_de(&cam, [-100.0, -300.0, 0.0]);
        let s = achar_snap(&ctx(&c, &cam, Some(origem)), (alvo.0, alvo.1 + 6.0)).unwrap();
        assert_eq!(s.tipo, TipoSnap::Eixo(EixoMundo::X));
        assert!((s.ponto[1] + 300.0).abs() < 1e-6, "{:?}", s.ponto);
        assert!((s.ponto[0] + 100.0).abs() < 15.0);
        // Sem ponto inicial não há eixo: cai no piso.
        let s = achar_snap(&ctx(&c, &cam, None), (alvo.0, alvo.1 + 6.0)).unwrap();
        assert_eq!(s.tipo, TipoSnap::Piso);
    }

    #[test]
    fn eixo_y_tambem() {
        let (c, cam) = (cena(), camera_de_cima());
        let origem = [-400.0, -300.0, 0.0];
        let alvo = px_de(&cam, [-400.0, 500.0, 0.0]);
        let s = achar_snap(&ctx(&c, &cam, Some(origem)), (alvo.0 + 5.0, alvo.1)).unwrap();
        assert_eq!(s.tipo, TipoSnap::Eixo(EixoMundo::Y));
        assert!((s.ponto[0] + 400.0).abs() < 1e-6);
    }

    #[test]
    fn eixo_z_visto_de_cima_e_paralelo_ao_raio_e_nao_atrai() {
        let (c, cam) = (cena(), camera_de_cima());
        let origem = [-400.0, -300.0, 0.0];
        let p = px_de(&cam, origem);
        let s = achar_snap(&ctx(&c, &cam, Some(origem)), p).unwrap();
        assert!(!matches!(s.tipo, TipoSnap::Eixo(EixoMundo::Z)));
    }

    #[test]
    fn ponto_escondido_atras_de_uma_face_nao_atrai() {
        // Duas placas empilhadas, vistas de cima: o canto da de baixo está sob a de cima.
        let mut c = CenaVista::vazia();
        c.adicionar(
            ReferenciaObjeto::Decoracao { malha: Id::novo() },
            "baixo".into(),
            MalhaMundo::caixa_orientada(&Transformacao::identidade(), 600.0, 400.0, 18.0, [0; 4]),
        );
        c.adicionar(
            ReferenciaObjeto::Decoracao { malha: Id::novo() },
            "cima".into(),
            MalhaMundo::caixa_orientada(
                &Transformacao::translacao(-100.0, -100.0, 500.0),
                800.0,
                600.0,
                18.0,
                [0; 4],
            ),
        );
        let cam = camera_de_cima();
        // O canto (600, 400, 18) da placa de baixo está sob a de cima (500 mm abaixo).
        let p = px_de(&cam, [600.0, 400.0, 18.0]);
        let s = achar_snap(&ctx(&c, &cam, None), p).unwrap();
        assert_eq!(s.tipo, TipoSnap::Face);
        assert!((s.ponto[2] - 518.0).abs() < 1e-6);
    }

    /// A porta 600 x 18 x 700 do relatório da revisão: vista de quina, o canto de trás
    /// (0, 18, 0) cai a 3 ou 4 px do canto da frente (0, 0, 0).
    fn porta_e_camera_da_revisao() -> (CenaVista, CameraVista) {
        let mut c = CenaVista::vazia();
        c.adicionar(
            ReferenciaObjeto::Decoracao { malha: Id::novo() },
            "porta".into(),
            MalhaMundo::caixa_orientada(&Transformacao::identidade(), 600.0, 18.0, 700.0, [0; 4]),
        );
        let cam = CameraVista {
            olho: [1900.0, -2300.0, 1900.0],
            alvo: [300.0, 9.0, 350.0],
            cima: [0.0, 0.0, 1.0],
            projecao: Projecao::Perspectiva {
                campo_de_visao: 45.0,
            },
            perto: 10.0,
            longe: 50_000.0,
        };
        (c, cam)
    }

    #[test]
    fn canto_de_tras_de_chapa_fina_nao_atrai() {
        let (c, cam) = porta_e_camera_da_revisao();
        let escondido = [0.0, 18.0, 0.0];
        let visivel = [0.0, 0.0, 0.0];
        let (pe, pv) = (px_de(&cam, escondido), px_de(&cam, visivel));
        assert!(dist2(pe, pv) < 6.0, "os dois cantos ficam colados na tela");
        let mut contexto = ctx(&c, &cam, None);
        contexto.largura = 1000.0;
        contexto.altura = 800.0;
        // Cursor exatamente sobre o canto escondido: tem de atrair o visível, não o de trás.
        let s = achar_snap(&contexto, pe).unwrap();
        assert_eq!(s.tipo, TipoSnap::PontoFinal);
        assert!(
            distancia(s.ponto, visivel) < 1e-6,
            "atraiu {:?} (o de trás é {:?})",
            s.ponto,
            escondido
        );
    }

    #[test]
    fn vertice_visivel_de_objeto_do_fundo_ao_lado_da_silhueta_atrai() {
        // Vista de cima: placa a 500 mm de altura e, bem abaixo, uma caixa cujo canto
        // aparece 4 px para fora da borda da placa. O cursor está sobre a placa.
        let mut c = CenaVista::vazia();
        c.adicionar(
            ReferenciaObjeto::Decoracao { malha: Id::novo() },
            "placa".into(),
            MalhaMundo::caixa_orientada(
                &Transformacao::translacao(0.0, 0.0, 500.0),
                600.0,
                400.0,
                18.0,
                [0; 4],
            ),
        );
        c.adicionar(
            ReferenciaObjeto::Decoracao { malha: Id::novo() },
            "fundo".into(),
            MalhaMundo::caixa_orientada(
                &Transformacao::translacao(150.0, -8.0, 0.0),
                100.0,
                100.0,
                18.0,
                [0; 4],
            ),
        );
        let cam = camera_de_cima();
        let canto_fundo = [150.0, -8.0, 18.0];
        let cursor = px_de(&cam, [150.0, 4.0, 518.0]);
        let s = achar_snap(&ctx(&c, &cam, None), cursor).unwrap();
        assert_eq!(s.tipo, TipoSnap::PontoFinal);
        assert!(distancia(s.ponto, canto_fundo) < 1e-6, "{:?}", s.ponto);
    }

    #[test]
    fn funciona_em_perspectiva() {
        let c = cena();
        let cam = CameraVista {
            olho: [900.0, -1500.0, 1200.0],
            alvo: [300.0, 200.0, 0.0],
            cima: [0.0, 0.0, 1.0],
            projecao: Projecao::Perspectiva {
                campo_de_visao: 45.0,
            },
            perto: 10.0,
            longe: 50_000.0,
        };
        let alvo = [600.0, 0.0, 18.0];
        let p = px_de(&cam, alvo);
        let s = achar_snap(&ctx(&c, &cam, None), (p.0 + 2.0, p.1 - 2.0)).unwrap();
        assert_eq!(s.tipo, TipoSnap::PontoFinal);
        assert!(distancia(s.ponto, alvo) < 1e-6);
    }

    fn snap_em(p: V3) -> Snap {
        Snap {
            ponto: p,
            tipo: TipoSnap::Face,
            distancia_px: 0.0,
        }
    }

    #[test]
    fn dois_cliques_medem() {
        let mut f = Fita::default();
        f.ativar();
        f.mover(Some(snap_em([0.0, 0.0, 0.0])));
        assert_eq!(f.clicar(), None);
        assert_eq!(f.ponto_inicial(), Some([0.0; 3]));
        f.mover(Some(snap_em([300.0, 400.0, 0.0])));
        let m = f.clicar().unwrap();
        assert_eq!(m.distancia, 500.0);
        assert!(!m.digitada);
        assert_eq!(m.texto(), "500 mm");
        assert_eq!(f.ponto_inicial(), None);
    }

    #[test]
    fn clique_sem_snap_nao_faz_nada() {
        let mut f = Fita::default();
        f.ativar();
        assert_eq!(f.clicar(), None);
        assert_eq!(f.ponto_inicial(), None);
        let mut inativa = Fita::default();
        inativa.mover(Some(snap_em([0.0; 3])));
        assert_eq!(inativa.ultimo_snap(), None);
    }

    #[test]
    fn medida_digitada_vale_na_direcao_do_cursor() {
        let mut f = Fita::default();
        f.ativar();
        f.mover(Some(snap_em([100.0, 100.0, 0.0])));
        f.clicar();
        f.mover(Some(snap_em([100.0, 350.0, 0.0])));
        for c in "1,2m".chars() {
            f.digitar(c);
        }
        assert_eq!(f.texto_digitado(), "1,2m");
        let m = f.confirmar_digitado().unwrap();
        assert!(m.digitada);
        assert!((m.distancia - 1200.0).abs() < 1e-9);
        assert!(distancia(m.fim, [100.0, 1300.0, 0.0]) < 1e-9);
        assert_eq!(f.texto_digitado(), "");
        assert_eq!(f.ponto_inicial(), None);
    }

    #[test]
    fn digitar_aceita_mm_e_sem_unidade() {
        for (txt, esperado) in [("1200", 1200.0), ("1200mm", 1200.0), ("12cm", 120.0)] {
            let mut f = Fita::default();
            f.ativar();
            f.mover(Some(snap_em([0.0; 3])));
            f.clicar();
            f.mover(Some(snap_em([0.0, 10.0, 0.0])));
            f.definir_texto(txt);
            assert!((f.confirmar_digitado().unwrap().distancia - esperado).abs() < 1e-9);
        }
    }

    #[test]
    fn erros_do_enter_nao_estragam_a_medida_em_andamento() {
        let mut f = Fita::default();
        f.ativar();
        f.definir_texto("500");
        assert_eq!(f.confirmar_digitado(), Err(ErroFita::SemPontoInicial));
        f.mover(Some(snap_em([0.0; 3])));
        f.clicar();
        // Cursor em cima do ponto inicial: sem direção.
        f.mover(Some(snap_em([0.0; 3])));
        f.definir_texto("500");
        assert_eq!(f.confirmar_digitado(), Err(ErroFita::SemDirecao));
        f.mover(Some(snap_em([5.0, 0.0, 0.0])));
        f.definir_texto("abc");
        assert_eq!(
            f.confirmar_digitado(),
            Err(ErroFita::Medida(ErroMedida::Invalida))
        );
        f.definir_texto("");
        assert_eq!(
            f.confirmar_digitado(),
            Err(ErroFita::Medida(ErroMedida::Vazia))
        );
        assert_eq!(f.ponto_inicial(), Some([0.0; 3]));
        f.definir_texto("500");
        assert!(f.confirmar_digitado().is_ok());
    }

    #[test]
    fn apagar_e_cancelar() {
        let mut f = Fita::default();
        f.ativar();
        f.digitar('1');
        f.digitar('2');
        f.apagar();
        assert_eq!(f.texto_digitado(), "1");
        f.digitar('#'); // ignorado
        assert_eq!(f.texto_digitado(), "1");
        f.mover(Some(snap_em([0.0; 3])));
        f.clicar();
        f.cancelar(); // cancela a medida
        assert!(f.ativa());
        assert_eq!(f.ponto_inicial(), None);
        f.cancelar(); // sai do comando
        assert!(!f.ativa());
    }

    #[test]
    fn digitar_so_vale_com_o_comando_ativo() {
        let mut f = Fita::default();
        f.digitar('5');
        assert_eq!(f.texto_digitado(), "");
    }

    #[test]
    fn status_acompanha_o_estado() {
        let mut f = Fita::default();
        assert_eq!(f.status(), "");
        f.ativar();
        assert!(f.status().contains("ponto inicial"));
        f.mover(Some(snap_em([0.0; 3])));
        f.clicar();
        f.mover(Some(snap_em([1234.5, 0.0, 0.0])));
        assert!(f.status().contains("1234,5 mm"), "{}", f.status());
        assert!(f.linha_provisoria().is_some());
    }

    #[test]
    fn medida_digitada_com_milhar_e_recusada_e_nao_estraga_a_medida() {
        let mut f = Fita::default();
        f.ativar();
        f.mover(Some(snap_em([0.0; 3])));
        f.clicar();
        f.mover(Some(snap_em([100.0, 0.0, 0.0])));
        f.definir_texto("1.200");
        assert_eq!(
            f.confirmar_digitado(),
            Err(ErroFita::Medida(ErroMedida::Ambigua))
        );
        assert_eq!(f.ponto_inicial(), Some([0.0; 3]));
        f.definir_texto("1200");
        assert!((f.confirmar_digitado().unwrap().distancia - 1200.0).abs() < 1e-9);
    }

    #[test]
    fn raio_segmento_acha_o_ponto_mais_perto() {
        let r = Raio {
            origem: [5.0, 3.0, 10.0],
            direcao: [0.0, 0.0, -1.0],
        };
        let (q, u) = raio_segmento(&r, [0.0, 0.0, 0.0], [10.0, 0.0, 0.0]);
        assert!(distancia(q, [5.0, 0.0, 0.0]) < 1e-9 && (u - 0.5).abs() < 1e-9);
        // Fora do segmento: preso na ponta.
        let (q, _) = raio_segmento(&r, [6.0, 0.0, 0.0], [10.0, 0.0, 0.0]);
        assert!(distancia(q, [6.0, 0.0, 0.0]) < 1e-9);
    }

    #[test]
    fn raio_triangulo_e_caixa() {
        let r = Raio {
            origem: [0.2, 0.2, 5.0],
            direcao: [0.0, 0.0, -1.0],
        };
        let tri = [[0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0]];
        assert_eq!(raio_triangulo(&r, &tri), Some(5.0));
        let fora = Raio {
            origem: [0.9, 0.9, 5.0],
            ..r
        };
        assert_eq!(raio_triangulo(&fora, &tri), None);
        assert!(raio_caixa(&r, [0.0; 3], [1.0, 1.0, 1.0]).is_some());
        assert!(raio_caixa(&fora, [0.0; 3], [0.5, 0.5, 1.0]).is_none());
    }

    /// Gerador congruencial de semente fixa (sem dependência): a mesma sequência em toda máquina.
    struct Sorteio(u64);

    impl Sorteio {
        /// Número em 0..1.
        fn proximo(&mut self) -> f64 {
            self.0 = self
                .0
                .wrapping_mul(6364136223846793005)
                .wrapping_add(1442695040888963407);
            (self.0 >> 11) as f64 / (1u64 << 53) as f64
        }
    }

    /// Quadrado de 1000 mm em Z = 0, partido pela diagonal (0,0)-(1000,1000) em dois triângulos.
    fn quadrado_partido() -> ([V3; 3], [V3; 3]) {
        (
            [[0.0, 0.0, 0.0], [L, 0.0, 0.0], [L, L, 0.0]],
            [[0.0, 0.0, 0.0], [L, L, 0.0], [0.0, L, 0.0]],
        )
    }

    /// Os quatro arranjos da mesma diagonal (0,0)-(1000,1000), com o nome e a quantidade de raios de cada um: o atual
    /// (u = 0 em t1 e w = 0 em t2) e três com os vértices de cada triângulo girados, para a aresta comum cair em
    /// u = 0 nos dois, em w = 0 nos dois e em u + w = 1 nos dois. Girado, cada teste da barra pega a sua borda.
    fn arranjos_da_diagonal() -> [(&'static str, usize, [V3; 3], [V3; 3]); 4] {
        [
            (
                "atual (u = 0 em t1, w = 0 em t2)",
                300_000,
                [[0.0, 0.0, 0.0], [L, 0.0, 0.0], [L, L, 0.0]],
                [[0.0, 0.0, 0.0], [L, L, 0.0], [0.0, L, 0.0]],
            ),
            (
                "u = 0 nos dois",
                100_000,
                [[0.0, 0.0, 0.0], [L, 0.0, 0.0], [L, L, 0.0]],
                [[L, L, 0.0], [0.0, L, 0.0], [0.0, 0.0, 0.0]],
            ),
            (
                "w = 0 nos dois",
                100_000,
                [[0.0, 0.0, 0.0], [L, L, 0.0], [L, 0.0, 0.0]],
                [[0.0, 0.0, 0.0], [L, L, 0.0], [0.0, L, 0.0]],
            ),
            (
                "u + w = 1 nos dois",
                100_000,
                [[L, 0.0, 0.0], [0.0, 0.0, 0.0], [L, L, 0.0]],
                [[0.0, L, 0.0], [0.0, 0.0, 0.0], [L, L, 0.0]],
            ),
        ]
    }

    #[test]
    fn raio_mirado_na_aresta_comum_acerta_um_dos_triangulos() {
        for (arranjo, quantos, t1, t2) in arranjos_da_diagonal() {
            // Mesma semente em cada arranjo: os mesmos raios, só a triangulação muda.
            let mut s = Sorteio(0x2D00_0000_0000_0001);
            let mut falhas = 0usize;
            for _ in 0..quantos {
                let origem = [
                    -3000.0 + 6000.0 * s.proximo(),
                    -3000.0 + 6000.0 * s.proximo(),
                    2000.0,
                ];
                let t = s.proximo();
                let alvo = [L * t, L * t, 0.0];
                let r = Raio {
                    origem,
                    direcao: subtrair(alvo, origem),
                };
                if raio_triangulo(&r, &t1).is_none() && raio_triangulo(&r, &t2).is_none() {
                    falhas += 1;
                }
            }
            assert_eq!(
                falhas, 0,
                "arranjo {arranjo}: raios mirados na aresta comum sem acertar nenhum triângulo"
            );
        }
    }

    /// Triângulo (0,0), (1000,0), (0,1000) em Z = 0: u = 0 é o lado x = 0, w = 0 é o lado y = 0 e u + w = 1 é a
    /// hipotenusa. Um raio de cima 1e-6 (em u, w ou u + w) para fora da borda não acerta; 1e-10 para fora acerta.
    #[test]
    fn folga_nas_tres_bordas_do_triangulo() {
        let t = [[0.0, 0.0, 0.0], [L, 0.0, 0.0], [0.0, L, 0.0]];
        let para_baixo = [0.0, 0.0, -1.0];
        let meio = L * 0.5;
        // (nome, ponto no meio da borda, direção de fora: a mudança de u, w ou u + w é eps por cada L de passo)
        let bordas = [
            ("u = 0", [0.0, meio], [-1.0, 0.0]),
            ("w = 0", [meio, 0.0], [0.0, -1.0]),
            ("u + w = 1", [meio, meio], [0.5, 0.5]),
        ];
        for (nome, p, dir) in bordas {
            for (eps, acerta) in [(1e-6, false), (1e-10, true)] {
                let r = Raio {
                    origem: [p[0] + eps * L * dir[0], p[1] + eps * L * dir[1], 2000.0],
                    direcao: para_baixo,
                };
                let acertou = raio_triangulo(&r, &t).is_some();
                assert_eq!(acertou, acerta, "borda {nome}, {eps} para fora da barra");
            }
        }
    }

    #[test]
    fn folga_da_barra_nao_engorda_a_peca() {
        let (t1, t2) = quadrado_partido();
        let para_baixo = [0.0, 0.0, -1.0];
        // Borda de baixo de t1 (w = 0), deslocada 1e-6 da barra para fora: y = 1000 w = -1e-3 mm. Não acerta.
        let fora = Raio {
            origem: [L * 0.5 - 0.001, -0.001, 2000.0],
            direcao: para_baixo,
        };
        assert_eq!(raio_triangulo(&fora, &t1), None);
        assert_eq!(raio_triangulo(&fora, &t2), None);
        // Dentro da folga (w = -1e-10): acerta, o que mostra que a folga é a de FOLGA_DA_BARRA.
        let dentro = Raio {
            origem: [L * 0.5 - 1e-7, -1e-7, 2000.0],
            direcao: para_baixo,
        };
        assert!(raio_triangulo(&dentro, &t1).is_some());
    }

    /// Um U de paredes de 150 mm e 2700 de altura: M (0,0)-(4000,0) entre W1 (0,0)-(0,3000) e W2 (4000,0)-(4000,3000).
    fn cena_do_u() -> CenaVista {
        let mut projeto = modelo::Projeto::novo("fita U");
        projeto
            .transacao("U", |tx| {
                let ambiente = tx.inserir(modelo::Ambiente {
                    codigo: 1,
                    nome: "Sala".into(),
                    pe_direito: 2700.0,
                    ordem: 1,
                    nivel: None,
                    etiquetas: vec![],
                });
                for (de, ate) in [
                    ((0.0, 0.0), (4000.0, 0.0)),
                    ((0.0, 0.0), (0.0, 3000.0)),
                    ((4000.0, 0.0), (4000.0, 3000.0)),
                ] {
                    tx.inserir(modelo::Parede {
                        ambiente,
                        nivel: None,
                        inicio: modelo::PontoPlanta::novo(de.0, de.1),
                        fim: modelo::PontoPlanta::novo(ate.0, ate.1),
                        espessura: 150.0,
                        altura: 2700.0,
                        lado_referencia: modelo::LadoReferencia::Centro,
                        material_face_esquerda: None,
                        material_face_direita: None,
                        fase: modelo::Fase::Existente,
                        etiquetas: vec![],
                    });
                }
                Ok(())
            })
            .expect("transacao");
        vista3d::CenaVista::montar(&projeto, &vista3d::CenasImportadas::new())
    }

    /// Vista de cima do U: 1 px = 5 mm (o U tem 4150 mm de largura e cabe em 1000 px).
    fn camera_do_u() -> CameraVista {
        CameraVista {
            olho: [2000.0, 1500.0, 5000.0],
            alvo: [2000.0, 1500.0, 0.0],
            cima: [0.0, 1.0, 0.0],
            projecao: Projecao::Ortogonal { altura: A * 5.0 },
            perto: -100.0,
            longe: 20_000.0,
        }
    }

    #[test]
    fn fita_atrai_as_quinas_de_fora_a_4150_e_as_de_dentro_a_3850() {
        let (c, cam) = (cena_do_u(), camera_do_u());
        let perto = |p: V3| {
            let (x, y) = px_de(&cam, p);
            (x + 2.0, y - 2.0)
        };
        let quina = |p: V3| {
            let s = achar_snap(&ctx(&c, &cam, None), perto(p)).expect("snap");
            assert_eq!(s.tipo, TipoSnap::PontoFinal, "{p:?}");
            s.ponto
        };
        let (fe, fd) = (
            quina([-75.0, -75.0, 2700.0]),
            quina([4075.0, -75.0, 2700.0]),
        );
        let (de, dd) = (quina([75.0, 75.0, 2700.0]), quina([3925.0, 75.0, 2700.0]));
        for (ponto, esperado) in [
            (fe, [-75.0, -75.0]),
            (fd, [4075.0, -75.0]),
            (de, [75.0, 75.0]),
            (dd, [3925.0, 75.0]),
        ] {
            assert!(
                (ponto[0] - esperado[0]).abs() < 1e-6 && (ponto[1] - esperado[1]).abs() < 1e-6,
                "{ponto:?}"
            );
        }
        assert!(
            (((fd[0] - fe[0]).powi(2) + (fd[1] - fe[1]).powi(2)).sqrt() - 4150.0).abs() < 1e-6,
            "de fora"
        );
        assert!(
            (((dd[0] - de[0]).powi(2) + (dd[1] - de[1]).powi(2)).sqrt() - 3850.0).abs() < 1e-6,
            "de dentro"
        );
    }

    #[test]
    fn cursor_perto_do_meio_da_aresta_de_fora_atrai_o_ponto_medio_em_x_2000() {
        let (c, cam) = (cena_do_u(), camera_do_u());
        let (x, y) = px_de(&cam, [2000.0, -75.0, 0.0]);
        let s = achar_snap(&ctx(&c, &cam, None), (x + 2.0, y - 2.0)).expect("snap");
        assert_eq!(s.tipo, TipoSnap::PontoMedio);
        assert!((s.ponto[0] - 2000.0).abs() < 1e-6, "{:?}", s.ponto);
    }
}
