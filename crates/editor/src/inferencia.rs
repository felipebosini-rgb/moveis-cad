//! Inferência 3D do modo de edição do modelo livre (etapa 2A): o que o cursor captura.
//!
//! Função pura: cena, câmera, cursor, alvos do objeto em edição, estado (ponto inicial, trava de eixo, ponto de
//! referência) → captura com o ponto no mundo (mm), o ponto no objeto (metros do núcleo), o tipo e o alvo. Nada de
//! janela nem de GPU. A matemática e a oclusão são as da fita métrica (`fita.rs`, `pub(crate)`), que não muda.
//!
//! **Tipos e prioridade** (menor vence): ponta 0, origem do objeto 1, ponto-guia 2, meio de aresta 3, aresta 4, linha-guia
//! 5, alinhado à referência 6, eixo do objeto 7, face 8, piso 9. Na mesma prioridade vence o mais perto do cursor em pixels
//! (centésimos, para empate estável), depois o mais perto da câmera, depois a posição (ordem total). Assim, cursor
//! parado não troca de resposta, e dois candidatos no mesmo ponto dão sempre a mesma resposta.
//!
//! **Objeto e cena.** Ponta, meio, aresta e origem vêm dos alvos do objeto em edição (pontos exatos do núcleo, em
//! metros). Os outros objetos da cena entram pelos vértices, meios, arestas e faces da malha deles. Eixos são os do
//! objeto (a rotação dele), não os do mundo. Tudo o que o corte retirou e o que está atrás de geometria não conta.
//!
//! **Trava de eixo.** Com um eixo travado e um ponto inicial, a captura de ponta, meio, aresta, origem, face ou piso
//! leva a projeção desse ponto na reta do eixo que passa pelo ponto inicial (é como se copia a altura de um vizinho).
//! O próprio eixo entra como último recurso, pelo cursor. Sem ponto inicial não há reta, e a trava não projeta.
//!
//! **Referência.** Um ponto de referência (a última ponta ou meio que o cursor passou) gera a captura "alinhado": o
//! ponto da reta que passa pela referência, na direção de um eixo do objeto, mais perto do cursor.

use modelo::Transformacao;
use modelo_livre::unidades::{metros_para_mm, mm_para_metros};
use modelo_livre::{AlvoRef, AlvosLivres, DVec3};
use vista3d::matematica::{V3, distancia, dot, escalar, lerp, normalizar, somar, subtrair};
use vista3d::{CameraVista, CenaVista, PlanoDeCorte, Raio};

use crate::escolha::RegraDeGrupo;
use crate::fita::{
    ContextoSnap, EixoMundo, Projetor, TipoSnap, atinge_objeto, candidatos_do_objeto, dist2,
    e_avesso, profundidade, raio_ate, raio_caixa, raio_plano_z, raio_reta, raio_segmento,
    raio_triangulo, retirado,
};

/// Distância máxima, em pixels lógicos, para capturar ou escolher vértice, aresta e eixo.
pub const TOLERANCIA_CAPTURA_PX: f64 = 7.0;

/// Cosseno em módulo acima do qual duas linhas-guia são paralelas (não têm cruzamento).
const PARALELAS_DE_GUIA: f64 = 1.0 - 1e-12;

/// Distância, em metros, abaixo da qual duas linhas-guia se cruzam (o ponto médio do trecho mais curto).
const DISTANCIA_DE_CRUZAMENTO_M: f64 = 1e-6;

/// Tipo da captura. A ordem de prioridade é a de [`TipoCaptura::prioridade`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TipoCaptura {
    Ponta,
    Origem,
    Meio,
    Aresta,
    Alinhado,
    /// Eixo do objeto (X, Y ou Z do sistema dele).
    Eixo(EixoMundo),
    Face,
    Piso,
    /// Ponto de uma guia (ponto-guia, ou cruzamento de duas linhas-guia).
    PontoGuia,
    /// Linha-guia: o ponto dela mais perto do cursor.
    Guia,
}

impl TipoCaptura {
    /// Prioridade: menor vence.
    pub fn prioridade(self) -> u8 {
        match self {
            TipoCaptura::Ponta => 0,
            TipoCaptura::Origem => 1,
            TipoCaptura::PontoGuia => 2,
            TipoCaptura::Meio => 3,
            TipoCaptura::Aresta => 4,
            TipoCaptura::Guia => 5,
            TipoCaptura::Alinhado => 6,
            TipoCaptura::Eixo(_) => 7,
            TipoCaptura::Face => 8,
            TipoCaptura::Piso => 9,
        }
    }

    /// Texto curto para a marca e a legenda junto do cursor.
    pub fn rotulo(self) -> &'static str {
        match self {
            TipoCaptura::Ponta => "Ponta",
            TipoCaptura::Origem => "Origem",
            TipoCaptura::Meio => "Meio",
            TipoCaptura::Aresta => "Aresta",
            TipoCaptura::Alinhado => "Alinhado",
            TipoCaptura::Eixo(e) => rotulo_do_eixo(e),
            TipoCaptura::Face => "Face",
            TipoCaptura::Piso => "Piso",
            TipoCaptura::PontoGuia => "Ponto-guia",
            TipoCaptura::Guia => "Guia",
        }
    }
}

/// Nome do eixo como a tela diz: "No eixo vermelho (X)", "verde (Y)", "azul (Z)".
pub fn rotulo_do_eixo(eixo: EixoMundo) -> &'static str {
    match eixo {
        EixoMundo::X => "No eixo vermelho (X)",
        EixoMundo::Y => "No eixo verde (Y)",
        EixoMundo::Z => "No eixo azul (Z)",
    }
}

/// De onde vem uma captura ou escolha.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AlvoDaCaptura {
    /// Um alvo do objeto em edição.
    DoObjeto(AlvoRef),
    /// Outro objeto da cena, pelo id da cena.
    OutroObjeto(u32),
    /// Uma guia do objeto em edição, pelo id dela (no cruzamento de duas, a de menor id).
    Guia(u32),
    /// Nenhum (eixo, piso, origem, alinhado).
    Nenhum,
}

impl AlvoDaCaptura {
    /// `true` para uma peça (instância de componente) do objeto em edição.
    pub fn e_peca(self) -> bool {
        matches!(self, AlvoDaCaptura::DoObjeto(AlvoRef::Instancia(_)))
    }
}

/// O que o cursor captura.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Captura {
    /// Ponto no mundo, em mm.
    pub ponto: V3,
    /// Ponto no sistema do objeto, em metros do núcleo. Para ponta e origem sem trava, é o do núcleo bit a bit.
    pub ponto_objeto: DVec3,
    pub tipo: TipoCaptura,
    pub alvo: AlvoDaCaptura,
    /// Distância do cursor até o alvo, em pixels lógicos (0 para face, piso e eixo sem alvo).
    pub distancia_px: f64,
    /// `true` quando a trava de eixo projetou o ponto na reta.
    pub projetada: bool,
}

/// O estado da inferência entre um cursor e outro, guardado pela sessão.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct EstadoDaInferencia {
    /// Primeiro ponto da medida ou da construção, em mm no mundo.
    pub ponto_inicial: Option<V3>,
    /// Eixo do objeto travado (seta). `None` = solto.
    pub trava: Option<EixoMundo>,
    /// Ponto de referência: a última ponta ou meio que o cursor passou. Uma só.
    pub referencia: Option<V3>,
}

impl EstadoDaInferencia {
    /// Depois que o cursor captura uma ponta ou um meio, esse ponto vira a referência. Outra captura não muda nada. Uma
    /// captura projetada pela trava não vale: o ponto dela é o da reta do eixo, não o vértice que o cursor passou.
    pub fn observar(&mut self, captura: &Captura) {
        if matches!(captura.tipo, TipoCaptura::Ponta | TipoCaptura::Meio) && !captura.projetada {
            self.referencia = Some(captura.ponto);
        }
    }
}

/// Tudo o que a captura precisa, de uma vez.
#[derive(Clone, Copy)]
pub struct Contexto<'a> {
    pub cena: &'a CenaVista,
    pub camera: &'a CameraVista,
    /// Tamanho da imagem em pixels.
    pub largura: f64,
    pub altura: f64,
    /// Plano de corte da vista (o que ele retira não captura nem esconde nada).
    pub corte: Option<PlanoDeCorte>,
    /// O id, na cena, do objeto em edição (os outros são capturados pela malha; ele, pelos alvos).
    pub id_do_objeto: u32,
    /// Os alvos do objeto em edição (metros, no sistema dele).
    pub alvos: &'a AlvosLivres,
    /// Do sistema do objeto (mm) para o mundo (mm).
    pub transformacao: Transformacao,
    /// Altura do piso do objeto no mundo, em mm.
    pub piso_mm: f64,
    /// Escala da tela (1,0 = 100%; 2,0 = 200%): a tolerância de captura é em pixels lógicos.
    pub escala: f64,
}

/// Um candidato antes da trava e da escolha.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Candidato {
    /// Ponto no mundo (mm), antes da trava.
    pub(crate) ponto: V3,
    pub(crate) tipo: TipoCaptura,
    pub(crate) alvo: AlvoDaCaptura,
    /// O ponto no objeto, exato do núcleo (metros), quando o candidato é um alvo do objeto.
    pub(crate) exato: Option<DVec3>,
    /// Distância do cursor até o alvo, em pixels.
    pub(crate) px: f64,
    /// Profundidade (menor = mais perto da câmera).
    pub(crate) prof: f64,
    /// Passa pelo teste de oclusão (o escondido atrás de geometria não conta).
    pub(crate) verificar: bool,
    /// A trava de eixo projeta este candidato.
    pub(crate) projetavel: bool,
    /// Último recurso (o eixo travado, quando nada mais capturou).
    pub(crate) reserva: bool,
}

/// Uma face ou instância atingida pelo raio, a mais perto.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Acerto {
    pub(crate) ponto: V3,
    pub(crate) alvo: AlvoDaCaptura,
}

/// Metros do núcleo (sistema do objeto) → mm no mundo.
pub fn mundo_de_metros(t: &Transformacao, p: DVec3) -> V3 {
    t.aplicar([
        metros_para_mm(p.x),
        metros_para_mm(p.y),
        metros_para_mm(p.z),
    ])
}

/// Mm no mundo → metros do núcleo (sistema do objeto).
pub fn ponto_objeto_de_mundo(t: &Transformacao, p: V3) -> DVec3 {
    let local = t.inversa().aplicar(p);
    DVec3::new(
        mm_para_metros(local[0]),
        mm_para_metros(local[1]),
        mm_para_metros(local[2]),
    )
}

/// Os três eixos do objeto no mundo (unitários): X, Y, Z dele.
pub fn eixos_do_objeto(t: &Transformacao) -> [V3; 3] {
    [
        normalizar(t.aplicar_vetor([1.0, 0.0, 0.0])),
        normalizar(t.aplicar_vetor([0.0, 1.0, 0.0])),
        normalizar(t.aplicar_vetor([0.0, 0.0, 1.0])),
    ]
}

/// A direção do eixo do objeto (X, Y ou Z dele), no mundo.
pub fn direcao_do_eixo(t: &Transformacao, eixo: EixoMundo) -> V3 {
    eixos_do_objeto(t)[indice(eixo)]
}

fn indice(eixo: EixoMundo) -> usize {
    match eixo {
        EixoMundo::X => 0,
        EixoMundo::Y => 1,
        EixoMundo::Z => 2,
    }
}

/// Projeção de `q` na reta `p0 + t·dir` (dir unitário).
pub(crate) fn projetar_na_reta(p0: V3, dir: V3, q: V3) -> V3 {
    somar(p0, escalar(dir, dot(subtrair(q, p0), dir)))
}

/// Roda `f` com o contexto de atração da fita, a projeção e o raio do cursor, todos no mesmo escopo. `None` se o
/// raio do cursor não existe (câmera degenerada).
pub(crate) fn com_contexto<R>(
    ctx: &Contexto,
    cursor: (f64, f64),
    f: impl FnOnce(&ContextoSnap, &Projetor, &Raio) -> R,
) -> Option<R> {
    let raio = ctx
        .camera
        .raio_do_pixel(cursor.0, cursor.1, ctx.largura, ctx.altura)?;
    let snap = ContextoSnap {
        cena: ctx.cena,
        camera: ctx.camera,
        largura: ctx.largura,
        altura: ctx.altura,
        tolerancia_px: TOLERANCIA_CAPTURA_PX * ctx.escala,
        origem_eixos: None,
        corte: ctx.corte,
    };
    let proj = Projetor {
        ctx: &snap,
        vp: ctx.camera.matriz_visao_projecao(ctx.largura / ctx.altura),
    };
    Some(f(&snap, &proj, &raio))
}

/// Captura o que está sob o cursor (ver a documentação do módulo). `None` se o cursor não aponta para nada
/// (câmera degenerada, ou nada atrás do cursor e sem piso).
pub fn capturar(
    ctx: &Contexto,
    estado: &EstadoDaInferencia,
    cursor: (f64, f64),
) -> Option<Captura> {
    com_contexto(ctx, cursor, |snap, proj, raio| {
        let mut cands = Vec::new();
        candidatos(ctx, estado, snap, proj, raio, cursor, true, &mut cands);
        ordenar(&mut cands);
        preferir_o_do_objeto_em_edicao(&mut cands);
        cands
            .into_iter()
            .filter(|c| !projeta_no_inicio(ctx, estado, proj, cursor, c))
            .find(|c| !c.verificar || !escondido_no_modo(ctx, snap, c.ponto))
            .map(|c| finalizar(ctx, estado, c))
    })
    .flatten()
}

/// Com o eixo travado, um alvo cuja projeção no eixo cai no próprio ponto inicial (a borda da face de onde a medida
/// saiu, com a trava na normal dela) não diz aonde ir: a medida ficaria presa em zero com o cursor longe. Responde o
/// eixo sob o cursor, como já é com a face (ver o passo 5 de `candidatos`). Perto do ponto inicial na tela, ele vale.
fn projeta_no_inicio(
    ctx: &Contexto,
    estado: &EstadoDaInferencia,
    proj: &Projetor,
    cursor: (f64, f64),
    c: &Candidato,
) -> bool {
    let (Some(eixo), Some(p0)) = (estado.trava, estado.ponto_inicial) else {
        return false;
    };
    let dir = direcao_do_eixo(&ctx.transformacao, eixo);
    c.projetavel
        && distancia(projetar_na_reta(p0, dir, c.ponto), p0) < 1.0
        && proj
            .px(p0)
            .is_none_or(|px| dist2(px, cursor) > TOLERANCIA_CAPTURA_PX * ctx.escala)
}

/// Gera os candidatos. `inferir` falso deixa só o que a escolha usa (ponta, aresta, face): sem origem, meio, eixo,
/// alinhado e piso.
#[allow(clippy::too_many_arguments)]
pub(crate) fn candidatos(
    ctx: &Contexto,
    estado: &EstadoDaInferencia,
    snap: &ContextoSnap,
    proj: &Projetor,
    raio: &Raio,
    cursor: (f64, f64),
    inferir: bool,
    out: &mut Vec<Candidato>,
) {
    let tol = TOLERANCIA_CAPTURA_PX * ctx.escala;
    let t = &ctx.transformacao;
    let eixo_travado = estado.trava;

    // 1. Alvos do objeto em edição, pelos pontos exatos do núcleo.
    for v in &ctx.alvos.vertices {
        let p = mundo_de_metros(t, v.ponto);
        if retirado(&ctx.corte, p) {
            continue;
        }
        if let Some(px) = proj.px(p) {
            let d = dist2(px, cursor);
            if d <= tol {
                out.push(Candidato {
                    ponto: p,
                    tipo: TipoCaptura::Ponta,
                    alvo: AlvoDaCaptura::DoObjeto(AlvoRef::Vertice(v.id)),
                    exato: Some(v.ponto),
                    px: d,
                    prof: profundidade(snap, p),
                    verificar: true,
                    projetavel: true,
                    reserva: false,
                });
            }
        }
    }
    if inferir {
        let origem = t.aplicar([0.0; 3]);
        if !retirado(&ctx.corte, origem)
            && let Some(px) = proj.px(origem)
        {
            let d = dist2(px, cursor);
            if d <= tol {
                out.push(Candidato {
                    ponto: origem,
                    tipo: TipoCaptura::Origem,
                    alvo: AlvoDaCaptura::Nenhum,
                    exato: Some(DVec3::ZERO),
                    px: d,
                    prof: profundidade(snap, origem),
                    verificar: true,
                    projetavel: true,
                    reserva: false,
                });
            }
        }
    }
    for a in ctx.alvos.arestas_escolheveis() {
        let (pa, pb) = (mundo_de_metros(t, a.a), mundo_de_metros(t, a.b));
        if retirado(&ctx.corte, pa) && retirado(&ctx.corte, pb) {
            continue;
        }
        if inferir {
            let meio = lerp(pa, pb, 0.5);
            if !retirado(&ctx.corte, meio)
                && let Some(px) = proj.px(meio)
            {
                let d = dist2(px, cursor);
                if d <= tol {
                    out.push(Candidato {
                        ponto: meio,
                        tipo: TipoCaptura::Meio,
                        alvo: AlvoDaCaptura::DoObjeto(AlvoRef::Aresta(a.id)),
                        exato: Some((a.a + a.b) * 0.5),
                        px: d,
                        prof: profundidade(snap, meio),
                        verificar: true,
                        projetavel: true,
                        reserva: false,
                    });
                }
            }
        }
        let (q, _) = raio_segmento(raio, pa, pb);
        if !retirado(&ctx.corte, q)
            && let Some(px) = proj.px(q)
        {
            let d = dist2(px, cursor);
            if d <= tol {
                out.push(Candidato {
                    ponto: q,
                    tipo: TipoCaptura::Aresta,
                    alvo: AlvoDaCaptura::DoObjeto(AlvoRef::Aresta(a.id)),
                    exato: None,
                    px: d,
                    prof: profundidade(snap, q),
                    verificar: true,
                    projetavel: true,
                    reserva: false,
                });
            }
        }
    }

    // 2a. As guias do objeto em edição (ponto-guia, linha-guia e cruzamento de duas linhas). Só a inferência as usa,
    // e a oclusão vale para elas como para os outros alvos.
    if inferir {
        candidatos_das_guias(ctx, snap, proj, raio, cursor, tol, out);
    }

    // 2. Os outros objetos da cena (vértices, meios, arestas), pelo mesmo código da fita. Só a inferência os usa:
    // a escolha pega deles só a face (ver `face_sob_com_regra`).
    if inferir {
        for o in &ctx.cena.objetos {
            if o.id == ctx.id_do_objeto {
                continue;
            }
            let mut dos_outros = Vec::new();
            candidatos_do_objeto(snap, proj, raio, o, None, cursor, &mut dos_outros);
            for (c, _, verificar) in dos_outros {
                let tipo = match c.tipo {
                    TipoSnap::PontoFinal => TipoCaptura::Ponta,
                    TipoSnap::PontoMedio => TipoCaptura::Meio,
                    TipoSnap::Aresta => TipoCaptura::Aresta,
                    TipoSnap::Eixo(_) | TipoSnap::Face | TipoSnap::Piso => continue,
                };
                out.push(Candidato {
                    ponto: c.ponto,
                    tipo,
                    alvo: AlvoDaCaptura::OutroObjeto(o.id),
                    exato: None,
                    px: c.distancia_px,
                    prof: profundidade(snap, c.ponto),
                    verificar,
                    projetavel: true,
                    reserva: false,
                });
            }
        }
    }

    // 3. Eixos do objeto a partir do ponto inicial. Com eixo travado, só ele, e como último recurso.
    if let Some(p0) = estado.ponto_inicial {
        for eixo in [EixoMundo::X, EixoMundo::Y, EixoMundo::Z] {
            if eixo_travado.is_some_and(|e| e != eixo) {
                continue;
            }
            let dir = direcao_do_eixo(t, eixo);
            if let Some(q) = raio_reta(raio, p0, dir)
                && let Some(px) = proj.px(q)
            {
                let d = dist2(px, cursor);
                let travado = eixo_travado == Some(eixo);
                if travado || d <= tol {
                    out.push(Candidato {
                        ponto: q,
                        tipo: TipoCaptura::Eixo(eixo),
                        alvo: AlvoDaCaptura::Nenhum,
                        exato: None,
                        px: d,
                        prof: profundidade(snap, q),
                        verificar: false,
                        projetavel: false,
                        reserva: travado,
                    });
                }
            }
        }
    }

    // Travado com ponto inicial, a captura é a reta do eixo: nada de alinhado nem de piso (B2, I2). Só ponta, origem,
    // meio, aresta, outro objeto e face de verdade projetam nela; o resto cai no eixo sob o cursor (reserva).
    let na_reta = eixo_travado.is_some() && estado.ponto_inicial.is_some();

    // 4. Alinhado à referência: a reta da referência na direção de um eixo do objeto. A referência que é o próprio
    // ponto inicial não conta: as retas dela são as do eixo, que o passo 3 já dá como "No eixo".
    let referencia_propria = match (estado.referencia, estado.ponto_inicial) {
        (Some(r), Some(p0)) => distancia(r, p0) < 1e-6,
        _ => false,
    };
    if inferir
        && !na_reta
        && !referencia_propria
        && let Some(r) = estado.referencia
    {
        for eixo in [EixoMundo::X, EixoMundo::Y, EixoMundo::Z] {
            if eixo_travado.is_some_and(|e| e != eixo) {
                continue;
            }
            let dir = direcao_do_eixo(t, eixo);
            if let Some(q) = raio_reta(raio, r, dir)
                && let Some(px) = proj.px(q)
            {
                let d = dist2(px, cursor);
                if d <= tol {
                    out.push(Candidato {
                        ponto: q,
                        tipo: TipoCaptura::Alinhado,
                        alvo: AlvoDaCaptura::Nenhum,
                        exato: None,
                        px: d,
                        prof: profundidade(snap, q),
                        verificar: false,
                        projetavel: false,
                        reserva: false,
                    });
                }
            }
        }
    }

    // 5. Face sob o cursor (a mais perto de tudo, do objeto ou de outro) e, sem face, o piso. Só a inferência.
    // Travado na reta, a face só vale se a projeção dela na reta sai do ponto inicial: a face que contém o ponto
    // inicial projeta nele (distância zero, sentido de arredondamento), e então o eixo sob o cursor responde. O piso
    // não entra na reta.
    if !inferir {
        return;
    }
    if let Some((a, normal, tampa)) = primeiro_acerto_e_tampa(ctx, raio) {
        // A tampa não é alvo, e o piso atrás dela não aparece.
        if tampa {
            return;
        }
        let degenerada = match (eixo_travado, estado.ponto_inicial) {
            (Some(eixo), Some(p0)) => {
                let dir = direcao_do_eixo(t, eixo);
                // Uma face de outro objeto paralela ao eixo travado (a parede atrás, com a trava em Z) não diz onde parar nele: a
                // projeção cairia longe do cursor, até do lado contrário. Responde o eixo sob o cursor.
                (matches!(a.alvo, AlvoDaCaptura::OutroObjeto(_)) && dot(normal, dir).abs() < 1e-3)
                    || distancia(projetar_na_reta(p0, dir, a.ponto), p0) < 1.0
            }
            _ => false,
        };
        if degenerada {
            return;
        }
        out.push(Candidato {
            ponto: a.ponto,
            tipo: TipoCaptura::Face,
            alvo: a.alvo,
            exato: None,
            px: 0.0,
            prof: profundidade(snap, a.ponto),
            verificar: false,
            projetavel: true,
            reserva: false,
        });
    } else if !na_reta && let Some(p) = raio_plano_z(raio, ctx.piso_mm) {
        out.push(Candidato {
            ponto: p,
            tipo: TipoCaptura::Piso,
            alvo: AlvoDaCaptura::Nenhum,
            exato: None,
            px: 0.0,
            prof: profundidade(snap, p),
            verificar: false,
            projetavel: true,
            reserva: false,
        });
    }
}

/// Os alvos das guias do objeto em edição (ver `candidatos`, passo 2a). Cada ponto-guia perto do cursor é `PontoGuia`;
/// cada linha-guia entra pelo ponto dela mais perto do raio do cursor (a reta inteira), como `Guia`; e o cruzamento de
/// duas linhas perto do cursor é `PontoGuia`, no ponto médio do trecho de menor distância entre elas, calculado no
/// objeto. Cruzamento de guia com aresta não entra (lacuna aceita).
#[allow(clippy::too_many_arguments)]
fn candidatos_das_guias(
    ctx: &Contexto,
    snap: &ContextoSnap,
    proj: &Projetor,
    raio: &Raio,
    cursor: (f64, f64),
    tol: f64,
    out: &mut Vec<Candidato>,
) {
    let t = &ctx.transformacao;
    // (id, ponto, direção) das linhas que estão a até a tolerância do cursor, no sistema do objeto.
    let mut perto: Vec<(u32, DVec3, DVec3)> = Vec::new();
    for g in &ctx.alvos.guias {
        let p = mundo_de_metros(t, g.ponto);
        match g.direcao {
            None => {
                if retirado(&ctx.corte, p) {
                    continue;
                }
                if let Some(px) = proj.px(p) {
                    let d = dist2(px, cursor);
                    if d <= tol {
                        out.push(Candidato {
                            ponto: p,
                            tipo: TipoCaptura::PontoGuia,
                            alvo: AlvoDaCaptura::Guia(g.id),
                            exato: Some(g.ponto),
                            px: d,
                            prof: profundidade(snap, p),
                            verificar: true,
                            projetavel: true,
                            reserva: false,
                        });
                    }
                }
            }
            Some(dir) => {
                let dir_mundo = normalizar(t.aplicar_vetor(dir.to_array()));
                let Some(q) = raio_reta(raio, p, dir_mundo) else {
                    continue;
                };
                if retirado(&ctx.corte, q) {
                    continue;
                }
                if let Some(px) = proj.px(q) {
                    let d = dist2(px, cursor);
                    if d <= tol {
                        out.push(Candidato {
                            ponto: q,
                            tipo: TipoCaptura::Guia,
                            alvo: AlvoDaCaptura::Guia(g.id),
                            exato: None,
                            px: d,
                            prof: profundidade(snap, q),
                            verificar: true,
                            projetavel: true,
                            reserva: false,
                        });
                        perto.push((g.id, g.ponto, dir));
                    }
                }
            }
        }
    }
    // Cruzamentos só entre as linhas que estão perto do cursor. As guias vêm por id crescente: a de `a` é a menor.
    for (i, a) in perto.iter().enumerate() {
        for b in &perto[i + 1..] {
            let Some(x) = cruzamento_de_guias(a.1, a.2, b.1, b.2) else {
                continue;
            };
            let p = mundo_de_metros(t, x);
            if retirado(&ctx.corte, p) {
                continue;
            }
            if let Some(px) = proj.px(p) {
                let d = dist2(px, cursor);
                if d <= tol {
                    out.push(Candidato {
                        ponto: p,
                        tipo: TipoCaptura::PontoGuia,
                        alvo: AlvoDaCaptura::Guia(a.0),
                        exato: Some(x),
                        px: d,
                        prof: profundidade(snap, p),
                        verificar: true,
                        projetavel: true,
                        reserva: false,
                    });
                }
            }
        }
    }
}

/// O ponto médio do trecho de menor distância entre duas retas (`p1 + s·d1` e `p2 + u·d2`, com `d1` e `d2` unitárias,
/// no sistema do objeto, em metros). `None` se elas são paralelas ou passam a 1e-6 m ou mais uma da outra.
fn cruzamento_de_guias(p1: DVec3, d1: DVec3, p2: DVec3, d2: DVec3) -> Option<DVec3> {
    let b = d1.dot(d2);
    if b.abs() > PARALELAS_DE_GUIA {
        return None;
    }
    let w = p1 - p2;
    let (d, e) = (d1.dot(w), d2.dot(w));
    let denominador = 1.0 - b * b;
    let s = (b * e - d) / denominador;
    let u = (e - b * d) / denominador;
    let (x, y) = (p1 + d1 * s, p2 + d2 * u);
    ((x - y).length() < DISTANCIA_DE_CRUZAMENTO_M).then(|| (x + y) * 0.5)
}

/// O raio do ponto de vista até `p` é tapado por alguma coisa antes de `p`? O objeto em edição conta pelos triângulos
/// dele (a árvore de `AlvosLivres`, no sistema do objeto), e os outros da cena pela malha deles. Tiram-se os triângulos
/// que o corte retira, como em `atinge_objeto`.
pub(crate) fn escondido_no_modo(ctx: &Contexto, snap: &ContextoSnap, p: V3) -> bool {
    let Some((raio, limite, folga)) = raio_ate(snap.camera, p) else {
        return false;
    };
    if atinge_o_objeto_em_edicao(ctx, &raio, limite) {
        return true;
    }
    ctx.cena
        .objetos
        .iter()
        .filter(|o| o.id != ctx.id_do_objeto)
        .any(|o| atinge_objeto(snap, &raio, limite, folga, o, None))
}

/// O raio (mundo, mm) atinge um triângulo do objeto em edição antes de `limite`, sem o que o corte retira. A árvore só
/// escolhe quais triângulos conferir; a conta de cada um é a mesma da varredura.
fn atinge_o_objeto_em_edicao(ctx: &Contexto, raio: &Raio, limite: f64) -> bool {
    let (origem, direcao) = raio_no_sistema_do_objeto(ctx, raio);
    ctx.alvos.arvore().algum(origem, direcao, limite, &mut |i| {
        let Some((_, tri)) = ctx.alvos.triangulo(i) else {
            return false;
        };
        acerto_do_triangulo(ctx, raio, tri).is_some_and(|s| s < limite)
    })
}

/// A origem e a direção do raio (mundo) no sistema do objeto (metros). O parâmetro `t` é o mesmo nos dois sistemas.
fn raio_no_sistema_do_objeto(ctx: &Contexto, raio: &Raio) -> (DVec3, DVec3) {
    let origem = ponto_objeto_de_mundo(&ctx.transformacao, raio.origem);
    let fim = ponto_objeto_de_mundo(&ctx.transformacao, somar(raio.origem, raio.direcao));
    (origem, fim - origem)
}

/// O parâmetro em que o raio acerta o triângulo (`tri`, metros do objeto), contando só o que o corte não retira: a
/// conta de `primeiro_acerto_e_tampa` e de `atinge_o_objeto_em_edicao`.
fn acerto_do_triangulo(ctx: &Contexto, raio: &Raio, tri: [DVec3; 3]) -> Option<f64> {
    let v = tri.map(|p| mundo_de_metros(&ctx.transformacao, p));
    if v.iter().all(|q| retirado(&ctx.corte, *q)) {
        return None;
    }
    let s = raio_triangulo(raio, &v)?;
    let p = somar(raio.origem, escalar(raio.direcao, s));
    (!retirado(&ctx.corte, p)).then_some(s)
}

/// O triângulo do objeto em edição (metros) no mundo (mm), para a conta de avesso.
fn tri_mundo(ctx: &Contexto, tri: [DVec3; 3]) -> [V3; 3] {
    tri.map(|p| mundo_de_metros(&ctx.transformacao, p))
}

/// A face atingida pelo raio mais perto da câmera, de todo o conteúdo (o objeto em edição e os outros da cena), sem
/// o que o corte retirou. Para o objeto, a face ou a instância dele (pela árvore de triângulos, com o mesmo desempate
/// da varredura); para outro, o id da cena. Com o corte ligado, se o acerto mais perto é um avesso (a tampa), não há
/// alvo: o que a tampa cobre não aparece, e a tampa não é alvo.
/// Só os testes a usam: a escolha passa por `face_sob_com_regra`.
#[cfg(test)]
pub(crate) fn primeiro_acerto(ctx: &Contexto, raio: &Raio) -> Option<Acerto> {
    primeiro_acerto_e_tampa(ctx, raio)
        .filter(|(_, _, tampa)| !tampa)
        .map(|(a, _, _)| a)
}

/// O acerto mais perto, a normal unitária dele no mundo e se ele é a tampa do corte. A tampa não é alvo, mas tapa: quem
/// procura o piso precisa saber que há algo na frente.
fn primeiro_acerto_e_tampa(ctx: &Contexto, raio: &Raio) -> Option<(Acerto, V3, bool)> {
    let normal_de = |v: &[V3; 3]| {
        normalizar(vista3d::matematica::cruz(
            subtrair(v[1], v[0]),
            subtrair(v[2], v[0]),
        ))
    };
    let (origem, direcao) = raio_no_sistema_do_objeto(ctx, raio);
    // (distância, acerto, é avesso)
    let mut melhor: Option<(f64, Acerto, V3, bool)> = None;
    if let Some((s, i)) = ctx.alvos.arvore().mais_perto(origem, direcao, &mut |i| {
        let (_, tri) = ctx.alvos.triangulo(i)?;
        acerto_do_triangulo(ctx, raio, tri)
    }) && let Some((alvo, tri)) = ctx.alvos.triangulo(i)
    {
        let ponto = somar(raio.origem, escalar(raio.direcao, s));
        let alvo = AlvoDaCaptura::DoObjeto(alvo);
        let v = tri_mundo(ctx, tri);
        melhor = Some((s, Acerto { ponto, alvo }, normal_de(&v), e_avesso(&v, raio)));
    }
    for o in &ctx.cena.objetos {
        if o.id == ctx.id_do_objeto || raio_caixa(raio, o.caixa.min, o.caixa.max).is_none() {
            continue;
        }
        for i in 0..o.malha.triangulos.len() {
            let v = o.malha.vertices_do_triangulo(i);
            if v.iter().all(|q| retirado(&ctx.corte, *q)) {
                continue;
            }
            if let Some(s) = raio_triangulo(raio, &v) {
                let p = somar(raio.origem, escalar(raio.direcao, s));
                if !retirado(&ctx.corte, p) && melhor.is_none_or(|(m, _, _, _)| s < m) {
                    let alvo = AlvoDaCaptura::OutroObjeto(o.id);
                    melhor = Some((
                        s,
                        Acerto { ponto: p, alvo },
                        normal_de(&v),
                        e_avesso(&v, raio),
                    ));
                }
            }
        }
    }
    melhor.map(|(_, a, n, avesso)| (a, n, ctx.corte.is_some() && avesso))
}

/// A face sob o cursor (do objeto em edição ou de outro objeto da cena) e a normal unitária dela no mundo (mm), para o
/// plano de um retângulo ou de um círculo (B4). Sem o corte que tapa, nem a tampa. `None` se o raio não acerta face.
pub(crate) fn face_sob_o_cursor(ctx: &Contexto, cursor: (f64, f64)) -> Option<(Acerto, V3)> {
    let raio = ctx
        .camera
        .raio_do_pixel(cursor.0, cursor.1, ctx.largura, ctx.altura)?;
    primeiro_acerto_e_tampa(ctx, &raio)
        .filter(|(_, _, tampa)| !tampa)
        .map(|(a, n, _)| (a, n))
}

/// Janela, em mm, da face do objeto sobre a face editável: uma face solta desenhada sobre a face de um grupo empata
/// com ela, e o arredondamento decidiria errado em metade dos pontos. Com 0, o clique cai na face do grupo.
pub(crate) const JANELA_DA_FACE_MM: f64 = 0.001;

/// O que o raio acerta primeiro, com a preferência pela face editável da regra de grupo (ver `escolha`).
#[derive(Clone, Copy, Debug)]
pub(crate) enum FaceSob {
    /// Nada.
    Nada,
    /// A tampa do corte.
    Tampa,
    /// Outro objeto da cena, pelo id.
    Outro(u32),
    /// Um alvo do objeto em edição, com o ponto dele.
    DoObjeto(Acerto),
}

/// O acerto mais perto. Se ele não é editável, procura a face editável que está na mesma posição (até
/// `JANELA_DA_FACE_MM` além do acerto mais perto) e fica com a mais perto dela. Sem ela, vale o acerto mais perto.
pub(crate) fn face_sob_com_regra(ctx: &Contexto, regra: RegraDeGrupo, raio: &Raio) -> FaceSob {
    let Some((acerto, _, tampa)) = primeiro_acerto_e_tampa(ctx, raio) else {
        return FaceSob::Nada;
    };
    if tampa {
        return FaceSob::Tampa;
    }
    let alvo = match acerto.alvo {
        AlvoDaCaptura::DoObjeto(a) => a,
        AlvoDaCaptura::OutroObjeto(id) => return FaceSob::Outro(id),
        _ => return FaceSob::Nada,
    };
    if regra.editavel(ctx.alvos, alvo) {
        return FaceSob::DoObjeto(acerto);
    }
    // A direção do raio é unitária: a distância até o acerto é o parâmetro `s` (mm).
    let s0 = distancia(raio.origem, acerto.ponto);
    let (origem, direcao) = raio_no_sistema_do_objeto(ctx, raio);
    let mut melhor: Option<(f64, usize)> = None;
    ctx.alvos
        .arvore()
        .algum(origem, direcao, s0 + JANELA_DA_FACE_MM + 1e-6, &mut |i| {
            let Some((a, tri)) = ctx.alvos.triangulo(i) else {
                return false;
            };
            if !regra.editavel(ctx.alvos, a)
                || (ctx.corte.is_some() && e_avesso(&tri_mundo(ctx, tri), raio))
            {
                return false;
            }
            if let Some(s) = acerto_do_triangulo(ctx, raio, tri)
                && s <= s0 + JANELA_DA_FACE_MM
                && melhor.is_none_or(|(m, j)| s < m || (s == m && i < j))
            {
                melhor = Some((s, i));
            }
            false
        });
    if let Some((s, i)) = melhor
        && let Some((a, _)) = ctx.alvos.triangulo(i)
    {
        let ponto = somar(raio.origem, escalar(raio.direcao, s));
        return FaceSob::DoObjeto(Acerto {
            ponto,
            alvo: AlvoDaCaptura::DoObjeto(a),
        });
    }
    FaceSob::DoObjeto(acerto)
}

/// Ordem de prioridade (ver o módulo): reserva por último, depois o tipo, a distância em centésimos de pixel, a
/// profundidade e a posição. Ordem total: o mesmo conjunto de candidatos sempre sai na mesma ordem.
pub(crate) fn ordenar(cands: &mut [Candidato]) {
    cands.sort_by(|a, b| {
        a.reserva
            .cmp(&b.reserva)
            .then(a.tipo.prioridade().cmp(&b.tipo.prioridade()))
            .then(((a.px * 100.0).round() as i64).cmp(&((b.px * 100.0).round() as i64)))
            .then(a.prof.total_cmp(&b.prof))
            .then(a.ponto[0].total_cmp(&b.ponto[0]))
            .then(a.ponto[1].total_cmp(&b.ponto[1]))
            .then(a.ponto[2].total_cmp(&b.ponto[2]))
    });
}

/// Empate de posição com outro objeto: se o primeiro candidato é de outro objeto e há um do objeto em edição, do mesmo
/// tipo, no mesmo pixel e a menos de 0,001 mm dele, o do objeto em edição vence (o 2B liga a aresta no vértice dele,
/// bit a bit). Só mexe na ordem: o conjunto é o mesmo.
pub(crate) fn preferir_o_do_objeto_em_edicao(cands: &mut [Candidato]) {
    let Some(primeiro) = cands.first().copied() else {
        return;
    };
    if !matches!(primeiro.alvo, AlvoDaCaptura::OutroObjeto(_)) {
        return;
    }
    let do_objeto = cands.iter().position(|d| {
        matches!(d.alvo, AlvoDaCaptura::DoObjeto(_))
            && d.tipo == primeiro.tipo
            && (d.px - primeiro.px).abs() < 0.01
            && distancia(d.ponto, primeiro.ponto) < 0.001
    });
    if let Some(j) = do_objeto {
        cands.swap(0, j);
    }
}

/// O candidato vencedor virando captura: com a trava, o ponto é a projeção na reta do eixo que passa pelo ponto
/// inicial; sem ela, o ponto do candidato. Ponta e origem sem trava mantêm o ponto exato do núcleo.
fn finalizar(ctx: &Contexto, estado: &EstadoDaInferencia, c: Candidato) -> Captura {
    let projetada = match (estado.trava, estado.ponto_inicial) {
        (Some(e), Some(p0)) if c.projetavel => Some(projetar_na_reta(
            p0,
            direcao_do_eixo(&ctx.transformacao, e),
            c.ponto,
        )),
        _ => None,
    };
    let ponto = projetada.unwrap_or(c.ponto);
    let ponto_objeto = match (projetada, c.exato) {
        (None, Some(exato)) => exato,
        _ => ponto_objeto_de_mundo(&ctx.transformacao, ponto),
    };
    Captura {
        ponto,
        ponto_objeto,
        tipo: c.tipo,
        alvo: c.alvo,
        distancia_px: c.px,
        projetada: projetada.is_some(),
    }
}

#[cfg(test)]
mod testes_da_arvore {
    //! I1: a árvore de caixas responde o mesmo que a varredura linear, em milhares de cursores, com e sem corte, em
    //! perspectiva e paralela. A varredura de referência é a mesma conta, feita sobre todos os triângulos.
    use super::*;
    use crate::fita::{ContextoSnap, atinge_objeto, raio_ate};
    use modelo::{Id, ObjetoLivre, Projecao};
    use vista3d::{CenaVista, MalhaMundo, PlanoDeCorte, ReferenciaObjeto};

    /// Os acertos (ponto e alvo) como tupla, para comparar sem `PartialEq` no `Acerto`.
    fn chave(a: &Option<Acerto>) -> Option<(V3, AlvoDaCaptura)> {
        a.as_ref().map(|a| (a.ponto, a.alvo))
    }

    /// A varredura de referência do acerto mais perto: todos os triângulos do objeto em edição, na ordem, e os outros
    /// objetos (com a caixa, como sempre), e a mesma regra do avesso com o corte. Mesma conta de `primeiro_acerto`,
    /// sem a árvore.
    fn primeiro_acerto_varredura(ctx: &Contexto, raio: &Raio) -> Option<Acerto> {
        let mut melhor: Option<(f64, Acerto, bool)> = None;
        let mut i = 0;
        while let Some((alvo, tri)) = ctx.alvos.triangulo(i) {
            if let Some(s) = acerto_do_triangulo(ctx, raio, tri) {
                let p = somar(raio.origem, escalar(raio.direcao, s));
                if melhor.is_none_or(|(m, _, _)| s < m) {
                    let alvo = AlvoDaCaptura::DoObjeto(alvo);
                    let avesso = e_avesso(&tri_mundo(ctx, tri), raio);
                    melhor = Some((s, Acerto { ponto: p, alvo }, avesso));
                }
            }
            i += 1;
        }
        for o in &ctx.cena.objetos {
            if o.id == ctx.id_do_objeto || raio_caixa(raio, o.caixa.min, o.caixa.max).is_none() {
                continue;
            }
            for i in 0..o.malha.triangulos.len() {
                let v = o.malha.vertices_do_triangulo(i);
                if v.iter().all(|q| retirado(&ctx.corte, *q)) {
                    continue;
                }
                if let Some(s) = raio_triangulo(raio, &v) {
                    let p = somar(raio.origem, escalar(raio.direcao, s));
                    if !retirado(&ctx.corte, p) && melhor.is_none_or(|(m, _, _)| s < m) {
                        let alvo = AlvoDaCaptura::OutroObjeto(o.id);
                        melhor = Some((s, Acerto { ponto: p, alvo }, e_avesso(&v, raio)));
                    }
                }
            }
        }
        melhor
            .filter(|(_, _, avesso)| !(ctx.corte.is_some() && *avesso))
            .map(|(_, a, _)| a)
    }

    /// A varredura de referência da oclusão: o objeto em edição por todos os triângulos, os outros por caixa.
    fn escondido_varredura(ctx: &Contexto, snap: &ContextoSnap, p: V3) -> bool {
        let Some((raio, limite, folga)) = raio_ate(snap.camera, p) else {
            return false;
        };
        let mut i = 0;
        while let Some((_, tri)) = ctx.alvos.triangulo(i) {
            if acerto_do_triangulo(ctx, &raio, tri).is_some_and(|s| s < limite) {
                return true;
            }
            i += 1;
        }
        ctx.cena
            .objetos
            .iter()
            .filter(|o| o.id != ctx.id_do_objeto)
            .any(|o| atinge_objeto(snap, &raio, limite, folga, o, None))
    }

    /// Cena de prova: o objeto em edição (de `caixas` caixas de 600 mm) e três caixas de outros objetos, uma delas no
    /// meio do caminho até o objeto. Devolve a cena, o id do objeto e os alvos.
    fn cena_de_prova(caixas: usize) -> (CenaVista, u32, AlvosLivres, Transformacao) {
        let modelo = modelo_livre::casos::caixas_diretas(caixas);
        let alvos = AlvosLivres::de_modelo(&modelo);
        let t = Transformacao::translacao(1000.0, 500.0, 200.0);
        let mut c = CenaVista::vazia();
        let id = c.adicionar(
            ReferenciaObjeto::ModeloLivre {
                objeto: Id::<ObjetoLivre>::novo(),
            },
            "objeto".into(),
            MalhaMundo::caixa_orientada(&t, 600.0, 600.0, 600.0, [190, 192, 200, 255]),
        );
        for (x, y, z, lado) in [
            (-900.0, 2400.0, 0.0, 500.0),
            (3000.0, 800.0, 100.0, 300.0),
            (-200.0, -1400.0, -50.0, 700.0),
        ] {
            c.adicionar(
                ReferenciaObjeto::Decoracao { malha: Id::novo() },
                "outro".into(),
                MalhaMundo::caixa_orientada(
                    &Transformacao::translacao(x, y, z),
                    lado,
                    lado,
                    lado,
                    [230, 220, 200, 255],
                ),
            );
        }
        (c, id, alvos, t)
    }

    fn cursores(n: usize, w: f64, h: f64) -> Vec<(f64, f64)> {
        let mut semente: u64 = 0x9E37_79B9_7F4A_7C15;
        let mut proximo = move || {
            semente ^= semente << 13;
            semente ^= semente >> 7;
            semente ^= semente << 17;
            (semente >> 11) as f64 / (1u64 << 53) as f64
        };
        (0..n).map(|_| (proximo() * w, proximo() * h)).collect()
    }

    #[test]
    fn arvore_responde_como_a_varredura_em_milhares_de_cursores_com_e_sem_corte() {
        let (c, id, alvos, t) = cena_de_prova(120);
        let (w, h) = (1000.0, 700.0);
        let perspectiva = |olho: V3, alvo: V3| CameraVista {
            olho,
            alvo,
            cima: [0.0, 0.0, 1.0],
            projecao: Projecao::Perspectiva {
                campo_de_visao: 45.0,
            },
            perto: 10.0,
            longe: 100_000.0,
        };
        let paralela = |olho: V3, alvo: V3| CameraVista {
            olho,
            alvo,
            cima: [0.0, 0.0, 1.0],
            projecao: Projecao::Ortogonal { altura: 9000.0 },
            perto: 10.0,
            longe: 100_000.0,
        };
        let cameras = [
            perspectiva([1000.0, -6000.0, 3000.0], [1000.0, 500.0, 200.0]),
            perspectiva([-2500.0, 3000.0, 4000.0], [1000.0, 500.0, 200.0]),
            perspectiva([1500.0, 1000.0, 900.0], [1000.0, 500.0, 200.0]),
            paralela([1000.0, -6000.0, 3000.0], [1000.0, 500.0, 200.0]),
            paralela([-2500.0, 3000.0, 1200.0], [1000.0, 500.0, 200.0]),
        ];
        let mut comparados = 0usize;
        for cam in &cameras {
            for corte in [
                None,
                Some(PlanoDeCorte::horizontal(230.0)),
                Some(PlanoDeCorte::horizontal(-40.0)),
            ] {
                let ctx = Contexto {
                    cena: &c,
                    camera: cam,
                    largura: w,
                    altura: h,
                    corte,
                    id_do_objeto: id,
                    alvos: &alvos,
                    transformacao: t,
                    piso_mm: 0.0,
                    escala: 1.0,
                };
                let snap = ContextoSnap {
                    cena: &c,
                    camera: cam,
                    largura: w,
                    altura: h,
                    tolerancia_px: TOLERANCIA_CAPTURA_PX,
                    origem_eixos: None,
                    corte,
                };
                for (x, y) in cursores(1500, w, h) {
                    let raio = cam.raio_do_pixel(x, y, w, h).expect("raio");
                    let arvore = primeiro_acerto(&ctx, &raio);
                    let linear = primeiro_acerto_varredura(&ctx, &raio);
                    assert_eq!(
                        chave(&arvore),
                        chave(&linear),
                        "acerto em ({x}, {y}), corte {corte:?}"
                    );
                    // A oclusão de pontos ao longo do raio: antes, no meio e depois do acerto.
                    if let Some(a) = linear {
                        for k in [0.5, 0.9, 1.0, 1.1, 2.0] {
                            let p = somar(a.ponto, escalar(raio.direcao, 50.0 * k));
                            assert_eq!(
                                escondido_no_modo(&ctx, &snap, p),
                                escondido_varredura(&ctx, &snap, p),
                                "oclusão em {p:?}"
                            );
                        }
                    }
                    let p = somar(raio.origem, escalar(raio.direcao, 4000.0));
                    assert_eq!(
                        escondido_no_modo(&ctx, &snap, p),
                        escondido_varredura(&ctx, &snap, p)
                    );
                    comparados += 1;
                }
            }
        }
        assert!(comparados >= 20_000, "comparou {comparados}");
    }

    #[test]
    fn empate_de_distancia_responde_como_a_varredura() {
        // N10: duas caixas no mesmo lugar, então cada triângulo tem um gêmeo à mesma distância. O acerto é o do menor
        // índice, como na varredura em ordem; com o desempate trocado para o maior, a face escolhida muda.
        let modelo = modelo_livre::casos::caixas_coincidentes();
        let alvos = AlvosLivres::de_modelo(&modelo);
        let t = Transformacao::translacao(1000.0, 500.0, 200.0);
        let mut sopa = Vec::new();
        let mut i = 0;
        while let Some((_, tri)) = alvos.triangulo(i) {
            sopa.push((tri.map(|q| mundo_de_metros(&t, q)), [190u8, 192, 200, 255]));
            i += 1;
        }
        let mut c = CenaVista::vazia();
        let id = c.adicionar(
            ReferenciaObjeto::ModeloLivre {
                objeto: Id::<ObjetoLivre>::novo(),
            },
            "objeto".into(),
            MalhaMundo::de_sopa(sopa),
        );
        let (w, h) = (1000.0, 700.0);
        let cam = CameraVista {
            olho: [1000.0, -6000.0, 3000.0],
            alvo: [1000.0, 500.0, 200.0],
            cima: [0.0, 0.0, 1.0],
            projecao: Projecao::Perspectiva {
                campo_de_visao: 45.0,
            },
            perto: 10.0,
            longe: 100_000.0,
        };
        let ctx = Contexto {
            cena: &c,
            camera: &cam,
            largura: w,
            altura: h,
            corte: None,
            id_do_objeto: id,
            alvos: &alvos,
            transformacao: t,
            piso_mm: 0.0,
            escala: 1.0,
        };
        // Grade de cursores em volta do centro da caixa (onde ela aparece na tela).
        let (cx, cy, _) = cam
            .projetar(somar(t.translacao, [300.0, 300.0, 300.0]), w, h)
            .expect("o centro da caixa é visível");
        let mut acertos = 0usize;
        for i in -150..=150 {
            for j in -150..=150 {
                let (x, y) = (cx + i as f64 * 2.0, cy + j as f64 * 2.0);
                let raio = cam.raio_do_pixel(x, y, w, h).expect("raio");
                let arvore = primeiro_acerto(&ctx, &raio);
                let linear = primeiro_acerto_varredura(&ctx, &raio);
                assert_eq!(
                    chave(&arvore),
                    chave(&linear),
                    "empate em ({x}, {y}): a árvore e a varredura acham triângulos diferentes"
                );
                acertos += arvore.is_some() as usize;
            }
        }
        assert!(acertos >= 1000, "acertos com empate: {acertos}");
    }
}

#[cfg(test)]
mod testes_da_tampa {
    //! M1: com o corte ligado, a tampa (o avesso que o corte deixa ver) não é alvo, e o que ela cobre não é escolhido
    //! nem atraído. A conta de referência é por força bruta: o acerto mais perto de todos os triângulos que o corte
    //! deixa, e se ele é avesso (a normal aponta para longe do olho, como no sombreador).
    use super::*;
    use crate::escolha::{Escolha, escolher_com_captura};
    use crate::fita::{ContextoSnap, TipoSnap, achar_snap, raio_triangulo};
    use modelo::{Id, ObjetoLivre, Projecao};
    use vista3d::{CenaVista, MalhaMundo, PlanoDeCorte, ReferenciaObjeto};

    /// O acerto mais perto (qualquer lado, de qualquer objeto, sem o que o corte retira) e se é avesso.
    fn mais_perto_mundo(
        c: &CenaVista,
        corte: Option<PlanoDeCorte>,
        eye: V3,
        dir: V3,
    ) -> Option<(f64, bool)> {
        let mut melhor: Option<(f64, bool)> = None;
        let r = Raio {
            origem: eye,
            direcao: dir,
        };
        for o in &c.objetos {
            for i in 0..o.malha.triangulos.len() {
                let v = o.malha.vertices_do_triangulo(i);
                let Some(t) = raio_triangulo(&r, &v) else {
                    continue;
                };
                let h = somar(eye, escalar(dir, t));
                let fica = corte.as_ref().is_none_or(|k| k.fica(h));
                if t > 1e-7 && fica && melhor.is_none_or(|(m, _)| t < m) {
                    let (a, b) = (subtrair(v[1], v[0]), subtrair(v[2], v[0]));
                    let n = [
                        a[1] * b[2] - a[2] * b[1],
                        a[2] * b[0] - a[0] * b[2],
                        a[0] * b[1] - a[1] * b[0],
                    ];
                    melhor = Some((t, dot(n, subtrair(eye, h)) < 0.0));
                }
            }
        }
        melhor
    }

    /// Cena de prova: o objeto em edição (uma caixa de 600 mm, com a malha dos alvos, para que a ordem dos
    /// triângulos e o sentido de cada um sejam os do modelo) e uma caixa de outro objeto.
    fn cena_da_tampa() -> (CenaVista, u32, AlvosLivres, Transformacao) {
        let modelo = modelo_livre::casos::caixas_diretas(1);
        let alvos = AlvosLivres::de_modelo(&modelo);
        let t = Transformacao::translacao(1000.0, 500.0, 200.0);
        let mut sopa = Vec::new();
        let mut i = 0;
        while let Some((_, tri)) = alvos.triangulo(i) {
            sopa.push((tri.map(|q| mundo_de_metros(&t, q)), [190u8, 192, 200, 255]));
            i += 1;
        }
        let mut c = CenaVista::vazia();
        let id = c.adicionar(
            ReferenciaObjeto::ModeloLivre {
                objeto: Id::<ObjetoLivre>::novo(),
            },
            "objeto".into(),
            MalhaMundo::de_sopa(sopa),
        );
        c.adicionar(
            ReferenciaObjeto::Decoracao { malha: Id::novo() },
            "outro".into(),
            MalhaMundo::caixa_orientada(
                &Transformacao::translacao(3000.0, 800.0, 100.0),
                300.0,
                300.0,
                300.0,
                [230, 220, 200, 255],
            ),
        );
        (c, id, alvos, t)
    }

    /// Câmeras e cortes em que a tampa aparece: de cima, de lado e de frente, e uma com o outro objeto atrás da tampa.
    fn casos() -> Vec<(CameraVista, Option<PlanoDeCorte>)> {
        let cam = |olho: V3, alvo: V3| CameraVista {
            olho,
            alvo,
            cima: [0.0, 0.0, 1.0],
            projecao: Projecao::Perspectiva {
                campo_de_visao: 45.0,
            },
            perto: 10.0,
            longe: 100_000.0,
        };
        vec![
            (
                cam([1300.0, -1500.0, 900.0], [1300.0, 800.0, 500.0]),
                Some(PlanoDeCorte::horizontal(500.0)),
            ),
            (
                cam([1300.0, -400.0, 2000.0], [1300.0, 800.0, 300.0]),
                Some(PlanoDeCorte::horizontal(300.0)),
            ),
            (
                cam([-300.0, 1300.0, 1400.0], [1300.0, 800.0, 500.0]),
                Some(PlanoDeCorte::horizontal(300.0)),
            ),
        ]
    }

    #[test]
    fn cursor_sobre_a_tampa_nao_escolhe_nem_atrai_o_avesso() {
        let (c, id, alvos, t) = cena_da_tampa();
        let (w, h) = (1000.0, 700.0);
        let mut tampas = 0usize;
        for (cam, corte) in casos() {
            let ctx = Contexto {
                cena: &c,
                camera: &cam,
                largura: w,
                altura: h,
                corte,
                id_do_objeto: id,
                alvos: &alvos,
                transformacao: t,
                piso_mm: 0.0,
                escala: 1.0,
            };
            let snap = ContextoSnap {
                cena: &c,
                camera: &cam,
                largura: w,
                altura: h,
                tolerancia_px: TOLERANCIA_CAPTURA_PX,
                origem_eixos: None,
                corte,
            };
            for y in (4..h as usize).step_by(8) {
                for x in (4..w as usize).step_by(8) {
                    let (x, y) = (x as f64, y as f64);
                    let raio = cam.raio_do_pixel(x, y, w, h).expect("raio");
                    let Some((_, true)) = mais_perto_mundo(&c, corte, cam.olho, raio.direcao)
                    else {
                        continue;
                    };
                    tampas += 1;
                    let (esc, _) = escolher_com_captura(&ctx, (x, y));
                    assert!(
                        !matches!(esc, Escolha::Outro(_) | Escolha::Alvo(AlvoRef::Face(_))),
                        "a tampa não é alvo: em ({x}, {y}) a escolha foi {esc:?}"
                    );
                    if let Some(sn) = achar_snap(&snap, (x, y)) {
                        assert!(
                            sn.tipo != TipoSnap::Face,
                            "a fita não atrai à tampa: em ({x}, {y}) o snap foi {sn:?}"
                        );
                    }
                }
            }
        }
        assert!(tampas >= 500, "o teste pegou a tampa em {tampas} cursores");
    }

    #[test]
    fn aresta_que_a_tampa_cobre_nao_e_escolhida() {
        let (c, id, alvos, t) = cena_da_tampa();
        let (w, h) = (1000.0, 700.0);
        let mut cobertas = 0usize;
        for (cam, corte) in casos() {
            let ctx = Contexto {
                cena: &c,
                camera: &cam,
                largura: w,
                altura: h,
                corte,
                id_do_objeto: id,
                alvos: &alvos,
                transformacao: t,
                piso_mm: 0.0,
                escala: 1.0,
            };
            let m = cam.matriz_visao_projecao(w / h);
            for a in alvos.arestas_escolheveis() {
                let (pa, pb) = (mundo_de_metros(&t, a.a), mundo_de_metros(&t, a.b));
                for k in (1..10).map(|i| i as f64 / 10.0) {
                    let p = lerp(pa, pb, k);
                    if corte.as_ref().is_some_and(|cc| !cc.fica(p)) {
                        continue;
                    }
                    let Some((px, py, _)) = vista3d::projetar_com(&m, p, w, h) else {
                        continue;
                    };
                    // Só o que a tampa cobre: o raio do olho até o ponto tem um avesso antes dele. Um raio que passa
                    // rente ao plano do corte (a menos de 0,5 mm) é decisão de borda, e o teste não a conta.
                    let dp = distancia(cam.olho, p);
                    let dir = normalizar(subtrair(p, cam.olho));
                    let Some((tn, avesso)) = mais_perto_mundo(&c, corte, cam.olho, dir) else {
                        continue;
                    };
                    let na_borda = corte.as_ref().is_some_and(|k| {
                        k.distancia(somar(cam.olho, escalar(dir, tn))).abs() < 0.5
                    });
                    if !(avesso && tn < dp - 0.02) || na_borda {
                        continue;
                    }
                    cobertas += 1;
                    let (esc, _) = escolher_com_captura(&ctx, (px, py));
                    assert!(
                        !matches!(esc, Escolha::Alvo(AlvoRef::Aresta(e)) if e == a.id),
                        "a aresta {} coberta pela tampa foi escolhida em ({px}, {py}): {esc:?}",
                        a.id
                    );
                }
            }
        }
        assert!(
            cobertas >= 10,
            "pontos de aresta cobertos pela tampa: {cobertas}"
        );
    }

    #[test]
    fn cursor_sobre_a_tampa_nao_cai_no_piso() {
        // N4: a tampa tapa o que está atrás dela, o piso também. Nem a fita (fora do modo) nem a inferência (no modo)
        // oferecem o piso sob a tampa.
        let (c, id, alvos, t) = cena_da_tampa();
        let (w, h) = (1000.0, 700.0);
        let mut tampas = 0usize;
        for (cam, corte) in casos() {
            let ctx = Contexto {
                cena: &c,
                camera: &cam,
                largura: w,
                altura: h,
                corte,
                id_do_objeto: id,
                alvos: &alvos,
                transformacao: t,
                piso_mm: 0.0,
                escala: 1.0,
            };
            let snap = ContextoSnap {
                cena: &c,
                camera: &cam,
                largura: w,
                altura: h,
                tolerancia_px: TOLERANCIA_CAPTURA_PX,
                origem_eixos: None,
                corte,
            };
            for y in (4..h as usize).step_by(8) {
                for x in (4..w as usize).step_by(8) {
                    let (x, y) = (x as f64, y as f64);
                    let raio = cam.raio_do_pixel(x, y, w, h).expect("raio");
                    let Some((_, true)) = mais_perto_mundo(&c, corte, cam.olho, raio.direcao)
                    else {
                        continue;
                    };
                    tampas += 1;
                    let fita = achar_snap(&snap, (x, y));
                    assert!(
                        fita.is_none_or(|s| s.tipo != TipoSnap::Piso),
                        "a fita põe o piso sob a tampa em ({x}, {y}): {:?}",
                        fita.map(|s| (s.tipo, s.ponto))
                    );
                    let modo = capturar(&ctx, &EstadoDaInferencia::default(), (x, y));
                    assert!(
                        modo.is_none_or(|cap| cap.tipo != TipoCaptura::Piso),
                        "a inferência põe o piso sob a tampa em ({x}, {y}): {:?}",
                        modo.map(|cap| (cap.tipo, cap.ponto))
                    );
                }
            }
        }
        assert!(tampas >= 500, "o teste pegou a tampa em {tampas} cursores");
    }

    #[test]
    fn sem_corte_o_acerto_continua_acerto_e_nao_vira_piso() {
        // N4, controle: sem corte não há tampa. Onde a conta acha uma face da frente, a fita segue dando um ponto, e não
        // o piso.
        let (c, _, _, _) = cena_da_tampa();
        let (w, h) = (1000.0, 700.0);
        let mut acertos = 0usize;
        for (cam, _) in casos() {
            let snap = ContextoSnap {
                cena: &c,
                camera: &cam,
                largura: w,
                altura: h,
                tolerancia_px: TOLERANCIA_CAPTURA_PX,
                origem_eixos: None,
                corte: None,
            };
            for y in (4..h as usize).step_by(4) {
                for x in (4..w as usize).step_by(4) {
                    let (x, y) = (x as f64, y as f64);
                    let raio = cam.raio_do_pixel(x, y, w, h).expect("raio");
                    let Some((_, false)) = mais_perto_mundo(&c, None, cam.olho, raio.direcao)
                    else {
                        continue;
                    };
                    acertos += 1;
                    let fita = achar_snap(&snap, (x, y));
                    assert!(
                        fita.is_some_and(|s| s.tipo != TipoSnap::Piso),
                        "sem corte, o acerto em ({x}, {y}) virou {:?}",
                        fita.map(|s| (s.tipo, s.ponto))
                    );
                }
            }
        }
        assert!(acertos >= 200, "acertos sem corte: {acertos}");
    }
}
