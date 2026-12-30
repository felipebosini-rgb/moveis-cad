//! Adaptador para o `hidden` do SketchCraft (cópia podada em third_party). A cena entra em milímetros, como o
//! upstream pede em metros: aqui se converte (÷ 1000) e o desenho volta em mm do projeto. Quem enxerga o quê é o
//! `hidden`, sem mudança de algoritmo.
//!
//! Escala: `k = 1000 / E` mm de papel por metro (1:E). A amostra (0,5 mm) e a resolução (0,05 mm) são do papel.
//!
//! Âncora: o `hidden` guarda os triângulos em f32 relativos à âncora, então a âncora tem de ficar perto da cena.
//! Ela é o centro da caixa dos pontos do lado que fica. Se fosse a origem do modelo, um projeto a 5 km (ou em UTM,
//! ~7,4e9 mm) perderia a precisão e as linhas ocultas sairiam visíveis. O papel não muda: com
//! `c = [âncora·direita·k, −âncora·cima·k]`, a coordenada do papel é a mesma de sempre, e na volta
//! `x_mm = x_papel·E` e `y_mm = −y_papel·E`.

use std::panic::AssertUnwindSafe;
use std::sync::Arc;

use glam::DVec3;
use sketchcraft::components::WEdge;
use sketchcraft::deadline;
use sketchcraft::draft::cache::World;
use sketchcraft::draft::hidden::{Proj, View};
use sketchcraft::draft::ir::{Pens, Prim, Seg};
use sketchcraft::model::Model;

use crate::plano::{Plano, V3};
use crate::{ErroCorte, Malha};

/// Folga (mm de papel) em volta do desenho dentro do retângulo de visão.
const MARGEM_PAPEL: f64 = 1.0;

/// Normal horizontal abaixo disto (`√(n_x² + n_y²)`) é um plano deitado. É o mesmo limite do `Proj::new` do `hidden`
/// do SketchCraft (`third_party/sketchcraft-core/src/draft/hidden.rs`, `f.cross(Z).length() < 1e-3`), que troca a
/// referência do `right` nesse caso. Com normal unitária, o comprimento de `f × Z` é esse `√(n_x² + n_y²)`.
const LIMITE_DEITADO: f64 = 1e-3;

/// Mensagem (em português) para quando um operário do `hidden` para sem o prazo ter passado.
const MSG_OPERARIO: &str =
    "o cálculo das linhas ocultas parou antes de terminar, então o desenho ficaria incompleto";
/// Mensagem (em português) para um erro interno do `hidden`.
const MSG_INTERNO: &str = "erro interno no cálculo das linhas ocultas; o desenho não foi gerado";

/// Um trecho de linha da vista, em mm do projeto. `oculta` é `true` para o trecho tapado (tracejado).
pub(crate) struct Trecho {
    pub a: [f64; 2],
    pub b: [f64; 2],
    pub oculta: bool,
}

/// O quadro da saída: a base da vista (eixos unitários, no sistema do modelo), o deslocamento, em mm, que se
/// subtrai das coordenadas absolutas, e o sinal do x. A vista olha na direção da normal do plano (do lado que
/// fica): corte horizontal = planta cortada, em coordenadas do projeto (sem deslocamento); corte vertical = a
/// horizontal conta da origem do plano e a vertical do piso, como `cad2d::vistas::gerar_corte` (R6).
///
/// No deitado olhando para cima (corte invertido, normal +Z), o `Proj` do upstream tem `right = −X`: sem
/// correção a planta sairia espelhada, com x negativo. Por isso o x sai com o sinal do projeto (x = X e y = Y,
/// a planta de forro refletida, igual à planta). No vertical o sinal é sempre `+1`: o lado direito sai com x de
/// 0 para a frente, nunca negativo (R6).
///
/// Em pé ou inclinado, sem `origem_h` (caso do `Plano::novo`), o sinal é sempre `+1`: o `right` é `normal × Z`, a
/// direita de quem está do lado retirado. Ali o x pode sair negativo (o desenho fica do lado que a direita
/// aponta), e isso não é espelho.
pub(crate) struct Quadro {
    right: DVec3,
    up: DVec3,
    desloc: [f64; 2],
    sinal_x: f64,
}

impl Quadro {
    pub(crate) fn novo(plano: &Plano, piso_mm: f64) -> Quadro {
        let n = plano.normal();
        let proj = Proj::new(DVec3::ZERO, DVec3::from_array(n), 1.0, [0.0, 0.0]);
        // No vertical o `up` é o Z (ver `Plano::vertical_por_dois_pontos`): a cota do piso desce a vista.
        let (desloc, sinal_x) = match plano.origem_h() {
            Some(origem) => ([DVec3::from_array(origem).dot(proj.right), piso_mm], 1.0),
            // Deitado: o `right` é ±X. Olhando para cima ele sai −X, e o sinal o devolve para +X. Em pé ou
            // inclinado o `right` é `normal × Z` e o sinal fica +1, senão a vista sairia espelhada.
            None => {
                let deitado = (n[0] * n[0] + n[1] * n[1]).sqrt() < LIMITE_DEITADO;
                let sinal = if deitado && proj.right.x < 0.0 {
                    -1.0
                } else {
                    1.0
                };
                ([0.0, 0.0], sinal)
            }
        };
        Quadro {
            right: proj.right,
            up: proj.up,
            desloc,
            sinal_x,
        }
    }

    /// A coordenada de saída (mm) de um ponto do modelo (mm).
    pub(crate) fn saida(&self, p: V3) -> [f64; 2] {
        let p = DVec3::from_array(p);
        self.ajustar([p.dot(self.right), p.dot(self.up)])
    }

    /// A coordenada de saída (mm) a partir de uma coordenada absoluta (mm, no `right`/`up` do upstream): aplica o
    /// sinal do x e tira o deslocamento. É o caminho de `saida` e o das linhas do `hidden`.
    pub(crate) fn ajustar(&self, absoluta: [f64; 2]) -> [f64; 2] {
        [
            self.sinal_x * absoluta[0] - self.desloc[0],
            absoluta[1] - self.desloc[1],
        ]
    }
}

/// Os trechos visíveis (e, com `beyond`, os tapados) da malha vista pelo plano. Nada do lado que fica: nenhum
/// trecho. Prazo estourado (`sketchcraft::deadline`): `Cancelado`. Outra falha: `Falha`, sem pânico.
pub(crate) fn desenhar(
    malha: &Malha,
    plano: &Plano,
    quadro: &Quadro,
    escala: u32,
    beyond: bool,
    cover: bool,
) -> Result<Vec<Trecho>, ErroCorte> {
    let escala = f64::from(escala);
    let fica: Vec<bool> = malha.posicoes.iter().map(|p| plano.fica(*p)).collect();
    if !fica.iter().any(|f| *f) {
        return Ok(Vec::new());
    }
    let look = DVec3::from_array(plano.normal());
    // Metros, como o upstream trabalha.
    let pontos: Vec<DVec3> = malha
        .posicoes
        .iter()
        .map(|p| DVec3::from_array(*p) / 1000.0)
        .collect();

    // Âncora: centro da caixa dos pontos do lado que fica (metros).
    let (lo, hi) = pontos.iter().zip(&fica).filter(|(_, f)| **f).fold(
        (DVec3::splat(f64::MAX), DVec3::splat(f64::MIN)),
        |(lo, hi), (p, _)| (lo.min(*p), hi.max(*p)),
    );
    let ancora = (lo + hi) * 0.5;
    let k = 1000.0 / escala;
    let mut proj = Proj::new(ancora, look, k, [0.0, 0.0]);
    proj.c = [ancora.dot(proj.right) * k, -ancora.dot(proj.up) * k];

    // Retângulo de visão: só o que fica do plano. Os pontos são os vértices do lado que fica e os pontos onde
    // as arestas (dos triângulos e as de contorno) cruzam o plano, que são o que sobra do lado que fica.
    let mut no_quadro: Vec<[f64; 2]> = pontos
        .iter()
        .zip(&fica)
        .filter(|(_, f)| **f)
        .map(|(p, _)| proj.xy(*p))
        .collect();
    let distancias: Vec<f64> = malha.posicoes.iter().map(|p| plano.distancia(*p)).collect();
    let mut arestas_da_malha: Vec<(usize, usize)> = Vec::new();
    for t in &malha.triangulos {
        let t = t.map(|k| k as usize);
        arestas_da_malha.extend([(t[0], t[1]), (t[1], t[2]), (t[2], t[0])]);
    }
    arestas_da_malha.extend(malha.arestas.iter().map(|e| (e[0] as usize, e[1] as usize)));
    for (a, b) in arestas_da_malha {
        if (distancias[a] >= 0.0) != (distancias[b] >= 0.0) {
            let f = distancias[a] / (distancias[a] - distancias[b]);
            let c = pontos[a] + (pontos[b] - pontos[a]) * f;
            no_quadro.push(proj.xy(c));
        }
    }
    let mut lo2 = [f64::MAX; 2];
    let mut hi2 = [f64::MIN; 2];
    for q in &no_quadro {
        for i in 0..2 {
            lo2[i] = lo2[i].min(q[i]);
            hi2[i] = hi2[i].max(q[i]);
        }
    }
    let rect = [
        lo2[0] - MARGEM_PAPEL,
        lo2[1] - MARGEM_PAPEL,
        hi2[0] - lo2[0] + 2.0 * MARGEM_PAPEL,
        hi2[1] - lo2[1] + 2.0 * MARGEM_PAPEL,
    ];

    // O mundo entra pronto (`Pens.world`): o upstream não precisa de um `Model` com essa geometria.
    let tris: Vec<[DVec3; 3]> = malha
        .triangulos
        .iter()
        .map(|t| t.map(|k| pontos[k as usize]))
        .collect();
    let arestas: Vec<WEdge> = malha
        .arestas
        .iter()
        .map(|e| WEdge {
            owner: 0,
            a: pontos[e[0] as usize],
            b: pontos[e[1] as usize],
            soft: false,
            path: Arc::from(Vec::new()),
            v: *e,
            tag: None,
        })
        .collect();
    let pens = Pens {
        world: Some(Arc::new(World::pronto(tris, arestas))),
        ..Pens::new(false)
    };
    let modelo = Model::default();
    let vista = View {
        m: &modelo,
        proj: proj.clone(),
        rect,
        clip: Some((DVec3::from_array(plano.ponto()) / 1000.0, look)),
        beyond,
        pens: &pens,
        inject_panic: false,
        cover,
    };
    // O `hidden` sai por unwind quando o prazo estoura (`deadline::poll`) e pode falhar num operário. Nada disso
    // pode escapar pela API.
    let prims = match std::panic::catch_unwind(AssertUnwindSafe(|| vista.lines())) {
        Ok(Ok(prims)) => prims,
        Ok(Err(_)) if deadline::over() => return Err(ErroCorte::Cancelado),
        Ok(Err(_)) => return Err(ErroCorte::Falha(MSG_OPERARIO.to_owned())),
        Err(payload) if deadline::is_exceeded(&*payload) => return Err(ErroCorte::Cancelado),
        Err(_) => return Err(ErroCorte::Falha(MSG_INTERNO.to_owned())),
    };

    let mut saida = Vec::with_capacity(prims.len());
    for prim in &prims {
        let Prim::Path(pp) = prim else { continue };
        let [Seg::M(a), Seg::L(b)] = pp.segs.as_slice() else {
            continue;
        };
        // O estilo tracejado é o da caneta com padrão de traço (o trecho tapado).
        let oculta = pp.pen.as_ref().is_some_and(|pen| !pen.dash.is_empty());
        saida.push(Trecho {
            a: quadro.ajustar(papel_para_mm(*a, escala)),
            b: quadro.ajustar(papel_para_mm(*b, escala)),
            oculta,
        });
    }
    Ok(saida)
}

/// Ponto do papel (mm, y para baixo) para mm do projeto (y para cima).
fn papel_para_mm(p: [f64; 2], escala: f64) -> [f64; 2] {
    [p[0] * escala, -p[1] * escala]
}
