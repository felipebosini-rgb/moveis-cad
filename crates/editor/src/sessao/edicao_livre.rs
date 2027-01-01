//! Modo de edição do modelo livre (PR 2A): entrar por dentro de um modelo livre, escolher faces, arestas e
//! pontas, marcar medidas e sair. **A geometria não muda nesta etapa**: o desenho é da 2B e o puxar, da 2C. A Trena,
//! dentro do modo, cria linhas-guia e pontos-guia: ficam gravados no modelo, mas não são geometria.
//!
//! **Entrada.** Duplo clique num modelo livre com a ferramenta Selecionar (`duplo_clique`). Entrar, escolher e
//! sair não passam pelo histórico e não mudam a versão do projeto.
//!
//! **Escolha.** Um clique escolhe o alvo sob o cursor (ponta, aresta ou face; ver `escolha.rs`). Uma face escolhe a
//! superfície inteira (`AlvosLivres::superficie`: as faces ligadas por aresta macia do mesmo grupo, como a lateral de
//! um cilindro). Dois cliques seguidos numa face levam também as arestas de toda a superfície; três, o que o núcleo
//! liga à face clicada. Ctrl soma, Shift alterna, Ctrl+Shift tira. Uma caixa de seleção (`selecionar_caixa_na_edicao`)
//! escolhe pela regra de `selecao.rs`: da esquerda para a direita, o que está inteiro dentro; da direita para a
//! esquerda, o que toca. Uma superfície entra inteira: da esquerda para a direita, só se toda ela está dentro (o que o
//! corte retira não conta); da direita para a esquerda, basta uma face tocar.
//!
//! **Medidas.** A fita dentro do modo usa a inferência (`inferencia.rs`): o primeiro clique marca o ponto inicial,
//! o segundo fecha a medida. A caixa de medidas do rodapé aceita um valor digitado, aplicado na direção travada
//! (setas) ou na direção do cursor. O Mover (`transformar_livre.rs`) usa a mesma inferência: o primeiro clique marca a
//! partida, e o segundo, ou a distância digitada, a chegada; a pegada fica até gravar ou Esc.
//!
//! **Esc em camadas.** Trava de eixo; caixa com texto; pegada (da face ou do Mover); medida em andamento; a fita; a
//! escolha; e por fim sai do modo.

use std::cell::RefCell;
use std::collections::BTreeSet;
use std::sync::Arc;

use modelo::{Id, ObjetoLivre, Transformacao};
use modelo_livre::grupos::normalizar_escolha;
use modelo_livre::guias::{ErroGuia, MAXIMO_DE_GUIAS, criar_linha_guia, criar_ponto_guia};
use modelo_livre::{AlvoRef, AlvosLivres, DVec3, de_geometria};
use vista3d::matematica::{V3, cruz, distancia, dot, escalar, normalizar, somar, subtrair};
use vista3d::{CameraVista, CenaVista, PlanoDeCorte, ReferenciaObjeto};

use super::{Ferramenta, Sessao};
use crate::caixa_de_medidas::{CaixaDeMedidas, ErroCaixa};
use crate::escolha::{self, Escolha};
use crate::fita::{EixoMundo, ErroFita, Medicao};
use crate::inferencia::{self, AlvoDaCaptura, Captura, Contexto, EstadoDaInferencia, TipoCaptura};
use crate::mouse::Modificadores;
use crate::painel_da_escolha::resumo_da_escolha;
use crate::selecao::{Item, ModoSelecao, Retangulo};

/// Cor da caixa tracejada do objeto em edição (cinza-azulado escuro: não briga com o azul da escolha nem com o
/// laranja do contorno de "selecionado").
const COR_CAIXA_DA_EDICAO: [u8; 4] = [40, 60, 80, 255];
/// A caixa de P com o grupo aberto (G4b): laranja, para não confundir com a caixa do objeto.
const COR_DO_GRUPO_ABERTO: [u8; 4] = [214, 120, 20, 255];

/// Cor das linhas-guia e dos pontos-guia na vista (PR 1 do 2D, A5).
const COR_DA_GUIA: [u8; 4] = [230, 120, 0, 255];

/// Metade do comprimento de uma linha-guia desenhada, em metros: a reta vai de 20 m para cada lado do ponto dela.
const METADE_DA_LINHA_GUIA_M: f64 = 20.0;

/// Metade do comprimento de cada uma das três marcas de um ponto-guia, em milímetros (30 mm no total).
const METADE_DA_MARCA_DO_PONTO_GUIA_MM: f64 = 15.0;

/// Abaixo deste desvio (mm, no mundo), o ponto do segundo clique de uma medida da reta está sobre a própria reta: a
/// guia sai sobre a aresta, e não há medida. É a mesma folga da medida digitada.
const LIMITE_DA_RETA_SOBRE_A_ARESTA_MM: f64 = 1e-3;

/// Com a trava de um eixo, a medida da reta só tem lado se o eixo faz pelo menos este ângulo (graus) com a reta.
const ANGULO_MINIMO_DA_TRAVA_GRAUS: f64 = 15.0;

/// Cor da aresta que a borracha marca enquanto o botão está apertado (vermelho: é a que vai sair no soltar). Mesma
/// faixa de 3 px das arestas escolhidas, só a cor muda.
const COR_DA_BORRACHA: [u8; 4] = [200, 40, 40, 255];

/// Por que o modo de edição não abriu.
#[derive(Debug, Clone, PartialEq)]
pub enum ErroEdicaoLivre {
    /// O modelo livre não está no projeto.
    Inexistente,
    /// A geometria não abre: não há o que editar. O motivo vai junto.
    NaoAbre(String),
}

impl std::fmt::Display for ErroEdicaoLivre {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            ErroEdicaoLivre::Inexistente => write!(f, "o modelo livre não está no projeto"),
            ErroEdicaoLivre::NaoAbre(motivo) => {
                write!(f, "o modelo livre não abre para editar: {motivo}")
            }
        }
    }
}

/// O estado do modo de edição, guardado pela sessão enquanto o modo está aberto.
#[derive(Debug)]
pub(crate) struct EdicaoLivre {
    pub(crate) objeto: Id<ObjetoLivre>,
    /// O que está escolhido (faces, arestas, pontas, peças).
    pub(crate) escolhidos: BTreeSet<AlvoRef>,
    /// Trava de eixo, ponto inicial da medida e ponto de referência.
    pub(crate) inferencia: EstadoDaInferencia,
    /// O valor digitado no rodapé, à espera do Enter.
    pub(crate) caixa: CaixaDeMedidas,
    /// A captura sob o cursor no último movimento (as marcas desenhadas no cursor).
    pub(crate) captura: Option<Captura>,
    /// Onde o cursor está (pixels), no último movimento. A captura se refaz a partir dele quando a vista ou a medida
    /// muda (ver `garantir_captura`).
    pub(crate) cursor: Option<(f64, f64)>,
    /// Com que vista, posição e medida a captura foi feita.
    chave_da_captura: Option<ChaveDaCaptura>,
    /// A escolha quando começou a sequência de cliques (o simples que abre uma). Duplo e triplo com Shift ou Ctrl
    /// aplicam o grupo sobre ela, não sobre o que o primeiro clique deixou (I9).
    pub(crate) base_da_sequencia: BTreeSet<AlvoRef>,
    /// O grupo do usuário aberto (G4a), se há. Morre com o modo.
    pub(crate) grupo_em_edicao: Option<u32>,
    /// Os destaques da escolha, guardados entre quadros (ver `destaques_livres`).
    destaques: Option<CacheDosDestaques>,
    /// O véu do grupo aberto, guardado entre quadros (ver `veu_livre`).
    veu: Option<CacheDoVeu>,
    /// O painel da escolha, guardado entre chamadas (ver `painel_da_escolha`). Fica num `RefCell` porque o painel se lê com `&self`.
    painel: RefCell<Option<CacheDoPainel>>,
    /// O trecho em andamento da ferramenta de desenho (o início e o grupo da sequência).
    pub(crate) desenho: super::desenho_livre::EstadoDoDesenho,
    /// O que a borracha marcou no arrasto em curso.
    pub(crate) borracha: super::desenho_livre::EstadoDaBorracha,
    /// O que o puxar tem: a face pega (depois do primeiro clique) e a face sob o cursor (antes dele).
    pub(crate) puxar: super::puxar_livre::EstadoDoPuxar,
    pub(crate) offset: super::offset_livre::EstadoDoOffset,
    /// O que o Mover tem: a pegada (partida e prévia), a escolha temporária e a geometria em que vale.
    pub(crate) transformar: super::transformar_livre::EstadoDeTransformar,
    /// O arrasto em curso já marcou a partida do Mover. Se ela sair antes do soltar (Esc, Ctrl+Z), o soltar não marca
    /// outra. Fica fora de `transformar`, que se zera justamente nesses casos.
    pub(crate) arrasto_do_mover: bool,
    /// A direção (unitária, no mundo) da reta que a Trena mede: a da aresta ou da linha-guia do primeiro clique. `None`
    /// quando a medida é de ponto. Só se lê por `Sessao::direcao_da_medida`, que confere a ferramenta e o ponto inicial.
    pub(crate) direcao_da_trena: Option<V3>,
    /// A geometria (os alvos) em que a escolha foi completada pela superfície inteira por último. A sincronização roda a
    /// cada movimento do mouse: só refaz essa conta quando a geometria mudou desde então.
    superficies_completas_de: Option<Arc<AlvosLivres>>,
}

/// O que a captura depende, fora o cursor: a câmera, o corte, a posição do objeto, a vista, a geometria (os alvos) e
/// a medida em andamento (trava e ponto inicial). Se algo disso muda, a captura guardada não vale mais.
#[derive(Debug)]
struct ChaveDaCaptura {
    ferramenta: Ferramenta,
    camera: CameraVista,
    corte: Option<PlanoDeCorte>,
    transformacao: Transformacao,
    viewport: (f64, f64),
    alvos: Arc<AlvosLivres>,
    trava: Option<EixoMundo>,
    ponto_inicial: Option<V3>,
}

impl ChaveDaCaptura {
    fn de(ferramenta: Ferramenta, pecas: &Pecas, estado: &EstadoDaInferencia) -> Self {
        ChaveDaCaptura {
            ferramenta,
            camera: pecas.camera,
            corte: pecas.corte,
            transformacao: pecas.transformacao,
            viewport: pecas.viewport,
            alvos: Arc::clone(&pecas.alvos),
            trava: estado.trava,
            ponto_inicial: estado.ponto_inicial,
        }
    }
}

impl PartialEq for ChaveDaCaptura {
    fn eq(&self, outra: &Self) -> bool {
        self.ferramenta == outra.ferramenta
            && self.camera == outra.camera
            && self.corte == outra.corte
            && self.transformacao == outra.transformacao
            && self.viewport == outra.viewport
            && Arc::ptr_eq(&self.alvos, &outra.alvos)
            && self.trava == outra.trava
            && self.ponto_inicial == outra.ponto_inicial
    }
}

/// Os destaques do modo, com a chave que diz quando eles valem: a escolha, a câmera, o corte, a posição do objeto,
/// a vista e a geometria (os alvos). Qualquer uma dessas mudanças refaz a lista; o resto do tempo ela é reusada.
#[derive(Debug)]
struct CacheDosDestaques {
    camera: CameraVista,
    corte: Option<PlanoDeCorte>,
    transformacao: Transformacao,
    viewport: (f64, f64),
    escala: f64,
    escolhidos: BTreeSet<AlvoRef>,
    /// As arestas que a borracha marca no arrasto (ver `EstadoDaBorracha`): mudam a lista como a escolha muda.
    marcadas: BTreeSet<AlvoRef>,
    /// A face que o puxar destaca (pega, ou sob o cursor antes do clique).
    puxar: Option<u32>,
    alvos: Arc<AlvosLivres>,
    lista: Arc<Vec<vista3d::Destaque3d>>,
}

/// O véu do grupo aberto, com a chave que diz quando ele vale: o corte, a posição do objeto, o grupo aberto e a
/// geometria (os alvos). Sem a câmera, o `viewport` nem a `escala`: o véu não depende deles.
#[derive(Debug)]
struct CacheDoVeu {
    corte: Option<PlanoDeCorte>,
    transformacao: Transformacao,
    aberto: u32,
    alvos: Arc<AlvosLivres>,
    lista: Arc<Vec<vista3d::Destaque3d>>,
}

/// O painel da escolha com a chave que diz quando ele vale: os alvos (o mesmo `Arc`), a escolha e o grupo aberto (G4b).
#[derive(Debug)]
struct CacheDoPainel {
    alvos: Arc<AlvosLivres>,
    escolhidos: BTreeSet<AlvoRef>,
    aberto: Option<u32>,
    painel: crate::painel_da_escolha::PainelDaEscolha,
}

impl EdicaoLivre {
    fn nova(objeto: Id<ObjetoLivre>) -> Self {
        EdicaoLivre {
            objeto,
            escolhidos: BTreeSet::new(),
            inferencia: EstadoDaInferencia::default(),
            caixa: CaixaDeMedidas::default(),
            captura: None,
            cursor: None,
            chave_da_captura: None,
            base_da_sequencia: BTreeSet::new(),
            grupo_em_edicao: None,
            destaques: None,
            veu: None,
            painel: RefCell::new(None),
            desenho: Default::default(),
            borracha: Default::default(),
            puxar: Default::default(),
            offset: Default::default(),
            transformar: Default::default(),
            arrasto_do_mover: false,
            direcao_da_trena: None,
            superficies_completas_de: None,
        }
    }
}

/// O que o modo precisa da vista para olhar o cursor: a cena (o objeto em edição e os outros), a câmera, os alvos
/// do objeto, a posição dele no mundo e a vista. Tudo em posse própria: quem usa não empresta a sessão.
pub(crate) struct Pecas {
    cena: Arc<CenaVista>,
    pub(crate) camera: CameraVista,
    pub(crate) alvos: Arc<AlvosLivres>,
    pub(crate) transformacao: Transformacao,
    id_cena: u32,
    pub(crate) corte: Option<PlanoDeCorte>,
    pub(crate) viewport: (f64, f64),
    pub(crate) escala: f64,
    /// Altura do piso do ambiente do objeto, em mm (a cota do nível), não a base do objeto (M2).
    piso_mm: f64,
}

impl Pecas {
    pub(crate) fn contexto(&self) -> Contexto<'_> {
        Contexto {
            cena: &self.cena,
            camera: &self.camera,
            largura: self.viewport.0,
            altura: self.viewport.1,
            corte: self.corte,
            id_do_objeto: self.id_cena,
            alvos: &self.alvos,
            transformacao: self.transformacao,
            piso_mm: self.piso_mm,
            escala: self.escala,
        }
    }
}

/// As arestas não macias que são lado (contorno ou furo) de alguma das faces dadas. Uma passada pelas arestas (o
/// `ligados` por face refazia a varredura inteira a cada face).
fn arestas_da_superficie(
    alvos: &modelo_livre::AlvosLivres,
    modelo: &modelo_livre::ModeloLivre,
    faces: &[AlvoRef],
) -> Vec<AlvoRef> {
    let mut lados: BTreeSet<(Option<u32>, u32, u32)> = BTreeSet::new();
    for alvo in faces {
        let AlvoRef::Face(id) = alvo else { continue };
        let (Some(af), Some(f)) = (alvos.face(*id), modelo.modelo().faces.get(id)) else {
            continue;
        };
        for laco in std::iter::once(&f.outer).chain(f.holes.iter()) {
            for i in 0..laco.len() {
                let (x, y) = (laco[i], laco[(i + 1) % laco.len()]);
                lados.insert((af.grupo, x.min(y), x.max(y)));
            }
        }
    }
    alvos
        .arestas_escolheveis()
        .filter(|a| {
            let (x, y) = (a.vertices[0], a.vertices[1]);
            lados.contains(&(a.grupo, x.min(y), x.max(y)))
        })
        .map(|a| AlvoRef::Aresta(a.id))
        .collect()
}

fn dentro(p: (f64, f64), r: &Retangulo) -> bool {
    p.0 >= r.x0 && p.0 <= r.x1 && p.1 >= r.y0 && p.1 <= r.y1
}

/// Os dois segmentos se cruzam (contando o toque nas pontas).
fn segmentos_se_cruzam(a: (f64, f64), b: (f64, f64), c: (f64, f64), d: (f64, f64)) -> bool {
    fn orient(p: (f64, f64), q: (f64, f64), r: (f64, f64)) -> f64 {
        (q.0 - p.0) * (r.1 - p.1) - (q.1 - p.1) * (r.0 - p.0)
    }
    fn no_meio(p: (f64, f64), q: (f64, f64), r: (f64, f64)) -> bool {
        r.0 >= p.0.min(q.0) && r.0 <= p.0.max(q.0) && r.1 >= p.1.min(q.1) && r.1 <= p.1.max(q.1)
    }
    let (o1, o2) = (orient(a, b, c), orient(a, b, d));
    let (o3, o4) = (orient(c, d, a), orient(c, d, b));
    if ((o1 > 0.0 && o2 < 0.0) || (o1 < 0.0 && o2 > 0.0))
        && ((o3 > 0.0 && o4 < 0.0) || (o3 < 0.0 && o4 > 0.0))
    {
        return true;
    }
    (o1 == 0.0 && no_meio(a, b, c))
        || (o2 == 0.0 && no_meio(a, b, d))
        || (o3 == 0.0 && no_meio(c, d, a))
        || (o4 == 0.0 && no_meio(c, d, b))
}

/// Ponto dentro de um polígono (regra do raio), em pixels.
fn dentro_do_poligono(p: (f64, f64), poly: &[(f64, f64)]) -> bool {
    let mut dentro = false;
    let n = poly.len();
    for i in 0..n {
        let (a, b) = (poly[i], poly[(i + 1) % n]);
        if (a.1 > p.1) != (b.1 > p.1) && p.0 < (b.0 - a.0) * (p.1 - a.1) / (b.1 - a.1) + a.0 {
            dentro = !dentro;
        }
    }
    dentro
}

/// O polígono (triângulo ou face) toca o retângulo: algum vértice dentro, alguma aresta cruza o retângulo, ou o
/// retângulo está dentro do polígono.
fn poligono_toca(poly: &[(f64, f64)], r: &Retangulo) -> bool {
    if poly.iter().any(|p| dentro(*p, r)) {
        return true;
    }
    let cantos = [(r.x0, r.y0), (r.x1, r.y0), (r.x1, r.y1), (r.x0, r.y1)];
    let n = poly.len();
    for i in 0..n {
        let (a, b) = (poly[i], poly[(i + 1) % n]);
        for k in 0..4 {
            if segmentos_se_cruzam(a, b, cantos[k], cantos[(k + 1) % 4]) {
                return true;
            }
        }
    }
    dentro_do_poligono(cantos[0], poly)
}

/// Um segmento toca o retângulo: uma das pontas dentro, ou cruza um dos quatro lados.
fn segmento_toca(a: (f64, f64), b: (f64, f64), r: &Retangulo) -> bool {
    if dentro(a, r) || dentro(b, r) {
        return true;
    }
    let cantos = [(r.x0, r.y0), (r.x1, r.y0), (r.x1, r.y1), (r.x0, r.y1)];
    (0..4).any(|k| segmentos_se_cruzam(a, b, cantos[k], cantos[(k + 1) % 4]))
}

/// O ponto projetado (pixels e profundidade em -1..1) cai dentro da vista de `w` por `h` e entre os planos.
pub(crate) fn no_quadro((x, y, z): (f64, f64, f64), w: f64, h: f64) -> bool {
    (0.0..=w).contains(&x) && (0.0..=h).contains(&y) && (-1.0..=1.0).contains(&z)
}

pub(crate) fn plano_fica(corte: &Option<PlanoDeCorte>, p: V3) -> bool {
    corte.as_ref().is_none_or(|c| c.fica(p))
}

/// A mensagem da faixa depois de uma medida: "Linha-guia: {medida}", ou "{medida}. {aviso}" quando a guia não coube.
fn mensagem_da_medida(medida: &Medicao, aviso: Option<String>) -> String {
    match aviso {
        None => format!("Linha-guia: {}", medida.texto()),
        Some(aviso) => format!("{}. {aviso}", medida.texto()),
    }
}

/// A frase de um erro de guia para quem usa. Montada aqui, dentro do fecho de `gravar_acao_livre`, porque depois dele o
/// tipo do erro já não se distingue.
pub(crate) fn texto_do_erro_de_guia(erro: ErroGuia) -> String {
    match erro {
        ErroGuia::Demais => format!(
            "Há linhas-guia demais neste modelo ({MAXIMO_DE_GUIAS}): apague algumas para guardar esta."
        ),
        ErroGuia::Invalida => "O ponto fica longe demais para guardar a linha-guia.".to_owned(),
        ErroGuia::Livre(e) => e.to_string(),
    }
}

/// A parte de `p - p1` perpendicular à reta (`p1`, `d`), no mundo (mm). Com `d` unitária, é o vetor da distância entre
/// as duas retas paralelas: `p1` (200; 0; 0), `d` = X e `p` (350; 0; 400) dão (0; 0; 400).
fn perpendicular_a_reta(p1: V3, d: V3, p: V3) -> V3 {
    let v = subtrair(p, p1);
    subtrair(v, escalar(d, dot(v, d)))
}

/// A direção, no mundo e unitária, da reta que a Trena mede a partir da captura do primeiro clique: a da aresta do
/// próprio objeto, ou a da linha-guia (com direção). `None` para qualquer outra captura, e para aresta sem comprimento.
fn direcao_da_reta(pecas: &Pecas, c: &Captura) -> Option<V3> {
    let t = &pecas.transformacao;
    match (c.tipo, c.alvo) {
        (TipoCaptura::Aresta, AlvoDaCaptura::DoObjeto(AlvoRef::Aresta(id))) => {
            let a = pecas.alvos.aresta(id)?;
            let pa = inferencia::mundo_de_metros(t, a.a);
            let pb = inferencia::mundo_de_metros(t, a.b);
            let d = subtrair(pb, pa);
            if dot(d, d) <= 1e-18 {
                return None;
            }
            Some(normalizar(d))
        }
        (TipoCaptura::Guia, AlvoDaCaptura::Guia(id)) => {
            let dir = pecas.alvos.guias.iter().find(|g| g.id == id)?.direcao?;
            Some(normalizar(t.aplicar_vetor(dir.to_array())))
        }
        _ => None,
    }
}

/// O sentido, na tela, em que o cursor está do ponto inicial ao longo do eixo travado: `1.0` se o cursor fica do lado da
/// direção do eixo (projetada na tela), `-1.0` do lado oposto. `None` quando não há sentido que se possa dizer: o eixo
/// aponta para a câmera (a projeção dele some), o cursor está sobre o ponto inicial, ou está exatamente sobre a reta
/// perpendicular. Nunca chuta: quem chama avisa.
pub(crate) fn sentido_do_eixo_na_tela(
    pecas: &Pecas,
    inicio: V3,
    dir: V3,
    cursor: (f64, f64),
) -> Option<f64> {
    let (w, h) = pecas.viewport;
    let a = pecas.camera.projetar(inicio, w, h)?;
    let b = pecas
        .camera
        .projetar(somar(inicio, escalar(dir, 1.0)), w, h)?;
    let v = (b.0 - a.0, b.1 - a.1);
    let c = (cursor.0 - a.0, cursor.1 - a.1);
    let (tam_v, tam_c) = (v.0.hypot(v.1), c.0.hypot(c.1));
    if tam_v < 1e-6 || tam_c < 1e-6 {
        return None;
    }
    let produto = v.0 * c.0 + v.1 * c.1;
    if produto.abs() <= 1e-9 * tam_v * tam_c {
        return None;
    }
    Some(produto.signum())
}

/// Os triângulos (mm, no mundo) do que fica do lado do corte: o que o corte retira some, e o triângulo que ele corta
/// fica só com a parte que resta (a mesma conta de `corte.rs`).
pub(super) fn partes_que_ficam(tri: [V3; 3], corte: &Option<PlanoDeCorte>) -> Vec<[V3; 3]> {
    match corte {
        Some(c) => vista3d::corte::recortar_triangulo_pelo_corte(tri, c),
        None => vec![tri],
    }
}

/// Se alguma parte que o corte deixa tem canto que `projetar` não acha na vista (atrás da câmera). Isso põe o grupo
/// dela em `fora`: a parte que não se vê não pode dar como dentro da caixa.
fn alguma_parte_sem_projecao(
    tris: &[[modelo_livre::DVec3; 3]],
    t: &modelo::Transformacao,
    corte: &Option<PlanoDeCorte>,
    projetar: impl Fn(V3) -> Option<(f64, f64)>,
) -> bool {
    tris.iter().any(|tri| {
        let mundo = tri.map(|q| inferencia::mundo_de_metros(t, q));
        partes_que_ficam(mundo, corte)
            .iter()
            .any(|parte| parte.iter().any(|q| projetar(*q).is_none()))
    })
}

/// O segmento (mm, no mundo) do lado que fica do corte. Cortado, vai só até o plano. `None` se nada fica.
fn segmento_do_lado_que_fica(a: V3, b: V3, corte: &Option<PlanoDeCorte>) -> Option<(V3, V3)> {
    let Some(c) = corte else {
        return Some((a, b));
    };
    let (da, db) = (c.distancia(a), c.distancia(b));
    let no_corte = |f: f64| somar(a, escalar(subtrair(b, a), f));
    match (da >= 0.0, db >= 0.0) {
        (true, true) => Some((a, b)),
        (false, false) => None,
        (true, false) => Some((a, no_corte(da / (da - db)))),
        (false, true) => Some((no_corte(da / (da - db)), b)),
    }
}

/// Para onde um destaque sai da superfície, na direção do observador: de `ponto` ao olho na perspectiva; na paralela,
/// o contrário da direção de visão, igual para todo ponto. Olho menos ponto erra com zoom na paralela: o olho sai da
/// reta de visão do ponto, e o destaque iria para o lado de trás da face (ver `direcao_para_o_observador`, do desenho).
pub(crate) fn direcao_ao_observador(camera: &CameraVista, ponto: V3) -> V3 {
    match camera.projecao {
        modelo::Projecao::Perspectiva { .. } => normalizar(subtrair(camera.olho, ponto)),
        modelo::Projecao::Ortogonal { .. } => escalar(camera.direcao_de_visao(), -1.0),
    }
}

/// A cor do véu do que está fora do grupo aberto: o fundo da Maquete (`vista3d::FUNDO_MAQUETE`), meio transparente.
pub const COR_DO_VEU: [u8; 4] = [0xf7, 0xf2, 0xe9, 150];

/// Cobre os triângulos com `cor`, pelo que o corte deixa (o corte tira o que ele retira). Com `afastar` (a escolha), a
/// normal sai um pouco para o lado do observador, para o destaque vencer a profundidade da face. Sem ele (o véu), os
/// vértices ficam como estão: quem vence a profundidade é o `vs_linha`, que já puxa o desenho para a câmera.
fn cobrir_triangulos(
    out: &mut Vec<vista3d::Destaque3d>,
    pecas: &Pecas,
    triangulos: &[[DVec3; 3]],
    cor: [u8; 4],
    afastar: bool,
) {
    let t = pecas.transformacao;
    let camera = &pecas.camera;
    for tri in triangulos {
        let tri_mundo = tri.map(|q| inferencia::mundo_de_metros(&t, q));
        for v in partes_que_ficam(tri_mundo, &pecas.corte) {
            let v = if afastar {
                // A normal do próprio triângulo, no mundo: a face (ou a peça) sai um pouco do lado da câmera,
                // para o destaque vencer a profundidade dela.
                let n = normalizar(cruz(subtrair(v[1], v[0]), subtrair(v[2], v[0])));
                let centro = escalar(somar(somar(v[0], v[1]), v[2]), 1.0 / 3.0);
                let lado = if dot(n, direcao_ao_observador(camera, centro)) >= 0.0 {
                    0.5
                } else {
                    -0.5
                };
                let off = escalar(n, lado);
                [somar(v[0], off), somar(v[1], off), somar(v[2], off)]
            } else {
                v
            };
            out.push(vista3d::Destaque3d {
                a: v[0],
                b: v[1],
                c: v[2],
                cor,
            });
        }
    }
}

/// O véu do grupo aberto `aberto`: o que é do mesmo objeto e está fora dele (faces e instâncias), coberto por
/// `COR_DO_VEU`. Tem lista própria (ver `veu_livre`), desenhada antes das anotações.
fn montar_veu(pecas: &Pecas, aberto: u32) -> Vec<vista3d::Destaque3d> {
    let mut out = Vec::new();
    for f in &pecas.alvos.faces {
        if pecas.alvos.grupos.de_cima(f.grupo) != Some(aberto) {
            cobrir_triangulos(&mut out, pecas, &f.triangulos, COR_DO_VEU, false);
        }
    }
    for i in &pecas.alvos.instancias {
        if pecas.alvos.grupos.de_cima(i.grupo) != Some(aberto) {
            cobrir_triangulos(&mut out, pecas, &i.triangulos, COR_DO_VEU, false);
        }
    }
    out
}

/// A cor do azul translúcido da face escolhida.
const AZUL_DA_FACE: [u8; 4] = [40, 100, 230, 70];

/// A cor do azul do realce da conversão em chapas: mais forte que a da face escolhida, para a peça acesa se ver.
pub(super) const AZUL_DO_REALCE: [u8; 4] = [40, 100, 230, 170];

/// A cor da aresta escolhida e das arestas do realce da conversão.
const AZUL_DA_ARESTA: [u8; 4] = [30, 100, 255, 255];

/// O realce da conversão em chapas: as faces `faces` do objeto, no azul do realce, e as arestas do contorno delas, na
/// cor das arestas escolhidas. Face que não existe no objeto não sai (sem erro).
fn montar_realce_da_conversao(pecas: &Pecas, faces: &BTreeSet<u32>) -> Vec<vista3d::Destaque3d> {
    let mut out = Vec::new();
    // Os pares de vértices do contorno das faces realçadas: uma aresta sai se é um desses pares.
    let mut contornos: BTreeSet<(u32, u32)> = BTreeSet::new();
    for id in faces {
        if let Some(face) = pecas.alvos.face(*id) {
            cobrir_triangulos(&mut out, pecas, &face.triangulos, AZUL_DO_REALCE, true);
            let c = &face.contorno;
            for (a, b) in c.iter().zip(c.iter().cycle().skip(1)) {
                contornos.insert(par_ordenado(*a, *b));
            }
        }
    }
    let projeta = projetor_da_vista(pecas);
    for aresta in &pecas.alvos.arestas {
        if contornos.contains(&par_ordenado(aresta.vertices[0], aresta.vertices[1])) {
            cobrir_aresta(&mut out, pecas, &projeta, aresta.id, AZUL_DA_ARESTA);
        }
    }
    out
}

/// Os dois vértices em ordem crescente, para comparar arestas sem olhar o sentido.
fn par_ordenado(a: u32, b: u32) -> (u32, u32) {
    (a.min(b), a.max(b))
}

/// A projeção de um ponto do mundo para a tela da vista de `pecas`. A matriz da câmera sai uma vez: projetar pelo método
/// refaria a matriz a cada ponto.
fn projetor_da_vista(pecas: &Pecas) -> impl Fn(V3) -> Option<(f64, f64)> {
    let (w, h) = pecas.viewport;
    let m = pecas.camera.matriz_visao_projecao(w / h);
    move |p| vista3d::projetar_com(&m, p, w, h).map(|(x, y, _)| (x, y))
}

/// Quantos pixels cabem em 1 mm perto de `p`, na direção `dir` (para o tamanho de uma faixa de n px).
fn pixels_por_mm(projeta: &impl Fn(V3) -> Option<(f64, f64)>, p: V3, dir: V3) -> Option<f64> {
    let a = projeta(p)?;
    let b = projeta(somar(p, dir))?;
    let d = ((b.0 - a.0).powi(2) + (b.1 - a.1).powi(2)).sqrt();
    (d > 1e-9).then_some(d)
}

/// Desenha a aresta `id` como uma faixa de 3 px de largura na tela, na cor `cor`: é o desenho da aresta escolhida e o
/// das arestas do realce da conversão. Aresta que não existe, ou que o corte tira, não sai.
fn cobrir_aresta(
    out: &mut Vec<vista3d::Destaque3d>,
    pecas: &Pecas,
    projeta: &impl Fn(V3) -> Option<(f64, f64)>,
    id: u32,
    cor: [u8; 4],
) {
    let t = pecas.transformacao;
    let camera = &pecas.camera;
    let Some(a) = pecas.alvos.aresta(id) else {
        return;
    };
    let (ma, mb) = (
        inferencia::mundo_de_metros(&t, a.a),
        inferencia::mundo_de_metros(&t, a.b),
    );
    let Some((pa, pb)) = segmento_do_lado_que_fica(ma, mb, &pecas.corte) else {
        return;
    };
    let meio = escalar(somar(pa, pb), 0.5);
    let dir_aresta = normalizar(subtrair(pb, pa));
    let vista = direcao_ao_observador(camera, meio);
    let lateral = normalizar(cruz(dir_aresta, vista));
    // A meia largura sai em cada ponta (a perspectiva muda o tamanho de 1 mm de uma ponta para a outra):
    // a faixa tem a mesma largura na tela do começo ao fim.
    let (Some(ka), Some(kb)) = (
        pixels_por_mm(projeta, pa, lateral),
        pixels_por_mm(projeta, pb, lateral),
    ) else {
        return;
    };
    let meia_a = escalar(lateral, 1.5 * pecas.escala / ka);
    let meia_b = escalar(lateral, 1.5 * pecas.escala / kb);
    let (a1, a2, b1, b2) = (
        somar(pa, meia_a),
        subtrair(pa, meia_a),
        somar(pb, meia_b),
        subtrair(pb, meia_b),
    );
    out.push(vista3d::Destaque3d {
        a: a1,
        b: a2,
        c: b1,
        cor,
    });
    out.push(vista3d::Destaque3d {
        a: a2,
        b: b2,
        c: b1,
        cor,
    });
}

/// A lista de destaques de uma escolha e das arestas que a borracha marca (ver `destaques_livres`). Cada alvo sai pelo
/// id, em busca binária (`AlvosLivres` mantém as listas ordenadas por id): o custo cresce com a escolha, não com o
/// modelo inteiro. A borracha só marca arestas: uma aresta marcada sai em `COR_DA_BORRACHA`, mesmo que também esteja
/// escolhida, e uma vez só.
fn montar_destaques(
    pecas: &Pecas,
    escolhidos: &BTreeSet<AlvoRef>,
    marcadas: &BTreeSet<AlvoRef>,
    puxar: Option<u32>,
) -> Vec<vista3d::Destaque3d> {
    let t = pecas.transformacao;
    let camera = &pecas.camera;
    let fica = |p: V3| plano_fica(&pecas.corte, p);
    let projeta = projetor_da_vista(pecas);
    let mut out = Vec::new();
    let azul_forte = AZUL_DA_ARESTA;
    let px_por_mm = |p: V3, dir: V3| pixels_por_mm(&projeta, p, dir);
    let mut a_desenhar: BTreeSet<AlvoRef> = escolhidos.union(marcadas).copied().collect();
    if let Some(face) = puxar {
        a_desenhar.insert(AlvoRef::Face(face));
    }
    for alvo in a_desenhar {
        match alvo {
            AlvoRef::Face(id) | AlvoRef::Instancia(id) => {
                let triangulos = match alvo {
                    AlvoRef::Face(_) => pecas.alvos.face(id).map(|f| &f.triangulos),
                    _ => pecas.alvos.instancia(id).map(|i| &i.triangulos),
                };
                let Some(triangulos) = triangulos else {
                    continue;
                };
                cobrir_triangulos(&mut out, pecas, triangulos, AZUL_DA_FACE, true);
            }
            AlvoRef::Aresta(id) => {
                let cor_da_aresta = if marcadas.contains(&alvo) {
                    COR_DA_BORRACHA
                } else {
                    azul_forte
                };
                cobrir_aresta(&mut out, pecas, &projeta, id, cor_da_aresta);
            }
            AlvoRef::Grupo(_) => {}
            AlvoRef::Vertice(id) => {
                let Some(v) = pecas.alvos.vertice(id) else {
                    continue;
                };
                let p = inferencia::mundo_de_metros(&t, v.ponto);
                if !fica(p) {
                    continue;
                }
                let vista = direcao_ao_observador(camera, p);
                let direita = normalizar(cruz(vista, camera.cima));
                let acima = normalizar(cruz(direita, vista));
                let (Some(kd), Some(ka)) = (px_por_mm(p, direita), px_por_mm(p, acima)) else {
                    continue;
                };
                let dx = escalar(direita, 3.0 * pecas.escala / kd);
                let dy = escalar(acima, 3.0 * pecas.escala / ka);
                let c = [
                    subtrair(subtrair(p, dx), dy),
                    somar(subtrair(p, dx), dy),
                    somar(somar(p, dx), dy),
                    somar(subtrair(p, dy), dx),
                ];
                out.push(vista3d::Destaque3d {
                    a: c[0],
                    b: c[1],
                    c: c[2],
                    cor: azul_forte,
                });
                out.push(vista3d::Destaque3d {
                    a: c[0],
                    b: c[2],
                    c: c[3],
                    cor: azul_forte,
                });
            }
        }
    }
    out
}

impl Sessao {
    /// O modo de edição do modelo livre aberto (o objeto), se houver.
    pub fn editando_livre(&self) -> Option<Id<ObjetoLivre>> {
        self.edicao_livre.as_ref().map(|e| e.objeto)
    }

    /// O que está escolhido no modo (vazio fora dele).
    pub fn escolhidos_livres(&self) -> Vec<AlvoRef> {
        self.edicao_livre
            .as_ref()
            .map(|e| e.escolhidos.iter().copied().collect())
            .unwrap_or_default()
    }

    /// A captura do cursor no último movimento dentro do modo (a marca do cursor e o alvo da medida).
    pub fn captura_livre(&self) -> Option<&Captura> {
        self.edicao_livre.as_ref()?.captura.as_ref()
    }

    /// Abre o modo de edição do modelo livre. Sai da edição de móvel e cancela um arrasto em curso. Não muda o
    /// projeto nem o histórico. Se já está aberto neste objeto, não zera a escolha.
    pub fn entrar_na_edicao_livre(
        &mut self,
        objeto: Id<ObjetoLivre>,
    ) -> Result<(), ErroEdicaoLivre> {
        self.atualizar_malhas_livres();
        if self.projeto.modelos_livres().obter(objeto).is_none() {
            return Err(ErroEdicaoLivre::Inexistente);
        }
        if let Some(falha) = self.falhas_livres.get(&objeto) {
            return Err(ErroEdicaoLivre::NaoAbre(falha.motivo.clone()));
        }
        if !self.malhas_livres.contains_key(&objeto) {
            return Err(ErroEdicaoLivre::Inexistente);
        }
        self.acabar_o_encaixe_em_curso();
        if self.editando_livre() == Some(objeto) {
            return Ok(());
        }
        // Outro objeto: o modo do primeiro sai antes (e apaga o que ficou vazio, como qualquer saída).
        self.sair_da_edicao_livre();
        self.cancelar_arrasto_decoracao();
        self.sair_da_edicao_do_movel();
        let nome = self
            .projeto
            .modelos_livres()
            .obter(objeto)
            .map(|o| o.nome.clone())
            .unwrap_or_default();
        self.edicao_livre = Some(Box::new(EdicaoLivre::nova(objeto)));
        self.zerar_fita_de_fora();
        self.selecao.selecionar_so(Item::ModeloLivre(objeto));
        self.mensagem = format!("Editando: {nome}.");
        Ok(())
    }

    /// A fita de fora começa e termina o modo limpa: a medida em andamento e a linha dela não passam para dentro, e
    /// não voltam depois. Com a fita como ferramenta, ela fica ativa e vazia.
    fn zerar_fita_de_fora(&mut self) {
        if self.ferramenta == Ferramenta::FitaMetrica {
            self.fita.ativar();
        } else {
            self.fita.desativar();
        }
    }

    /// A direção da reta que a Trena mede agora. `None` se a ferramenta não é a Trena ou não há ponto inicial: todo uso
    /// da direção passa por aqui.
    pub(crate) fn direcao_da_medida(&self) -> Option<V3> {
        if self.ferramenta != Ferramenta::FitaMetrica {
            return None;
        }
        let e = self.edicao_livre.as_ref()?;
        e.inferencia.ponto_inicial?;
        e.direcao_da_trena
    }

    /// Zera a medida em andamento do modo: o ponto inicial, a trava, a referência e a caixa de texto. A captura refaz-se
    /// a partir do cursor (com o estado novo). Chamada ao trocar de ferramenta, e depois de desfazer e refazer.
    pub(crate) fn zerar_medida_livre(&mut self) {
        if let Some(e) = self.edicao_livre.as_mut() {
            e.inferencia = EstadoDaInferencia::default();
            e.caixa.limpar();
            e.desenho = Default::default();
            e.borracha = Default::default();
            e.puxar = Default::default();
            e.offset = Default::default();
            e.transformar = Default::default();
            e.direcao_da_trena = None;
        }
        self.garantir_captura();
    }

    /// Sai do modo de edição. Se o modelo ficou vazio e o projeto pode ser gravado, o objeto sai do projeto num passo
    /// ("Apagar modelo livre vazio"): um modelo sem geometria não fica no projeto à toa. Usada por Esc, Concluir, clique
    /// em outro objeto, editar móvel e as inserções. Sem modo aberto, não faz nada. Não mexe na seleção do objeto.
    pub fn sair_da_edicao_livre(&mut self) {
        let Some(objeto) = self.editando_livre() else {
            return;
        };
        self.fechar_modo();
        if !self.somente_leitura && self.modelo_livre_esta_vazio(objeto) {
            // Sem modo, sem escolha e sem alvo: a remoção é de um objeto que já não é editado. Erro não deixa nada
            // pendente (o projeto recusou, e o objeto continua).
            let _ = self
                .apagar_modelo_livre_com_nome(objeto, super::modelo_livre::NOME_DO_PASSO_DO_VAZIO);
        }
    }

    /// Fecha o modo sem tirar nada do projeto: a medida, a escolha e a ferramenta de desenho saem; o objeto fica. Usada
    /// por abrir, criar ou fechar projeto (trocar o projeto não pode gravar nada no que sai). Sem modo aberto, não faz
    /// nada.
    pub fn fechar_modo(&mut self) {
        if self.edicao_livre.take().is_some() {
            self.mensagem.clear();
            self.zerar_fita_de_fora();
            if self.ferramenta.e_de_desenho() {
                self.ferramenta = Ferramenta::Selecionar;
            }
        }
    }

    /// O modelo livre do projeto não tem aresta, face nem instância (ver `ModeloLivre::vazio`). `false` se ele não abre
    /// ou não existe.
    pub(crate) fn modelo_livre_esta_vazio(&self, objeto: Id<ObjetoLivre>) -> bool {
        self.projeto
            .modelos_livres()
            .obter(objeto)
            .and_then(|o| modelo_livre::de_geometria(&o.geometria).ok())
            .is_some_and(|(m, _)| m.vazio())
    }

    /// A geometria de cada modelo livre do projeto (cópias rasas), para saber depois o que um passo mudou.
    pub(crate) fn geometrias_livres(&self) -> Vec<(Id<ObjetoLivre>, modelo::GeometriaLivre)> {
        self.projeto
            .modelos_livres()
            .iter()
            .map(|(id, o)| (id, o.geometria.clone()))
            .collect()
    }

    /// Se algum modelo livre que voltou ou mudou desde `antes` está sem geometria e não é o que está em edição. Um
    /// objeto assim não aparece na vista, e não pode ficar no projeto (ver `sair_da_edicao_livre`).
    pub(crate) fn ficou_vazio_fora_do_modo(
        &mut self,
        antes: &[(Id<ObjetoLivre>, modelo::GeometriaLivre)],
    ) -> bool {
        let em_edicao = self.editando_livre();
        // Os modelos já abertos do cache: a malha do que mudou se refaria de qualquer modo no próximo quadro.
        self.atualizar_malhas_livres();
        self.projeto.modelos_livres().iter().any(|(id, o)| {
            Some(id) != em_edicao
                && !antes.iter().any(|(i, g)| *i == id && *g == o.geometria)
                && self
                    .malhas_livres
                    .get(&id)
                    .is_some_and(|m| m.modelo.vazio())
        })
    }

    /// O ponto único de saída do modo para as ações que põem algo no projeto (I4): inserir modelo livre, móvel,
    /// eletrodoméstico, objeto do acervo, importar (todos os formatos). Cada uma chama esta função **antes** de agir:
    /// o modo não sobrevive a uma inserção. Sem modo aberto, não faz nada. Abrir e criar projeto usam `fechar_modo`.
    pub fn sair_do_modo_antes_de_agir(&mut self) {
        self.sair_da_edicao_livre();
    }

    /// O que o rodapé diz que fazer agora, no modo (ou a mensagem da última ação antes do passo).
    pub(crate) fn status_da_edicao_livre(&self) -> String {
        let Some(e) = self.edicao_livre.as_ref() else {
            return self.mensagem.clone();
        };
        let eixo = |t: EixoMundo| match t {
            EixoMundo::X => "X",
            EixoMundo::Y => "Y",
            EixoMundo::Z => "Z",
        };
        // Com uma medida em andamento, o rodapé diz a distância corrente e o próximo passo; com a trava, diz também
        // que a seta solta.
        let passo = if let Some(texto) = self.texto_do_passo_de_desenho(e) {
            texto
        } else if let Some(inicio) = e.inferencia.ponto_inicial {
            let corrente = self
                .captura_livre()
                .map(|c| {
                    // Medida da reta: a distância é |w|, a que há entre as duas retas paralelas.
                    let mm = match self.direcao_da_medida() {
                        Some(d) => {
                            let w = perpendicular_a_reta(inicio, d, c.ponto);
                            dot(w, w).sqrt()
                        }
                        None => distancia(inicio, c.ponto),
                    };
                    format!("Distância: {}. ", crate::medida::formatar_mm(mm))
                })
                .unwrap_or_default();
            let proximo = if !e.caixa.vazia() {
                "Digite a medida e Enter. Esc cancela."
            } else {
                "Clique no segundo ponto, ou digite a medida e Enter."
            };
            format!("{corrente}{proximo}")
        } else if self.ferramenta == Ferramenta::FitaMetrica {
            "Clique no primeiro ponto da medida; depois digite a medida e Enter.".to_owned()
        } else {
            // Com grupo aberto, Esc fecha o grupo (só com Selecionar). Duplo abre o grupo quando a escolha é um grupo.
            let sai = if e.grupo_em_edicao.is_some() && self.ferramenta == Ferramenta::Selecionar {
                "Esc fecha o grupo."
            } else {
                "Esc sai."
            };
            let duplo = if e.grupo_em_edicao.is_none()
                && e.escolhidos.iter().any(|a| matches!(a, AlvoRef::Grupo(_)))
            {
                "duplo clique abre o grupo"
            } else {
                "duplo clique leva a face"
            };
            format!(
                "{}. Clique escolhe; Ctrl soma, Shift alterna, {duplo}. {sai}",
                resumo_da_escolha(&e.escolhidos)
            )
        };
        let passo = match e.inferencia.trava {
            Some(t) => format!("Eixo {} travado: a mesma seta solta. {passo}", eixo(t)),
            None => passo,
        };
        // Com grupo aberto, o rodapé começa dizendo qual grupo e quantas peças, antes do aviso de eixo (G4b).
        let passo = match e.grupo_em_edicao {
            Some(p) => {
                let pecas = self
                    .malhas_livres
                    .get(&e.objeto)
                    .and_then(|m| m.alvos.grupos.grupo(p))
                    .map_or(0, |g| g.numero_de_pecas());
                format!(
                    "Grupo aberto ({}). {passo}",
                    crate::painel_da_escolha::plural(pecas, "peça", "peças")
                )
            }
            None => passo,
        };
        if self.mensagem.is_empty() {
            passo
        } else {
            format!("{}. {passo}", self.mensagem.trim_end_matches('.'))
        }
    }

    /// As peças da vista para olhar o cursor no modo. `None` se o modo não está aberto ou o objeto não tem malha.
    pub(crate) fn pecas_da_edicao(&mut self) -> Option<Pecas> {
        let objeto = self.editando_livre()?;
        self.pecas_do_objeto(objeto)
    }

    /// As peças do objeto `objeto` para a vista, com ou sem o modo aberto (o realce da conversão as usa fora dele).
    /// `None` se o objeto não está no projeto ou não tem malha.
    pub(crate) fn pecas_do_objeto(&mut self, objeto: Id<ObjetoLivre>) -> Option<Pecas> {
        self.atualizar_malhas_livres();
        // O piso é o do ambiente (a cota do nível), a mesma que a posição do objeto soma: não a base dele (M2).
        let (transformacao, piso_mm) = {
            let o = self.projeto.modelos_livres().obter(objeto)?;
            (
                vista3d::cena::posicao_do_modelo_livre(&self.projeto, o),
                self.projeto.cota_do_ambiente(o.ambiente),
            )
        };
        let alvos = Arc::clone(&self.malhas_livres.get(&objeto)?.alvos);
        let cena = self.cena();
        let id_cena = cena.id_de(ReferenciaObjeto::ModeloLivre { objeto })?;
        let camera = self.camera_vista();
        Some(Pecas {
            cena,
            camera,
            alvos,
            transformacao,
            id_cena,
            corte: self.corte_3d(),
            viewport: self.viewport,
            escala: self.escala,
            piso_mm,
        })
    }

    /// O modelo do objeto em edição (para o que o núcleo liga). `None` se não abre.
    pub(crate) fn modelo_da_edicao(&self) -> Option<modelo_livre::ModeloLivre> {
        let objeto = self.editando_livre()?;
        let geometria = &self.malhas_livres.get(&objeto)?.geometria;
        de_geometria(geometria).ok().map(|(m, _)| m)
    }

    /// Um clique (com `contagem` cliques seguidos, de 1 a 3) no pixel `pos`, no modo. Um clique escolhe o alvo (numa
    /// face, a superfície inteira: `alvos_do_clique`); dois levam também o ligado a ele (numa face, o de toda a
    /// superfície); três, o que o núcleo liga à face clicada. Clique no vazio sem modificador limpa a escolha.
    /// Devolve `true` quando o clique foi em **outro** objeto: o modo saiu e o outro ficou selecionado (quem chama
    /// usa isso para contar um duplo clique seguinte, ver `duplo_clique`).
    pub fn clicar_na_edicao_livre(
        &mut self,
        pos: (f64, f64),
        mods: Modificadores,
        contagem: u8,
    ) -> bool {
        let Some(pecas) = self.pecas_da_edicao() else {
            return false;
        };
        self.mensagem.clear();
        let modo = ModoSelecao::dos_modificadores(mods);
        // A regra de grupo deste clique: `Aberto(P)` com grupo aberto, senão `Fechados`.
        let regra = self.regra_de_grupo();
        // O grupo aberto (G4a) entra na normalização: a escolha da sequência fica só com o que é dele.
        let aberto = self.grupo_em_edicao();
        // Um clique simples começa a sequência: guarda a escolha de antes. Duplo e triplo partem dela.
        if let Some(e) = self.edicao_livre.as_mut() {
            if contagem <= 1 {
                e.base_da_sequencia = e.escolhidos.clone();
            } else {
                // O duplo normaliza a base agora: um passo entre o clique simples e ele (agrupar, apagar)
                // pode ter deixado nela face que já é de P, ou Grupo que não existe mais.
                e.escolhidos = normalizar_escolha(&pecas.alvos, aberto, &e.base_da_sequencia).1;
            }
        }
        match escolha::escolher_com_regra(&pecas.contexto(), regra, pos).0 {
            Escolha::Alvo(a) => {
                // Duplo ou triplo sem modificador num grupo fechado abre o grupo (G4a). Com Shift ou Ctrl, o grupo
                // é alvo como no G3.
                if let AlvoRef::Grupo(p) = a
                    && contagem >= 2
                    && modo == ModoSelecao::Substituir
                {
                    self.abrir_grupo(p);
                    return false;
                }
                // Uma face escolhe a superfície inteira; uma aresta de círculo, o círculo inteiro (B5). É o que o
                // Delete vai apagar.
                // O grupo do usuário é um alvo só com modificador, em qualquer contagem. Sem modificador, duplo e triplo o abrem (acima).
                let mut grupo = match a {
                    AlvoRef::Grupo(_) => vec![a],
                    _ => super::desenho_livre::alvos_do_clique(&pecas.alvos, a),
                };
                if contagem >= 2
                    && !matches!(a, AlvoRef::Grupo(_))
                    && let Some(modelo) = self.modelo_da_edicao()
                {
                    // Duplo clique numa face leva as arestas de toda a superfície, numa passada só; o triplo, o que a
                    // face clicada liga, como antes. Aresta clicada: como antes; as faces que ela liga vêm com a
                    // superfície inteira (o laço abaixo).
                    if contagem == 2 && matches!(a, AlvoRef::Face(_)) {
                        grupo.extend(arestas_da_superficie(&pecas.alvos, &modelo, &grupo));
                    } else if let Some(ligados) = pecas.alvos.ligados(&modelo, a, contagem >= 3) {
                        let mut de_ligados: std::collections::BTreeSet<AlvoRef> = ligados
                            .faces
                            .into_iter()
                            .map(AlvoRef::Face)
                            .chain(ligados.arestas.into_iter().map(AlvoRef::Aresta))
                            .collect();
                        // Com grupo aberto, o que vem de fora de P não entra na escolha (item 5 do G4).
                        if aberto.is_some() {
                            de_ligados = normalizar_escolha(&pecas.alvos, aberto, &de_ligados).1;
                        }
                        grupo.extend(de_ligados);
                    }
                    // Cada face do grupo traz a superfície dela; a superfície já trazida não se refaz.
                    let mut vistas: BTreeSet<u32> = BTreeSet::new();
                    for alvo in grupo.clone() {
                        if let AlvoRef::Face(f) = alvo
                            && !vistas.contains(&f)
                        {
                            for g in pecas.alvos.superficie(f) {
                                vistas.insert(g);
                                grupo.push(AlvoRef::Face(g));
                            }
                        }
                    }
                    grupo.sort_unstable();
                    grupo.dedup();
                }
                self.aplicar_escolha(grupo, modo);
                false
            }
            Escolha::Outro(id) => {
                let Some(referencia) = pecas.cena.objeto(id).map(|o| o.referencia) else {
                    return false;
                };
                self.sair_da_edicao_livre();
                self.selecao.clicar(Some(referencia), modo);
                true
            }
            // Clique fora do grupo aberto: fecha, limpa e refaz o mesmo clique, já com a regra fechada (G4a).
            Escolha::Fora(_) if modo == ModoSelecao::Substituir && aberto.is_some() => {
                self.fechar_grupo();
                self.aplicar_escolha(Vec::new(), modo);
                self.clicar_na_edicao_livre(pos, mods, 1)
            }
            // Vazio: com grupo aberto, fecha e a escolha fica vazia (sem grupo aberto, `fechar_grupo` não faz nada).
            Escolha::Nada => {
                if modo == ModoSelecao::Substituir {
                    self.fechar_grupo();
                    self.aplicar_escolha(Vec::new(), modo);
                }
                false
            }
            // A tampa limpa a escolha, mas não fecha o grupo.
            Escolha::Fora(_) | Escolha::Tampa => {
                if modo == ModoSelecao::Substituir {
                    self.aplicar_escolha(Vec::new(), modo);
                }
                false
            }
        }
    }

    fn aplicar_escolha(&mut self, grupo: Vec<AlvoRef>, modo: ModoSelecao) {
        let Some(e) = self.edicao_livre.as_mut() else {
            return;
        };
        match modo {
            ModoSelecao::Substituir => {
                e.escolhidos.clear();
                e.escolhidos.extend(grupo);
            }
            ModoSelecao::Somar => e.escolhidos.extend(grupo),
            ModoSelecao::Alternar => {
                for a in grupo {
                    if !e.escolhidos.remove(&a) {
                        e.escolhidos.insert(a);
                    }
                }
            }
            ModoSelecao::Tirar => {
                for a in grupo {
                    e.escolhidos.remove(&a);
                }
            }
        }
    }

    /// A caixa de seleção no modo, em pixels. Da esquerda para a direita (`fim.0 >= inicio.0`), pega o que está
    /// inteiro dentro; da direita para a esquerda, pega o que toca. Face de superfície curva entra com a superfície
    /// inteira, pela mesma regra; o que o corte retira não conta (uma face que ele tira inteira não impede a entrada).
    /// Pontas e arestas são testadas sem oclusão:
    /// a caixa pega também o que está escondido atrás de outra face (limite desta etapa). Faces e peças usam os
    /// triângulos (com furos).
    pub fn selecionar_caixa_na_edicao(
        &mut self,
        inicio: (f64, f64),
        fim: (f64, f64),
        mods: Modificadores,
    ) {
        let Some(pecas) = self.pecas_da_edicao() else {
            return;
        };
        // Como o clique: a caixa é uma ação nova, e a mensagem da anterior (uma recusa, por exemplo) sai do rodapé.
        self.mensagem.clear();
        let janela = fim.0 >= inicio.0;
        // A caixa troca o que é de um grupo pelo `Grupo(P)` (ver `trocar_por_grupos`).
        // Os P com parte de fora da caixa (só na janela): nenhum `Grupo(P)` entra para eles.
        let mut fora: BTreeSet<u32> = BTreeSet::new();
        let r = Retangulo::de_cantos(inicio, fim);
        let (w, h) = pecas.viewport;
        let t = &pecas.transformacao;
        let projeta = |p_obj: modelo_livre::DVec3| -> Option<(f64, f64)> {
            let mundo = inferencia::mundo_de_metros(t, p_obj);
            if !plano_fica(&pecas.corte, mundo) {
                return None;
            }
            pecas.camera.projetar(mundo, w, h).map(|(x, y, _)| (x, y))
        };
        let mut achados = Vec::new();
        for v in &pecas.alvos.vertices {
            if projeta(v.ponto).is_some_and(|p| dentro(p, &r)) {
                achados.push(AlvoRef::Vertice(v.id));
            }
        }
        // Arestas e faces pela parte que fica do lado do corte (I5): o que o corte retira não conta.
        let projetar = |p: V3| pecas.camera.projetar(p, w, h).map(|(x, y, _)| (x, y));
        for a in pecas.alvos.arestas.iter().filter(|a| !a.soft) {
            let (ma, mb) = (
                inferencia::mundo_de_metros(t, a.a),
                inferencia::mundo_de_metros(t, a.b),
            );
            let trecho = segmento_do_lado_que_fica(ma, mb, &pecas.corte);
            let tem_trecho = trecho.is_some();
            let visivel = trecho.and_then(|(p, q)| Some((projetar(p)?, projetar(q)?)));
            let acertou = match visivel {
                Some((pa, pb)) if janela => dentro(pa, &r) && dentro(pb, &r),
                Some((pa, pb)) => segmento_toca(pa, pb, &r),
                None => false,
            };
            if acertou {
                achados.push(AlvoRef::Aresta(a.id));
            } else if janela && tem_trecho {
                // Um trecho que fica e não entrou (ou nem se projeta): parte de fora do grupo dela.
                fora.extend(pecas.alvos.grupos.de_cima(a.grupo));
            }
        }
        // Os triângulos projetados das partes que ficam. Um triângulo com um vértice atrás da câmera não entra.
        let partes_projetadas = |tris: &[[modelo_livre::DVec3; 3]]| -> Vec<Vec<(f64, f64)>> {
            let mut polys = Vec::new();
            for tri in tris {
                let mundo = tri.map(|q| inferencia::mundo_de_metros(t, q));
                for parte in partes_que_ficam(mundo, &pecas.corte) {
                    let p: Option<Vec<(f64, f64)>> = parte.iter().map(|q| projetar(*q)).collect();
                    polys.extend(p);
                }
            }
            polys
        };
        // Faces: primeiro quais acertaram (a conta de sempre); depois a regra da superfície. Da esquerda para a
        // direita, a superfície entra só se toda ela está dentro; da direita para a esquerda, uma face que toca basta
        // e leva a superfície inteira. Cada superfície é montada uma vez, não uma por face.
        // Faixa que o corte retira inteira: nenhum triângulo tem parte que fica. Não é "polys vazio", que também
        // acontece com ponta atrás da câmera. Só a janela precisa: a regra de tocar não olha a superfície inteira.
        let mut retiradas: BTreeSet<u32> = BTreeSet::new();
        if janela {
            for f in &pecas.alvos.faces {
                let sem_parte = !f.triangulos.is_empty()
                    && f.triangulos.iter().all(|tri| {
                        let mundo = tri.map(|q| inferencia::mundo_de_metros(t, q));
                        partes_que_ficam(mundo, &pecas.corte).is_empty()
                    });
                if sem_parte {
                    retiradas.insert(f.id);
                }
            }
        }
        let mut acertadas: BTreeSet<u32> = BTreeSet::new();
        for f in &pecas.alvos.faces {
            // Parte da face atrás da câmera põe o grupo dela em `fora`, mesmo que a face tenha acertado (C3).
            if janela && alguma_parte_sem_projecao(&f.triangulos, t, &pecas.corte, projetar) {
                fora.extend(pecas.alvos.grupos.de_cima(f.grupo));
            }
            let polys = partes_projetadas(&f.triangulos);
            let acertou = if janela {
                !polys.is_empty() && polys.iter().all(|poly| poly.iter().all(|p| dentro(*p, &r)))
            } else {
                polys.iter().any(|poly| poligono_toca(poly, &r))
            };
            if acertou {
                acertadas.insert(f.id);
            }
        }
        // Face que não entrou e que o corte não retira: o grupo dela tem parte de fora (G3b).
        if janela {
            for f in &pecas.alvos.faces {
                // Face sem triângulo não se vê: as arestas dela já contam, e ela não tira o grupo da caixa.
                if f.triangulos.is_empty() {
                    continue;
                }
                if !acertadas.contains(&f.id) && !retiradas.contains(&f.id) {
                    fora.extend(pecas.alvos.grupos.de_cima(f.grupo));
                }
            }
        }
        let mut vistas: BTreeSet<u32> = BTreeSet::new();
        for f in &pecas.alvos.faces {
            if vistas.contains(&f.id) {
                continue;
            }
            let superficie = pecas.alvos.superficie(f.id);
            let entra = if janela {
                superficie
                    .iter()
                    .all(|id| acertadas.contains(id) || retiradas.contains(id))
                    && superficie.iter().any(|id| acertadas.contains(id))
            } else {
                superficie.iter().any(|id| acertadas.contains(id))
            };
            vistas.extend(superficie.iter().copied());
            if entra {
                achados.extend(superficie.into_iter().map(AlvoRef::Face));
            }
        }
        for i in &pecas.alvos.instancias {
            if janela && alguma_parte_sem_projecao(&i.triangulos, t, &pecas.corte, projetar) {
                fora.extend(pecas.alvos.grupos.de_cima(i.grupo));
            }
            let polys = partes_projetadas(&i.triangulos);
            let acertou = if janela {
                !polys.is_empty() && polys.iter().all(|poly| poly.iter().all(|p| dentro(*p, &r)))
            } else {
                polys.iter().any(|poly| poligono_toca(poly, &r))
            };
            if acertou {
                achados.push(AlvoRef::Instancia(i.id));
            } else if janela {
                let fica = i.triangulos.iter().any(|tri| {
                    let mundo = tri.map(|q| inferencia::mundo_de_metros(t, q));
                    !partes_que_ficam(mundo, &pecas.corte).is_empty()
                });
                if fica {
                    fora.extend(pecas.alvos.grupos.de_cima(i.grupo));
                }
            }
        }
        // Com grupo aberto, a caixa não troca peça por `Grupo(P)`: pega as peças de P uma a uma (G4a).
        let achados = if self.grupo_em_edicao().is_none() {
            super::grupos_livres::trocar_por_grupos(&pecas.alvos, achados, &fora, janela)
        } else {
            achados
        };
        let achados: Vec<AlvoRef> = match self.grupo_em_edicao() {
            Some(p) => achados
                .into_iter()
                .filter(|a| {
                    !matches!(a, AlvoRef::Grupo(_)) && pecas.alvos.grupo_de_cima(*a) == Some(p)
                })
                .collect(),
            None => achados,
        };
        self.aplicar_escolha(achados, ModoSelecao::dos_modificadores(mods));
    }

    /// Esquece a captura guardada e a conta das superfícies completas: o grupo abriu ou fechou.
    pub(crate) fn esquecer_contas_do_grupo(&mut self) {
        let Some(e) = self.edicao_livre.as_mut() else {
            return;
        };
        e.captura = None;
        e.chave_da_captura = None;
        e.superficies_completas_de = None;
    }

    /// O cursor andou sobre a vista no modo: guarda a captura (a marca no cursor). Com a fita, a captura é da
    /// inferência e a referência observa uma ponta ou meio. Com a Selecionar, é a mesma conta do clique
    /// (`escolha::escolher_com_regra`): a marca mostra o que o clique pega, e só aparece sobre alvo do objeto.
    /// Com outra ferramenta não há marca.
    pub(crate) fn mover_na_edicao_livre(&mut self, pos: (f64, f64)) {
        self.mover_aviso_do_puxar();
        let ferramenta = self.ferramenta;
        let regra = self.regra_de_grupo();
        let Some(estado) = self.edicao_livre.as_ref().map(|e| e.inferencia) else {
            return;
        };
        let mut sob_cursor = None;
        let mut alvos_do_puxar = None;
        let mut sob_do_mover = None;
        let mut alvos_do_mover = None;
        let (captura, chave) = match ferramenta {
            Ferramenta::Selecionar
            | Ferramenta::FitaMetrica
            | Ferramenta::Linha
            | Ferramenta::Retangulo
            | Ferramenta::Circulo
            | Ferramenta::Puxar
            | Ferramenta::Offset => {
                let Some(pecas) = self.pecas_da_edicao() else {
                    return;
                };
                let captura = if ferramenta == Ferramenta::Selecionar {
                    escolha::escolher_com_regra(&pecas.contexto(), regra, pos).1
                } else {
                    inferencia::capturar(&pecas.contexto(), &estado, pos)
                };
                if matches!(ferramenta, Ferramenta::Puxar | Ferramenta::Offset) {
                    sob_cursor = match super::puxar_livre::face_do_clique(&pecas, regra, pos) {
                        super::puxar_livre::FaceDoClique::Pega(f, _) => Some(f),
                        _ => None,
                    };
                    alvos_do_puxar = Some(Arc::clone(&pecas.alvos));
                }
                (
                    captura,
                    Some(ChaveDaCaptura::de(ferramenta, &pecas, &estado)),
                )
            }
            Ferramenta::Mover | Ferramenta::Girar | Ferramenta::Escala => {
                let Some(pecas) = self.pecas_da_edicao() else {
                    return;
                };
                let captura = inferencia::capturar(&pecas.contexto(), &estado, pos);
                // Sem nada escolhido nem pegada, a marca mostra o que o clique pegaria (a mesma conta do Selecionar).
                let sem_escolha = self
                    .edicao_livre
                    .as_ref()
                    .is_some_and(|e| e.escolhidos.is_empty() && e.transformar.pegada.is_none());
                if sem_escolha {
                    sob_do_mover = Some(super::transformar_livre::sob_o_cursor(&pecas, regra, pos));
                }
                alvos_do_mover = Some(Arc::clone(&pecas.alvos));
                (
                    captura,
                    Some(ChaveDaCaptura::de(ferramenta, &pecas, &estado)),
                )
            }
            _ => (None, None),
        };
        if let Some(e) = self.edicao_livre.as_mut() {
            if ferramenta == Ferramenta::FitaMetrica
                && let Some(c) = captura.as_ref()
            {
                e.inferencia.observar(c);
            }
            e.captura = captura;
            e.cursor = Some(pos);
            e.chave_da_captura = chave;
            if ferramenta.e_de_transformacao() {
                e.transformar.alvos = alvos_do_mover;
                e.transformar.sob_o_cursor = sob_do_mover.unwrap_or_default();
            }
            if let Some(alvos) = alvos_do_puxar {
                if ferramenta == Ferramenta::Offset {
                    e.offset.alvos = Some(alvos);
                    e.offset.sob_cursor = if e.offset.pegada.is_none() {
                        sob_cursor
                    } else {
                        None
                    };
                } else {
                    e.puxar.alvos = Some(alvos);
                    e.puxar.sob_cursor = if e.puxar.pegada.is_none() {
                        sob_cursor
                    } else {
                        None
                    };
                }
            }
        }
        self.atualizar_previa_do_desenho();
    }

    /// Refaz a captura a partir do cursor guardado, se a vista, o corte, a posição do objeto, a geometria ou a medida
    /// (trava, ponto inicial) mudaram desde a última conta. Sem cursor (o modo acabou de abrir), não faz nada. Chamada
    /// antes de usar a captura: a marca, o clique da fita e o Enter da caixa de medidas.
    pub(crate) fn garantir_captura(&mut self) {
        let Some(pos) = self.edicao_livre.as_ref().and_then(|e| e.cursor) else {
            return;
        };
        let Some(estado) = self.edicao_livre.as_ref().map(|e| e.inferencia) else {
            return;
        };
        let Some(pecas) = self.pecas_da_edicao() else {
            return;
        };
        let atual = ChaveDaCaptura::de(self.ferramenta, &pecas, &estado);
        let vale = self
            .edicao_livre
            .as_ref()
            .and_then(|e| e.chave_da_captura.as_ref())
            .is_some_and(|c| *c == atual);
        if !vale {
            self.mover_na_edicao_livre(pos);
        }
    }

    /// Onde a marca do cursor vai na vista: a captura guardada, projetada com a câmera **atual** (a marca acompanha
    /// o ponto quando a câmera muda), em pixels físicos. `None` sem captura, ou se o ponto está fora da vista, atrás
    /// da câmera ou além dos planos.
    pub fn marca_da_edicao_livre(&mut self) -> Option<(Captura, (f64, f64))> {
        self.garantir_captura();
        let captura = *self.captura_livre()?;
        let (w, h) = self.viewport;
        let camera = self.camera_vista();
        let projetado = camera.projetar(captura.ponto, w, h)?;
        no_quadro(projetado, w, h).then_some((captura, (projetado.0, projetado.1)))
    }

    /// Alterna a trava de um eixo do objeto (seta). A mesma seta de novo solta. Sem modo aberto, não faz nada.
    pub fn alternar_trava_na_edicao(&mut self, eixo: EixoMundo) {
        self.mensagem.clear();
        // O puxar anda na normal da face: a trava de eixo não entra nele (as setas não fazem nada ali).
        if matches!(self.ferramenta, Ferramenta::Puxar | Ferramenta::Offset) {
            return;
        }
        if let Some(e) = self.edicao_livre.as_mut() {
            e.inferencia.trava = if e.inferencia.trava == Some(eixo) {
                None
            } else {
                Some(eixo)
            };
        }
        self.garantir_captura();
    }

    /// Solta a trava de eixo, se houver (seta para baixo, ou a primeira camada do Esc).
    pub fn soltar_trava_na_edicao(&mut self) {
        self.mensagem.clear();
        if let Some(e) = self.edicao_livre.as_mut() {
            e.inferencia.trava = None;
        }
        self.garantir_captura();
    }

    /// Guarda no modelo em edição uma linha-guia (com `direcao`, no mundo) ou um ponto-guia (sem ela), num passo
    /// "Linha-guia". Devolve o aviso para quem usa, ou `None` quando não há o que avisar (inclusive se a guia já existia).
    /// Em só leitura não chama `gravar_acao_livre`: a medida segue, sem guia e sem erro.
    fn guardar_guia_livre(&mut self, ponto: V3, direcao: Option<V3>) -> Option<String> {
        if self.somente_leitura {
            return None;
        }
        let Some(objeto) = self.editando_livre() else {
            return Some("Não há modelo em edição: a guia não foi guardada.".to_owned());
        };
        let Some(pecas) = self.pecas_da_edicao() else {
            return Some("Não há malha do modelo em edição: a guia não foi guardada.".to_owned());
        };
        let t = pecas.transformacao;
        let p = inferencia::ponto_objeto_de_mundo(&t, ponto);
        let resultado = match direcao {
            Some(d) => {
                let d = normalizar(t.inversa().aplicar_vetor(d));
                let d = DVec3::new(d[0], d[1], d[2]);
                self.gravar_acao_livre(objeto, "Linha-guia", |m| {
                    criar_linha_guia(m, p, d).map_err(texto_do_erro_de_guia)
                })
            }
            None => self.gravar_acao_livre(objeto, "Linha-guia", |m| {
                criar_ponto_guia(m, p).map_err(texto_do_erro_de_guia)
            }),
        };
        match resultado {
            Ok(_) => None,
            Err(erro) => Some(erro.to_string()),
        }
    }

    /// Clique da fita no modo. O primeiro marca o ponto inicial e, numa aresta ou numa linha-guia, a direção da reta. O
    /// segundo fecha a medida: se é da reta, a distância é a que há entre as duas retas paralelas e a guia sai por P;
    /// se é de ponto, a medida é a de sempre e a guia (um ponto-guia) sai no fim, salvo nas pontas e nos pontos-guia
    /// que o cursor marca sem projeção.
    pub(crate) fn fita_clicar_na_edicao(&mut self) {
        self.garantir_captura();
        let Some(c) = self.edicao_livre.as_ref().and_then(|e| e.captura) else {
            return;
        };
        let primeiro = self
            .edicao_livre
            .as_ref()
            .is_some_and(|e| e.inferencia.ponto_inicial.is_none());
        let da_reta = if primeiro {
            self.pecas_da_edicao().and_then(|p| direcao_da_reta(&p, &c))
        } else {
            None
        };
        let dir_reta = self.direcao_da_medida();
        let Some(e) = self.edicao_livre.as_mut() else {
            return;
        };
        e.inferencia.observar(&c);
        let Some(inicio) = e.inferencia.ponto_inicial else {
            e.inferencia.ponto_inicial = Some(c.ponto);
            e.direcao_da_trena = da_reta;
            e.caixa.limpar();
            // A guia da medida anterior não fica no rodapé (N6).
            self.mensagem.clear();
            return;
        };
        // Medida da reta primeiro: dois cliques no mesmo lugar da aresta dão a linha-guia sobre ela, não o aviso abaixo.
        if let Some(d) = dir_reta {
            self.fechar_medida_da_reta(inicio, d, c.ponto);
            return;
        }
        // O segundo clique no mesmo ponto não fecha uma medida de zero: a medida segue, à espera de outro ponto.
        if distancia(inicio, c.ponto) < 1e-6 {
            self.mensagem = "O segundo ponto é o mesmo do primeiro: escolha outro.".to_owned();
            return;
        }
        let medida = Medicao {
            inicio,
            fim: c.ponto,
            distancia: distancia(inicio, c.ponto),
            digitada: false,
        };
        self.fechar_medida_na_edicao();
        // Numa ponta, numa origem ou num ponto-guia que o cursor marca sem projeção, o ponto já está ali: não cria outro.
        let ja_e_ponto = matches!(
            c.tipo,
            TipoCaptura::Ponta | TipoCaptura::Origem | TipoCaptura::PontoGuia
        ) && !c.projetada;
        let aviso = if ja_e_ponto {
            None
        } else {
            self.guardar_guia_livre(c.ponto, None)
        };
        self.mensagem = mensagem_da_medida(&medida, aviso);
        self.guias.push(medida);
    }

    /// O segundo clique de uma medida da reta (`d` é a direção dela, `inicio` o primeiro ponto, `ponto` o do cursor). A
    /// distância é a perpendicular entre as duas retas; a guia sai por `ponto` com a direção `d`. Quase sobre a própria
    /// aresta (menos de `LIMITE_DA_RETA_SOBRE_A_ARESTA_MM`), a guia sai por `inicio` e não há medida.
    fn fechar_medida_da_reta(&mut self, inicio: V3, d: V3, ponto: V3) {
        let w = perpendicular_a_reta(inicio, d, ponto);
        let tamanho = dot(w, w).sqrt();
        if tamanho < LIMITE_DA_RETA_SOBRE_A_ARESTA_MM {
            if self.somente_leitura {
                self.mensagem = "Esse ponto fica sobre a própria aresta: escolha outro, ou comece numa ponta para medir ao longo dela.".to_owned();
                return;
            }
            let aviso = self.guardar_guia_livre(inicio, Some(d));
            self.mensagem = aviso.unwrap_or_else(|| "Linha-guia sobre a aresta.".to_owned());
            self.fechar_medida_na_edicao();
            return;
        }
        let medida = Medicao {
            inicio: subtrair(ponto, w),
            fim: ponto,
            distancia: tamanho,
            digitada: false,
        };
        let aviso = self.guardar_guia_livre(ponto, Some(d));
        self.mensagem = mensagem_da_medida(&medida, aviso);
        self.guias.push(medida);
        self.fechar_medida_na_edicao();
    }

    /// Fecha a medida em andamento: o ponto inicial, a trava, a referência, a caixa e a direção da reta.
    fn fechar_medida_na_edicao(&mut self) {
        if let Some(e) = self.edicao_livre.as_mut() {
            e.inferencia.ponto_inicial = None;
            e.inferencia.trava = None;
            e.inferencia.referencia = None;
            e.caixa.limpar();
            e.direcao_da_trena = None;
        }
    }

    /// Digitação na caixa de medidas do rodapé (no modo, sem clicar antes).
    pub(crate) fn fita_digitar_na_edicao(&mut self, c: char) {
        self.soltar_aviso_do_puxar();
        if let Some(e) = self.edicao_livre.as_mut() {
            e.caixa.digitar(c);
        }
        self.atualizar_previa_do_desenho();
    }

    pub(crate) fn fita_apagar_na_edicao(&mut self) {
        self.soltar_aviso_do_puxar();
        if let Some(e) = self.edicao_livre.as_mut() {
            e.caixa.apagar();
        }
        self.atualizar_previa_do_desenho();
    }

    pub(crate) fn fita_definir_texto_na_edicao(&mut self, texto: &str) {
        self.soltar_aviso_do_puxar();
        if let Some(e) = self.edicao_livre.as_mut() {
            e.caixa.definir(texto);
        }
        self.atualizar_previa_do_desenho();
    }

    /// Enter na caixa de medidas do modo: aplica o valor digitado a partir do ponto inicial, na direção da trava
    /// (no sentido do cursor) ou na direção do cursor. Numa medida da reta, a direção é a perpendicular à reta.
    pub(crate) fn fita_enter_na_edicao(&mut self) -> Result<Medicao, ErroFita> {
        let resultado = self.aplicar_medida_na_edicao();
        if let Err(erro) = &resultado {
            self.mensagem =
                if matches!(erro, ErroFita::SemDirecao) && self.direcao_da_medida().is_some() {
                    "Aponte para o lado da aresta antes de digitar a medida.".to_owned()
                } else {
                    erro.to_string()
                };
        }
        resultado
    }

    fn aplicar_medida_na_edicao(&mut self) -> Result<Medicao, ErroFita> {
        self.garantir_captura();
        let pecas = self.pecas_da_edicao().ok_or(ErroFita::SemPontoInicial)?;
        let reta = self.direcao_da_medida();
        let e = self
            .edicao_livre
            .as_mut()
            .ok_or(ErroFita::SemPontoInicial)?;
        let inicio = e
            .inferencia
            .ponto_inicial
            .ok_or(ErroFita::SemPontoInicial)?;
        let direcao = match (reta, e.inferencia.trava) {
            // Medida da reta com trava: a parte do eixo perpendicular à reta, no sentido do cursor na tela. Eixo quase
            // paralelo à reta (menos de `ANGULO_MINIMO_DA_TRAVA_GRAUS`) não tem esse lado.
            (Some(d), Some(eixo)) => {
                let e_eixo = inferencia::direcao_do_eixo(&pecas.transformacao, eixo);
                if dot(e_eixo, d).abs() > ANGULO_MINIMO_DA_TRAVA_GRAUS.to_radians().cos() {
                    return Err(ErroFita::SemDirecao);
                }
                let cursor = e.cursor.ok_or(ErroFita::SemDirecao)?;
                let perp = normalizar(perpendicular_a_reta([0.0; 3], d, e_eixo));
                let sentido = sentido_do_eixo_na_tela(&pecas, inicio, perp, cursor)
                    .ok_or(ErroFita::SemDirecao)?;
                escalar(perp, sentido)
            }
            // Medida da reta sem trava: a perpendicular do cursor à reta. Quase sobre a reta, não há lado.
            (Some(d), None) => {
                let c = e.captura.ok_or(ErroFita::SemDirecao)?;
                let w = perpendicular_a_reta(inicio, d, c.ponto);
                if dot(w, w).sqrt() < LIMITE_DA_RETA_SOBRE_A_ARESTA_MM {
                    return Err(ErroFita::SemDirecao);
                }
                normalizar(w)
            }
            (None, Some(eixo)) => {
                // O sentido vem do cursor na tela, nunca da projeção (que pode cair no próprio ponto inicial).
                let d = inferencia::direcao_do_eixo(&pecas.transformacao, eixo);
                let cursor = e.cursor.ok_or(ErroFita::SemDirecao)?;
                let sentido = sentido_do_eixo_na_tela(&pecas, inicio, d, cursor)
                    .ok_or(ErroFita::SemDirecao)?;
                [d[0] * sentido, d[1] * sentido, d[2] * sentido]
            }
            (None, None) => {
                let c = e.captura.ok_or(ErroFita::SemDirecao)?;
                let v = subtrair(c.ponto, inicio);
                if distancia(inicio, c.ponto) <= 1e-9 {
                    return Err(ErroFita::SemDirecao);
                }
                normalizar(v)
            }
        };
        let fim = e
            .caixa
            .confirmar(inicio, direcao)
            .map_err(|erro| match erro {
                ErroCaixa::SemPontoInicial => ErroFita::SemPontoInicial,
                ErroCaixa::SemDirecao => ErroFita::SemDirecao,
                ErroCaixa::Medida(m) => ErroFita::Medida(m),
            })?;
        let medida = Medicao {
            inicio,
            fim,
            distancia: distancia(inicio, fim),
            digitada: true,
        };
        self.fechar_medida_na_edicao();
        // Com medida da reta, a guia sai por `fim` na direção dela; sem ela, é um ponto-guia em `fim`.
        let aviso = self.guardar_guia_livre(fim, reta);
        self.mensagem = mensagem_da_medida(&medida, aviso);
        self.guias.push(medida);
        Ok(medida)
    }

    /// Esc no modo, em camadas: trava; medida em andamento (o ponto inicial e a caixa); a fita; a escolha; e por
    /// fim sai do modo.
    pub fn esc_na_edicao_livre(&mut self) {
        // Esc com o botão da borracha apertado cancela o arrasto (B5), antes de qualquer outra camada.
        if self
            .edicao_livre
            .as_ref()
            .is_some_and(|e| e.borracha.arrastando)
        {
            self.cancelar_borracha();
            return;
        }
        // Com uma ferramenta de câmera (orbitar, panorâmica, zoom), o Esc volta para Selecionar e é só essa camada (M5),
        // como fora do modo.
        if self.ferramenta.e_de_camera() {
            self.definir_ferramenta(Ferramenta::Selecionar);
            return;
        }
        let Some(e) = self.edicao_livre.as_mut() else {
            return;
        };
        // Com o botão apertado no Mover, no Girar ou na Escala, o Esc cancela a operação inteira, como o da borracha. Por
        // camadas ele tiraria só a trava (ou o número), e o soltar gravaria o que a pessoa acabou de cancelar. O
        // `arrasto_do_mover` fica: é ele que faz o soltar não marcar outro ponto.
        if e.arrasto_do_mover && e.transformar.pegada.is_some() {
            e.inferencia = Default::default();
            e.desenho = Default::default();
            e.transformar = Default::default();
            e.caixa.limpar();
            self.mensagem.clear();
            return;
        }
        if e.inferencia.trava.is_some() {
            e.inferencia.trava = None;
        } else if !e.caixa.vazia() {
            // B3: com número na caixa, a primeira tecla só limpa a caixa; a face pega (ou o início) sai na seguinte.
            e.caixa.limpar();
            self.atualizar_previa_do_desenho();
        } else if e.inferencia.ponto_inicial.is_some()
            || e.desenho.inicio.is_some()
            || e.puxar.pegada.is_some()
            || e.offset.pegada.is_some()
            || e.transformar.pegada.is_some()
        {
            // O aviso de recusa do puxar sai com a face (item 8): o segundo Esc o tira da faixa na hora.
            let soltou_a_face = e.puxar.pegada.is_some()
                || e.offset.pegada.is_some()
                || e.transformar.pegada.is_some();
            e.inferencia.ponto_inicial = None;
            e.inferencia.referencia = None;
            e.desenho = Default::default();
            e.puxar.pegada = None;
            e.offset.pegada = None;
            e.transformar = Default::default();
            e.offset.recusado = false;
            e.puxar.cabe_menor = false;
            e.caixa.limpar();
            if soltou_a_face {
                self.mensagem.clear();
            }
        } else if self.ferramenta == Ferramenta::FitaMetrica || self.ferramenta.e_de_desenho() {
            self.definir_ferramenta(Ferramenta::Selecionar);
        } else if !e.escolhidos.is_empty() {
            e.escolhidos.clear();
        } else if self.grupo_em_edicao().is_some() {
            // Com grupo aberto, o Esc fecha antes de sair (G4a): a escolha fica `{Grupo(P)}`.
            self.fechar_grupo();
        } else {
            self.sair_da_edicao_livre();
        }
    }

    /// O que dizer no rodapé com uma ferramenta de desenho (a linha tem o texto do passo da medida, então só o início
    /// dela sai daqui). `None` para as outras ferramentas.
    fn texto_do_passo_de_desenho(&self, e: &EdicaoLivre) -> Option<String> {
        if self.ferramenta == Ferramenta::Puxar {
            return Some(self.texto_do_passo_do_puxar());
        }
        if self.ferramenta == Ferramenta::Offset {
            return Some(self.texto_do_passo_do_offset());
        }
        if self.ferramenta.e_de_transformacao() {
            return Some(self.texto_do_passo_da_transformacao());
        }
        if self.ferramenta == Ferramenta::Pintar {
            return Some(self.texto_do_passo_do_pintar().to_owned());
        }
        let comeco = e.desenho.inicio.is_some();
        let texto = match self.ferramenta {
            // Antes do primeiro ponto, o rodapé só pede o ponto: a medida digitada é do passo seguinte (o Enter a
            // recusaria aqui, ver `enter_de_desenho`).
            Ferramenta::Linha if !comeco => "Clique no primeiro ponto da linha. Esc sai.",
            Ferramenta::Retangulo if !comeco => "Clique no primeiro canto.",
            Ferramenta::Retangulo => {
                "Clique no canto oposto, ou digite 600;400 e Enter. Esc volta."
            }
            Ferramenta::Circulo if !comeco => {
                "Clique no centro. Ou digite 32l e Enter para mudar os lados."
            }
            Ferramenta::Circulo => "Clique no raio, ou digite o raio e Enter. Esc volta.",
            Ferramenta::Borracha => {
                "Clique numa aresta ou numa linha-guia para apagá-la, ou aperte e arraste. Delete apaga o escolhido. Esc sai."
            }
            _ => return None,
        };
        // Com o início, o rodapé diz as medidas correntes da forma (B4); sem ele, o número de lados do círculo.
        let corrente = match (comeco, e.desenho.medidas.as_deref()) {
            (true, Some(medidas)) => format!("{medidas}. "),
            _ => String::new(),
        };
        Some(match self.ferramenta {
            Ferramenta::Circulo if !comeco => {
                format!("{corrente}{texto} Lados: {}.", self.lados_do_circulo)
            }
            _ => format!("{corrente}{texto}"),
        })
    }

    /// Põe o modo em dia com o projeto: sai se o objeto sumiu ou não abre mais, e tira da escolha o que não existe
    /// mais na geometria. Chamada depois de refazer as malhas, e depois de desfazer e refazer.
    pub(crate) fn sincronizar_edicao_livre(&mut self) {
        let Some(objeto) = self.editando_livre() else {
            return;
        };
        let existe = self.projeto.modelos_livres().obter(objeto).is_some();
        let alvos = self
            .malhas_livres
            .get(&objeto)
            .map(|m| Arc::clone(&m.alvos));
        let mut sumiu_o_aberto = false;
        match (existe, alvos) {
            (true, Some(alvos)) => {
                if let Some(e) = self.edicao_livre.as_mut() {
                    e.escolhidos.retain(|a| alvos.contem(*a));
                    // Uma face que sobrou leva a superfície dela, como no clique: o desfazer e o refazer não deixam
                    // uma faixa só. Esta função roda a cada movimento do mouse: a conta só se refaz quando a geometria
                    // mudou (o `Arc` é outro), senão um cilindro de 360 lados custava a cada movimento.
                    let ja_completada = e
                        .superficies_completas_de
                        .as_ref()
                        .is_some_and(|a| Arc::ptr_eq(a, &alvos));
                    if !ja_completada {
                        let faces: Vec<u32> = e
                            .escolhidos
                            .iter()
                            .filter_map(|a| match a {
                                AlvoRef::Face(f) => Some(*f),
                                _ => None,
                            })
                            .collect();
                        // Uma superfície monta uma vez: as outras faces dela já estão em `vistas`.
                        let mut vistas: BTreeSet<u32> = BTreeSet::new();
                        for f in faces {
                            if vistas.contains(&f) {
                                continue;
                            }
                            for g in alvos.superficie(f) {
                                vistas.insert(g);
                                e.escolhidos.insert(AlvoRef::Face(g));
                            }
                        }
                        // A escolha vai para o grupo de cima (`Grupo(P)`), como no clique. Só aqui: a conta roda
                        // quando a geometria mudou.
                        // O grupo aberto entra na conta; se ela o tira (P sumiu), a sessão sai do grupo abaixo.
                        let (aberto, escolhidos) =
                            normalizar_escolha(&alvos, e.grupo_em_edicao, &e.escolhidos);
                        sumiu_o_aberto = e.grupo_em_edicao.is_some() && aberto.is_none();
                        e.escolhidos = escolhidos;
                        e.superficies_completas_de = Some(Arc::clone(&alvos));
                    }
                    // O puxar guarda a face e os limites da geometria em que foi pego: uma malha nova larga o estado.
                    if e.puxar
                        .alvos
                        .as_ref()
                        .is_some_and(|a| !Arc::ptr_eq(a, &alvos))
                    {
                        e.puxar = Default::default();
                    }
                    if e.offset
                        .alvos
                        .as_ref()
                        .is_some_and(|a| !Arc::ptr_eq(a, &alvos))
                    {
                        e.offset = Default::default();
                    }
                    // O Mover guarda a geometria em que pegou: uma malha nova larga a pegada (e a escolha temporária).
                    if e.transformar
                        .alvos
                        .as_ref()
                        .is_some_and(|a| !Arc::ptr_eq(a, &alvos))
                    {
                        let tinha_pegada = e.transformar.pegada.is_some();
                        e.transformar = Default::default();
                        if tinha_pegada {
                            e.inferencia.ponto_inicial = None;
                            e.desenho = Default::default();
                        }
                    }
                }
            }
            // O objeto sumiu: o modo fecha sem tirar nada (não há o que apagar).
            _ => self.fechar_modo(),
        }
        if sumiu_o_aberto {
            self.largar_operacoes();
            if let Some(e) = self.edicao_livre.as_mut() {
                e.grupo_em_edicao = None;
            }
        }
    }

    /// A trava de eixo do modo (seta), se houver.
    pub fn trava_livre(&self) -> Option<EixoMundo> {
        self.edicao_livre.as_ref()?.inferencia.trava
    }

    /// A medida em andamento no modo, da ponta inicial ao ponto capturado. Na cor do eixo (vermelho X, verde Y, azul Z)
    /// quando ela anda numa direção de eixo: travada, ou alinhada a um eixo do objeto. Senão, na cor da fita. `None`
    /// fora da fita, sem ponto inicial ou sem captura.
    pub fn linha_da_medida_livre(&self) -> Option<vista3d::Linha3d> {
        let e = self.edicao_livre.as_ref()?;
        if self.ferramenta != Ferramenta::FitaMetrica && self.ferramenta != Ferramenta::Linha {
            return None;
        }
        let inicio = e.inferencia.ponto_inicial?;
        let p = e.captura.as_ref()?.ponto;
        // Medida da reta: o trecho é a perpendicular entre as duas retas, de P - w a P (a distância que a medida mostra).
        let (a, b) = match self.direcao_da_medida() {
            Some(d) => (subtrair(p, perpendicular_a_reta(inicio, d, p)), p),
            None => (inicio, p),
        };
        let cor = match self.eixo_da_medida_livre(a, b) {
            Some(eixo) => eixo.cor(),
            None => [20, 90, 220, 255],
        };
        Some(vista3d::Linha3d { a, b, cor })
    }

    /// A reta que a guia da Trena vai ter se o clique for agora: por P, na direção da reta medida, com
    /// `METADE_DA_LINHA_GUIA_M` (em mm, 20 000) para cada lado. Só existe com a medida da reta e uma captura; em só
    /// leitura, não há guia para prever.
    pub fn linha_da_guia_futura(&self) -> Option<vista3d::Linha3d> {
        if self.somente_leitura {
            return None;
        }
        let d = self.direcao_da_medida()?;
        let p = self.captura_livre()?.ponto;
        let meia = METADE_DA_LINHA_GUIA_M * 1000.0;
        Some(vista3d::Linha3d {
            a: subtrair(p, escalar(d, meia)),
            b: somar(p, escalar(d, meia)),
            cor: super::puxar_livre::COR_DA_PREVIA,
        })
    }

    /// O eixo do objeto em que a medida de `a` a `b` anda: a trava, ou a direção de um dos eixos do objeto quando `b`
    /// está alinhado com `a` numa delas. `None` se não anda em eixo nenhum.
    fn eixo_da_medida_livre(&self, a: V3, b: V3) -> Option<EixoMundo> {
        let e = self.edicao_livre.as_ref()?;
        // Na medida da reta, o trecho é a perpendicular a ela: com a trava e uma reta inclinada, ele não anda no eixo.
        if let Some(eixo) = e.inferencia.trava
            && self.direcao_da_medida().is_none()
        {
            return Some(eixo);
        }
        let objeto = self.editando_livre()?;
        let o = self.projeto.modelos_livres().obter(objeto)?;
        let t = vista3d::cena::posicao_do_modelo_livre(&self.projeto, o);
        let n = distancia(a, b);
        if n < 1e-6 {
            return None;
        }
        let u = escalar(subtrair(b, a), 1.0 / n);
        EixoMundo::TODOS
            .into_iter()
            .find(|eixo| dot(u, inferencia::direcao_do_eixo(&t, *eixo)).abs() > 1.0 - 1e-9)
    }

    /// Se o modelo em edição tem linha-guia ou ponto-guia gravado. Lê os alvos já prontos (`atualizar_malhas_livres`
    /// refaz só as malhas que mudaram), sem abrir o modelo a cada chamada. `false` se o modelo não abre ou não existe.
    fn modelo_tem_guias(&mut self, objeto: Id<ObjetoLivre>) -> bool {
        self.atualizar_malhas_livres();
        self.malhas_livres
            .get(&objeto)
            .is_some_and(|m| !m.alvos.guias.is_empty())
    }

    /// Se o botão "Apagar guias" fica habilitado: dentro do modo, com medida de guia na sessão, ou com guia gravada no
    /// modelo que o projeto pode apagar (fora de só leitura). Fora do modo, `false`.
    pub fn tem_guias_livres(&mut self) -> bool {
        let Some(objeto) = self.editando_livre() else {
            return false;
        };
        !self.guias.is_empty() || (!self.somente_leitura && self.modelo_tem_guias(objeto))
    }

    /// O comando "Apagar guias": tira do modelo em edição todas as linhas-guia e pontos-guia, num passo, e as medidas da
    /// sessão. Sem modo aberto, não faz nada. A medida em andamento não muda. Em só leitura, o modelo não é mexido: as
    /// medidas saem, e a frase diz que as guias dele ficam.
    pub fn apagar_guias_livres(&mut self) {
        let Some(objeto) = self.editando_livre() else {
            return;
        };
        self.mensagem.clear();
        self.limpar_guias();
        if self.somente_leitura {
            if self.modelo_tem_guias(objeto) {
                self.mensagem =
                    "Projeto só para leitura: as linhas-guia do modelo ficam.".to_owned();
            }
            return;
        }
        if let Err(erro) = self.gravar_acao_livre(objeto, "Apagar guias", |m| {
            modelo_livre::guias::apagar_todas_as_guias(m)
                .map(|n| (n, n > 0))
                .map_err(texto_do_erro_de_guia)
        }) {
            self.mensagem = erro.to_string();
        }
    }

    /// A linha pontilhada da referência até a medida em andamento, quando a captura é um alinhado (ela anda na reta
    /// que passa pela referência). Vazia nos outros casos.
    pub fn linha_de_referencia_livre(&self) -> Vec<vista3d::Linha3d> {
        let Some(e) = self.edicao_livre.as_ref() else {
            return Vec::new();
        };
        let (Some(c), Some(r)) = (e.captura, e.inferencia.referencia) else {
            return Vec::new();
        };
        if self.ferramenta != Ferramenta::FitaMetrica
            || c.tipo != inferencia::TipoCaptura::Alinhado
            || e.inferencia.ponto_inicial.is_none()
        {
            return Vec::new();
        }
        vista3d::linha_tracejada(r, c.ponto, [200, 80, 200, 255])
    }

    /// A caixa tracejada em volta do objeto em edição, nos eixos **dele** (girado, a caixa gira com ele). Os 8
    /// cantos saem dos vértices do objeto, no sistema do objeto, e passam pela transformação. Vazia fora do modo.
    pub fn caixa_tracejada_da_edicao(&self) -> Vec<vista3d::Linha3d> {
        let Some(objeto) = self.editando_livre() else {
            return Vec::new();
        };
        let (Some(malha), Some(o)) = (
            self.malhas_livres.get(&objeto),
            self.projeto.modelos_livres().obter(objeto),
        ) else {
            return Vec::new();
        };
        let mut min = [f64::INFINITY; 3];
        let mut max = [f64::NEG_INFINITY; 3];
        for v in &malha.alvos.vertices {
            for (k, c) in [v.ponto.x, v.ponto.y, v.ponto.z].into_iter().enumerate() {
                min[k] = min[k].min(c);
                max[k] = max[k].max(c);
            }
        }
        if min[0] > max[0] {
            return Vec::new();
        }
        // Com grupo aberto, a caixa é a de P (a geometria visível dele); sem ela, a do objeto (G4b).
        let caixa_de_p = self
            .edicao_livre
            .as_ref()
            .and_then(|e| e.grupo_em_edicao)
            .and_then(|p| malha.alvos.grupos.grupo(p))
            .and_then(|g| g.caixa);
        let (lo, hi, cor) = match caixa_de_p {
            Some((lo, hi)) => (lo, hi, COR_DO_GRUPO_ABERTO),
            None => (
                DVec3::new(min[0], min[1], min[2]),
                DVec3::new(max[0], max[1], max[2]),
                COR_CAIXA_DA_EDICAO,
            ),
        };
        let t = vista3d::cena::posicao_do_modelo_livre(&self.projeto, o);
        let cantos = cantos_no_mundo(&t, lo, hi);
        vista3d::linhas_da_caixa_tracejada(&cantos, cor)
    }

    /// As linhas-guia e os pontos-guia do objeto em edição, para a vista (PR 1 do 2D, A5). Só com o objeto em edição e só
    /// as guias dele. Linha: uma reta de 20 m para cada lado do ponto, no mundo. Ponto: três marcas de 30 mm, cruzadas
    /// nele, nos eixos do objeto. Não entra na malha da cena (o corte 2D e a fita medem nela).
    pub fn linhas_das_guias(&self) -> Vec<vista3d::Linha3d> {
        let Some(objeto) = self.editando_livre() else {
            return Vec::new();
        };
        let (Some(malha), Some(o)) = (
            self.malhas_livres.get(&objeto),
            self.projeto.modelos_livres().obter(objeto),
        ) else {
            return Vec::new();
        };
        let t = vista3d::cena::posicao_do_modelo_livre(&self.projeto, o);
        let eixos = inferencia::eixos_do_objeto(&t);
        // A guia que a borracha marca sai na cor dela; as outras, na da guia.
        let marcadas = self.edicao_livre.as_ref().map(|e| &e.borracha.guias);
        let cor_de = |id: u32| {
            if marcadas.is_some_and(|m| m.contains(&id)) {
                COR_DA_BORRACHA
            } else {
                COR_DA_GUIA
            }
        };
        let mut linhas = Vec::new();
        for g in &malha.alvos.guias {
            let cor = cor_de(g.id);
            match g.direcao {
                Some(d) => linhas.push(vista3d::Linha3d {
                    a: inferencia::mundo_de_metros(&t, g.ponto - d * METADE_DA_LINHA_GUIA_M),
                    b: inferencia::mundo_de_metros(&t, g.ponto + d * METADE_DA_LINHA_GUIA_M),
                    cor,
                }),
                None => {
                    let p = inferencia::mundo_de_metros(&t, g.ponto);
                    for e in eixos {
                        let meio = escalar(e, METADE_DA_MARCA_DO_PONTO_GUIA_MM);
                        linhas.push(vista3d::Linha3d {
                            a: subtrair(p, meio),
                            b: somar(p, meio),
                            cor,
                        });
                    }
                }
            }
        }
        linhas
    }

    /// Os destaques do que está escolhido no modo, para a vista 3D: a face em azul translúcido (o fundo aparece), a
    /// aresta em azul e mais grossa (uma faixa de 3 px na tela), a ponta com uma marca quadrada. As arestas que a
    /// borracha marca no arrasto saem na mesma faixa, em vermelho (`COR_DA_BORRACHA`), até o botão soltar. O corte
    /// tira o que ele retira. Vazio fora do modo ou sem escolha nem marca. Não mexe na malha da cena.
    ///
    /// A lista sai guardada entre quadros: só se refaz quando muda a escolha, as marcas da borracha, a câmera, o corte,
    /// a posição do objeto, a vista ou a geometria. Num quadro igual ao anterior, é só entregar o que já está pronto.
    pub fn destaques_livres(&mut self) -> Arc<Vec<vista3d::Destaque3d>> {
        // Com o realce da conversão, só ele aparece (a escolha do modo fica escondida até ele sair). Vale fora do modo.
        if let Some((objeto, faces)) = self.realce_da_conversao.clone() {
            let lista = self
                .pecas_do_objeto(objeto)
                .map(|pecas| montar_realce_da_conversao(&pecas, &faces))
                .unwrap_or_default();
            return Arc::new(lista);
        }
        // O realce da borda da chapa livre (E2): só aparece quando está posto e vale.
        if let Some(lista) = self.destaques_da_borda() {
            return Arc::new(lista);
        }
        // O realce do bloco do arquiteto escolhido (B3a-a3): só sem a edição livre aberta.
        if self.edicao_livre.is_none()
            && let Some(lista) = self.destaques_do_bloco()
        {
            return lista;
        }
        let puxar = self.face_do_puxar_destacada();
        let pegos = self.pegos_para_mover();
        let pintando = self.ferramenta == Ferramenta::Pintar;
        if self.edicao_livre.as_ref().is_none_or(|e| {
            e.escolhidos.is_empty()
                && e.borracha.marcadas.is_empty()
                && puxar.is_none()
                && pegos.is_empty()
        }) {
            return Arc::new(Vec::new());
        }
        let Some(pecas) = self.pecas_da_edicao() else {
            return Arc::new(Vec::new());
        };
        let Some(e) = self.edicao_livre.as_mut() else {
            return Arc::new(Vec::new());
        };
        // Com a pegada do Mover, o que se destaca é a pegada; senão, a escolha. Com Pintar, as faces escolhidas não se
        // destacam: o realce taparia a cor nova delas. O resto da escolha continua destacado.
        let so_nao_faces: BTreeSet<AlvoRef>;
        let destacados = if !pegos.is_empty() {
            &pegos
        } else if pintando {
            so_nao_faces = e
                .escolhidos
                .iter()
                .filter(|a| !matches!(a, AlvoRef::Face(_)))
                .copied()
                .collect();
            &so_nao_faces
        } else {
            &e.escolhidos
        };
        if let Some(c) = e.destaques.as_ref()
            && c.camera == pecas.camera
            && c.corte == pecas.corte
            && c.transformacao == pecas.transformacao
            && c.viewport == pecas.viewport
            && c.escala == pecas.escala
            && c.escolhidos == *destacados
            && c.marcadas == e.borracha.marcadas
            && c.puxar == puxar
            && Arc::ptr_eq(&c.alvos, &pecas.alvos)
        {
            return Arc::clone(&c.lista);
        }
        let lista = Arc::new(montar_destaques(
            &pecas,
            destacados,
            &e.borracha.marcadas,
            puxar,
        ));
        e.destaques = Some(CacheDosDestaques {
            camera: pecas.camera,
            corte: pecas.corte,
            transformacao: pecas.transformacao,
            viewport: pecas.viewport,
            escala: pecas.escala,
            escolhidos: destacados.clone(),
            marcadas: e.borracha.marcadas.clone(),
            puxar,
            alvos: Arc::clone(&pecas.alvos),
            lista: Arc::clone(&lista),
        });
        lista
    }

    /// O véu do grupo aberto (G8): o que é do mesmo objeto e está fora dele sai coberto por `COR_DO_VEU`, para se ver o
    /// que se edita. Lista vazia sem grupo aberto e no raio X (ali as faces não gravam profundidade e os véus se
    /// somariam). É só desenho: a malha, a captura e o projeto não mudam.
    ///
    /// Tem cache próprio e não depende da câmera, do viewport nem da escala: só se refaz quando muda o corte (o efetivo,
    /// ver abaixo), a posição, o grupo aberto ou a geometria.
    pub fn veu_livre(&mut self) -> Arc<Vec<vista3d::Destaque3d>> {
        if self.grupo_em_edicao().is_none() {
            return Arc::new(Vec::new());
        }
        // Antes de ler o grupo de novo: `pecas_da_edicao` fecha um grupo que sumiu.
        let Some(mut pecas) = self.pecas_da_edicao() else {
            return Arc::new(Vec::new());
        };
        // No Realista o corte não vale na tela (`corte_rel`, em `gpu.rs`), então o véu também não recorta. A chave
        // guarda o corte usado: ao trocar de modo, o véu se refaz.
        if self.modo_vista() == vista3d::ModoVista::Realista {
            pecas.corte = None;
        }
        let Some(aberto) = self
            .grupo_em_edicao()
            .filter(|_| self.modo_vista() != vista3d::ModoVista::RaioX)
        else {
            return Arc::new(Vec::new());
        };
        let Some(e) = self.edicao_livre.as_mut() else {
            return Arc::new(Vec::new());
        };
        if let Some(c) = e.veu.as_ref()
            && c.corte == pecas.corte
            && c.transformacao == pecas.transformacao
            && c.aberto == aberto
            && Arc::ptr_eq(&c.alvos, &pecas.alvos)
        {
            return Arc::clone(&c.lista);
        }
        let lista = Arc::new(montar_veu(&pecas, aberto));
        e.veu = Some(CacheDoVeu {
            corte: pecas.corte,
            transformacao: pecas.transformacao,
            aberto,
            alvos: Arc::clone(&pecas.alvos),
            lista: Arc::clone(&lista),
        });
        lista
    }

    /// A face que o puxar destaca: a pega, ou a que está sob o cursor antes do clique.
    fn face_do_puxar_destacada(&self) -> Option<u32> {
        self.edicao_livre.as_ref().and_then(|e| {
            e.puxar
                .pegada
                .as_ref()
                .map(|p| p.face)
                .or(e.puxar.sob_cursor)
                .or(e.offset.pegada.as_ref().map(|p| p.face))
                .or(e.offset.sob_cursor)
        })
    }

    /// O texto digitado na caixa de medidas do modo, ainda não aplicado (Enter aplica).
    pub fn caixa_de_medidas_livre(&self) -> Option<&str> {
        self.edicao_livre.as_ref().map(|e| e.caixa.texto())
    }

    /// O painel do modo (o que está escolhido, as medidas e a dica), se o modo está aberto. Só lê.
    pub fn painel_da_escolha(&self) -> Option<crate::painel_da_escolha::PainelDaEscolha> {
        let e = self.edicao_livre.as_ref()?;
        let malha = self.malhas_livres.get(&e.objeto)?;
        let mut guardado = e.painel.borrow_mut();
        if let Some(c) = guardado.as_ref()
            && Arc::ptr_eq(&c.alvos, &malha.alvos)
            && c.escolhidos == e.escolhidos
            && c.aberto == e.grupo_em_edicao
        {
            return Some(c.painel.clone());
        }
        let painel =
            crate::painel_da_escolha::painel(&malha.alvos, &e.escolhidos, e.grupo_em_edicao);
        *guardado = Some(CacheDoPainel {
            alvos: Arc::clone(&malha.alvos),
            escolhidos: e.escolhidos.clone(),
            aberto: e.grupo_em_edicao,
            painel: painel.clone(),
        });
        Some(painel)
    }
}

/// Os 8 cantos de uma caixa, de `min` a `max` em metros no sistema do objeto, passados para o mundo (mm) pela
/// transformação `t`. Bit 0 = X, bit 1 = Y, bit 2 = Z: a ordem que `linhas_da_caixa_tracejada` espera.
pub(crate) fn cantos_no_mundo(t: &Transformacao, min: DVec3, max: DVec3) -> [V3; 8] {
    std::array::from_fn(|i| {
        let p = DVec3::new(
            if i & 1 == 0 { min.x } else { max.x },
            if i & 2 == 0 { min.y } else { max.y },
            if i & 4 == 0 { min.z } else { max.z },
        );
        inferencia::mundo_de_metros(t, p)
    })
}

#[cfg(test)]
mod testes {
    use super::{direcao_ao_observador, no_quadro, perpendicular_a_reta};
    use crate::Sessao;
    use vista3d::matematica::{cruz, dot, escalar, normalizar, somar, subtrair};

    /// A perpendicular tira a parte da reta: p1 (200; 0; 0), d = X, p (350; 0; 400) dá (0; 0; 400).
    #[test]
    fn perpendicular_a_reta_tira_a_parte_ao_longo_dela() {
        let w = perpendicular_a_reta([200.0, 0.0, 0.0], [1.0, 0.0, 0.0], [350.0, 0.0, 400.0]);
        for (a, b) in w.iter().zip([0.0, 0.0, 400.0]) {
            assert!((a - b).abs() < 1e-9, "{w:?}");
        }
    }

    /// Um triângulo de 600 mm no plano `z` (metros): os cantos caem em (0; 0), (600; 0) e (0; 600) mm.
    fn triangulo_em(z: f64) -> [modelo_livre::DVec3; 3] {
        [
            modelo_livre::DVec3::new(0.0, 0.0, z),
            modelo_livre::DVec3::new(0.6, 0.0, z),
            modelo_livre::DVec3::new(0.0, 0.6, z),
        ]
    }

    #[test]
    fn alguma_parte_sem_projecao_triangulo_a_frente_nao_conta() {
        let t = modelo::Transformacao::identidade();
        assert!(!super::alguma_parte_sem_projecao(
            &[triangulo_em(0.0)],
            &t,
            &None,
            |_| Some((0.0, 0.0))
        ));
    }

    #[test]
    fn alguma_parte_sem_projecao_canto_sem_projecao_conta() {
        // O canto em y 600 mm não se projeta (como atrás da câmera).
        let t = modelo::Transformacao::identidade();
        assert!(super::alguma_parte_sem_projecao(
            &[triangulo_em(0.0)],
            &t,
            &None,
            |p| if p[1] > 500.0 { None } else { Some((0.0, 0.0)) }
        ));
    }

    #[test]
    fn alguma_parte_sem_projecao_do_lado_que_o_corte_retira_nao_conta() {
        // O corte em 300 mm mantém o lado de baixo: o triângulo em 600 mm some, e o canto sem projeção dele não conta.
        let t = modelo::Transformacao::identidade();
        let corte = Some(vista3d::PlanoDeCorte::horizontal(300.0));
        assert!(!super::alguma_parte_sem_projecao(
            &[triangulo_em(0.6)],
            &t,
            &corte,
            |p| if p[1] > 500.0 { None } else { Some((0.0, 0.0)) }
        ));
    }

    #[test]
    fn alguma_parte_sem_projecao_lista_vazia_nao_conta() {
        let t = modelo::Transformacao::identidade();
        assert!(!super::alguma_parte_sem_projecao(&[], &t, &None, |_| None));
    }

    /// Na paralela, `olho - ponto` sai da reta de visão quando o ponto está longe do eixo (com zoom, o olho fica a uma
    /// distância que não cobre o canto): o destaque iria para trás da face e sumia. A direção ao observador é o contrário
    /// da visão, igual para todo ponto. O teste põe o ponto a 0,9 da distância do olho, para fora do eixo.
    #[test]
    fn destaque_na_paralela_vai_para_o_observador_mesmo_longe_do_eixo() {
        let mut s = Sessao::nova();
        s.definir_viewport(1000.0, 800.0);
        s.alternar_projecao();
        let cam = s.camera_vista();
        assert!(matches!(cam.projecao, modelo::Projecao::Ortogonal { .. }));
        let visao = cam.direcao_de_visao();
        let para_o_olho = escalar(visao, -1.0);
        let distancia = subtrair(cam.olho, cam.alvo);
        let lateral = normalizar(cruz(visao, cam.cima));
        let meio_lado = (dot(distancia, distancia)).sqrt() * 0.9;
        let ponto = somar(cam.alvo, escalar(lateral, meio_lado));
        let obtido = direcao_ao_observador(&cam, ponto);
        assert!(
            dot(obtido, para_o_olho) > 1.0 - 1e-9,
            "na paralela, o contrário da visão: {obtido:?}"
        );
        // O caso que a conta antiga errava: `olho - ponto` não aponta para o observador aqui.
        let antiga = normalizar(subtrair(cam.olho, ponto));
        assert!(
            dot(antiga, para_o_olho) < 0.99,
            "o caso do teste: {antiga:?}"
        );
    }

    /// Na perspectiva, o destaque vai do ponto para o olho (a conta de sempre).
    #[test]
    fn destaque_na_perspectiva_vai_para_o_olho() {
        let mut s = Sessao::nova();
        s.definir_viewport(1000.0, 800.0);
        let cam = s.camera_vista();
        assert!(matches!(cam.projecao, modelo::Projecao::Perspectiva { .. }));
        let ponto = somar(cam.alvo, [100.0, -50.0, 20.0]);
        let esperado = normalizar(subtrair(cam.olho, ponto));
        assert!(dot(direcao_ao_observador(&cam, ponto), esperado) > 1.0 - 1e-12);
    }

    #[test]
    fn no_quadro_inclui_as_bordas_e_exclui_o_que_sai() {
        assert!(no_quadro((0.0, 0.0, 0.0), 100.0, 50.0));
        assert!(no_quadro((100.0, 50.0, 1.0), 100.0, 50.0));
        assert!(!no_quadro((100.1, 10.0, 0.0), 100.0, 50.0));
        assert!(!no_quadro((-0.1, 10.0, 0.0), 100.0, 50.0));
        assert!(!no_quadro((10.0, 50.5, 0.0), 100.0, 50.0));
        assert!(!no_quadro((10.0, 10.0, 1.01), 100.0, 50.0), "além do plano");
        assert!(!no_quadro((f64::NAN, 10.0, 0.0), 100.0, 50.0));
    }
}
