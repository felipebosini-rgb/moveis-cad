//! Montagem dos vértices que vão para a GPU, sem tocar na GPU (por isso é testável sempre).
//!
//! Tudo é convertido de `f64` do mundo para `f32` **relativo a uma origem** (ver
//! [`crate::matematica::relativo_f32`]). Os triângulos saem sem índice (três vértices por
//! triângulo, com a normal da face), o que dá sombreado por face e um id por vértice.

use std::ops::Range;

use modelo::Transformacao;

use crate::cena::{CenaVista, MalhaMundo, ObjetoVista};
use crate::matematica::{
    Mat4, V3, distancia, escalar, lerp, recortar, relativo_f32, somar, subtrair,
};
use crate::simplificacao::NiveisDaCena;

/// Vértice de triângulo: posição relativa, normal da face, cor RGBA (sRGB, 0..255) e id.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, bytemuck::Pod, bytemuck::Zeroable)]
pub struct Vertice {
    pub posicao: [f32; 3],
    pub normal: [f32; 3],
    pub cor: [u8; 4],
    pub id: u32,
}

/// Dados por instância de uma decoração compartilhada enviados à GPU (88 bytes).
///
/// A matriz afim 3×4 (`modelo_0..modelo_2`) leva a posição local do vértice (já relativa a
/// `ponto_base`) para coordenadas relativas à `origem` da cena (`p_rel = M · p_local`).
/// A matriz normal 3×3 (`normal_0..normal_2`) é a inversa-transposta da parte linear 3×3 de `M`.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, bytemuck::Pod, bytemuck::Zeroable)]
pub struct DadosInstancia {
    /// Linha 0 da matriz modelo-para-relativo: `[m00, m01, m02, tx]`.
    pub modelo_0: [f32; 4],
    /// Linha 1 da matriz modelo-para-relativo: `[m10, m11, m12, ty]`.
    pub modelo_1: [f32; 4],
    /// Linha 2 da matriz modelo-para-relativo: `[m20, m21, m22, tz]`.
    pub modelo_2: [f32; 4],
    /// Linha 0 da matriz normal 3×3 (inversa-transposta da parte linear).
    pub normal_0: [f32; 3],
    /// Linha 1 da matriz normal 3×3.
    pub normal_1: [f32; 3],
    /// Linha 2 da matriz normal 3×3.
    pub normal_2: [f32; 3],
    /// Id numérico do objeto na cena (usado na imagem de id e nos passes da IA).
    pub id: u32,
}

impl DadosInstancia {
    /// Monta os dados de GPU de uma instância: `transformacao` leva a malha-base para o mundo,
    /// `ponto_base` é a origem local subtraída dos vértices da malha-base e `origem` é a origem da
    /// câmera. A subtração da origem ocorre em `f64` antes de converter para `f32`, mantendo a
    /// mesma precisão em obras longe da origem.
    pub fn de(transformacao: &Transformacao, ponto_base: V3, origem: V3, id: u32) -> Self {
        let r = &transformacao.rotacao;
        let t_mundo = transformacao.aplicar(ponto_base);
        let t_rel = [
            (t_mundo[0] - origem[0]) as f32,
            (t_mundo[1] - origem[1]) as f32,
            (t_mundo[2] - origem[2]) as f32,
        ];
        let n = inversa_transposta_3x3(r);
        DadosInstancia {
            modelo_0: [r[0][0] as f32, r[0][1] as f32, r[0][2] as f32, t_rel[0]],
            modelo_1: [r[1][0] as f32, r[1][1] as f32, r[1][2] as f32, t_rel[1]],
            modelo_2: [r[2][0] as f32, r[2][1] as f32, r[2][2] as f32, t_rel[2]],
            normal_0: [n[0][0] as f32, n[0][1] as f32, n[0][2] as f32],
            normal_1: [n[1][0] as f32, n[1][1] as f32, n[1][2] as f32],
            normal_2: [n[2][0] as f32, n[2][1] as f32, n[2][2] as f32],
            id,
        }
    }
}

/// Inversa-transposta da matriz 3×3 `m` (para rotações puras coincide com `m`; se singular, devolve
/// `m` sem gerar NaN).
fn inversa_transposta_3x3(m: &[[f64; 3]; 3]) -> [[f64; 3]; 3] {
    let c00 = m[1][1] * m[2][2] - m[1][2] * m[2][1];
    let c01 = -(m[1][0] * m[2][2] - m[1][2] * m[2][0]);
    let c02 = m[1][0] * m[2][1] - m[1][1] * m[2][0];
    let c10 = -(m[0][1] * m[2][2] - m[0][2] * m[2][1]);
    let c11 = m[0][0] * m[2][2] - m[0][2] * m[2][0];
    let c12 = -(m[0][0] * m[2][1] - m[0][1] * m[2][0]);
    let c20 = m[0][1] * m[1][2] - m[0][2] * m[1][1];
    let c21 = -(m[0][0] * m[1][2] - m[0][2] * m[1][0]);
    let c22 = m[0][0] * m[1][1] - m[0][1] * m[1][0];
    let det = m[0][0] * c00 + m[0][1] * c01 + m[0][2] * c02;
    if !det.is_finite() || det.abs() < 1e-12 {
        return *m;
    }
    let inv = 1.0 / det;
    // A matriz de cofatores dividida por `det` já é a inversa-transposta.
    [
        [c00 * inv, c01 * inv, c02 * inv],
        [c10 * inv, c11 * inv, c12 * inv],
        [c20 * inv, c21 * inv, c22 * inv],
    ]
}

/// Vértice de linha: posição relativa, cor RGBA e a cor da face vizinha.
///
/// `cor_face` só serve ao modo Maquete (o traço acompanha a cor da face). Linhas de anotação
/// levam alfa 0 nela, e o shader as deixa como estão.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, bytemuck::Pod, bytemuck::Zeroable)]
pub struct VerticeLinha {
    pub posicao: [f32; 3],
    pub cor: [u8; 4],
    pub cor_face: [u8; 4],
}

/// Cor padrão das arestas da cena.
pub const COR_ARESTA: [u8; 4] = [38, 38, 46, 255];

/// Alfa de `cor_face` das arestas de objeto esmaecido: a aresta recua no shader (o alfa 255 é o de sempre).
pub const ALFA_ARESTA_RECUADA: u8 = 200;

/// Uma linha de anotação (medida, guia) em coordenadas do mundo.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Linha3d {
    pub a: V3,
    pub b: V3,
    pub cor: [u8; 4],
}

/// Um triângulo de destaque por cima da cena (a face escolhida no modo de edição, um trecho de aresta grossa, uma
/// marca de ponta). Desenhado com a cor de `cor`: alfa baixo deixa ver a cor de baixo. Respeita a profundidade da
/// cena; o corte é de quem monta (não passam triângulos cortados).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Destaque3d {
    pub a: V3,
    pub b: V3,
    pub c: V3,
    pub cor: [u8; 4],
}

/// Chama `f(objeto, triângulo do objeto, triângulo global)` para cada triângulo de `tris`, na sequência
/// da cena (objeto a objeto, triângulo a triângulo: a ordem de [`montar_vertices`] e dos blocos de
/// [`crate::blocos`]). Os objetos fora do intervalo não são tocados: montar um bloco custa o que ele
/// tem, não a cena inteira.
pub fn para_cada_triangulo_no_intervalo(
    cena: &CenaVista,
    tris: Range<u32>,
    mut f: impl FnMut(&ObjetoVista, usize, u32),
) {
    let mut inicio = 0u32;
    for o in &cena.objetos {
        if inicio >= tris.end {
            break;
        }
        let fim = inicio + o.malha.triangulos.len() as u32;
        for t in tris.start.max(inicio)..tris.end.min(fim) {
            f(o, (t - inicio) as usize, t);
        }
        inicio = fim;
    }
}

/// Como [`para_cada_triangulo_no_intervalo`], percorrendo apenas os `trechos` diretos (na ordem
/// dada), que são partes de objetos.
pub fn para_cada_triangulo_direto_no_intervalo(
    cena: &CenaVista,
    trechos: &[crate::desenho::TrechoDireto],
    tris: Range<u32>,
    mut f: impl FnMut(&ObjetoVista, usize, u32),
) {
    let mut inicio = 0u32;
    for trecho in trechos {
        if inicio >= tris.end {
            break;
        }
        let o = &cena.objetos[trecho.objeto];
        let fim = inicio + trecho.triangulos.len() as u32;
        for t in tris.start.max(inicio)..tris.end.min(fim) {
            f(o, (trecho.triangulos.start + (t - inicio)) as usize, t);
        }
        inicio = fim;
    }
}

/// Como [`para_cada_vertice_do_intervalo`], mas apenas para os objetos diretos (não instanciados).
pub fn para_cada_vertice_direto_do_intervalo(
    cena: &CenaVista,
    trechos: &[crate::desenho::TrechoDireto],
    origem: V3,
    tris: Range<u32>,
    mut f: impl FnMut(Vertice),
) {
    para_cada_triangulo_direto_no_intervalo(cena, trechos, tris, |o, i, _| {
        let n = o.malha.normal_do_triangulo(i);
        let normal = [n[0] as f32, n[1] as f32, n[2] as f32];
        for k in o.malha.triangulos[i] {
            f(Vertice {
                posicao: relativo_f32(posicao_do_canto_no_desenho(o, i, k), origem),
                normal,
                cor: o.malha.cores[i],
                id: o.id,
            });
        }
    });
}

/// Os triângulos `inicio + tris` de uma malha com `total` triângulos, cortados ao que ela tem: devolve
/// `(primeiro, depois do último)` como índices da malha.
pub(crate) fn intervalo_da_base(total: usize, inicio: u32, tris: &Range<u32>) -> (usize, usize) {
    let fim = (inicio as usize + tris.end as usize).min(total);
    let ini = (inicio as usize + tris.start as usize).min(fim);
    (ini, fim)
}

/// Emite os vértices de um intervalo de triângulos de uma única [`MalhaMundo`] (usada para subir
/// malhas-base locais de decorações instanciadas, relativas a `ponto_base`).
pub fn para_cada_vertice_da_malha_no_intervalo(
    malha: &MalhaMundo,
    ponto_base: V3,
    inicio: u32,
    tris: Range<u32>,
    mut f: impl FnMut(Vertice),
) {
    let (ini, fim) = intervalo_da_base(malha.triangulos.len(), inicio, &tris);
    for i in ini..fim {
        let n = malha.normal_do_triangulo(i);
        let normal = [n[0] as f32, n[1] as f32, n[2] as f32];
        for k in malha.triangulos[i] {
            f(Vertice {
                posicao: relativo_f32(malha.posicoes[k as usize], ponto_base),
                normal,
                cor: malha.cores[i],
                id: 0,
            });
        }
    }
}

/// Chama `f` com os vértices (3 por triângulo, na ordem de [`montar_vertices`]) dos triângulos `tris` da
/// cena, relativos a `origem`: a faixa que um bloco de GPU ocupa. Sem `Vec`: o renderizador escreve os
/// vértices direto no buffer do bloco, e a cena inteira nunca fica montada na RAM.
pub fn para_cada_vertice_do_intervalo(
    cena: &CenaVista,
    origem: V3,
    tris: Range<u32>,
    mut f: impl FnMut(Vertice),
) {
    para_cada_triangulo_no_intervalo(cena, tris, |o, i, _| {
        let n = o.malha.normal_do_triangulo(i);
        let normal = [n[0] as f32, n[1] as f32, n[2] as f32];
        for k in o.malha.triangulos[i] {
            f(Vertice {
                posicao: relativo_f32(posicao_do_canto_no_desenho(o, i, k), origem),
                normal,
                cor: o.malha.cores[i],
                id: o.id,
            });
        }
    });
}

/// O canto `k` do triângulo `i` do objeto, em mm no mundo, já com o afastamento do desenho
/// ([`ObjetoVista::afastamento_do_desenho_mm`]) na direção da normal do triângulo. É o único ponto que monta
/// a posição de vértice para a GPU a partir da malha: com afastamento 0 devolve a posição da malha, sem conta
/// nenhuma (os bytes saem iguais aos de antes).
pub fn posicao_do_canto_no_desenho(o: &ObjetoVista, i: usize, k: u32) -> V3 {
    let p = o.malha.posicoes[k as usize];
    if o.afastamento_do_desenho_mm == 0.0 {
        return p;
    }
    let normal = o.malha.normal_do_triangulo(i);
    somar(p, escalar(normal, o.afastamento_do_desenho_mm))
}

/// A cena como a BVH da luz indireta a enxerga: a mesma superfície que a rasterização monta. Cada objeto com
/// afastamento do desenho ganha uma malha nova, com três cantos por triângulo, já afastados por
/// [`posicao_do_canto_no_desenho`] (o mesmo ajudante dos vértices). Os demais objetos ficam como estão. Sem
/// nenhum afastamento, devolve `None` (a cena serve como está). Só para a BVH: as arestas não são copiadas
/// (a BVH não as lê) e a caixa é refeita.
pub fn cena_do_desenho(cena: &CenaVista) -> Option<CenaVista> {
    if cena
        .objetos
        .iter()
        .all(|o| o.afastamento_do_desenho_mm == 0.0)
    {
        return None;
    }
    let objetos = cena
        .objetos
        .iter()
        .map(|o| {
            if o.afastamento_do_desenho_mm == 0.0 {
                return o.clone();
            }
            let n = o.malha.triangulos.len();
            let mut posicoes = Vec::with_capacity(3 * n);
            let mut triangulos = Vec::with_capacity(n);
            for i in 0..n {
                let base = posicoes.len() as u32;
                for k in o.malha.triangulos[i] {
                    posicoes.push(posicao_do_canto_no_desenho(o, i, k));
                }
                triangulos.push([base, base + 1, base + 2]);
            }
            let mut copia = o.clone();
            copia.malha.posicoes = posicoes;
            copia.malha.triangulos = triangulos;
            copia.malha.arestas = Vec::new();
            // A cópia já leva o afastamento na malha: quem a ler não o aplica de novo.
            copia.afastamento_do_desenho_mm = 0.0;
            copia.caixa = copia.malha.caixa();
            copia
        })
        .collect();
    Some(CenaVista {
        objetos,
        aparencias: cena.aparencias.clone(),
        texturas: cena.texturas.clone(),
        dimensoes_dos_grupos: cena.dimensoes_dos_grupos.clone(),
        malhas_base: cena.malhas_base.clone(),
    })
}

/// Triângulos da cena inteira, relativos a `origem` (o renderizador monta bloco a bloco, com
/// [`para_cada_vertice_do_intervalo`]).
pub fn montar_vertices(cena: &CenaVista, origem: V3) -> Vec<Vertice> {
    let total = cena
        .objetos
        .iter()
        .map(|o| o.malha.triangulos.len() as u32)
        .sum();
    let mut v = Vec::new();
    para_cada_vertice_do_intervalo(cena, origem, 0..total, |x| v.push(x));
    v
}

/// Chama `f` com os vértices dos níveis simplificados nos triângulos `tris` da sequência dos níveis,
/// relativos a `origem` (a faixa de um bloco dos níveis; ver
/// [`NiveisDaCena::para_cada_nivel_no_intervalo`], na ordem do [`crate::desenho::LayoutDeMalhas`]). Os
/// `niveis` já devem ter passado por [`NiveisDaCena::validar`].
pub fn para_cada_vertice_dos_niveis_do_intervalo(
    cena: &CenaVista,
    niveis: &NiveisDaCena,
    origem: V3,
    tris: Range<u32>,
    mut f: impl FnMut(Vertice),
) {
    niveis.para_cada_nivel_no_intervalo(cena, tris, |i, malha, dentro| {
        let id = cena.objetos[i].id;
        for t in dentro {
            let n = malha.normal_do_triangulo(t);
            let normal = [n[0] as f32, n[1] as f32, n[2] as f32];
            for k in malha.triangulos[t] {
                f(Vertice {
                    posicao: relativo_f32(malha.posicoes[k as usize], origem),
                    normal,
                    cor: malha.cores[t],
                    id,
                });
            }
        }
    });
}

/// Acrescenta em `destino` os vértices de linha das arestas de uma única [`MalhaMundo`], relativos
/// a `origem`.
fn acrescentar_arestas_da_malha(
    malha: &MalhaMundo,
    origem: V3,
    esmaecido: bool,
    destino: &mut Vec<VerticeLinha>,
) {
    // Um objeto sem arestas não paga nada (antes o mapa de cores era montado para todos os
    // triângulos, mesmo sem arestas: ~200 MB de pico num objeto de 4 milhões).
    if malha.arestas.is_empty() {
        return;
    }
    // Só as arestas do objeto recebem cor: o mapa tem uma entrada por aresta, não por triângulo.
    // A cor é a do primeiro triângulo que usa a aresta (a ordem dos triângulos é a mesma).
    let procuradas: std::collections::HashSet<(u32, u32)> = malha
        .arestas
        .iter()
        .map(|a| (a[0].min(a[1]), a[0].max(a[1])))
        .collect();
    let mut cor_da_aresta: std::collections::HashMap<(u32, u32), [u8; 4]> =
        std::collections::HashMap::with_capacity(procuradas.len());
    for (i, t) in malha.triangulos.iter().enumerate() {
        let cor = malha.cores[i];
        for k in 0..3 {
            let (a, b) = (t[k], t[(k + 1) % 3]);
            let chave = (a.min(b), a.max(b));
            if procuradas.contains(&chave) {
                cor_da_aresta.entry(chave).or_insert(cor);
            }
        }
    }
    let alfa = if esmaecido { ALFA_ARESTA_RECUADA } else { 255 };
    for a in &malha.arestas {
        let cor = cor_da_aresta
            .get(&(a[0].min(a[1]), a[0].max(a[1])))
            .copied()
            .unwrap_or(COR_ARESTA);
        for k in a {
            destino.push(VerticeLinha {
                posicao: relativo_f32(malha.posicoes[*k as usize], origem),
                cor: COR_ARESTA,
                cor_face: [cor[0], cor[1], cor[2], alfa],
            });
        }
    }
}

/// Arestas de uma única [`MalhaMundo`] como pares de vértices, relativas a `origem` (usada para
/// malhas-base locais instanciadas).
pub fn montar_arestas_da_malha(malha: &MalhaMundo, origem: V3) -> Vec<VerticeLinha> {
    let mut v = Vec::with_capacity(malha.arestas.len() * 2);
    acrescentar_arestas_da_malha(malha, origem, false, &mut v);
    v
}

/// As arestas soltas dos objetos de modelo livre entre os diretos da cena, relativas a `origem`. Só o modelo livre
/// as tem em conta: elas aparecem no Sombreado, que não desenha as arestas das faces (B8). A lista vem do núcleo
/// ([`ObjetoVista::soltas`]); não se deduz dos triângulos.
pub fn montar_arestas_soltas_diretas(
    cena: &CenaVista,
    diretos: &[usize],
    origem: V3,
) -> Vec<VerticeLinha> {
    let mut v = Vec::new();
    for &i in diretos {
        let o = &cena.objetos[i];
        if !matches!(
            o.referencia,
            crate::cena::ReferenciaObjeto::ModeloLivre { .. }
        ) {
            continue;
        }
        for a in &o.soltas {
            for &k in a {
                v.push(VerticeLinha {
                    posicao: relativo_f32(o.malha.posicoes[k as usize], origem),
                    cor: COR_ARESTA,
                    cor_face: COR_ARESTA,
                });
            }
        }
    }
    v
}

/// Arestas apenas dos objetos diretos (não instanciados) da cena, relativas a `origem`. Os objetos de `esmaecidos`
/// vêm primeiro: as linhas não gravam profundidade, e entre duas linhas no mesmo pixel ganha a desenhada por último,
/// então a do esmaecido não pode cobrir a do objeto comum. Com `esmaecidos` vazio, a ordem é a da cena.
/// Limite: a cópia instanciada (só quando duas malhas ou mais dividem a mesma base) vem depois das diretas e pode
/// cobrir meio pixel da linha vizinha. Esse caso não é tratado.
pub fn montar_arestas_diretas(
    cena: &CenaVista,
    diretos: &[usize],
    origem: V3,
    esmaecidos: &[u32],
) -> Vec<VerticeLinha> {
    let total: usize = diretos
        .iter()
        .map(|&i| cena.objetos[i].malha.arestas.len())
        .sum();
    let mut v = Vec::with_capacity(total * 2);
    let (primeiro, depois): (Vec<usize>, Vec<usize>) = diretos
        .iter()
        .copied()
        .partition(|&i| esmaecidos.contains(&cena.objetos[i].id));
    for &i in primeiro.iter().chain(depois.iter()) {
        let esmaecido = esmaecidos.contains(&cena.objetos[i].id);
        acrescentar_arestas_da_malha(&cena.objetos[i].malha, origem, esmaecido, &mut v);
    }
    v
}

/// Arestas da cena como pares de vértices (lista de linhas), relativas a `origem`. Cada
/// vértice leva a cor da face (o primeiro triângulo que usa a aresta), para o modo Maquete.
pub fn montar_arestas(cena: &CenaVista, origem: V3) -> Vec<VerticeLinha> {
    let total: usize = cena.objetos.iter().map(|o| o.malha.arestas.len()).sum();
    let mut v = Vec::with_capacity(total * 2);
    for o in &cena.objetos {
        acrescentar_arestas_da_malha(&o.malha, origem, false, &mut v);
    }
    v
}

#[inline]
#[allow(dead_code)]
fn chave_aresta(a: u32, b: u32) -> u64 {
    ((a.min(b) as u64) << 32) | (a.max(b) as u64)
}

/// Emite os vértices de aresta de um intervalo de arestas (`intervalo`, índices globais em
/// `0..total_arestas`) sem alocar `Vec<VerticeLinha>` para a cena inteira nem tabelas hash.
#[allow(dead_code)]
pub(crate) fn para_cada_vertice_de_aresta_no_intervalo(
    cena: &CenaVista,
    origem: V3,
    intervalo: Range<usize>,
    mut f: impl FnMut(VerticeLinha),
) {
    let mut base = 0usize;
    for o in &cena.objetos {
        let n = o.malha.arestas.len();
        let fim = base + n;
        if n == 0 || fim <= intervalo.start {
            base = fim;
            continue;
        }
        if base >= intervalo.end {
            break;
        }
        let ini_local = intervalo.start.saturating_sub(base);
        let fim_local = (intervalo.end - base).min(n);

        let mut chaves: Vec<u64> = o.malha.arestas[ini_local..fim_local]
            .iter()
            .map(|a| chave_aresta(a[0], a[1]))
            .collect();
        chaves.sort_unstable();
        chaves.dedup();
        let mut cores = vec![[0u8; 4]; chaves.len()];
        let mut achou = vec![0u8; chaves.len().div_ceil(8)];

        for (i, t) in o.malha.triangulos.iter().enumerate() {
            let cor = o.malha.cores[i];
            for k in 0..3 {
                let chave = chave_aresta(t[k], t[(k + 1) % 3]);
                if let Ok(idx) = chaves.binary_search(&chave) {
                    let byte = idx >> 3;
                    let mascara = 1u8 << (idx & 7);
                    if (achou[byte] & mascara) == 0 {
                        achou[byte] |= mascara;
                        cores[idx] = cor;
                    }
                }
            }
        }

        for a in &o.malha.arestas[ini_local..fim_local] {
            let chave = chave_aresta(a[0], a[1]);
            let cor = match chaves.binary_search(&chave) {
                Ok(idx) if (achou[idx >> 3] & (1u8 << (idx & 7))) != 0 => cores[idx],
                _ => COR_ARESTA,
            };
            for k in a {
                f(VerticeLinha {
                    posicao: relativo_f32(o.malha.posicoes[*k as usize], origem),
                    cor: COR_ARESTA,
                    cor_face: [cor[0], cor[1], cor[2], 255],
                });
            }
        }
        base = fim;
    }
}

/// Linhas de anotação como pares de vértices, relativas a `origem`. Cada linha é aparada na vista
/// `vp` (a matriz dos uniformes, também relativa a `origem`): o que não cabe não gera vértice.
pub fn montar_anotacoes(linhas: &[Linha3d], origem: V3, vp: &Mat4) -> Vec<VerticeLinha> {
    let mut v = Vec::with_capacity(linhas.len() * 2);
    for l in linhas {
        let Some((a, b)) = aparar_na_vista(vp, subtrair(l.a, origem), subtrair(l.b, origem)) else {
            continue;
        };
        for p in [a, b] {
            v.push(VerticeLinha {
                posicao: relativo_f32(p, [0.0; 3]),
                cor: l.cor,
                cor_face: [0; 4],
            });
        }
    }
    v
}

/// Folga, em múltiplos de `w`, além da borda da tela: a ponta aparada cai fora da tela, não na borda.
const FOLGA_DA_TELA: f64 = 2.0;

/// Corta o segmento `a`–`b` (já relativo à origem) nas faces do volume de visão, com a folga de
/// [`FOLGA_DA_TELA`] nos lados, para nenhuma ponta ficar atrás da câmera. Uma ponta assim cai a
/// dezenas de milhares de pixels, e o desenho por software (medido no llvmpipe) some com a linha.
/// Devolve `None` se o trecho não cabe na vista, ou se alguma coordenada não é finita.
fn aparar_na_vista(vp: &Mat4, a: V3, b: V3) -> Option<(V3, V3)> {
    let ca = recortar(vp, a);
    let cb = recortar(vp, b);
    if !ca.iter().chain(cb.iter()).all(|c| c.is_finite()) {
        return None;
    }
    // Distâncias com sinal a cada face (dentro quando ≥ 0): x e y com a folga, z entre 0 e w.
    let faces = |c: [f64; 4]| {
        let k = FOLGA_DA_TELA * c[3];
        [k + c[0], k - c[0], k + c[1], k - c[1], c[2], c[3] - c[2]]
    };
    let (mut t0, mut t1) = (0.0_f64, 1.0_f64);
    for (da, db) in faces(ca).into_iter().zip(faces(cb)) {
        if da < 0.0 && db < 0.0 {
            return None;
        }
        if da < 0.0 {
            t0 = t0.max(da / (da - db));
        } else if db < 0.0 {
            t1 = t1.min(da / (da - db));
        }
    }
    if t0 > t1 {
        return None;
    }
    // Sem corte, os próprios pontos (os mesmos bits de antes).
    let pa = if t0 == 0.0 { a } else { lerp(a, b, t0) };
    let pb = if t1 == 1.0 { b } else { lerp(a, b, t1) };
    Some((pa, pb))
}

/// Os vértices dos destaques (três por triângulo, em lista de triângulos), relativos à origem da malha, para o
/// pipeline de linhas (`vs_linha` / `fs_linha`), que já sabe ler posição e cor com alfa.
pub fn montar_destaques(destaques: &[Destaque3d], origem: V3) -> Vec<VerticeLinha> {
    let mut v = Vec::with_capacity(destaques.len() * 3);
    for d in destaques {
        for p in [d.a, d.b, d.c] {
            v.push(VerticeLinha {
                posicao: relativo_f32(p, origem),
                cor: d.cor,
                cor_face: [0; 4],
            });
        }
    }
    v
}

/// Distância mínima (mm) do alvo à origem da malha a partir da qual a malha pode ser refeita.
/// O limite real é `max(DISTANCIA_MAXIMA_ORIGEM, 0,5 · distância olho-alvo)`: a precisão em
/// `f32` que importa é **relativa à distância de visão**, e com a câmera a 30 m do alvo a
/// órbita desloca o olho vários metros a cada poucos graus (refazer a malha a cada passo
/// travaria com decorações grandes). Com valores até alguns metros o erro fica abaixo de
/// 0,001 mm.
pub const DISTANCIA_MAXIMA_ORIGEM: f64 = 5_000.0;

/// A origem preferida para uma câmera: o **alvo** (o que se olha), não o olho: o olho anda
/// muito mais que o alvo ao orbitar.
pub fn origem_para(camera: &crate::CameraVista) -> V3 {
    camera.alvo
}

/// Se a origem atual já está longe demais para a precisão em `f32`: mais que
/// `max(5 m, 0,5 · distância olho-alvo)`, medida até o alvo ou até o olho, a menor das duas.
///
/// A precisão do `f32` só importa perto do olho ou do alvo. Por isso a menor das duas distâncias
/// conta: um alvo que salta para uma parede distante (zoom no cursor) não reenvia a malha inteira
/// à placa de vídeo, enquanto o olho continuar perto da origem.
pub fn origem_precisa_mudar(origem: V3, camera: &crate::CameraVista) -> bool {
    let limite = DISTANCIA_MAXIMA_ORIGEM.max(0.5 * distancia(camera.olho, camera.alvo));
    distancia(origem, camera.alvo).min(distancia(origem, camera.olho)) > limite
}

#[cfg(test)]
mod testes {
    use super::*;
    use crate::cena::{MalhaMundo, ReferenciaObjeto};
    use modelo::{Id, Transformacao};

    fn cena_com_caixa(deslocamento: V3) -> CenaVista {
        let t = Transformacao::translacao(deslocamento[0], deslocamento[1], deslocamento[2]);
        let mut c = CenaVista::vazia();
        c.adicionar(
            ReferenciaObjeto::Decoracao { malha: Id::novo() },
            "caixa".into(),
            MalhaMundo::caixa_orientada(&t, 100.0, 50.0, 18.0, [10, 20, 30, 255]),
        );
        c
    }

    /// Um objeto de modelo livre com um triângulo (0,1,2) e a aresta (2, 3) sem face. `soltas` é o que o núcleo diz.
    fn objeto_livre(malha: MalhaMundo, soltas: Vec<[u32; 2]>) -> CenaVista {
        let mut c = CenaVista::vazia();
        c.adicionar(
            ReferenciaObjeto::ModeloLivre { objeto: Id::novo() },
            "livre".into(),
            malha,
        );
        c.objetos[0].soltas = soltas;
        c
    }

    fn malha_com_diagonal() -> MalhaMundo {
        // O triângulo (0,1,2) tem as três arestas dele; (0,2) é uma diagonal da triangulação (lado de triângulo que
        // nenhuma face do modelo tem), e (2,3) é a linha solta.
        MalhaMundo {
            posicoes: vec![[0.0; 3], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [1.0, 1.0, 1.0]],
            triangulos: vec![[0, 1, 2]],
            cores: vec![[0, 0, 0, 255]],
            aparencias: Vec::new(),
            uvs: Vec::new(),
            arestas: vec![[0, 1], [1, 2], [2, 0], [2, 3]],
        }
    }

    #[test]
    fn soltas_vem_da_lista_do_nucleo_e_nao_dos_triangulos() {
        // A diagonal (0,2) é lado de triângulo: a lista do núcleo não a tem, e a vista não a desenha.
        let c = objeto_livre(malha_com_diagonal(), vec![[2, 3]]);
        let v = montar_arestas_soltas_diretas(&c, &[0], [0.0; 3]);
        let pontos: Vec<[f32; 3]> = v.iter().map(|x| x.posicao).collect();
        assert_eq!(pontos, vec![[0.0, 1.0, 0.0], [1.0, 1.0, 1.0]]);
    }

    #[test]
    fn diagonal_que_a_lista_nao_tem_nao_e_desenhada() {
        // Mesma malha, com a lista do núcleo vazia (nenhuma aresta solta): a diagonal (0,2) não aparece.
        let c = objeto_livre(malha_com_diagonal(), Vec::new());
        assert!(montar_arestas_soltas_diretas(&c, &[0], [0.0; 3]).is_empty());
    }

    #[test]
    fn objeto_que_nao_e_modelo_livre_nao_tem_soltas_desenhadas() {
        let mut c = CenaVista::vazia();
        c.adicionar(
            ReferenciaObjeto::Decoracao { malha: Id::novo() },
            "caixa".into(),
            malha_com_diagonal(),
        );
        c.objetos[0].soltas = vec![[2, 3]];
        assert!(montar_arestas_soltas_diretas(&c, &[0], [0.0; 3]).is_empty());
    }

    #[test]
    fn vertices_e_arestas_tem_as_contagens_certas() {
        let c = cena_com_caixa([0.0; 3]);
        assert_eq!(montar_vertices(&c, [0.0; 3]).len(), 36);
        assert_eq!(montar_arestas(&c, [0.0; 3]).len(), 24);
        let v = montar_vertices(&c, [0.0; 3]);
        assert!(v.iter().all(|x| x.id == 1 && x.cor == [10, 20, 30, 255]));
    }

    #[test]
    fn vertices_longe_da_origem_ficam_precisos_quando_relativos() {
        let longe = [40_000_000.0, 25_000_000.0, 0.0];
        let c = cena_com_caixa(longe);
        let v = montar_vertices(&c, longe);
        let max = v
            .iter()
            .flat_map(|x| x.posicao)
            .fold(0.0f32, |a, b| a.max(b.abs()));
        assert!(max <= 100.0 + 1e-3);
        // Medida exata: a diferença entre dois vértices de x = 0 e x = 100.
        let xs: Vec<f32> = v.iter().map(|x| x.posicao[0]).collect();
        let (mn, mx) = xs
            .iter()
            .fold((f32::MAX, f32::MIN), |(a, b), x| (a.min(*x), b.max(*x)));
        assert_eq!(mx - mn, 100.0);
    }

    #[test]
    fn arestas_levam_a_cor_da_face_e_anotacoes_nao() {
        let c = cena_com_caixa([0.0; 3]);
        let a = montar_arestas(&c, [0.0; 3]);
        assert!(a.iter().all(|x| x.cor == COR_ARESTA));
        assert!(a.iter().all(|x| x.cor_face == [10, 20, 30, 255]));
        let l = Linha3d {
            a: [0.0; 3],
            b: [1.0, 0.0, 0.0],
            cor: [9, 9, 9, 255],
        };
        assert!(
            montar_anotacoes(&[l], [0.0; 3], &vp_que_ve_tudo())
                .iter()
                .all(|x| x.cor_face[3] == 0)
        );
    }

    #[test]
    fn normais_sao_unitarias() {
        let c = cena_com_caixa([0.0; 3]);
        for v in montar_vertices(&c, [0.0; 3]) {
            let n = v.normal;
            let len = (n[0] * n[0] + n[1] * n[1] + n[2] * n[2]).sqrt();
            assert!((len - 1.0).abs() < 1e-5);
        }
    }

    #[test]
    fn anotacoes_viram_pares() {
        let l = Linha3d {
            a: [0.0; 3],
            b: [10.0, 0.0, 0.0],
            cor: [1, 2, 3, 4],
        };
        let v = montar_anotacoes(&[l, l], [1.0, 0.0, 0.0], &vp_que_ve_tudo());
        assert_eq!(v.len(), 4);
        assert_eq!(v[0].posicao, [-1.0, 0.0, 0.0]);
        assert_eq!(v[1].cor, [1, 2, 3, 4]);
    }

    /// Uma `vp` que não corta nada perto da origem (z = 0, |x| e |y| até 2·10⁶ mm): para os testes que
    /// não são de corte.
    fn vp_que_ve_tudo() -> Mat4 {
        let mut m = [0.0; 16];
        m[0] = 1.0;
        m[5] = 1.0;
        m[10] = 1.0;
        m[15] = 1e6;
        m
    }

    /// A `vp` de uma câmera em perspectiva de 45°, perto de 10 mm, longe de 100 000 mm, tela quadrada, olho em
    /// (0; −1500; 1500) olhando a origem, relativa a `origem`.
    fn vp_da_camera(origem: V3) -> Mat4 {
        crate::CameraVista {
            olho: [0.0, -1500.0, 1500.0],
            alvo: [0.0; 3],
            cima: [0.0, 0.0, 1.0],
            projecao: modelo::Projecao::Perspectiva {
                campo_de_visao: 45.0,
            },
            perto: 10.0,
            longe: 100_000.0,
        }
        .matriz_visao_projecao_relativa(origem, 1.0)
    }

    fn linha_de(a: V3, b: V3) -> Linha3d {
        Linha3d {
            a,
            b,
            cor: [230, 120, 0, 255],
        }
    }

    #[test]
    fn anotacao_que_cabe_na_tela_sai_igual_a_antes() {
        let origem = [50.0, 20.0, 0.0];
        let l = linha_de([-100.0, 0.0, 0.0], [100.0, 0.0, 0.0]);
        let v = montar_anotacoes(&[l], origem, &vp_da_camera(origem));
        let esperado: Vec<VerticeLinha> = [l.a, l.b]
            .into_iter()
            .map(|p| VerticeLinha {
                posicao: relativo_f32(p, origem),
                cor: l.cor,
                cor_face: [0; 4],
            })
            .collect();
        assert_eq!(v, esperado);
    }

    #[test]
    fn linha_inteira_atras_da_camera_nao_gera_vertice() {
        // Os dois pontos estão atrás do olho (0; −1500; 1500), na direção oposta à de visão.
        let l = linha_de([0.0, -3000.0, 3000.0], [0.0, -2000.0, 2000.0]);
        assert!(montar_anotacoes(&[l], [0.0; 3], &vp_da_camera([0.0; 3])).is_empty());
    }

    #[test]
    fn linha_de_40_m_com_uma_ponta_atras_da_camera_gera_dois_vertices_na_tela() {
        let vp = vp_da_camera([0.0; 3]);
        // 40 m a partir da origem (que está na frente): a ponta final fica atrás da câmera.
        let d = 40_000.0 / 2.0_f64.sqrt();
        let l = linha_de([0.0; 3], [d, -d, 0.0]);
        let v = montar_anotacoes(&[l], [0.0; 3], &vp);
        assert_eq!(v.len(), 2);
        for x in &v {
            let c = recortar(&vp, x.posicao.map(f64::from));
            assert!(c[3] > 0.0, "ponta com w {}", c[3]);
            assert!(c[0].abs() <= 2.001 * c[3], "x fora da tela: {c:?}");
            assert!(c[1].abs() <= 2.001 * c[3], "y fora da tela: {c:?}");
        }
    }

    #[test]
    fn linha_que_passa_do_plano_distante_e_cortada_nele() {
        let vp = vp_da_camera([0.0; 3]);
        // Vai da origem, na frente, a 200 m pela direção de visão, pelo centro da tela: além de 100 m (longe)
        // só o plano distante corta. A profundidade z/w satura perto de 1 (1,0001 no limite), então a
        // conferência é em f64 e com folga de 1e-9.
        let (a, b) = ([0.0; 3], [0.0, 141_421.4, -141_421.4]);
        let (_, pb) = aparar_na_vista(&vp, a, b).expect("o trecho da frente cabe");
        let c = recortar(&vp, pb);
        assert!(
            (-1e-9 * c[3]..=(1.0 + 1e-9) * c[3]).contains(&c[2]),
            "profundidade fora do volume: {c:?}"
        );
    }

    #[test]
    fn linha_que_passa_pelo_olho_e_cortada_no_plano_de_perto() {
        let vp = vp_da_camera([0.0; 3]);
        // Pelo centro da tela, da origem até atrás do olho: só o plano de perto (10 mm) corta.
        let (_, pb) = aparar_na_vista(&vp, [0.0; 3], [0.0, -3000.0, 3000.0]).expect("cabe");
        let c = recortar(&vp, pb);
        assert!((c[3] - 10.0).abs() < 1e-6, "ponta com w {}", c[3]);
        assert!(c[2].abs() < 1e-6, "profundidade {}", c[2]);
    }

    #[test]
    fn linha_fora_da_tela_a_direita_nao_gera_vertice() {
        let l = linha_de([5_000.0, 0.0, 0.0], [6_000.0, 0.0, 0.0]);
        assert!(montar_anotacoes(&[l], [0.0; 3], &vp_da_camera([0.0; 3])).is_empty());
    }

    #[test]
    fn ponta_nao_finita_nao_gera_vertice() {
        let l = linha_de([f64::NAN, 0.0, 0.0], [0.0; 3]);
        assert!(montar_anotacoes(&[l], [0.0; 3], &vp_da_camera([0.0; 3])).is_empty());
    }

    fn camera_a(distancia_olho_alvo: f64, alvo: V3) -> crate::CameraVista {
        crate::CameraVista {
            olho: [alvo[0], alvo[1] - distancia_olho_alvo, alvo[2]],
            alvo,
            ..crate::CameraVista::default()
        }
    }

    #[test]
    fn origem_muda_quando_o_alvo_se_afasta() {
        assert_eq!(
            origem_para(&camera_a(1000.0, [7.0, 8.0, 9.0])),
            [7.0, 8.0, 9.0]
        );
        assert!(!origem_precisa_mudar(
            [0.0; 3],
            &camera_a(1000.0, [4000.0, 0.0, 0.0])
        ));
        assert!(origem_precisa_mudar(
            [0.0; 3],
            &camera_a(1000.0, [6000.0, 0.0, 0.0])
        ));
    }

    #[test]
    fn alvo_que_salta_para_longe_nao_reenvia_a_malha() {
        // Origem em 0, olho a 1 m dela, alvo a 20 m: a precisão do f32 só importa perto do olho.
        let c = crate::CameraVista {
            olho: [0.0, -1000.0, 0.0],
            alvo: [20000.0, 0.0, 0.0],
            ..crate::CameraVista::default()
        };
        assert!(!origem_precisa_mudar([0.0; 3], &c));
    }

    #[test]
    fn limiar_cresce_com_a_distancia_de_visao() {
        // Olho a 40 m do alvo: o limite é 20 m. Um alvo a 15 m da origem não refaz; a 25 m sim.
        assert!(!origem_precisa_mudar(
            [0.0; 3],
            &camera_a(40_000.0, [15_000.0, 0.0, 0.0])
        ));
        assert!(origem_precisa_mudar(
            [0.0; 3],
            &camera_a(40_000.0, [25_000.0, 0.0, 0.0])
        ));
        // E o olho andar muito (órbita) com o alvo parado nunca muda a origem.
        let mut c = camera_a(40_000.0, [0.0; 3]);
        c.olho = [30_000.0, 0.0, 10_000.0];
        assert!(!origem_precisa_mudar([0.0; 3], &c));
    }

    #[test]
    fn arestas_por_intervalo_batem_com_montar_arestas() {
        let mut c = cena_com_caixa([0.0; 3]);
        c.adicionar(
            ReferenciaObjeto::Decoracao { malha: Id::novo() },
            "caixa 2".into(),
            MalhaMundo::caixa_orientada(
                &Transformacao::identidade(),
                50.0,
                40.0,
                30.0,
                [5, 6, 7, 255],
            ),
        );
        let tudo = montar_arestas(&c, [0.0; 3]);
        let total_arestas: usize = c.objetos.iter().map(|o| o.malha.arestas.len()).sum();
        let mut fatiado = Vec::new();
        let meio = total_arestas / 2;
        para_cada_vertice_de_aresta_no_intervalo(&c, [0.0; 3], 0..meio, |v| fatiado.push(v));
        para_cada_vertice_de_aresta_no_intervalo(&c, [0.0; 3], meio..total_arestas, |v| {
            fatiado.push(v)
        });
        assert_eq!(fatiado, tudo);
    }

    /// MEN-C: a cópia para a BVH mantém os ids e a contagem de triângulos de cada objeto, com ou sem
    /// afastamento. Mantém também as malhas-base: a decoração instanciada aponta para uma delas por
    /// `instancia`, e a cópia não a tira dali.
    #[test]
    fn copia_para_a_bvh_mantem_ids_triangulos_e_malhas_base() {
        let mut c = CenaVista::vazia();
        let base = c.registrar_malha_base(MalhaMundo::caixa_orientada(
            &Transformacao::identidade(),
            100.0,
            50.0,
            18.0,
            [10, 20, 30, 255],
        ));
        c.adicionar_instancia_decoracao(
            ReferenciaObjeto::Decoracao { malha: Id::novo() },
            "cadeira".into(),
            base,
            Transformacao::translacao(500.0, 0.0, 0.0),
        );
        c.adicionar(
            ReferenciaObjeto::Decoracao { malha: Id::novo() },
            "parede a demolir".into(),
            MalhaMundo::caixa_orientada(
                &Transformacao::translacao(0.0, 300.0, 0.0),
                800.0,
                100.0,
                2700.0,
                [200, 50, 50, 255],
            ),
        );
        c.objetos[1].afastamento_do_desenho_mm = 2.0;
        c.adicionar(
            ReferenciaObjeto::Decoracao { malha: Id::novo() },
            "caixa sem afastamento".into(),
            MalhaMundo::caixa_orientada(
                &Transformacao::translacao(0.0, -300.0, 0.0),
                400.0,
                400.0,
                400.0,
                [5, 6, 7, 255],
            ),
        );
        let copia = cena_do_desenho(&c).expect("há um objeto com afastamento");
        assert_eq!(copia.objetos.len(), c.objetos.len());
        for (o, k) in c.objetos.iter().zip(&copia.objetos) {
            assert_eq!(o.id, k.id, "{}", o.nome);
            assert_eq!(
                o.malha.triangulos.len(),
                k.malha.triangulos.len(),
                "{}",
                o.nome
            );
        }
        assert_eq!(copia.malhas_base.len(), c.malhas_base.len());
        let instancias: Vec<u32> = copia
            .objetos
            .iter()
            .filter_map(|o| o.instancia.as_ref().map(|i| i.base))
            .collect();
        assert_eq!(instancias, vec![base]);
        assert!(copia.malhas_base.get(base as usize).is_some());
    }
}

#[cfg(test)]
mod ordem_das_arestas_testes {
    use super::*;

    fn caixa(x: f64) -> crate::cena::MalhaMundo {
        crate::cena::MalhaMundo::caixa_orientada(
            &modelo::Transformacao::translacao(x, 0.0, 0.0),
            100.0,
            100.0,
            100.0,
            [200, 60, 60, 255],
        )
    }

    #[test]
    fn o_esmaecido_sai_primeiro_com_alfa_200() {
        let mut c = CenaVista::vazia();
        c.adicionar(
            crate::cena::ReferenciaObjeto::Decoracao {
                malha: modelo::Id::novo(),
            },
            "comum".into(),
            caixa(0.0),
        );
        c.adicionar(
            crate::cena::ReferenciaObjeto::Decoracao {
                malha: modelo::Id::novo(),
            },
            "esm".into(),
            caixa(300.0),
        );
        let n = c.objetos[0].malha.arestas.len();
        let m = c.objetos[1].malha.arestas.len();
        // O esmaecido é o id 2, o segundo da cena: com ele na lista, as arestas dele saem antes, com alfa 200.
        let out = montar_arestas_diretas(&c, &[0, 1], [0.0; 3], &[2]);
        assert_eq!(out.len(), 2 * (n + m));
        assert!(out[..2 * m].iter().all(|v| v.cor_face[3] == 200));
        assert!(out[2 * m..].iter().all(|v| v.cor_face[3] == 255));
    }

    #[test]
    fn lista_vazia_da_a_ordem_da_cena() {
        let mut c = CenaVista::vazia();
        c.adicionar(
            crate::cena::ReferenciaObjeto::Decoracao {
                malha: modelo::Id::novo(),
            },
            "a".into(),
            caixa(0.0),
        );
        c.adicionar(
            crate::cena::ReferenciaObjeto::Decoracao {
                malha: modelo::Id::novo(),
            },
            "b".into(),
            caixa(300.0),
        );
        let sem = montar_arestas_diretas(&c, &[0, 1], [0.0; 3], &[]);
        assert_eq!(sem, montar_arestas(&c, [0.0; 3]));
    }
}
