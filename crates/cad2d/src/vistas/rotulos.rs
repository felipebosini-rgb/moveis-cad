//! Etiquetas (textos) das vistas: altura mínima, anticolisão e teste de interseção (D7, PR 9a item 5).
//!
//! Regra do D7: texto com altura mínima de 2,5 mm de papel, afastado de outras etiquetas e de cotas.
//! Se a etiqueta colide, ela desloca em passos de 2 mm de papel até 10 passos; se não achar lugar,
//! sai fora do aglomerado com uma linha de chamada.

use std::collections::HashMap;

use modelo::{Bloco, Documento2D, Forma2D, Uuid};

use super::construtor::{Construtor, camadas};

/// Altura mínima de qualquer etiqueta, em mm de papel.
pub const ALTURA_MINIMA_ETIQUETA_PAPEL_MM: f64 = 2.5;

/// Cor ACI do vermelho do "A DEFINIR" nas etiquetas.
pub(crate) const COR_A_DEFINIR: i32 = 1;

/// Passo de deslocamento anti-colisão de rótulos, em mm de papel.
pub const PASSO_ROTULO_PAPEL_MM: f64 = 2.0;

/// Número máximo de passos anti-colisão antes de recorrer à linha de chamada com seta.
pub const MAX_PASSOS_ROTULO: usize = 10;

/// Distância máxima, em mm de papel, da etiqueta à âncora quando ela vai para uma posição com
/// chamada (R11). Se nem assim cabe, a etiqueta fica no lugar e a geração avisa.
pub const DISTANCIA_MAXIMA_CHAMADA_PAPEL_MM: f64 = 30.0;

/// Folga, em mm de papel, em volta da caixa de uma cota: pega o texto que sai acima da linha dela.
const FOLGA_DA_COTA_PAPEL_MM: f64 = 3.0;

/// Rótulo candidato ao posicionamento sem sobreposição.
#[derive(Clone, Debug, PartialEq)]
pub struct RotuloCandidato {
    pub ancora: (f64, f64),
    pub texto: String,
    pub altura_modelo: f64,
    /// Rotação do texto, em graus (0 = horizontal, como o `Texto` do modelo).
    pub rotacao: f64,
    /// Versão mais curta (a linha principal) que sai se o texto cheio não couber a até 30 mm de
    /// papel (S5 da 2ª revisão do PR 142). `None`: não há versão mais curta. Só sai depois de a
    /// quebra em linhas não caber (T2 da 3ª revisão do PR 142), e sempre com aviso.
    pub reduzido: Option<String>,
    /// Quebra em linhas (T2 da 3ª revisão do PR 142): o texto cheio, dividido em linhas (texto e se a
    /// linha é vermelha, "A DEFINIR"). Sai empilhada para baixo da âncora se o texto cheio não cabe
    /// num lugar livre. Vazia: não há quebra. Só vale com rotação zero.
    pub quebra: Vec<(String, bool)>,
}

/// Rótulo já posicionado sem colidir com os demais.
#[derive(Clone, Debug, PartialEq)]
pub struct RotuloPosicionado {
    pub texto: String,
    pub posicao: (f64, f64),
    pub altura_modelo: f64,
    pub rotacao: f64,
    /// Se `Some`, linha de chamada `(ancora, ponto_no_rotulo)` usada quando 10 passos não bastam.
    pub chamada: Option<((f64, f64), (f64, f64))>,
    /// Se verdadeiro, o texto é a versão reduzida do candidato (ver [`RotuloCandidato::reduzido`]).
    pub reduzido: bool,
    /// Se não vazio, o rótulo sai quebrado nestas linhas (texto e vermelho), empilhadas para baixo a
    /// partir de `posicao` (ver [`RotuloCandidato::quebra`]). `texto` é o texto cheio nesse caso.
    pub linhas: Vec<(String, bool)>,
    /// Se verdadeiro, nenhum lugar livre a até [`DISTANCIA_MAXIMA_CHAMADA_PAPEL_MM`]: a etiqueta
    /// ficou na âncora, sobre o desenho, e a geração deve avisar.
    pub sem_lugar: bool,
}

/// Caixa envolvente `[xmin, ymin, xmax, ymax]` de um texto centrado em `pos`.
pub fn caixa_texto(pos: (f64, f64), texto: &str, altura: f64, folga: f64) -> [f64; 4] {
    let chars = texto.chars().count().max(1) as f64;
    let meia_l = (chars * altura * 0.62) * 0.5 + folga;
    let meia_a = (altura * 1.25) * 0.5 + folga;
    [
        pos.0 - meia_l,
        pos.1 - meia_a,
        pos.0 + meia_l,
        pos.1 + meia_a,
    ]
}

/// Caixa envolvente de um texto girado em `rotacao` graus em volta de `pos`: a caixa do texto
/// horizontal, girada, e a envolvente (alinhada aos eixos) dos quatro cantos.
pub fn caixa_girada(
    pos: (f64, f64),
    texto: &str,
    altura: f64,
    folga: f64,
    rotacao: f64,
) -> [f64; 4] {
    if rotacao.abs() < 1e-9 || !rotacao.is_finite() {
        return caixa_texto(pos, texto, altura, folga);
    }
    let chars = texto.chars().count().max(1) as f64;
    let meia_l = (chars * altura * 0.62) * 0.5 + folga;
    let meia_a = (altura * 1.25) * 0.5 + folga;
    let (sen, cos) = rotacao.to_radians().sin_cos();
    let cantos = [
        (-meia_l, -meia_a),
        (meia_l, -meia_a),
        (meia_l, meia_a),
        (-meia_l, meia_a),
    ];
    let mut c = [
        f64::INFINITY,
        f64::INFINITY,
        f64::NEG_INFINITY,
        f64::NEG_INFINITY,
    ];
    for (dx, dy) in cantos {
        let x = pos.0 + dx * cos - dy * sen;
        let y = pos.1 + dx * sen + dy * cos;
        c[0] = c[0].min(x);
        c[1] = c[1].min(y);
        c[2] = c[2].max(x);
        c[3] = c[3].max(y);
    }
    c
}

fn caixas_sobrepoem(a: [f64; 4], b: [f64; 4]) -> bool {
    a[0] < b[2] && a[2] > b[0] && a[1] < b[3] && a[3] > b[1]
}

/// Caixas que uma etiqueta não pode tocar num documento: os textos (sem folga) e as cotas (pelos
/// pontos que as definem, com folga de 3 mm de papel). `escala` é o denominador (mm de modelo por
/// mm de papel).
pub fn caixas_de_obstaculos(doc: &Documento2D, escala: f64) -> Vec<[f64; 4]> {
    let blocos = indice_de_blocos(doc);
    let mut caixas = Vec::new();
    for e in &doc.modelo {
        match &e.forma {
            Forma2D::Texto(t) => {
                caixas.push(caixa_girada(
                    (t.posicao.x, t.posicao.y),
                    &t.valor,
                    t.altura,
                    0.0,
                    t.rotacao,
                ));
            }
            Forma2D::Cota(cota) => {
                if let Some(c) = caixa_da_cota(cota, escala) {
                    caixas.push(c);
                }
                caixas.extend(caixas_dos_textos_da_cota(&blocos, cota));
            }
            _ => {}
        }
    }
    caixas
}

/// Caixas só dos textos do desenho: as entidades `Texto` e os textos dos blocos das cotas (o número).
/// Sem a folga das cotas de [`caixas_de_obstaculos`]: o balão (M4b) só não pode tocar texto, cota
/// ou outro balão, e a chamada não pode cruzar texto.
pub(crate) fn caixas_dos_textos(doc: &Documento2D) -> Vec<[f64; 4]> {
    let blocos = indice_de_blocos(doc);
    let mut caixas = Vec::new();
    for e in &doc.modelo {
        match &e.forma {
            Forma2D::Texto(t) => caixas.push(caixa_girada(
                (t.posicao.x, t.posicao.y),
                &t.valor,
                t.altura,
                0.0,
                t.rotacao,
            )),
            Forma2D::Cota(cota) => caixas.extend(caixas_dos_textos_da_cota(&blocos, cota)),
            _ => {}
        }
    }
    caixas
}

/// Os blocos do documento pelo nome (minúsculo): uma busca por cota, não uma varredura por cota.
fn indice_de_blocos(doc: &Documento2D) -> HashMap<String, &Bloco> {
    doc.blocos
        .iter()
        .map(|b| (b.nome.to_ascii_lowercase(), b))
        .collect()
}

/// Caixas dos textos do bloco `*D` de uma cota (o número, já desenhado): a cota curta pode jogar o
/// texto para fora das linhas de chamada, onde a caixa dos pontos que a definem não chega (R10).
fn caixas_dos_textos_da_cota(
    blocos: &HashMap<String, &Bloco>,
    cota: &modelo::Cota,
) -> Vec<[f64; 4]> {
    let Some(bloco) = blocos.get(&cota.nome_bloco.to_ascii_lowercase()) else {
        return Vec::new();
    };
    bloco
        .entidades
        .iter()
        .filter_map(|e| match &e.forma {
            Forma2D::Texto(t) => Some(caixa_girada(
                (t.posicao.x, t.posicao.y),
                &t.valor,
                t.altura,
                0.0,
                t.rotacao,
            )),
            Forma2D::TextoMultilinha(t) => Some(caixa_girada(
                (t.posicao.x, t.posicao.y),
                &t.valor,
                t.altura,
                0.0,
                t.rotacao,
            )),
            _ => None,
        })
        .collect()
}

fn escala_valida(escala: f64) -> f64 {
    if escala.is_finite() && escala > 0.0 {
        escala
    } else {
        50.0
    }
}

/// Índice espacial das caixas ocupadas (grade de células): a checagem de colisão fica perto de
/// constante por etiqueta, em vez de varrer todas as caixas do desenho.
struct Grade {
    tam: f64,
    celulas: HashMap<(i64, i64), Vec<[f64; 4]>>,
    ymax: f64,
}

impl Grade {
    fn nova(tam: f64, obstaculos: &[[f64; 4]]) -> Self {
        let mut g = Grade {
            tam,
            celulas: HashMap::new(),
            ymax: f64::NEG_INFINITY,
        };
        for &c in obstaculos {
            g.inserir(c);
        }
        g
    }

    fn indices(&self, c: [f64; 4]) -> (i64, i64, i64, i64) {
        let f = |v: f64| (v / self.tam).floor() as i64;
        (f(c[0]), f(c[1]), f(c[2]), f(c[3]))
    }

    fn inserir(&mut self, c: [f64; 4]) {
        if !c.iter().all(|v| v.is_finite()) {
            return;
        }
        let (x0, y0, x1, y1) = self.indices(c);
        for x in x0..=x1 {
            for y in y0..=y1 {
                self.celulas.entry((x, y)).or_default().push(c);
            }
        }
        self.ymax = self.ymax.max(c[3]);
    }

    fn colide(&self, c: [f64; 4]) -> bool {
        let (x0, y0, x1, y1) = self.indices(c);
        for x in x0..=x1 {
            for y in y0..=y1 {
                if let Some(lista) = self.celulas.get(&(x, y))
                    && lista.iter().any(|&o| caixas_sobrepoem(c, o))
                {
                    return true;
                }
            }
        }
        false
    }
}

/// Espaço entre as linhas de um rótulo quebrado, em alturas do texto.
const ESPACO_ENTRE_LINHAS: f64 = 1.5;

/// Posição da linha `k` de um rótulo quebrado: as linhas descem da posição do rótulo.
fn posicao_da_linha(pos: (f64, f64), k: usize, altura: f64) -> (f64, f64) {
    (pos.0, pos.1 - (k as f64) * ESPACO_ENTRE_LINHAS * altura)
}

/// Caixas do rótulo na posição `pos`: a do texto (girado), ou, com `linhas`, uma caixa por linha
/// empilhada (rotação zero). Cada linha ocupa só o seu retângulo: a união seria maior que as linhas.
fn caixas_do_rotulo(
    pos: (f64, f64),
    texto: &str,
    linhas: &[(String, bool)],
    altura: f64,
    folga: f64,
    rotacao: f64,
) -> Vec<[f64; 4]> {
    if linhas.is_empty() {
        return vec![caixa_girada(pos, texto, altura, folga, rotacao)];
    }
    linhas
        .iter()
        .enumerate()
        .map(|(k, (linha, _))| caixa_texto(posicao_da_linha(pos, k, altura), linha, altura, folga))
        .collect()
}

/// Posiciona `candidatos` sem colidir entre si (ver [`posicionar_rotulos_com_obstaculos`]).
pub fn posicionar_rotulos_sem_sobreposicao(
    candidatos: &[RotuloCandidato],
    escala: f64,
) -> Vec<RotuloPosicionado> {
    posicionar_rotulos_com_obstaculos(candidatos, escala, &[])
}

/// Posiciona `candidatos` sem sobreposição: tenta a âncora e depois deslocamentos em passos de
/// `2 mm` de papel (`PASSO_ROTULO_PAPEL_MM * escala`) até `10` passos em 8 direções. Se nem assim
/// couber, sai com linha de chamada (`chamada = Some(...)`) num lugar livre mais afastado, até 30 mm
/// de papel. Sem lugar, tenta a versão reduzida do candidato (S5 da 2ª revisão do PR 142), com a
/// mesma busca; se nem ela couber, fica na âncora com `sem_lugar`, e a geração avisa.
pub fn posicionar_rotulos_com_obstaculos(
    candidatos: &[RotuloCandidato],
    escala: f64,
    obstaculos: &[[f64; 4]],
) -> Vec<RotuloPosicionado> {
    let esc = escala_valida(escala);
    let passo = PASSO_ROTULO_PAPEL_MM * esc;
    let folga = 0.5 * esc;
    let d = std::f64::consts::FRAC_1_SQRT_2;
    let direcoes: [(f64, f64); 8] = [
        (0.0, 1.0),
        (0.0, -1.0),
        (1.0, 0.0),
        (-1.0, 0.0),
        (d, d),
        (-d, d),
        (d, -d),
        (-d, -d),
    ];
    // Passos até a distância máxima da chamada (15 com 30 mm e 2 mm por passo).
    let passos_da_chamada =
        (DISTANCIA_MAXIMA_CHAMADA_PAPEL_MM / PASSO_ROTULO_PAPEL_MM).floor() as usize;
    let mut ocupadas = Grade::nova(20.0 * esc, obstaculos);

    // Um lugar livre para o rótulo (`texto`, ou o bloco de `linhas`): a âncora; depois anéis de 1 a 10
    // passos (sem chamada); depois anéis até a distância máxima, com chamada. `(posição, caixa, com
    // chamada)`.
    let buscar =
        |ocupadas: &Grade, cand: &RotuloCandidato, texto: &str, linhas: &[(String, bool)]| {
            let caixas_em = |pos: (f64, f64)| {
                caixas_do_rotulo(pos, texto, linhas, cand.altura_modelo, folga, cand.rotacao)
            };
            let livre = |cxs: &[[f64; 4]]| cxs.iter().all(|c| !ocupadas.colide(*c));
            let cx0 = caixas_em(cand.ancora);
            if livre(&cx0) {
                return Some((cand.ancora, cx0, false));
            }
            for k in 1..=passos_da_chamada {
                let r = (k as f64) * passo;
                for &(dx, dy) in &direcoes {
                    let pos = (cand.ancora.0 + dx * r, cand.ancora.1 + dy * r);
                    let cxs = caixas_em(pos);
                    if livre(&cxs) {
                        return Some((pos, cxs, k > MAX_PASSOS_ROTULO));
                    }
                }
            }
            None
        };

    // Três passadas (T2 da 3ª revisão): primeiro os rótulos que cabem inteiros; depois os que não
    // cabem e saem quebrados em linhas; por último os reduzidos (e os sem lugar). Assim um rótulo
    // quebrado não toma o espaço que um rótulo de uma linha ainda precisa.
    let mut colocados: Vec<Option<RotuloPosicionado>> = vec![None; candidatos.len()];
    let mut sem_texto_cheio: Vec<usize> = Vec::new();
    for (i, cand) in candidatos.iter().enumerate() {
        match buscar(&ocupadas, cand, &cand.texto, &[]) {
            Some((pos, cxs, ch)) => {
                for cx in cxs {
                    ocupadas.inserir(cx);
                }
                colocados[i] = Some(RotuloPosicionado {
                    texto: cand.texto.clone(),
                    posicao: pos,
                    altura_modelo: cand.altura_modelo,
                    rotacao: cand.rotacao,
                    chamada: ch.then_some((cand.ancora, pos)),
                    reduzido: false,
                    linhas: Vec::new(),
                    sem_lugar: false,
                });
            }
            None => sem_texto_cheio.push(i),
        }
    }
    let mut sem_quebra: Vec<usize> = Vec::new();
    for i in sem_texto_cheio {
        let cand = &candidatos[i];
        // Quebra só com rotação zero (o rótulo empilhado segue a vertical).
        let quebra: &[(String, bool)] = if cand.rotacao.abs() < 1e-9 {
            &cand.quebra
        } else {
            &[]
        };
        match (!quebra.is_empty())
            .then(|| buscar(&ocupadas, cand, "", quebra))
            .flatten()
        {
            Some((pos, cxs, ch)) => {
                for cx in cxs {
                    ocupadas.inserir(cx);
                }
                colocados[i] = Some(RotuloPosicionado {
                    texto: cand.texto.clone(),
                    posicao: pos,
                    altura_modelo: cand.altura_modelo,
                    rotacao: cand.rotacao,
                    chamada: ch.then_some((cand.ancora, pos)),
                    reduzido: false,
                    linhas: quebra.to_vec(),
                    sem_lugar: false,
                });
            }
            None => sem_quebra.push(i),
        }
    }
    for i in sem_quebra {
        let cand = &candidatos[i];
        // Versão reduzida (a geração avisa), com a mesma busca; sem lugar, fica na âncora.
        let reduzida = cand
            .reduzido
            .as_deref()
            .and_then(|r| buscar(&ocupadas, cand, r, &[]).map(|(pos, cxs, ch)| (r, pos, cxs, ch)));
        let (texto, pos, cxs, ch, reduzido, sem_lugar) = match reduzida {
            Some((r, pos, cxs, ch)) => (r.to_owned(), pos, cxs, ch, true, false),
            None => {
                let (t, red) = match cand.reduzido.as_deref() {
                    Some(r) => (r.to_owned(), true),
                    None => (cand.texto.clone(), false),
                };
                let cx = caixa_girada(cand.ancora, &t, cand.altura_modelo, folga, cand.rotacao);
                (t, cand.ancora, vec![cx], false, red, true)
            }
        };
        for cx in cxs {
            ocupadas.inserir(cx);
        }
        colocados[i] = Some(RotuloPosicionado {
            texto,
            posicao: pos,
            altura_modelo: cand.altura_modelo,
            rotacao: cand.rotacao,
            chamada: ch.then_some((cand.ancora, pos)),
            reduzido,
            linhas: Vec::new(),
            sem_lugar,
        });
    }
    let mut saida: Vec<RotuloPosicionado> = Vec::with_capacity(candidatos.len());
    saida.extend(colocados.into_iter().flatten());
    saida
}

/// Verifica se há pares de etiquetas que se sobrepõem num documento: texto com texto, e texto com
/// cota. Devolve os pares de índices `(i, j)` que colidem (vazio = nenhuma sobreposição).
pub fn verificar_sobreposicao_etiquetas(doc: &Documento2D, escala: f64) -> Vec<(usize, usize)> {
    let blocos = indice_de_blocos(doc);
    // Uma entidade pode ter mais de uma caixa (a cota: os pontos e o texto do bloco `*D`).
    let mut caixas: Vec<(usize, [f64; 4])> = Vec::new();
    for (idx, ent) in doc.modelo.iter().enumerate() {
        match &ent.forma {
            Forma2D::Texto(t) => caixas.push((
                idx,
                caixa_girada(
                    (t.posicao.x, t.posicao.y),
                    &t.valor,
                    t.altura,
                    0.0,
                    t.rotacao,
                ),
            )),
            Forma2D::Cota(cota) => {
                if let Some(c) = caixa_da_cota(cota, escala) {
                    caixas.push((idx, c));
                }
                caixas.extend(
                    caixas_dos_textos_da_cota(&blocos, cota)
                        .into_iter()
                        .map(|c| (idx, c)),
                );
            }
            _ => {}
        }
    }
    let mut colisoes = Vec::new();
    for i in 0..caixas.len() {
        for j in (i + 1)..caixas.len() {
            if caixas[i].0 == caixas[j].0 {
                continue;
            }
            let ambas_cotas = matches!(doc.modelo[caixas[i].0].forma, Forma2D::Cota(_))
                && matches!(doc.modelo[caixas[j].0].forma, Forma2D::Cota(_));
            if !ambas_cotas && caixas_sobrepoem(caixas[i].1, caixas[j].1) {
                colisoes.push((caixas[i].0, caixas[j].0));
            }
        }
    }
    colisoes
}

/// Caixa de uma cota: os pontos que a definem, com a folga de 3 mm de papel em volta.
fn caixa_da_cota(cota: &modelo::Cota, escala: f64) -> Option<[f64; 4]> {
    let folga = FOLGA_DA_COTA_PAPEL_MM * escala_valida(escala);
    let pts = [cota.ponto13, cota.ponto14, cota.ponto_definicao];
    let mut c = [
        f64::INFINITY,
        f64::INFINITY,
        f64::NEG_INFINITY,
        f64::NEG_INFINITY,
    ];
    for p in pts {
        c[0] = c[0].min(p.x);
        c[1] = c[1].min(p.y);
        c[2] = c[2].max(p.x);
        c[3] = c[3].max(p.y);
    }
    c[0].is_finite()
        .then_some([c[0] - folga, c[1] - folga, c[2] + folga, c[3] + folga])
}

/// Verifica se há pares de entidades `Texto` com caixas envolventes sobrepostas num documento.
/// Devolve os pares de índices `(i, j)` que colidem (vazio = nenhuma sobreposição).
pub fn verificar_sobreposicao_textos(doc: &Documento2D) -> Vec<(usize, usize)> {
    let mut caixas: Vec<(usize, [f64; 4])> = Vec::new();
    for (idx, ent) in doc.modelo.iter().enumerate() {
        if let Forma2D::Texto(t) = &ent.forma {
            let cx = caixa_girada(
                (t.posicao.x, t.posicao.y),
                &t.valor,
                t.altura,
                0.0,
                t.rotacao,
            );
            caixas.push((idx, cx));
        }
    }
    let mut colisoes = Vec::new();
    for i in 0..caixas.len() {
        for j in (i + 1)..caixas.len() {
            if caixas_sobrepoem(caixas[i].1, caixas[j].1) {
                colisoes.push((caixas[i].0, caixas[j].0));
            }
        }
    }
    colisoes
}

/// Uma etiqueta de vista antes de posicionar: o texto e a âncora, a entidade que ela marca (`base`
/// e `papel`, para o id) e se sai em vermelho ("A DEFINIR").
#[derive(Clone, Debug)]
pub(crate) struct Etiqueta {
    pub base: Uuid,
    pub papel: &'static str,
    pub indice: u32,
    pub cand: RotuloCandidato,
    pub vermelha: bool,
}

/// Escreve as etiquetas sem colidir com textos e cotas já desenhados (D7): desloca em passos de 2
/// mm de papel até 10 passos; se não couber, sai com linha de chamada. Chamar depois das cotas.
pub(crate) fn escrever_etiquetas(c: &mut Construtor<'_>, etiquetas: &[Etiqueta]) {
    if etiquetas.is_empty() {
        return;
    }
    let esc = c.p.escala_valida();
    let obstaculos = caixas_de_obstaculos(&c.doc, esc);
    // Ordem pela posição (não pelo id, que muda a cada execução): o resultado sai igual sempre.
    let mut ordem: Vec<usize> = (0..etiquetas.len()).collect();
    ordem.sort_by(|&a, &b| {
        let (ca, cb) = (&etiquetas[a].cand, &etiquetas[b].cand);
        ca.ancora
            .1
            .total_cmp(&cb.ancora.1)
            .then_with(|| ca.ancora.0.total_cmp(&cb.ancora.0))
            .then_with(|| ca.texto.cmp(&cb.texto))
    });
    let candidatos: Vec<RotuloCandidato> =
        ordem.iter().map(|&i| etiquetas[i].cand.clone()).collect();
    let posicionados = posicionar_rotulos_com_obstaculos(&candidatos, esc, &obstaculos);
    for (&i, p) in ordem.iter().zip(posicionados) {
        let e = &etiquetas[i];
        if p.linhas.is_empty() {
            let id = c.id(e.base, e.papel, e.indice);
            // R7: o texto sai com a rotação do rótulo (o SOBE da escada), a mesma da caixa de anticolisão.
            c.texto_centrado(id, p.posicao, p.altura_modelo, &p.texto, p.rotacao);
            // Vermelho se há "A DEFINIR", também na versão reduzida: ela mantém o "A DEFINIR" (T2).
            if e.vermelha {
                c.colorir(id, COR_A_DEFINIR);
            }
        } else {
            // T2 da 3ª revisão: a quebra em linhas. Cada linha tem a sua cor ("A DEFINIR" em vermelho).
            for (k, (linha, vermelha)) in p.linhas.iter().enumerate() {
                let id = c.id(e.base, "etiqueta.linha", e.indice * 8 + k as u32);
                let pos = posicao_da_linha(p.posicao, k, p.altura_modelo);
                c.texto_centrado(id, pos, p.altura_modelo, linha, 0.0);
                if *vermelha {
                    c.colorir(id, COR_A_DEFINIR);
                }
            }
        }
        if let Some((a, b)) = p.chamada {
            let id_chamada = c.id(e.base, "etiqueta.chamada", e.indice);
            c.linha(id_chamada, camadas::TEXTO, a, b);
            // R11: ponta de seta na âncora (duas linhas curtas, a 25 graus da chamada).
            let (dx, dy) = (b.0 - a.0, b.1 - a.1);
            let comp = dx.hypot(dy);
            if comp > super::geo::TOL {
                let (ux, uy) = (dx / comp, dy / comp);
                let tam = 1.5 * esc;
                let (sen, cos) = 25f64.to_radians().sin_cos();
                for (k, sinal) in [1.0, -1.0].into_iter().enumerate() {
                    let (rx, ry) = (ux * cos - sinal * uy * sen, ux * sinal * sen + uy * cos);
                    let id_seta = c.id(e.base, "etiqueta.seta", (e.indice * 2) + k as u32);
                    c.linha(id_seta, camadas::TEXTO, a, (a.0 + rx * tam, a.1 + ry * tam));
                }
            }
        }
        if p.sem_lugar {
            c.aviso(
                crate::vistas::CodigoDeAviso::EtiquetaSemLugar,
                None,
                format!(
                    "A etiqueta \"{}\" não coube a até 30 mm de papel da sua âncora: ficou no lugar, sobre o desenho.",
                    p.texto
                ),
            );
        }
        // T2 da 3ª revisão: se a etiqueta foi reduzida, o aviso sempre sai (chega ao caderno).
        if p.reduzido {
            c.aviso(
                crate::vistas::CodigoDeAviso::EtiquetaReduzida,
                None,
                format!(
                    "A etiqueta \"{}\" não coube, nem quebrada em linhas: saiu reduzida para \"{}\". Confira o que ficou de fora (área, N.A. ou piso).",
                    e.cand.texto, p.texto
                ),
            );
        }
    }
}
