//! Medidas de cada projeto da prova B0 (ver `prova_ponte_reais.rs`).
//!
//! O `.skp` entra pelo caminho do produto (`Sessao::preparar_importacao`, decisões recusadas,
//! `confirmar_importacao`). Daí saem os blocos (nós com triângulos visíveis, fora a raiz), a caixa
//! de cada bloco (retângulo mínimo e eixos do próprio nó), a impressão de geometria, o índice
//! proposto, os pesos, a vista e as decisões. Nada aqui imprime nome nem coordenada: quem mostra é
//! o `relatorio.rs`.

use std::collections::BTreeMap;
use std::io::Cursor;
use std::time::Instant;

use arquivo::{Conteiner, ConteinerZip, Entrada};
use editor::{ComoEntra, ErroImportar, Sessao};
use importador::cena::{Cena, Eixo, Formato, Opcoes};
use importador::recursos::SemRecursos;
use importador::{Acompanhamento, ErroImportacao};
use inspecao::Codigo;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use vista3d::limite_de_malha::{TETO_TOTAL_TRIANGULOS, ajustar_ao_teto_de_triangulos};

/// Um ponto do plano (x, y) ou um vetor 2D, em mm.
pub type P2 = [f64; 2];
/// Um ponto ou vetor 3D, em mm.
pub type P3 = [f64; 3];
/// Matriz 4x4 em coluna-maior, como vem da cena.
type Mat = [f64; 16];

/// Acima deste número de pontos, o índice guarda só os 4 cantos do retângulo mínimo.
pub const MAX_PONTOS_DO_CONTORNO: usize = 32;
/// Tolerância da simplificação do contorno no índice, em mm (Douglas-Peucker no anel).
pub const TOLERANCIA_DO_CONTORNO_MM: f64 = 0.05;

const IDENTIDADE: Mat = [
    1.0, 0.0, 0.0, 0.0, //
    0.0, 1.0, 0.0, 0.0, //
    0.0, 0.0, 1.0, 0.0, //
    0.0, 0.0, 0.0, 1.0,
];

/// Um retângulo em planta. `lado_u` anda na direção `u`; `lado_v`, na perpendicular.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Retangulo {
    pub lado_u: f64,
    pub lado_v: f64,
    pub centro: P2,
    pub u: P2,
}

impl Retangulo {
    /// Os quatro cantos, em ordem de volta.
    pub fn cantos(&self) -> [P2; 4] {
        let v = [-self.u[1], self.u[0]];
        let (hu, hv) = (self.lado_u / 2.0, self.lado_v / 2.0);
        let c = self.centro;
        let ponto = |su: f64, sv: f64| {
            [
                c[0] + self.u[0] * hu * su + v[0] * hv * sv,
                c[1] + self.u[1] * hu * su + v[1] * hv * sv,
            ]
        };
        [
            ponto(-1.0, -1.0),
            ponto(1.0, -1.0),
            ponto(1.0, 1.0),
            ponto(-1.0, 1.0),
        ]
    }
}

/// O material que cobre mais triângulos do bloco (ausente quando nenhum triângulo tem material).
#[derive(Clone, Debug, PartialEq)]
pub struct MaterialDoBloco {
    /// Nome do material (vazio se o arquivo não tem).
    pub nome: String,
    /// Cor base em hexadecimal (`#RRGGBB`), como se vê na tela.
    pub cor: String,
}

/// Um bloco medido: um nó (que não é raiz) com triângulos visíveis nele ou abaixo dele.
#[derive(Clone, Debug)]
pub struct BlocoMedido {
    /// Índice em `cena.nos`.
    pub indice: usize,
    /// Índice do nó pai em `cena.nos` (vazio para a raiz).
    pub pai: Option<usize>,
    /// Quantos nós há acima dele até a raiz (a raiz tem 0; o clique pega o nível 1).
    pub profundidade: usize,
    /// Índices de todos os nós acima dele, do pai até a raiz.
    pub ancestrais: Vec<usize>,
    /// Nome do nó (privado: só vai ao inventário, nunca ao relatório).
    pub nome: String,
    /// Se o nome foi gerado pelo importador (`extras.skp.nome_gerado`).
    pub nome_gerado: bool,
    /// Definição do componente (`extras.skp.definicao`), vazia se não houver.
    pub definicao: String,
    /// Etiqueta (camada) do nó (`extras.skp.etiqueta`), vazia se não houver.
    pub etiqueta: String,
    /// Identificador do componente (`extras.skp.guid`), vazio se não houver.
    pub guid: String,
    /// Triângulos visíveis do bloco: os dele e os dos descendentes visíveis.
    pub triangulos: u64,
    /// Triângulos do próprio nó, sem os dos descendentes. Zero num bloco que só embrulha outro.
    pub proprios: u64,
    /// Material que cobre mais triângulos do bloco, se algum triângulo tem material.
    pub material: Option<MaterialDoBloco>,
    /// Contorno convexo em planta (x, y), em mm, sem ordem garantida além da cadeia de Andrew.
    pub contorno: Vec<P2>,
    /// Retângulo de área mínima sobre o contorno (largura >= profundidade).
    pub minimo: Retangulo,
    /// Caixa nos eixos do próprio nó (giro tirado da coluna X da matriz global).
    pub eixos: Retangulo,
    /// Z mínimo e máximo, em mm, no sistema de obra (Z para cima).
    pub z_min: f64,
    pub z_max: f64,
    /// SHA-256 da impressão de geometria (sem mover nem girar; esticar muda; espelhar muda).
    pub impressao: String,
}

impl BlocoMedido {
    /// Altura da caixa do bloco, em mm.
    pub fn altura(&self) -> f64 {
        self.z_max - self.z_min
    }

    /// O centro 3D do bloco, em mm: o centro da caixa em planta e a metade da altura.
    pub fn centro_3d(&self) -> P3 {
        [
            self.minimo.centro[0],
            self.minimo.centro[1],
            (self.z_min + self.z_max) / 2.0,
        ]
    }
}

/// O que se mede de um projeto inteiro.
#[derive(Debug)]
pub struct Medicao {
    pub blocos: Vec<BlocoMedido>,
    /// Quantos nós a cena tem.
    pub nos: usize,
    /// Maior profundidade de nó (a raiz é 0).
    pub profundidade_max: usize,
    /// Triângulos visíveis da cena limpa.
    pub triangulos: u64,
    /// Triângulos que estão nas raízes, fora de qualquer bloco.
    pub triangulos_soltos_raiz: u64,
    /// Quantas raízes a cena tem (o esperado é 1).
    pub raizes: usize,
    /// Bytes do `.skp` original.
    pub bytes_skp: u64,
    /// Soma de `tamanho_no_arquivo` dos recursos da sessão, depois de confirmar.
    pub bytes_recursos: u64,
    /// Bytes do `.axarq` que o projeto ganha: recursos e laudos num `ConteinerZip` em memória.
    pub bytes_axarq: u64,
    /// Se o original também precisa ser guardado.
    pub precisa_guardar_original: bool,
    /// Se o B07 recentrou a cena (e o deslocamento foi somado de volta nas medidas).
    pub recentrado: bool,
    /// Bytes do índice proposto, em JSON cru.
    pub bytes_indice_cru: u64,
    /// Bytes do mesmo índice dentro de um `ConteinerZip`.
    pub bytes_indice_zip: u64,
    /// Quantos blocos têm no índice menos pontos de contorno que no contorno completo.
    pub contornos_simplificados: usize,
    /// Segundos para preparar: importar, decidir, confirmar e montar a vista (até `sessao.cena()`).
    pub segundos_preparar: f64,
    /// Segundos da medição em si (blocos, pesos, índice, teto da vista). Só da prova.
    pub segundos_medir: f64,
    /// Triângulos da cena da sessão (a vista).
    pub vista_triangulos: u64,
    /// Triângulos da cena limpa que a vista não mostra, por qualquer motivo.
    pub vista_a_menos: u64,
    /// Se a vista omitiu objetos pelo teto de triângulos.
    pub vista_omitiu: bool,
    /// Triângulos dos objetos que a vista omitiu pelo teto.
    pub vista_triangulos_omitidos: u64,
    /// Nós que a leitura trouxe e a cena limpa não tem (ocultos, pelo achado B15 do laudo).
    /// `None` quando o laudo não existe.
    pub nos_fora_da_cena_limpa: Option<u64>,
    /// Quantos códigos entraram em quarentena.
    pub quarentena_codigos: usize,
    /// Quantas partes entraram em quarentena.
    pub quarentena_partes: usize,
    /// Quantas decisões de cada código foram pedidas.
    pub decisoes: BTreeMap<String, usize>,
    /// Avisos da cena (sem nomes): raízes fora do esperado, medição incompleta.
    pub pendencias: Vec<String>,
    /// O maior desvio, em mm, de um nó com triângulo próprio entre a leitura direta do `.skp` e a
    /// cena limpa (item 3). `None` quando não dá para comparar (a leitura direta falhou, um nó da
    /// cena limpa não tem par na leitura direta, ou nenhum par tem caixa dos dois lados).
    pub maior_deslocamento_mm: Option<f64>,
}

/// O aviso do item 3, sem números: a posição ou a caixa de um nó saiu do lugar. O defeito que ele
/// vigiava (peças de dentro de um nó longe da origem saíam do lugar na importação) foi corrigido
/// no `escrita_glb`; o aviso ficou como vigia e só aparece se o mesmo acontecer de novo.
pub const AVISO_DESLOCAMENTO: &str =
    "posição e caixa não confiáveis: a limpeza tirou peças do lugar";

/// Acima disto, em mm, a posição ou a caixa de um nó saiu do lugar (item 3).
const LIMITE_DESLOCAMENTO_MM: f64 = 1.0;

/// Categoria de um erro: o nome da variante, sem o texto (que pode trazer nomes de arquivo).
pub fn categoria<E: std::fmt::Debug>(erro: &E) -> String {
    format!("{erro:?}")
        .chars()
        .take_while(|c| c.is_alphanumeric() || *c == '_')
        .collect()
}

/// A categoria de um erro de importação: `Arquivo/<variante>` quando o arquivo não abriu. Só o
/// nome das variantes entra; o texto dentro delas (um `String`, às vezes com nome) fica de fora.
pub fn categoria_importar(erro: &ErroImportar) -> String {
    match erro {
        ErroImportar::Arquivo(detalhe) => format!("Arquivo/{}", categoria_do_arquivo(detalhe)),
        outro => categoria(outro),
    }
}

/// O nome da variante de `ErroImportacao`. O enum é `non_exhaustive`: o resto cai no `categoria`,
/// que também só lê o nome da variante.
fn categoria_do_arquivo(erro: &ErroImportacao) -> String {
    match erro {
        ErroImportacao::Gltf(_) => "Gltf".into(),
        ErroImportacao::Obj(_) => "Obj".into(),
        ErroImportacao::Collada(_) => "Collada".into(),
        ErroImportacao::TresDs(_) => "TresDs".into(),
        ErroImportacao::Fbx(_) => "Fbx".into(),
        ErroImportacao::FormatoDesconhecido { .. } => "FormatoDesconhecido".into(),
        ErroImportacao::ArquivoGrandeDemais { .. } => "ArquivoGrandeDemais".into(),
        ErroImportacao::Es(_) => "Es".into(),
        ErroImportacao::SkpPeloLeitorSkp => "SkpPeloLeitorSkp".into(),
        ErroImportacao::LeitorSkp(_) => "LeitorSkp".into(),
        ErroImportacao::Cancelado => "Cancelado".into(),
        outro => categoria(outro),
    }
}

/// O deslocamento que o B07 tirou da malha, em mm, no sistema do arquivo (se houve).
/// Some-se de volta antes de trocar os eixos para a obra.
pub fn deslocamento_b07(cena: &Cena) -> Option<P3> {
    let arr = cena
        .extras
        .as_ref()?
        .get("axiordos")?
        .get("deslocamento_mm")?
        .as_array()?;
    if arr.len() != 3 {
        return None;
    }
    Some([arr[0].as_f64()?, arr[1].as_f64()?, arr[2].as_f64()?])
}

/// Contorno convexo pela cadeia monótona de Andrew. Pontos repetidos e colineares saem; com
/// menos de 3 pontos distintos, devolve os que há (sem pânico).
pub fn contorno_convexo(pontos: &[P2]) -> Vec<P2> {
    let mut p: Vec<P2> = pontos
        .iter()
        .copied()
        .filter(|q| q[0].is_finite() && q[1].is_finite())
        .collect();
    p.sort_by(|a, b| a[0].total_cmp(&b[0]).then(a[1].total_cmp(&b[1])));
    p.dedup();
    if p.len() < 3 {
        return p;
    }
    let cruz = |o: P2, a: P2, b: P2| (a[0] - o[0]) * (b[1] - o[1]) - (a[1] - o[1]) * (b[0] - o[0]);
    let mut baixo: Vec<P2> = Vec::new();
    for &q in &p {
        while baixo.len() >= 2 && cruz(baixo[baixo.len() - 2], baixo[baixo.len() - 1], q) <= 0.0 {
            baixo.pop();
        }
        baixo.push(q);
    }
    let mut cima: Vec<P2> = Vec::new();
    for &q in p.iter().rev() {
        while cima.len() >= 2 && cruz(cima[cima.len() - 2], cima[cima.len() - 1], q) <= 0.0 {
            cima.pop();
        }
        cima.push(q);
    }
    baixo.pop();
    cima.pop();
    baixo.extend(cima);
    baixo
}

/// A caixa dos pontos nos eixos `u` (e na perpendicular). Sem pontos, devolve zeros.
pub fn caixa_na_direcao(pontos: &[P2], u: P2) -> Retangulo {
    if pontos.is_empty() {
        return Retangulo {
            lado_u: 0.0,
            lado_v: 0.0,
            centro: [0.0, 0.0],
            u,
        };
    }
    let v = [-u[1], u[0]];
    let (mut umin, mut umax) = (f64::INFINITY, f64::NEG_INFINITY);
    let (mut vmin, mut vmax) = (f64::INFINITY, f64::NEG_INFINITY);
    for p in pontos {
        let a = p[0] * u[0] + p[1] * u[1];
        let b = p[0] * v[0] + p[1] * v[1];
        umin = umin.min(a);
        umax = umax.max(a);
        vmin = vmin.min(b);
        vmax = vmax.max(b);
    }
    let (ca, cb) = ((umin + umax) / 2.0, (vmin + vmax) / 2.0);
    Retangulo {
        lado_u: umax - umin,
        lado_v: vmax - vmin,
        centro: [ca * u[0] + cb * v[0], ca * u[1] + cb * v[1]],
        u,
    }
}

/// Retângulo de área mínima sobre o contorno: testa cada aresta do contorno e fica com a de
/// menor área. Devolve `lado_u >= lado_v` (a largura é o lado maior).
pub fn retangulo_minimo(contorno: &[P2]) -> Retangulo {
    let n = contorno.len();
    let mut melhor: Option<Retangulo> = None;
    for i in 0..n {
        let a = contorno[i];
        let b = contorno[(i + 1) % n];
        let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
        let comprimento = (dx * dx + dy * dy).sqrt();
        if comprimento.is_nan() || comprimento <= 1e-12 {
            continue;
        }
        let r = caixa_na_direcao(contorno, [dx / comprimento, dy / comprimento]);
        let r = if r.lado_u >= r.lado_v {
            r
        } else {
            Retangulo {
                lado_u: r.lado_v,
                lado_v: r.lado_u,
                centro: r.centro,
                u: [-r.u[1], r.u[0]],
            }
        };
        let area = r.lado_u * r.lado_v;
        if melhor.is_none_or(|m| area < m.lado_u * m.lado_v) {
            melhor = Some(r);
        }
    }
    melhor.unwrap_or_else(|| caixa_na_direcao(contorno, [1.0, 0.0]))
}

fn dist2(a: P2, b: P2) -> f64 {
    ((a[0] - b[0]).powi(2) + (a[1] - b[1]).powi(2)).sqrt()
}

/// Distância de `p` à reta que passa por `a` e `b` (à distância de `a` se `a` e `b` coincidem).
fn distancia_a_reta(p: P2, a: P2, b: P2) -> f64 {
    let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
    let comprimento = (dx * dx + dy * dy).sqrt();
    if comprimento <= 1e-12 {
        return dist2(p, a);
    }
    ((p[0] - a[0]) * dy - (p[1] - a[1]) * dx).abs() / comprimento
}

/// Douglas-Peucker numa cadeia aberta: marca os pontos que ficam. Cada ponto tirado está a no
/// máximo `tolerancia` do segmento final que o substitui, então o desvio não se acumula.
fn douglas_peucker(pontos: &[P2], tolerancia: f64) -> Vec<bool> {
    let n = pontos.len();
    let mut manter = vec![false; n];
    if n == 0 {
        return manter;
    }
    manter[0] = true;
    manter[n - 1] = true;
    let mut pilha = vec![(0usize, n - 1)];
    while let Some((a, b)) = pilha.pop() {
        if b <= a + 1 {
            continue;
        }
        let (mut imax, mut dmax) = (a, -1.0_f64);
        for (i, p) in pontos.iter().enumerate().take(b).skip(a + 1) {
            let d = distancia_a_reta(*p, pontos[a], pontos[b]);
            if d > dmax {
                dmax = d;
                imax = i;
            }
        }
        if dmax > tolerancia {
            manter[imax] = true;
            pilha.push((a, imax));
            pilha.push((imax, b));
        }
    }
    manter
}

/// Simplifica um contorno fechado (anel): tira os pontos a menos de `tolerancia` do segmento que
/// fica no lugar deles (Douglas-Peucker no anel). Os pontos das pontas da maior diagonal ficam.
pub fn simplifica_anel(pontos: &[P2], tolerancia: f64) -> Vec<P2> {
    let n = pontos.len();
    if n <= 3 {
        return pontos.to_vec();
    }
    let p0 = pontos[0];
    let f = (1..n)
        .max_by(|&a, &b| dist2(pontos[a], p0).total_cmp(&dist2(pontos[b], p0)))
        .unwrap_or(1);
    let cadeias: [Vec<usize>; 2] = [
        (0..=f).collect(),
        (f..n).chain(std::iter::once(0)).collect(),
    ];
    let mut manter = vec![false; n];
    for cadeia in &cadeias {
        let pts: Vec<P2> = cadeia.iter().map(|&k| pontos[k]).collect();
        for (i, ok) in douglas_peucker(&pts, tolerancia).into_iter().enumerate() {
            if ok {
                manter[cadeia[i]] = true;
            }
        }
    }
    (0..n).filter(|&i| manter[i]).map(|i| pontos[i]).collect()
}

/// Multiplicação de matrizes 4x4 em coluna-maior: `a * b`.
fn multiplica(a: &Mat, b: &Mat) -> Mat {
    let mut r = [0.0; 16];
    for c in 0..4 {
        for l in 0..4 {
            r[c * 4 + l] = (0..4).map(|k| a[k * 4 + l] * b[c * 4 + k]).sum();
        }
    }
    r
}

/// Aplica a matriz (com translação) a um ponto.
fn transforma(m: &Mat, p: P3) -> P3 {
    let mut r = [0.0; 3];
    for (l, valor) in r.iter_mut().enumerate() {
        *valor = m[l] * p[0] + m[4 + l] * p[1] + m[8 + l] * p[2] + m[12 + l];
    }
    r
}

/// Norma da coluna `c` da matriz (só a parte 3x3).
fn norma_da_coluna(m: &Mat, c: usize) -> f64 {
    (m[c * 4] * m[c * 4] + m[c * 4 + 1] * m[c * 4 + 1] + m[c * 4 + 2] * m[c * 4 + 2]).sqrt()
}

/// Determinante da parte 3x3 da matriz. Negativo quando o nó é espelhado (um sinal de escala
/// negativo, ou um número ímpar deles).
fn determinante_3x3(m: &Mat) -> f64 {
    m[0] * (m[5] * m[10] - m[9] * m[6]) - m[4] * (m[1] * m[10] - m[9] * m[2])
        + m[8] * (m[1] * m[6] - m[5] * m[2])
}

/// Leva um ponto do sistema do arquivo (mm, já com a escala) ao da obra: soma o deslocamento
/// do B07 e troca os eixos para Z para cima.
fn para_obra(p: P3, eixo: Eixo, deslocamento: Option<P3>) -> P3 {
    let q = match deslocamento {
        Some(d) => [p[0] + d[0], p[1] + d[1], p[2] + d[2]],
        None => p,
    };
    match eixo {
        Eixo::Z => q,
        Eixo::Y => [q[0], -q[2], q[1]],
        Eixo::X => [q[1], q[2], q[0]],
    }
}

/// Arredonda a 0,1 mm, em inteiro (sem -0).
fn arredonda(v: f64) -> i64 {
    (v * 10.0).round() as i64
}

/// Arredonda a 0,01 mm, para o índice.
fn duas_casas(v: f64) -> f64 {
    (v * 100.0).round() / 100.0
}

fn oculto(no: &importador::cena::No) -> bool {
    no.extras
        .as_ref()
        .and_then(|e| e.get("skp"))
        .and_then(|s| s.get("visivel"))
        .and_then(Value::as_bool)
        == Some(false)
}

fn extra_texto(no: &importador::cena::No, chave: &str) -> String {
    no.extras
        .as_ref()
        .and_then(|e| e.get("skp"))
        .and_then(|s| s.get(chave))
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_string()
}

fn extra_bool(no: &importador::cena::No, chave: &str) -> bool {
    no.extras
        .as_ref()
        .and_then(|e| e.get("skp"))
        .and_then(|s| s.get(chave))
        .and_then(Value::as_bool)
        .unwrap_or(false)
}

fn quantos_triangulos(cena: &Cena, no: usize) -> u64 {
    cena.nos[no]
        .malha
        .map_or(0, |m| cena.malhas[m].triangulos.len() as u64)
}

/// Triângulos visíveis da subárvore de `no` (zero se ele, ou a subárvore, estiver oculto).
fn triangulos_visiveis(cena: &Cena, no: usize) -> u64 {
    if oculto(&cena.nos[no]) {
        return 0;
    }
    quantos_triangulos(cena, no)
        + cena.nos[no]
            .filhos
            .iter()
            .map(|&f| triangulos_visiveis(cena, f))
            .sum::<u64>()
}

/// Índices dos nós acima de `no`, do pai até a raiz.
pub fn ancestrais(cena: &Cena, no: usize) -> Vec<usize> {
    let mut lista = Vec::new();
    let mut atual = cena.nos[no].pai;
    while let Some(p) = atual {
        lista.push(p);
        atual = cena.nos[p].pai;
    }
    lista
}

/// Os nós visíveis da subárvore de `no`, cada um com a matriz do bloco até ele (`t` é a matriz
/// de `no`, já com a `matriz_local` dele). Oculto corta a subárvore inteira.
fn nos_visiveis(cena: &Cena, no: usize, t: Mat, saida: &mut Vec<(usize, Mat)>) {
    if oculto(&cena.nos[no]) {
        return;
    }
    saida.push((no, t));
    for &f in &cena.nos[no].filhos {
        let filho = multiplica(&t, &cena.nos[f].matriz_local);
        nos_visiveis(cena, f, filho, saida);
    }
}

/// Direção do giro em planta do nó: coluna X da matriz global; se for vertical, a coluna Z;
/// se degenerar, zero (eixo X da planta).
fn direcao_do_no(cena: &Cena, no: usize) -> P2 {
    let m = &cena.nos[no].matriz_global;
    for c in [0, 2] {
        let d = para_obra(
            [m[c * 4], m[c * 4 + 1], m[c * 4 + 2]],
            cena.eixo_para_cima,
            None,
        );
        let n = (d[0] * d[0] + d[1] * d[1]).sqrt();
        if n > 1e-9 {
            return [d[0] / n, d[1] / n];
        }
    }
    [1.0, 0.0]
}

/// Arredonda a 0,1 mm e ordena: vértices de cada triângulo, depois os triângulos. Com inteiros,
/// não existe -0.
fn impressao_hash(mut tris: Vec<[[i64; 3]; 3]>) -> String {
    for t in &mut tris {
        t.sort();
    }
    tris.sort();
    let mut h = Sha256::new();
    for t in &tris {
        for v in t {
            for c in v {
                h.update(c.to_le_bytes());
            }
        }
    }
    h.finalize().iter().map(|b| format!("{b:02x}")).collect()
}

/// A cor base de um material (sRGB, 0 a 1) em `#RRGGBB`.
fn cor_hex(cor: [f64; 4]) -> String {
    let canal = |v: f64| (v.clamp(0.0, 1.0) * 255.0).round() as u8;
    format!(
        "#{:02X}{:02X}{:02X}",
        canal(cor[0]),
        canal(cor[1]),
        canal(cor[2])
    )
}

/// O material que cobre mais triângulos nos nós visíveis do bloco. Empate: o de menor índice.
fn material_do_bloco(cena: &Cena, visiveis: &[(usize, Mat)]) -> Option<MaterialDoBloco> {
    let mut contagem: BTreeMap<usize, u64> = BTreeMap::new();
    for &(d, _) in visiveis {
        let Some(m) = cena.nos[d].malha else { continue };
        for tri in &cena.malhas[m].triangulos {
            if let Some(mi) = tri.material {
                *contagem.entry(mi).or_insert(0) += 1;
            }
        }
    }
    let (&mi, _) = contagem
        .iter()
        .max_by(|a, b| a.1.cmp(b.1).then(b.0.cmp(a.0)))?;
    let material = cena.materiais.get(mi)?;
    Some(MaterialDoBloco {
        nome: material.nome.clone().unwrap_or_default(),
        cor: cor_hex(material.cor_base),
    })
}

/// Mede o bloco `b`, ou devolve `None` se ele não é bloco (raiz, oculto ou sem triângulos).
///
/// Espelhamento: se a parte 3x3 da matriz global do bloco tem determinante negativo, o X local
/// entra com o sinal trocado na impressão. Assim a peça espelhada (outra peça, para a marcenaria)
/// tem impressão diferente da original, e mover ou girar (determinante positivo) não muda nada.
fn medir_bloco(cena: &Cena, b: usize, deslocamento: Option<P3>) -> Option<BlocoMedido> {
    if cena.raizes.contains(&b) {
        return None;
    }
    let ancestrais = ancestrais(cena, b);
    if oculto(&cena.nos[b]) || ancestrais.iter().any(|&a| oculto(&cena.nos[a])) {
        return None;
    }
    let mut visiveis = Vec::new();
    nos_visiveis(cena, b, IDENTIDADE, &mut visiveis);
    let triangulos: u64 = visiveis
        .iter()
        .map(|&(d, _)| quantos_triangulos(cena, d))
        .sum();
    if triangulos == 0 {
        return None;
    }

    let mm = cena.mm_por_unidade;
    let eixo = cena.eixo_para_cima;
    let g_bloco = cena.nos[b].matriz_global;
    let escala = [0, 1, 2].map(|c| norma_da_coluna(&g_bloco, c) * mm);
    let sinal_x = if determinante_3x3(&g_bloco) < 0.0 {
        -1.0
    } else {
        1.0
    };

    let mut pontos: Vec<P2> = Vec::new();
    let mut z = (f64::INFINITY, f64::NEG_INFINITY);
    let mut impressao_tris: Vec<[[i64; 3]; 3]> = Vec::new();
    for &(d, t) in &visiveis {
        let no = &cena.nos[d];
        let Some(m) = no.malha else { continue };
        for tri in &cena.malhas[m].triangulos {
            let mut vertices = [[0i64; 3]; 3];
            for (k, p) in tri.posicoes.iter().enumerate() {
                let w = transforma(&no.matriz_global, *p);
                let w = [w[0] * mm, w[1] * mm, w[2] * mm];
                let o = para_obra(w, eixo, deslocamento);
                pontos.push([o[0], o[1]]);
                z.0 = z.0.min(o[2]);
                z.1 = z.1.max(o[2]);
                let l = transforma(&t, *p);
                vertices[k] = [
                    arredonda(sinal_x * l[0] * escala[0]),
                    arredonda(l[1] * escala[1]),
                    arredonda(l[2] * escala[2]),
                ];
            }
            vertices.sort();
            impressao_tris.push(vertices);
        }
    }

    let contorno = contorno_convexo(&pontos);
    let minimo = retangulo_minimo(&contorno);
    let eixos = caixa_na_direcao(&pontos, direcao_do_no(cena, b));
    let no = &cena.nos[b];
    Some(BlocoMedido {
        indice: b,
        pai: no.pai,
        profundidade: ancestrais.len(),
        ancestrais,
        nome: no.nome.clone().unwrap_or_default(),
        nome_gerado: extra_bool(no, "nome_gerado"),
        definicao: extra_texto(no, "definicao"),
        etiqueta: extra_texto(no, "etiqueta"),
        guid: extra_texto(no, "guid"),
        triangulos,
        proprios: quantos_triangulos(cena, b),
        material: material_do_bloco(cena, &visiveis),
        contorno,
        minimo,
        eixos,
        z_min: z.0,
        z_max: z.1,
        impressao: impressao_hash(impressao_tris),
    })
}

/// Todos os blocos da cena, na ordem dos nós (pré-ordem: pai antes do filho).
pub fn medir_blocos(cena: &Cena, deslocamento: Option<P3>) -> Vec<BlocoMedido> {
    (0..cena.nos.len())
        .filter_map(|b| medir_bloco(cena, b, deslocamento))
        .collect()
}

/// O índice proposto em JSON, e quantos blocos têm menos pontos de contorno que o completo.
/// O contorno passa por `simplifica_anel` (0,05 mm); se ainda tiver mais de 32 pontos, guarda os
/// 4 cantos do retângulo mínimo. Números a 0,01 mm; material (nome e cor) quando há.
pub fn indice_proposto(blocos: &[BlocoMedido]) -> (Value, usize) {
    let mut simplificados = 0;
    let itens: Vec<Value> = blocos
        .iter()
        .map(|b| {
            let reduzido = simplifica_anel(&b.contorno, TOLERANCIA_DO_CONTORNO_MM);
            let contorno: Vec<P2> = if reduzido.len() > MAX_PONTOS_DO_CONTORNO {
                b.minimo.cantos().to_vec()
            } else {
                reduzido
            };
            if contorno.len() < b.contorno.len() {
                simplificados += 1;
            }
            let contorno: Vec<[f64; 2]> = contorno
                .iter()
                .map(|p| [duas_casas(p[0]), duas_casas(p[1])])
                .collect();
            let mut item = json!({
                "indice": b.indice,
                "pai": b.pai,
                "nome": b.nome,
                "guid": b.guid,
                "definicao": b.definicao,
                "etiqueta": b.etiqueta,
                "contorno": contorno,
                "z_min": duas_casas(b.z_min),
                "z_max": duas_casas(b.z_max),
                "impressao": b.impressao,
            });
            if let Some(m) = &b.material {
                item["material"] = json!({ "nome": m.nome, "cor": m.cor });
            }
            item
        })
        .collect();
    (json!({ "blocos": itens }), simplificados)
}

/// A leitura direta do `.skp`, sem o escritor do `.glb` no meio (a "antes" do item 3). É a mesma
/// função pública que o importador usa (`editor::leitura_de_modelo`), com as opções padrão.
pub fn ler_direto(bytes: &[u8]) -> Result<Cena, String> {
    editor::leitura_de_modelo::ler_com_prazo(
        Formato::Skp,
        bytes,
        &SemRecursos,
        &Opcoes::default(),
        &Acompanhamento::default(),
        std::time::Duration::MAX,
    )
    .map_err(|e| categoria(&e))
}

/// Caixa (mínimo e máximo por eixo, nesta ordem), em mm na obra.
pub type Caixa = [f64; 6];

/// Um nó da lista leve de posição (item 3): só o que a comparação usa, sem a cena. A identidade
/// é nome, guid e nome do pai; a posição é a translação global, em mm na obra.
#[derive(Clone, Debug, PartialEq)]
pub struct NoDePosicao {
    pub nome: String,
    pub guid: String,
    /// Nome do pai (vazio na raiz ou sem nome).
    pub pai: String,
    /// A translação global do nó, em mm na obra. Só serve para escolher entre candidatos quando
    /// algum dos lados não tem caixa.
    pub posicao: P3,
    /// Caixa dos triângulos próprios do nó (os da malha dele, sem os dos filhos), em mm na obra,
    /// sem os degenerados. `None` quando não sobra nenhum.
    pub caixa: Option<Caixa>,
    /// Tem triângulo próprio não degenerado. Só esse nó entra na comparação, e só quando o
    /// outro lado também o tem.
    pub compara: bool,
}

/// Os nós visíveis com pelo menos um triângulo visível na subárvore, em pré-ordem por raiz.
/// Oculto corta a subárvore inteira. Triângulos não entram na identidade: a limpeza do programa
/// tira folhas sem malha, triângulos degenerados e duplicados, e isso não pode fazer a prova
/// desistir do arquivo.
fn nos_com_triangulo_em_ordem(cena: &Cena) -> Vec<usize> {
    fn desce(cena: &Cena, no: usize, saida: &mut Vec<usize>) {
        if oculto(&cena.nos[no]) || triangulos_visiveis(cena, no) == 0 {
            return;
        }
        saida.push(no);
        for &f in &cena.nos[no].filhos {
            desce(cena, f, saida);
        }
    }
    let mut saida = Vec::new();
    for &r in &cena.raizes {
        desce(cena, r, &mut saida);
    }
    saida
}

/// A lista leve de uma cena. `deslocamento` é o do B07 (só a cena limpa pode ter): é somado de
/// volta, para as duas listas ficarem no mesmo sistema. A leitura direta passa `None`.
fn lista_de_posicoes(cena: &Cena, deslocamento: Option<P3>) -> Vec<NoDePosicao> {
    nos_com_triangulo_em_ordem(cena)
        .into_iter()
        .map(|no| {
            let n = &cena.nos[no];
            let caixa = caixa_propria(cena, n, deslocamento);
            NoDePosicao {
                nome: n.nome.clone().unwrap_or_default(),
                guid: extra_texto(n, "guid"),
                pai: n
                    .pai
                    .and_then(|p| cena.nos[p].nome.clone())
                    .unwrap_or_default(),
                posicao: para_obra(
                    translacao_mm(&n.matriz_global, cena.mm_por_unidade),
                    cena.eixo_para_cima,
                    deslocamento,
                ),
                caixa,
                compara: caixa.is_some(),
            }
        })
        .collect()
}

/// A área, em mm², de um triângulo de três pontos em mm.
fn area_mm2(a: P3, b: P3, c: P3) -> f64 {
    let u = [b[0] - a[0], b[1] - a[1], b[2] - a[2]];
    let v = [c[0] - a[0], c[1] - a[1], c[2] - a[2]];
    let produto = [
        u[1] * v[2] - u[2] * v[1],
        u[2] * v[0] - u[0] * v[2],
        u[0] * v[1] - u[1] * v[0],
    ];
    0.5 * (produto[0] * produto[0] + produto[1] * produto[1] + produto[2] * produto[2]).sqrt()
}

/// A caixa (mínimo e máximo por eixo) dos triângulos próprios de `no`, no mundo, em mm na obra.
/// Usa só a malha do nó (os filhos ficam de fora) e ignora os degenerados, com a área mínima das
/// regras de inspeção. `None` se o nó não tem malha ou se não sobra triângulo.
fn caixa_propria(
    cena: &Cena,
    no: &importador::cena::No,
    deslocamento: Option<P3>,
) -> Option<Caixa> {
    let m = no.malha?;
    let area_minima = inspecao::RegrasDeInspecao::padrao().area_minima_mm2;
    let mut caixa: Option<Caixa> = None;
    for tri in &cena.malhas[m].triangulos {
        let pontos = tri.posicoes.map(|p| {
            let w = transforma(&no.matriz_global, p);
            para_obra(
                [
                    w[0] * cena.mm_por_unidade,
                    w[1] * cena.mm_por_unidade,
                    w[2] * cena.mm_por_unidade,
                ],
                cena.eixo_para_cima,
                deslocamento,
            )
        });
        if area_mm2(pontos[0], pontos[1], pontos[2]) < area_minima {
            continue;
        }
        let c = caixa.get_or_insert([
            f64::INFINITY,
            f64::INFINITY,
            f64::INFINITY,
            f64::NEG_INFINITY,
            f64::NEG_INFINITY,
            f64::NEG_INFINITY,
        ]);
        for p in pontos {
            for eixo in 0..3 {
                c[eixo] = c[eixo].min(p[eixo]);
                c[3 + eixo] = c[3 + eixo].max(p[eixo]);
            }
        }
    }
    caixa
}

/// O desvio, em mm, de um nó entre as duas listas: a maior diferença entre os seis números da
/// caixa própria. Sem caixa de um dos lados, a distância entre as origens.
fn desvio_do_no(antes: &NoDePosicao, depois: &NoDePosicao) -> f64 {
    match (antes.caixa, depois.caixa) {
        (Some(a), Some(b)) => a
            .iter()
            .zip(b.iter())
            .map(|(x, y)| (x - y).abs())
            .fold(0.0, f64::max),
        _ => distancia_mm(antes.posicao, depois.posicao),
    }
}

/// A identidade de um nó: nome, guid e nome do pai.
fn chave_do_no(n: &NoDePosicao) -> (&str, &str, &str) {
    (n.nome.as_str(), n.guid.as_str(), n.pai.as_str())
}

/// A distância, em mm, entre duas posições.
fn distancia_mm(a: P3, b: P3) -> f64 {
    let (dx, dy, dz) = (a[0] - b[0], a[1] - b[1], a[2] - b[2]);
    (dx * dx + dy * dy + dz * dz).sqrt()
}

/// Casa os nós de `depois` com os de `antes`. Os de `antes` pulados são os que a limpeza tirou.
/// Um nó de `depois` sem par devolve `None`.
///
/// Com irmãos de mesma identidade (nome, guid e nome do pai) e um do meio tirado, o casamento em
/// ordem casa o nó seguinte com o do meio e gera um deslocamento falso. Por isso o casamento é
/// feito nos dois sentidos: `esq[j]` é o primeiro par possível da esquerda para a direita, e
/// `dir[j]` o último possível da direita para a esquerda. Para cada `j`, o par é um nó de `antes`
/// de mesma identidade no intervalo `max(esq[j], anterior + 1)..=dir[j]`, em que `anterior` é o
/// índice escolhido para `j - 1` (no `j = 0`, o piso é `esq[0]`). Assim dois nós de `depois` nunca
/// casam com o mesmo nó de `antes`, e a escolha segue a ordem. O intervalo nunca fica vazio:
/// `dir[j]` está nele, porque `esq[j] <= dir[j]` e `anterior <= dir[j - 1] < dir[j]`.
/// Dentro do intervalo, o par é o nó com o mesmo tipo de caixa que `depois[j]` (com caixa ou
/// sem), e entre eles o de menor desvio (`desvio_do_no`); no empate, o primeiro índice. Só se não
/// houver nenhum desse tipo, vale o de menor desvio entre os outros. Sem empate, `esq == dir` e o
/// resultado é o mesmo de antes. Os índices de `antes` vão num `BTreeMap` por identidade, e só os
/// do grupo dentro do intervalo são percorridos.
fn alinhar(antes: &[NoDePosicao], depois: &[NoDePosicao]) -> Option<Vec<(usize, usize)>> {
    let mut grupos: BTreeMap<(&str, &str, &str), Vec<usize>> = BTreeMap::new();
    for (i, a) in antes.iter().enumerate() {
        grupos.entry(chave_do_no(a)).or_default().push(i);
    }

    // Esquerda para a direita: o primeiro índice de mesma identidade depois do anterior casado.
    let mut esq = Vec::with_capacity(depois.len());
    let mut inicio = 0;
    for d in depois {
        let grupo = grupos.get(&chave_do_no(d))?;
        let i = *grupo.get(grupo.partition_point(|&i| i < inicio))?;
        esq.push(i);
        inicio = i + 1;
    }

    // Direita para a esquerda: o último índice de mesma identidade antes do seguinte casado.
    let mut dir = vec![0; depois.len()];
    let mut fim = antes.len();
    for (j, d) in depois.iter().enumerate().rev() {
        let grupo = grupos.get(&chave_do_no(d))?;
        let k = grupo.partition_point(|&i| i < fim);
        let i = *grupo.get(k.checked_sub(1)?)?;
        dir[j] = i;
        fim = i;
    }

    let mut pares = Vec::with_capacity(depois.len());
    let mut anterior: Option<usize> = None;
    for (j, d) in depois.iter().enumerate() {
        let grupo = grupos.get(&chave_do_no(d))?;
        // Piso do intervalo: `esq[j]`, e nunca o índice que o par anterior já usou.
        let piso = anterior.map_or(esq[j], |a| esq[j].max(a + 1));
        let ini = grupo.partition_point(|&i| i < piso);
        let fim_excl = grupo.partition_point(|&i| i <= dir[j]);
        // Mesmo tipo de caixa que `d` vem antes; dentro do tipo, o menor desvio.
        let mesmo_tipo = |a: usize| antes[a].caixa.is_some() == d.caixa.is_some();
        let melhor = grupo[ini..fim_excl].iter().copied().min_by(|&a, &b| {
            (!mesmo_tipo(a))
                .cmp(&!mesmo_tipo(b))
                .then_with(|| desvio_do_no(&antes[a], d).total_cmp(&desvio_do_no(&antes[b], d)))
        })?;
        pares.push((melhor, j));
        anterior = Some(melhor);
    }
    Some(pares)
}

/// A translação de uma matriz global, em mm.
fn translacao_mm(m: &Mat, mm: f64) -> P3 {
    [m[12] * mm, m[13] * mm, m[14] * mm]
}

/// O maior desvio, em mm na obra, entre a leitura direta (`antes`) e a cena limpa (`depois`), as
/// duas listas de `lista_de_posicoes`. Os nós são casados por `alinhar`; um nó de `depois` sem par
/// devolve `None` ("não conferida"). Um nó de `depois` sem caixa própria (`compara` falso) fica de
/// fora. Um nó de `depois` com caixa pareado com um de `antes` sem caixa própria também devolve
/// `None`: não há o que comparar, e não sai um desvio parcial. Se nenhum par conta, o resultado é
/// `None` (não sai "conferido, zero"). A medida é a caixa (`desvio_do_no`), não a origem do nó: a
/// origem pode andar sem que a peça ande (o `.glb` põe o deslocamento da malha longe na matriz do nó).
pub fn maior_deslocamento_de_no(antes: &[NoDePosicao], depois: &[NoDePosicao]) -> Option<f64> {
    let mut maior: Option<f64> = None;
    for (i, j) in alinhar(antes, depois)? {
        if !depois[j].compara {
            continue;
        }
        if !antes[i].compara {
            return None;
        }
        let desvio = desvio_do_no(&antes[i], &depois[j]);
        maior = Some(maior.map_or(desvio, |m| m.max(desvio)));
    }
    maior
}

/// A pendência de posição (item 3) para o maior desvio da comparação. `None` quando não há
/// pendência; "não conferida" quando a comparação não saiu; o aviso, sem número, quando o desvio
/// passa de `LIMITE_DESLOCAMENTO_MM`. Nenhum texto traz algarismo de medida.
fn pendencia_de_posicao(desvio_mm: Option<f64>) -> Option<String> {
    match desvio_mm {
        None => Some(
            "posição não conferida: os nós visíveis da leitura direta e da cena limpa não batem"
                .to_string(),
        ),
        Some(d) if d > LIMITE_DESLOCAMENTO_MM => Some(AVISO_DESLOCAMENTO.to_string()),
        Some(_) => None,
    }
}

/// A posição de um projeto, montada inteira: o maior desvio (para a `Medicao`) e as pendências de
/// posição. `antes` é a leitura direta, lida no começo; `depois` é a lista da cena limpa. Se a
/// leitura direta falhou, a pendência diz isso com a categoria do erro, e o desvio sai `None`.
/// Senão, vale `pendencia_de_posicao` sobre o maior desvio.
fn posicao_da_medicao(
    antes: &Result<Vec<NoDePosicao>, String>,
    depois: &[NoDePosicao],
) -> (Option<f64>, Vec<String>) {
    match antes {
        Err(categoria) => (
            None,
            vec![format!(
                "posição não conferida: a leitura direta falhou ({categoria})"
            )],
        ),
        Ok(lista) => {
            let maior = maior_deslocamento_de_no(lista, depois);
            (maior, pendencia_de_posicao(maior).into_iter().collect())
        }
    }
}

/// Tamanho de um `ConteinerZip` com estas entradas, escrito em memória.
fn tamanho_do_zip(entradas: &[Entrada]) -> Result<u64, String> {
    let mut cursor = Cursor::new(Vec::new());
    ConteinerZip
        .escrever(entradas, &mut cursor)
        .map_err(|_| "a escrita do pacote falhou".to_string())?;
    Ok(cursor.into_inner().len() as u64)
}

/// Uma leitura de `.skp` por vez: o leitor tem trava de leituras simultâneas, e os testes do
/// mesmo binário rodam em paralelo. A prova lê os projetos em sequência, como o combinado.
static TRAVA_DE_LEITURA: std::sync::Mutex<()> = std::sync::Mutex::new(());

/// Mede um projeto inteiro pelo caminho do produto. O erro é `etapa: categoria`, sem nome de
/// arquivo nem texto do erro. `nome` é o nome que o produto vê: quem chama passa `projeto-<n>.skp`.
pub fn medir_projeto(bytes: &[u8], nome: &str) -> Result<Medicao, String> {
    let _vez = TRAVA_DE_LEITURA
        .lock()
        .unwrap_or_else(|erro| erro.into_inner());
    // Item 3, antes da sessão e do relógio: a leitura direta vira uma lista leve e a cena lida
    // sai daqui. Assim a segunda leitura não divide a memória com a sessão viva. Se ela falhar, o
    // produto segue e a posição fica "não conferida" (o erro que vale é o do produto).
    let antes = ler_direto(bytes).map(|cena| lista_de_posicoes(&cena, None));
    let inicio = Instant::now();
    let mut sessao = Sessao::nova();
    let mut importacao = sessao
        .preparar_importacao(bytes, nome, &SemRecursos)
        .map_err(|e| format!("abrir: {}", categoria_importar(&e)))?;

    let codigos: Vec<String> = importacao
        .decisoes()
        .iter()
        .map(|d| format!("{:?}", d.codigo))
        .collect();
    let mut decisoes: BTreeMap<String, usize> = BTreeMap::new();
    for (i, codigo) in codigos.iter().enumerate() {
        *decisoes.entry(codigo.clone()).or_insert(0) += 1;
        importacao
            .responder_decisao(i, false)
            .map_err(|e| format!("decisão: {}", categoria_importar(&e)))?;
    }
    if !importacao.pode_confirmar() {
        return Err("confirmar: faltam decisões".to_string());
    }
    let quarentena_codigos = importacao.quarentena_codigos().len();
    let quarentena_partes = importacao.partes_em_quarentena().len();
    let precisa_guardar_original = importacao.precisa_guardar_original();
    let nos_fora_da_cena_limpa = importacao.laudo().map(|laudo| {
        laudo
            .achados
            .iter()
            .filter(|a| a.codigo == Codigo::B15)
            .map(|a| a.quantidade)
            .sum::<u64>()
    });
    sessao
        .confirmar_importacao(&importacao, ComoEntra::Decoracao)
        .map_err(|e| format!("confirmar: {}", categoria_importar(&e)))?;

    // A vista é montada aqui; o relógio para logo depois (item 10).
    let vista = sessao.cena();
    let segundos_preparar = inicio.elapsed().as_secs_f64();
    let inicio_medir = Instant::now();

    let cena = importacao.cena();
    let deslocamento = deslocamento_b07(cena);
    let blocos = medir_blocos(cena, deslocamento);
    let posicoes_depois = lista_de_posicoes(cena, deslocamento);

    let raizes = cena.raizes.len();
    let triangulos: u64 = cena
        .raizes
        .iter()
        .map(|&r| triangulos_visiveis(cena, r))
        .sum();
    let triangulos_soltos_raiz: u64 = cena
        .raizes
        .iter()
        .map(|&r| {
            if oculto(&cena.nos[r]) {
                0
            } else {
                quantos_triangulos(cena, r)
            }
        })
        .sum();
    let profundidade_max = (0..cena.nos.len())
        .map(|i| ancestrais(cena, i).len())
        .max()
        .unwrap_or(0);
    let mut pendencias = Vec::new();
    if raizes != 1 {
        pendencias.push(format!("{raizes} raízes na cena (esperava 1)"));
    }
    if cena.medicao_incompleta.is_some() {
        pendencias.push("medição incompleta na cena".to_string());
    }
    // A posição de antes (lista lida no começo) contra a de depois (cena limpa). Sem números no
    // aviso; a montagem está em `posicao_da_medicao`.
    let (maior_deslocamento_mm, pendencias_de_posicao) =
        posicao_da_medicao(&antes, &posicoes_depois);
    pendencias.extend(pendencias_de_posicao);

    let vista_triangulos: u64 = vista
        .objetos
        .iter()
        .map(|o| o.malha.triangulos.len() as u64)
        .sum();
    let vista_a_menos = triangulos.saturating_sub(vista_triangulos);
    let (_, excesso) = ajustar_ao_teto_de_triangulos(vista, TETO_TOTAL_TRIANGULOS);

    let mut entradas = Vec::new();
    let mut bytes_recursos = 0u64;
    for (i, recurso) in sessao.arquivos_dos_recursos().values().enumerate() {
        bytes_recursos += recurso.tamanho_no_arquivo();
        entradas.push(Entrada {
            nome: format!("recursos/{i}.{}", recurso.extensao_no_arquivo()),
            bytes: recurso.conteudo_no_arquivo().into_owned(),
        });
    }
    for (i, laudo) in sessao.laudos().values().enumerate() {
        entradas.push(Entrada {
            nome: format!("laudos/{i}.json"),
            bytes: laudo.clone(),
        });
    }
    let bytes_axarq = tamanho_do_zip(&entradas)?;

    let (indice, contornos_simplificados) = indice_proposto(&blocos);
    let indice_cru =
        serde_json::to_vec(&indice).map_err(|_| "o índice não virou JSON".to_string())?;
    let bytes_indice_zip = tamanho_do_zip(&[Entrada {
        nome: "indice.json".to_string(),
        bytes: indice_cru.clone(),
    }])?;

    Ok(Medicao {
        blocos,
        nos: cena.nos.len(),
        profundidade_max,
        triangulos,
        triangulos_soltos_raiz,
        raizes,
        bytes_skp: bytes.len() as u64,
        bytes_recursos,
        bytes_axarq,
        precisa_guardar_original,
        recentrado: deslocamento.is_some(),
        bytes_indice_cru: indice_cru.len() as u64,
        bytes_indice_zip,
        contornos_simplificados,
        segundos_preparar,
        segundos_medir: inicio_medir.elapsed().as_secs_f64(),
        vista_triangulos,
        vista_a_menos,
        vista_omitiu: excesso.is_some(),
        vista_triangulos_omitidos: excesso.as_ref().map_or(0, |e| e.triangulos_omitidos),
        nos_fora_da_cena_limpa,
        quarentena_codigos,
        quarentena_partes,
        decisoes,
        pendencias,
        maior_deslocamento_mm,
    })
}

/// Gerador de `.skp` sintético (pelo escritor da OpenSKP), para os testes. Polegadas no
/// escritor; as dimensões e origens aqui são em mm.
#[cfg(test)]
pub(crate) mod geracao {
    use openskp::create::{
        ComponentDefinitionBuilder, DefinitionHandle, DefinitionOptions, FaceOptions,
        InstanceOptions, LayerOptions, SkpBuilder, create,
    };

    use super::P3;

    const MM_POR_POLEGADA: f64 = 25.4;

    /// Colocação de uma caixa na raiz.
    #[derive(Clone, Debug)]
    pub struct Colocacao {
        pub origem_mm: P3,
        pub giro_graus: f64,
        /// Escala por eixo (X, Y, Z), aplicada na própria instância.
        pub esticar: Option<P3>,
        pub oculto: bool,
    }

    impl Colocacao {
        pub fn na_origem() -> Self {
            Colocacao {
                origem_mm: [0.0, 0.0, 0.0],
                giro_graus: 0.0,
                esticar: None,
                oculto: false,
            }
        }
    }

    fn em_polegadas(p: P3) -> P3 {
        p.map(|v| v / MM_POR_POLEGADA)
    }

    /// As seis faces de uma caixa de `dims_mm` com o canto em `origem_mm`, em polegadas.
    fn faces_da_caixa(origem_mm: P3, dims_mm: P3) -> [[[f64; 3]; 4]; 6] {
        let [x0, y0, z0] = em_polegadas(origem_mm);
        let [w, p, h] = em_polegadas(dims_mm);
        let (x1, y1, z1) = (x0 + w, y0 + p, z0 + h);
        [
            [[x0, y0, z0], [x1, y0, z0], [x1, y1, z0], [x0, y1, z0]],
            [[x0, y0, z1], [x1, y0, z1], [x1, y1, z1], [x0, y1, z1]],
            [[x0, y0, z0], [x1, y0, z0], [x1, y0, z1], [x0, y0, z1]],
            [[x0, y1, z0], [x1, y1, z0], [x1, y1, z1], [x0, y1, z1]],
            [[x0, y0, z0], [x0, y1, z0], [x0, y1, z1], [x0, y0, z1]],
            [[x1, y0, z0], [x1, y1, z0], [x1, y1, z1], [x1, y0, z1]],
        ]
    }

    fn adicionar_faces_em(
        d: &mut ComponentDefinitionBuilder<'_>,
        origem_mm: P3,
        dims_mm: P3,
        opcoes: &FaceOptions,
    ) {
        for face in &faces_da_caixa(origem_mm, dims_mm) {
            d.add_face(face, opcoes).expect("face da caixa");
        }
    }

    fn definir_caixa(b: &mut SkpBuilder, nome: &str, dims_mm: P3) -> DefinitionHandle {
        let mut d = b
            .add_component_definition(nome, &DefinitionOptions::default())
            .expect("definição");
        adicionar_faces_em(&mut d, [0.0; 3], dims_mm, &FaceOptions::default());
        d.close().expect("fechar a definição")
    }

    fn opcoes_da_instancia(c: &Colocacao) -> InstanceOptions {
        InstanceOptions {
            translation: em_polegadas(c.origem_mm),
            rotation: (c.giro_graus != 0.0).then(|| ([0.0, 0.0, 1.0], c.giro_graus.to_radians())),
            matrix3x3: c
                .esticar
                .map(|e| [e[0], 0.0, 0.0, 0.0, e[1], 0.0, 0.0, 0.0, e[2]]),
            hidden: c.oculto,
            ..Default::default()
        }
    }

    /// Um .skp com uma caixa por (nome da definição, dimensões em mm, colocação) na raiz.
    /// Com `face_solta`, a raiz ganha uma face de 100 x 100 mm fora de qualquer componente.
    pub fn skp_de_caixas(caixas: &[(&str, P3, Colocacao)], face_solta: bool) -> Vec<u8> {
        let mut b = create();
        let handles: Vec<DefinitionHandle> = caixas
            .iter()
            .map(|(nome, dims, _)| definir_caixa(&mut b, nome, *dims))
            .collect();
        if face_solta {
            let [w, p, _] = em_polegadas([100.0, 100.0, 0.0]);
            b.add_face(
                &[[0.0, 0.0, 0.0], [w, 0.0, 0.0], [w, p, 0.0], [0.0, p, 0.0]],
                &FaceOptions::default(),
            )
            .expect("face solta na raiz");
        }
        for ((_, _, colocacao), handle) in caixas.iter().zip(handles) {
            b.add_instance(handle, &opcoes_da_instancia(colocacao))
                .expect("instância");
        }
        b.to_bytes().expect("bytes do .skp")
    }

    /// Uma caixa de 600 x 300 x 700 mm perto da origem e, na raiz, uma face de 100 x 100 mm a
    /// 300 m (300 000 mm) da origem: o caso que o escritor do `.glb` tratava mal (item 3; corrigido).
    pub fn skp_face_longe_e_caixa_perto() -> Vec<u8> {
        let mut b = create();
        let caixa = definir_caixa(&mut b, "Caixa perto", [600.0, 300.0, 700.0]);
        let [x0, y0, z0] = em_polegadas([300_000.0, 0.0, 0.0]);
        let [w, p, _] = em_polegadas([100.0, 100.0, 0.0]);
        b.add_face(
            &[
                [x0, y0, z0],
                [x0 + w, y0, z0],
                [x0 + w, y0 + p, z0],
                [x0, y0 + p, z0],
            ],
            &FaceOptions::default(),
        )
        .expect("face longe da origem");
        b.add_instance(caixa, &opcoes_da_instancia(&Colocacao::na_origem()))
            .expect("instância perto da origem");
        b.to_bytes().expect("bytes do .skp")
    }

    /// A cena da limpeza sem desvio: uma caixa perto da origem; um componente sem faces próprias,
    /// com uma peça dentro; um nó oculto; um componente com a mesma face duas vezes; uma face com
    /// vértice repetido (a limpeza tira o triângulo degenerado, bit a bit). Com `face_longe`, a
    /// raiz ganha uma face a 300 m da origem, o caso do item 3 (corrigido no escritor do `.glb`).
    /// Com isso a contagem de triângulos muda entre a leitura direta e a cena limpa.
    pub fn skp_limpeza(face_longe: bool) -> Vec<u8> {
        let mut b = create();
        let caixa = definir_caixa(&mut b, "Caixa perto", [600.0, 300.0, 700.0]);
        let escondida = definir_caixa(&mut b, "Escondida", [400.0, 400.0, 400.0]);
        let mut duplicada = b
            .add_component_definition("Face duplicada", &DefinitionOptions::default())
            .expect("componente com face duplicada");
        let [w, p, _] = em_polegadas([300.0, 200.0, 0.0]);
        let quadro = [[0.0, 0.0, 0.0], [w, 0.0, 0.0], [w, p, 0.0], [0.0, p, 0.0]];
        for _ in 0..2 {
            duplicada
                .add_face(&quadro, &FaceOptions::default())
                .expect("face da duplicada");
        }
        let duplicada = duplicada
            .close()
            .expect("fechar o componente com face duplicada");
        let mut degenerada = b
            .add_component_definition("Vertice repetido", &DefinitionOptions::default())
            .expect("componente com vértice repetido");
        // O último vértice repete o penúltimo: um dos dois triângulos sai com vértices iguais.
        degenerada
            .add_face(
                &[[0.0, 0.0, 0.0], [w, 0.0, 0.0], [w, p, 0.0], [w, p, 0.0]],
                &FaceOptions::default(),
            )
            .expect("face com vértice repetido");
        let degenerada = degenerada
            .close()
            .expect("fechar o componente com vértice repetido");
        // O escritor não grava componente sem geometria nenhuma: este não tem faces próprias e só
        // contém a peça com vértice repetido (um nó sem malha, com triângulos só abaixo dele).
        let mut sem_faces = b
            .add_component_definition("Sem faces", &DefinitionOptions::default())
            .expect("componente sem faces");
        sem_faces
            .add_instance(degenerada, &InstanceOptions::default())
            .expect("peça dentro do componente sem faces");
        let sem_faces = sem_faces.close().expect("fechar o componente sem faces");
        if face_longe {
            let [x0, y0, z0] = em_polegadas([300_000.0, 0.0, 0.0]);
            let [w, p, _] = em_polegadas([100.0, 100.0, 0.0]);
            b.add_face(
                &[
                    [x0, y0, z0],
                    [x0 + w, y0, z0],
                    [x0 + w, y0 + p, z0],
                    [x0, y0 + p, z0],
                ],
                &FaceOptions::default(),
            )
            .expect("face longe da origem");
        }
        b.add_instance(caixa, &opcoes_da_instancia(&Colocacao::na_origem()))
            .expect("caixa perto da origem");
        b.add_instance(
            escondida,
            &opcoes_da_instancia(&Colocacao {
                origem_mm: [3000.0, 0.0, 0.0],
                oculto: true,
                ..Colocacao::na_origem()
            }),
        )
        .expect("nó oculto");
        b.add_instance(sem_faces, &InstanceOptions::default())
            .expect("componente sem faces");
        b.add_instance(duplicada, &InstanceOptions::default())
            .expect("face duplicada");
        b.add_instance(degenerada, &InstanceOptions::default())
            .expect("peça degenerada");
        b.to_bytes().expect("bytes do .skp")
    }

    /// Uma parede de 3000 x 200 x 2600 mm com uma porta de 800 x 40 x 2000 mm dentro dela.
    pub fn skp_parede_com_porta() -> Vec<u8> {
        let mut b = create();
        let porta = definir_caixa(&mut b, "Porta", [800.0, 40.0, 2000.0]);
        let mut parede = b
            .add_component_definition("Parede", &DefinitionOptions::default())
            .expect("definição da parede");
        adicionar_faces_em(
            &mut parede,
            [0.0; 3],
            [3000.0, 200.0, 2600.0],
            &FaceOptions::default(),
        );
        parede
            .add_instance(
                porta,
                &InstanceOptions {
                    translation: em_polegadas([100.0, 80.0, 0.0]),
                    ..Default::default()
                },
            )
            .expect("porta dentro da parede");
        let parede = parede.close().expect("fechar a parede");
        b.add_instance(parede, &InstanceOptions::default())
            .expect("parede na raiz");
        b.to_bytes().expect("bytes do .skp")
    }

    /// Uma peça em L (1200 x 300 x 700 mm, mais 300 x 600 x 700 mm à direita), na raiz. Espelhada
    /// no X quando `espelhada`. Com `faces_proprias`, a própria definição tem as faces; sem elas,
    /// a peça é um grupo sem faces com as duas caixas dentro (só subcomponentes).
    pub fn skp_peca_em_l(faces_proprias: bool, espelhada: bool) -> Vec<u8> {
        const CAIXA_A: (P3, P3) = ([0.0, 0.0, 0.0], [1200.0, 300.0, 700.0]);
        const CAIXA_B: (P3, P3) = ([900.0, 0.0, 0.0], [300.0, 600.0, 700.0]);
        let mut b = create();
        let mut opcoes_raiz = InstanceOptions::default();
        if espelhada {
            opcoes_raiz.matrix3x3 = Some([-1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0]);
        }
        let handle = if faces_proprias {
            let mut d = b
                .add_component_definition("Peca em L", &DefinitionOptions::default())
                .expect("definição da peça");
            adicionar_faces_em(&mut d, CAIXA_A.0, CAIXA_A.1, &FaceOptions::default());
            adicionar_faces_em(&mut d, CAIXA_B.0, CAIXA_B.1, &FaceOptions::default());
            d.close().expect("fechar a peça")
        } else {
            let parte_a = definir_caixa(&mut b, "Parte A", CAIXA_A.1);
            let parte_b = definir_caixa(&mut b, "Parte B", CAIXA_B.1);
            let mut grupo = b
                .add_component_definition("Grupo em L", &DefinitionOptions::default())
                .expect("grupo");
            grupo
                .add_instance(
                    parte_a,
                    &InstanceOptions {
                        translation: em_polegadas(CAIXA_A.0),
                        ..Default::default()
                    },
                )
                .expect("parte A");
            grupo
                .add_instance(
                    parte_b,
                    &InstanceOptions {
                        translation: em_polegadas(CAIXA_B.0),
                        ..Default::default()
                    },
                )
                .expect("parte B");
            grupo.close().expect("fechar o grupo")
        };
        b.add_instance(handle, &opcoes_raiz).expect("peça na raiz");
        b.to_bytes().expect("bytes do .skp")
    }

    /// Uma peça com as próprias faces (600 x 300 x 700 mm) e uma caixa filha (200 x 100 x 100 mm)
    /// dentro dela; o B07 tem de recentrar quando a cena fica a mais de 10 km da origem. Item 4.
    ///
    /// Com `longe_no_local` falso, a geometria fica perto da origem do componente (faces na origem,
    /// filho em [100, 50, 0] mm) e a instância na raiz tem translação de 20 000 000 mm em X.
    /// Com `longe_no_local` verdadeiro, a distância está dentro do componente (faces e filho a
    /// 20 000 000 mm da origem dele) e a instância na raiz não tem translação: é o caso que aciona a
    /// malha longe do escritor do `.glb` (vértice a mais de 100 m da origem local), corrigido no
    /// escritor; o filho dela fica no lugar.
    pub fn skp_peca_longe_com_filho(longe_no_local: bool) -> Vec<u8> {
        const LONGE: P3 = [20_000_000.0, 0.0, 0.0];
        // A distância vai para um lugar só: dentro do componente, ou na instância da raiz.
        let deslocamento_local = if longe_no_local { LONGE } else { [0.0; 3] };
        let na_raiz = Colocacao {
            origem_mm: if longe_no_local { [0.0; 3] } else { LONGE },
            ..Colocacao::na_origem()
        };
        let mut b = create();
        let filho = definir_caixa(&mut b, "Filho", [200.0, 100.0, 100.0]);
        let mut d = b
            .add_component_definition("Peca longe", &DefinitionOptions::default())
            .expect("definição da peça longe");
        adicionar_faces_em(
            &mut d,
            deslocamento_local,
            [600.0, 300.0, 700.0],
            &FaceOptions::default(),
        );
        d.add_instance(
            filho,
            &InstanceOptions {
                translation: em_polegadas([deslocamento_local[0] + 100.0, 50.0, 0.0]),
                ..Default::default()
            },
        )
        .expect("filho dentro da peça longe");
        let peca = d.close().expect("fechar a peça longe");
        b.add_instance(peca, &opcoes_da_instancia(&na_raiz))
            .expect("peça longe na raiz");
        b.to_bytes().expect("bytes do .skp")
    }

    /// Um grupo sem faces (um bloco só com subcomponente) com uma caixa de 1200 x 600 x 700 mm.
    pub fn skp_grupo_com_caixa() -> Vec<u8> {
        let mut b = create();
        let caixa = definir_caixa(&mut b, "Caixa do grupo", [1200.0, 600.0, 700.0]);
        let mut grupo = b
            .add_component_definition("Grupo sem faces", &DefinitionOptions::default())
            .expect("grupo");
        grupo
            .add_instance(caixa, &InstanceOptions::default())
            .expect("caixa no grupo");
        let grupo = grupo.close().expect("fechar o grupo");
        b.add_instance(grupo, &InstanceOptions::default())
            .expect("grupo na raiz");
        b.to_bytes().expect("bytes do .skp")
    }

    /// Uma caixa de 600 x 300 x 700 mm dentro de um conjunto sem faces; o conjunto, escalado
    /// (x2 no X) dentro de um grupo que o gira em planta (37 graus); o grupo na raiz. Escala e
    /// giro ficam em níveis separados, porque o escritor não aceita os dois na mesma instância.
    pub fn skp_conjunto_escalado_e_girado() -> Vec<u8> {
        let mut b = create();
        let caixa = definir_caixa(&mut b, "Caixa aninhada", [600.0, 300.0, 700.0]);
        let mut conjunto = b
            .add_component_definition("Conjunto", &DefinitionOptions::default())
            .expect("conjunto");
        conjunto
            .add_instance(caixa, &InstanceOptions::default())
            .expect("caixa no conjunto");
        let conjunto = conjunto.close().expect("fechar o conjunto");
        let mut grupo = b
            .add_component_definition("Grupo girado", &DefinitionOptions::default())
            .expect("grupo");
        grupo
            .add_instance(
                conjunto,
                &InstanceOptions {
                    matrix3x3: Some([2.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0]),
                    ..Default::default()
                },
            )
            .expect("conjunto escalado no grupo");
        let grupo = grupo.close().expect("fechar o grupo");
        b.add_instance(
            grupo,
            &InstanceOptions {
                rotation: Some(([0.0, 0.0, 1.0], 37.0_f64.to_radians())),
                ..Default::default()
            },
        )
        .expect("grupo girado na raiz");
        b.to_bytes().expect("bytes do .skp")
    }

    /// Uma caixa de 1200 x 600 x 700 mm cuja definição, etiqueta (camada) e material têm a marca
    /// no nome. Para o teste de anonimato: o relatório não pode trazer a marca.
    pub fn skp_com_marcas(marca: &str) -> Vec<u8> {
        let mut b = create();
        let material = b
            .add_material(&format!("{marca}-material"), [255, 0, 0], None)
            .expect("material");
        let camada = b
            .add_layer(&format!("{marca}-etiqueta"), &LayerOptions::default())
            .expect("camada");
        let opcoes = FaceOptions {
            material: Some(material),
            layer: Some(camada),
            ..Default::default()
        };
        let mut d = b
            .add_component_definition(&format!("{marca}-definicao"), &DefinitionOptions::default())
            .expect("definição");
        adicionar_faces_em(&mut d, [0.0; 3], [1200.0, 600.0, 700.0], &opcoes);
        let handle = d.close().expect("fechar a definição");
        b.add_instance(
            handle,
            &InstanceOptions {
                layer: Some(camada),
                ..Default::default()
            },
        )
        .expect("instância");
        b.to_bytes().expect("bytes do .skp")
    }

    /// Uma pasta nova e única em `temp_dir()`, para um teste.
    pub fn pasta_temporaria(nome: &str) -> std::path::PathBuf {
        let agora = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        let pasta =
            std::env::temp_dir().join(format!("prova-ponte-{nome}-{}-{agora}", std::process::id()));
        std::fs::create_dir_all(&pasta).expect("criar a pasta do teste");
        pasta
    }
}

#[cfg(test)]
mod testes {
    use super::geracao::{
        Colocacao, pasta_temporaria, skp_com_marcas, skp_conjunto_escalado_e_girado, skp_de_caixas,
        skp_face_longe_e_caixa_perto, skp_grupo_com_caixa, skp_parede_com_porta, skp_peca_em_l,
    };
    use super::*;

    const TOL_MM: f64 = 0.05;

    fn perto(a: f64, b: f64, tol: f64) -> bool {
        (a - b).abs() <= tol
    }

    fn bloco_de_teste(lado_u: f64, lado_v: f64, altura: f64) -> BlocoMedido {
        let r = Retangulo {
            lado_u,
            lado_v,
            centro: [0.0, 0.0],
            u: [1.0, 0.0],
        };
        BlocoMedido {
            indice: 1,
            pai: None,
            profundidade: 1,
            ancestrais: vec![0],
            nome: String::new(),
            nome_gerado: false,
            definicao: String::new(),
            etiqueta: String::new(),
            guid: String::new(),
            triangulos: 12,
            proprios: 12,
            material: None,
            contorno: vec![[0.0, 0.0]],
            minimo: r,
            eixos: r,
            z_min: 0.0,
            z_max: altura,
            impressao: String::new(),
        }
    }

    /// A impressão do bloco de profundidade 1 (a peça da raiz) de um .skp.
    fn impressao_da_peca(bytes: &[u8], nome: &str) -> String {
        let m = medir_projeto(bytes, nome).expect("medir a peça");
        m.blocos
            .iter()
            .find(|b| b.profundidade == 1)
            .expect("a peça da raiz")
            .impressao
            .clone()
    }

    #[test]
    fn contorno_e_retangulo_girado_30_graus_dao_os_lados_certos() {
        let (w, p) = (1200.0_f64, 600.0_f64);
        let g = 30.0_f64.to_radians();
        let cantos = [
            (-w / 2.0, -p / 2.0),
            (w / 2.0, -p / 2.0),
            (w / 2.0, p / 2.0),
            (-w / 2.0, p / 2.0),
        ];
        let pontos: Vec<P2> = cantos
            .iter()
            .map(|&(x, y)| {
                [
                    x * g.cos() - y * g.sin() + 50.0,
                    x * g.sin() + y * g.cos() - 20.0,
                ]
            })
            .collect();
        let r = retangulo_minimo(&contorno_convexo(&pontos));
        assert!((r.lado_u - w).abs() < 1e-6, "largura {}", r.lado_u);
        assert!((r.lado_v - p).abs() < 1e-6, "profundidade {}", r.lado_v);
        assert!((r.centro[0] - 50.0).abs() < 1e-6 && (r.centro[1] + 20.0).abs() < 1e-6);
    }

    #[test]
    fn pontos_colineares_e_repetidos_nao_quebram_o_contorno() {
        let pontos: Vec<P2> = vec![[0.0, 0.0], [1.0, 1.0], [2.0, 2.0], [1.0, 1.0], [0.0, 0.0]];
        let contorno = contorno_convexo(&pontos);
        assert_eq!(contorno.len(), 2, "colineares: só as pontas");
        let r = retangulo_minimo(&contorno);
        assert!(r.lado_u.is_finite() && r.lado_v.is_finite());
        assert!(r.lado_v.abs() < 1e-9, "segmento não tem profundidade");
    }

    #[test]
    fn menos_de_tres_pontos_distintos_nao_da_panico() {
        assert!(contorno_convexo(&[]).is_empty());
        assert_eq!(contorno_convexo(&[[3.0, 4.0], [3.0, 4.0]]).len(), 1);
        let r = retangulo_minimo(&[]);
        assert_eq!(r.lado_u, 0.0);
        let r1 = retangulo_minimo(&[[3.0, 4.0]]);
        assert_eq!(r1.lado_v, 0.0);
        let _ = retangulo_minimo(&[[0.0, 0.0], [5.0, 0.0]]);
    }

    #[test]
    fn simplifica_tira_ponto_colinear_e_mantem_o_que_se_afasta() {
        let quadrado = [
            [0.0, 0.0],
            [500.0, 0.0],
            [1000.0, 0.0],
            [1000.0, 600.0],
            [0.0, 600.0],
        ];
        assert_eq!(
            simplifica_anel(&quadrado, TOLERANCIA_DO_CONTORNO_MM).len(),
            4
        );
        let com_desvio = [
            [0.0, 0.0],
            [500.0, 0.2],
            [1000.0, 0.0],
            [1000.0, 600.0],
            [0.0, 600.0],
        ];
        assert_eq!(
            simplifica_anel(&com_desvio, TOLERANCIA_DO_CONTORNO_MM).len(),
            5
        );
        assert_eq!(simplifica_anel(&[[0.0, 0.0], [1.0, 0.0]], 0.05).len(), 2);
    }

    #[test]
    fn caixa_girada_37_graus_mede_1200_600_700_no_retangulo_e_nos_eixos() {
        let bytes = skp_de_caixas(
            &[(
                "Caixa37",
                [1200.0, 600.0, 700.0],
                Colocacao {
                    giro_graus: 37.0,
                    ..Colocacao::na_origem()
                },
            )],
            false,
        );
        let m = medir_projeto(&bytes, "projeto-1.skp").expect("medir a caixa");
        assert_eq!(m.blocos.len(), 1, "uma instância, um bloco");
        let b = &m.blocos[0];
        assert!(
            perto(b.minimo.lado_u, 1200.0, TOL_MM),
            "min largura {}",
            b.minimo.lado_u
        );
        assert!(
            perto(b.minimo.lado_v, 600.0, TOL_MM),
            "min profundidade {}",
            b.minimo.lado_v
        );
        assert!(
            perto(b.eixos.lado_u, 1200.0, TOL_MM),
            "eixo X {}",
            b.eixos.lado_u
        );
        assert!(
            perto(b.eixos.lado_v, 600.0, TOL_MM),
            "eixo Y {}",
            b.eixos.lado_v
        );
        assert!(perto(b.altura(), 700.0, TOL_MM), "altura {}", b.altura());
    }

    #[test]
    fn movel_em_componente_aninhado_escalado_e_girado_mede_certo() {
        let m = medir_projeto(&skp_conjunto_escalado_e_girado(), "projeto-1.skp").expect("medir");
        // Raiz: grupo girado (nível 1); conjunto escalado (nível 2); caixa (nível 3).
        let caixa = m
            .blocos
            .iter()
            .find(|b| b.profundidade == 3)
            .expect("a caixa dentro do conjunto");
        assert!(
            perto(caixa.minimo.lado_u, 1200.0, TOL_MM),
            "{}",
            caixa.minimo.lado_u
        );
        assert!(
            perto(caixa.minimo.lado_v, 300.0, TOL_MM),
            "{}",
            caixa.minimo.lado_v
        );
        assert!(perto(caixa.altura(), 700.0, TOL_MM), "{}", caixa.altura());
    }

    #[test]
    fn caixa_longe_da_origem_mantem_o_centro_no_lugar() {
        // Mais de 10 km (10 000 000 mm): se o B07 recentrou, o deslocamento tem de voltar.
        let (x0, y0) = (10_000_600.0_f64, 2_000_300.0_f64);
        let bytes = skp_de_caixas(
            &[(
                "Longe",
                [1200.0, 600.0, 700.0],
                Colocacao {
                    origem_mm: [x0, y0, 0.0],
                    ..Colocacao::na_origem()
                },
            )],
            false,
        );
        let m = medir_projeto(&bytes, "projeto-1.skp").expect("medir a caixa longe");
        assert!(m.recentrado, "o B07 tem de ter recentrado a cena");
        let c = m.blocos[0].minimo.centro;
        assert!(
            perto(c[0], x0 + 600.0, TOL_MM),
            "x {} vs {}",
            c[0],
            x0 + 600.0
        );
        assert!(
            perto(c[1], y0 + 300.0, TOL_MM),
            "y {} vs {}",
            c[1],
            y0 + 300.0
        );
    }

    #[test]
    fn bloco_pai_com_filho_entra_como_dois_e_o_pai_cobre_o_filho() {
        let m = medir_projeto(&skp_parede_com_porta(), "projeto-1.skp").expect("medir a parede");
        assert_eq!(m.blocos.len(), 2, "parede e porta");
        let parede = m
            .blocos
            .iter()
            .find(|b| b.profundidade == 1)
            .expect("a parede");
        let porta = m
            .blocos
            .iter()
            .find(|b| b.profundidade == 2)
            .expect("a porta");
        assert!(
            porta.ancestrais.contains(&parede.indice),
            "a porta fica dentro da parede"
        );
        assert!(perto(parede.minimo.lado_u, 3000.0, TOL_MM));
        assert!(perto(parede.altura(), 2600.0, TOL_MM));
        assert!(perto(porta.minimo.lado_u, 800.0, TOL_MM));
        assert!(perto(porta.altura(), 2000.0, TOL_MM));
        assert!(parede.z_max >= porta.z_max - TOL_MM && parede.z_min <= porta.z_min + TOL_MM);
        assert_eq!(parede.proprios, 12, "a parede tem as próprias faces");
    }

    #[test]
    fn no_oculto_nao_vira_bloco_e_a_geometria_da_raiz_conta_como_solta() {
        let bytes = skp_de_caixas(
            &[
                ("Visivel", [600.0, 600.0, 600.0], Colocacao::na_origem()),
                (
                    "Escondida",
                    [400.0, 400.0, 400.0],
                    Colocacao {
                        origem_mm: [3000.0, 0.0, 0.0],
                        oculto: true,
                        ..Colocacao::na_origem()
                    },
                ),
            ],
            true,
        );
        let m = medir_projeto(&bytes, "projeto-1.skp").expect("medir");
        assert_eq!(m.blocos.len(), 1, "só o visível");
        assert!(m.triangulos_soltos_raiz > 0, "a face da raiz é solta");
        assert_eq!(m.raizes, 1);
        assert_eq!(
            m.nos_fora_da_cena_limpa,
            Some(1),
            "o nó oculto sai da cena limpa e conta pelo B15 do laudo"
        );
    }

    #[test]
    fn impressao_nao_muda_ao_mover_ou_girar_e_muda_ao_esticar() {
        let um = medir_projeto(
            &skp_de_caixas(
                &[("Peca", [1200.0, 600.0, 700.0], Colocacao::na_origem())],
                false,
            ),
            "projeto-1.skp",
        )
        .expect("medir");
        let movida = medir_projeto(
            &skp_de_caixas(
                &[(
                    "Peca",
                    [1200.0, 600.0, 700.0],
                    Colocacao {
                        origem_mm: [5000.0, 3000.0, 0.0],
                        giro_graus: 50.0,
                        ..Colocacao::na_origem()
                    },
                )],
                false,
            ),
            "projeto-1.skp",
        )
        .expect("medir");
        let esticada = medir_projeto(
            &skp_de_caixas(
                &[(
                    "Peca",
                    [1200.0, 600.0, 700.0],
                    Colocacao {
                        esticar: Some([1.5, 1.0, 1.0]),
                        ..Colocacao::na_origem()
                    },
                )],
                false,
            ),
            "projeto-1.skp",
        )
        .expect("medir");
        let h_um = &um.blocos[0].impressao;
        assert_eq!(h_um, &movida.blocos[0].impressao, "mover e girar não mudam");
        assert_ne!(h_um, &esticada.blocos[0].impressao, "esticar muda");
    }

    #[test]
    fn espelhado_muda_a_impressao_com_faces_proprias_e_so_com_subcomponentes() {
        for faces_proprias in [true, false] {
            let original =
                impressao_da_peca(&skp_peca_em_l(faces_proprias, false), "projeto-1.skp");
            let espelho = impressao_da_peca(&skp_peca_em_l(faces_proprias, true), "projeto-1.skp");
            assert_ne!(
                original, espelho,
                "peça em L espelhada tem impressão diferente (faces próprias: {faces_proprias})"
            );
        }
    }

    #[test]
    fn grupo_sem_faces_com_uma_caixa_conta_dois_blocos() {
        let m = medir_projeto(&skp_grupo_com_caixa(), "projeto-1.skp").expect("medir o grupo");
        assert_eq!(m.blocos.len(), 2, "o grupo e a caixa dentro dele");
        let grupo = m
            .blocos
            .iter()
            .find(|b| b.profundidade == 1)
            .expect("grupo");
        assert_eq!(grupo.proprios, 0, "o grupo não tem faces próprias");
        assert_eq!(grupo.triangulos, 12);
    }

    #[test]
    fn material_do_bloco_e_cor_no_indice_quando_ha() {
        let m = medir_projeto(&skp_com_marcas("Vermelho"), "projeto-1.skp").expect("medir");
        let material = m.blocos[0].material.as_ref().expect("há material");
        assert_eq!(material.cor, "#FF0000");
        assert_eq!(material.nome, "Vermelho-material");
        let (indice, _) = indice_proposto(&m.blocos);
        assert_eq!(indice["blocos"][0]["material"]["cor"], "#FF0000");
        // Sem material no bloco, a chave não sai do índice.
        let (indice_sem, _) = indice_proposto(&[bloco_de_teste(100.0, 50.0, 10.0)]);
        assert!(
            indice_sem["blocos"][0].get("material").is_none(),
            "sem material não sai"
        );
    }

    #[test]
    fn indice_simplifica_contorno_acima_de_32_pontos() {
        let mut grande = bloco_de_teste(100.0, 50.0, 10.0);
        grande.contorno = (0..40)
            .map(|i| {
                let a = i as f64 * std::f64::consts::TAU / 40.0;
                [a.cos() * 50.0, a.sin() * 50.0]
            })
            .collect();
        let pequeno = bloco_de_teste(100.0, 50.0, 10.0);
        let (json, simplificados) = indice_proposto(&[grande, pequeno]);
        assert_eq!(simplificados, 1);
        let blocos = json["blocos"].as_array().expect("lista");
        assert_eq!(blocos[0]["contorno"].as_array().expect("contorno").len(), 4);
        assert_eq!(blocos[1]["contorno"].as_array().expect("contorno").len(), 1);
    }

    #[test]
    fn categoria_do_erro_nao_traz_o_texto_do_arquivo() {
        let erro = medir_projeto(b"SEGREDO isto nao e um modelo", "projeto-1.skp")
            .expect_err("não é um modelo");
        assert!(erro.starts_with("abrir: Arquivo/"), "{erro}");
        assert!(
            !erro.contains("SEGREDO") && !erro.contains("modelo"),
            "{erro}"
        );
    }

    /// Item 8: a categoria é o nome exato da variante, com o texto de dentro fora.
    #[test]
    fn categoria_confere_o_nome_exato_da_variante() {
        let cancelado = ErroImportar::Arquivo(ErroImportacao::Cancelado);
        assert_eq!(categoria_importar(&cancelado), "Arquivo/Cancelado");
        let sem_leitor = ErroImportar::Arquivo(ErroImportacao::SkpPeloLeitorSkp);
        assert_eq!(categoria_importar(&sem_leitor), "Arquivo/SkpPeloLeitorSkp");
    }

    /// Item 3: a face solta a 300 m na raiz não faz o componente perto da origem sair do lugar
    /// (o defeito do `.glb` foi corrigido), e não há aviso. O aviso fica como vigia.
    #[test]
    fn face_solta_longe_na_raiz_nao_desloca_o_componente_nem_avisa() {
        let bytes = skp_face_longe_e_caixa_perto();
        let m = medir_projeto(&bytes, "projeto-1.skp").expect("medir");
        let deslocamento = m.maior_deslocamento_mm.expect("a comparação foi feita");
        assert!(deslocamento < 0.05, "o componente andou {deslocamento} mm");
        assert!(
            !m.pendencias.iter().any(|p| p == AVISO_DESLOCAMENTO),
            "{:?}",
            m.pendencias
        );
    }

    /// O controle do item 3: sem geometria longe, nada sai do lugar e não há aviso.
    #[test]
    fn caixa_perto_da_origem_nao_dispara_o_aviso_de_deslocamento() {
        let bytes = geracao::skp_de_caixas(
            &[("Caixa", [600.0, 300.0, 700.0], Colocacao::na_origem())],
            true,
        );
        let m = medir_projeto(&bytes, "projeto-1.skp").expect("medir");
        assert!(m.maior_deslocamento_mm.expect("comparado") < 0.05);
        assert!(!m.pendencias.iter().any(|p| p == AVISO_DESLOCAMENTO));
    }

    /// Item 3: com a cena de `skp_limpeza(false)`, a posição continua comparada (há valor, não
    /// "não conferida"), a diferença é menor que 0,05 mm e não há pendência. Este teste não confere
    /// que a limpeza tirou algo; isso é de `limpeza_de_verdade_encurta_a_lista_e_a_posicao_continua_conferida`.
    #[test]
    fn limpeza_sem_desvio_compara_e_nao_deixa_pendencia() {
        let bytes = geracao::skp_limpeza(false);
        let m = medir_projeto(&bytes, "projeto-1.skp").expect("medir");
        let d = m
            .maior_deslocamento_mm
            .expect("comparada, mesmo com a limpeza");
        assert!(perto(d, 0.0, TOL_MM), "{d} mm");
        assert!(m.pendencias.is_empty(), "{:?}", m.pendencias);
    }

    /// O mesmo, com a face solta a 300 m na raiz: a caixa não sai do lugar, a limpeza não deixa
    /// nó sem par e não há aviso (o defeito do `.glb` foi corrigido).
    #[test]
    fn limpeza_com_no_longe_nao_desloca_nem_avisa() {
        let bytes = geracao::skp_limpeza(true);
        let m = medir_projeto(&bytes, "projeto-1.skp").expect("medir");
        let d = m.maior_deslocamento_mm.expect("comparada");
        assert!(d < 0.05, "{d} mm");
        assert!(
            !m.pendencias.iter().any(|p| p == AVISO_DESLOCAMENTO),
            "{:?}",
            m.pendencias
        );
        assert!(
            !m.pendencias.iter().any(|p| p.contains("não conferida")),
            "{:?}",
            m.pendencias
        );
    }

    /// Um nó com triângulo próprio, de caixa reduzida a um ponto em `x` (mm).
    fn no_de_posicao(nome: &str, guid: &str, pai: &str, x: f64) -> NoDePosicao {
        NoDePosicao {
            nome: nome.into(),
            guid: guid.into(),
            pai: pai.into(),
            posicao: [x, 0.0, 0.0],
            caixa: Some([x, 0.0, 0.0, x, 0.0, 0.0]),
            compara: true,
        }
    }

    /// O cursor pula o que a limpeza tirou e recusa o que não tem par, em ordem e por identidade.
    #[test]
    fn alinhar_pula_o_que_a_limpeza_tirou_e_recusa_o_que_nao_tem_par() {
        let antes = [
            no_de_posicao("lixo", "", "raiz", 0.0),
            no_de_posicao("a", "g1", "raiz", 0.0),
            no_de_posicao("b", "g2", "raiz", 0.0),
        ];
        let depois = [
            no_de_posicao("a", "g1", "raiz", 0.0),
            no_de_posicao("b", "g2", "raiz", 0.0),
        ];
        assert_eq!(alinhar(&antes, &depois), Some(vec![(1, 0), (2, 1)]));
        // Fora de ordem: quando `b` chega, o cursor já passou de `a`.
        let trocada = [depois[1].clone(), depois[0].clone()];
        assert_eq!(alinhar(&antes, &trocada), None);
        // Mesmo nome e pai, outro guid: não casa.
        assert_eq!(
            alinhar(&antes, &[no_de_posicao("a", "g9", "raiz", 0.0)]),
            None
        );
        // Mesmo nome e guid, outro pai: não casa.
        assert_eq!(
            alinhar(&antes, &[no_de_posicao("a", "g1", "outro", 0.0)]),
            None
        );
        // Nó que a leitura direta não tem: não casa.
        assert_eq!(
            alinhar(&antes, &[no_de_posicao("novo", "g3", "raiz", 0.0)]),
            None
        );
    }

    /// O deslocamento sai só dos nós que comparam, em mm; um nó sem par dá "não conferida" (None).
    #[test]
    fn maior_deslocamento_so_mede_o_que_compara_e_none_sem_par() {
        let antes = [
            no_de_posicao("a", "g1", "raiz", 0.0),
            no_de_posicao("b", "g2", "raiz", 0.0),
        ];
        let mut depois = [
            no_de_posicao("a", "g1", "raiz", 0.0),
            no_de_posicao("b", "g2", "raiz", 300.0),
        ];
        depois[1].compara = false;
        assert!(maior_deslocamento_de_no(&antes, &depois).is_some_and(|d| perto(d, 0.0, TOL_MM)));
        depois[1].compara = true;
        assert!(maior_deslocamento_de_no(&antes, &depois).is_some_and(|d| perto(d, 300.0, TOL_MM)));
        let novo = [
            no_de_posicao("a", "g1", "raiz", 0.0),
            no_de_posicao("c", "g3", "raiz", 0.0),
        ];
        assert_eq!(maior_deslocamento_de_no(&antes, &novo), None);
    }

    /// Um nó `G` com a origem em `origem_x` (mm) e, se houver, caixa de um ponto em `caixa_x`.
    /// Sem `caixa_x`, é o nó sem triângulo próprio (`compara` falso).
    fn no_g(origem_x: f64, caixa_x: Option<f64>) -> NoDePosicao {
        NoDePosicao {
            nome: "G".into(),
            guid: "g".into(),
            pai: "raiz".into(),
            posicao: [origem_x, 0.0, 0.0],
            caixa: caixa_x.map(|x| [x, 0.0, 0.0, x, 0.0, 0.0]),
            compara: caixa_x.is_some(),
        }
    }

    /// `antes` tem um G sem caixa (origem em x = 1000) e um G com caixa em
    /// x = 2000. O nó de `depois` tem caixa em x = -298 000 e a mesma origem do G sem caixa. Pela
    /// origem o par seria o G sem caixa e o desvio sairia 0; o certo é casar com o que tem caixa e
    /// medir a caixa: 300 000 mm.
    #[test]
    fn no_com_caixa_em_depois_casa_com_o_que_tem_caixa_e_mede_a_caixa() {
        let antes = [no_g(1000.0, None), no_g(2000.0, Some(2000.0))];
        let depois = [no_g(1000.0, Some(-298_000.0))];
        assert_eq!(alinhar(&antes, &depois), Some(vec![(1, 0)]));
        let d = maior_deslocamento_de_no(&antes, &depois).expect("comparado");
        assert!(perto(d, 300_000.0, TOL_MM), "{d} mm");
    }

    /// O simétrico: `depois` sem caixa prefere o candidato sem caixa, mesmo que o de caixa tenha
    /// a origem mais perto.
    #[test]
    fn no_sem_caixa_em_depois_casa_com_o_que_nao_tem_caixa() {
        let antes = [no_g(0.0, Some(0.0)), no_g(1000.0, None)];
        let depois = [no_g(0.0, None)];
        assert_eq!(alinhar(&antes, &depois), Some(vec![(1, 0)]));
    }

    /// Um par com caixa de um lado só não mede nada: sem nenhum par que conte, o resultado é
    /// `None` ("não conferida"), e não zero.
    #[test]
    fn par_com_caixa_de_um_lado_so_nao_conta_e_sem_par_que_conte_da_none() {
        let antes = [no_g(0.0, None)];
        let depois = [no_g(0.0, Some(0.0))];
        assert_eq!(alinhar(&antes, &depois), Some(vec![(0, 0)]));
        assert_eq!(maior_deslocamento_de_no(&antes, &depois), None);
    }

    /// Um nó de `depois` com caixa pareado com um de `antes` sem caixa dá `None`, mesmo com outro
    /// par que conta: não sai um desvio parcial. (Antes da correção, o par que não contava era
    /// pulado e o outro dava `Some(0)`.)
    #[test]
    fn no_com_caixa_pareado_com_no_sem_caixa_da_none_mesmo_com_outro_par_que_conta() {
        let mut antes = [
            no_de_posicao("a", "g1", "raiz", 0.0),
            no_de_posicao("b", "g2", "raiz", 0.0),
        ];
        antes[1].caixa = None;
        antes[1].compara = false;
        let depois = [
            no_de_posicao("a", "g1", "raiz", 0.0),
            no_de_posicao("b", "g2", "raiz", 0.0),
        ];
        assert_eq!(alinhar(&antes, &depois), Some(vec![(0, 0), (1, 1)]));
        assert_eq!(maior_deslocamento_de_no(&antes, &depois), None);
    }

    /// Dois nós de `depois` não casam com o mesmo nó de `antes`: o segundo escolhe depois do
    /// primeiro. Com o do meio tirado, o deslocamento sai o do nó movido, e não um falso zero.
    #[test]
    fn dois_nos_de_depois_nao_casam_com_o_mesmo_no_de_antes() {
        let antes = [
            no_g(0.0, None),
            no_g(0.0, Some(0.0)),
            no_g(300_000.0, Some(300_000.0)),
        ];
        let depois = [no_g(0.0, Some(0.0)), no_g(0.0, Some(0.0))];
        assert_eq!(alinhar(&antes, &depois), Some(vec![(1, 0), (2, 1)]));
        let d = maior_deslocamento_de_no(&antes, &depois).expect("comparado");
        assert!(perto(d, 300_000.0, TOL_MM), "{d} mm");
    }

    /// A posição do projeto, montada inteira. Um nó movido 300 m dá o aviso e o maior desvio; um
    /// nó parado não dá pendência; com a leitura direta em erro, sai a pendência de sempre e o
    /// desvio fica `None`.
    #[test]
    fn posicao_da_medicao_avisa_no_movido_e_pendencia_de_sempre_com_leitura_em_erro() {
        let antes = Ok(vec![no_de_posicao("a", "g1", "raiz", 0.0)]);
        let movido = [no_de_posicao("a", "g1", "raiz", 300_000.0)];
        let (maior, pendencias) = posicao_da_medicao(&antes, &movido);
        assert!(maior.is_some_and(|d| perto(d, 300_000.0, TOL_MM)));
        assert_eq!(pendencias, vec![AVISO_DESLOCAMENTO.to_string()]);
        let parado = [no_de_posicao("a", "g1", "raiz", 0.0)];
        let (_, pendencias) = posicao_da_medicao(&antes, &parado);
        assert!(pendencias.is_empty(), "{pendencias:?}");
        let falhou: Result<Vec<NoDePosicao>, String> = Err("abrir: erro de leitura".to_string());
        let (maior, pendencias) = posicao_da_medicao(&falhou, &movido);
        assert_eq!(maior, None);
        assert_eq!(
            pendencias,
            vec![
                "posição não conferida: a leitura direta falhou (abrir: erro de leitura)"
                    .to_string()
            ]
        );
    }

    /// A decisão de pendência de posição, dado só o maior desvio. Acima do limite dá o aviso; até
    /// o limite, nada; sem comparação, "não conferida". Nenhum texto traz algarismo de medida.
    #[test]
    fn pendencia_de_posicao_avisa_so_acima_do_limite_e_nao_traz_numero() {
        assert_eq!(
            pendencia_de_posicao(Some(300_000.0)),
            Some(AVISO_DESLOCAMENTO.to_string())
        );
        assert_eq!(pendencia_de_posicao(Some(0.05)), None);
        assert_eq!(pendencia_de_posicao(Some(LIMITE_DESLOCAMENTO_MM)), None);
        let nao_conferida = pendencia_de_posicao(None).expect("sem comparação, há pendência");
        assert!(nao_conferida.contains("não conferida"), "{nao_conferida}");
        for texto in [AVISO_DESLOCAMENTO.to_string(), nao_conferida] {
            assert!(
                !texto.chars().any(|c| c.is_ascii_digit()),
                "o texto traz número: {texto}"
            );
        }
    }

    /// Item 1 da correção 4: irmãos de mesma identidade com o do meio tirado. O casamento em ordem
    /// casava o nó de x = 2000 com o do meio (x = 1000), e o deslocamento saía falso.
    #[test]
    fn irmaos_de_mesma_identidade_com_o_do_meio_tirado_casam_pelo_mais_perto() {
        let antes = [
            no_de_posicao("G", "g", "raiz", 0.0),
            no_de_posicao("G", "g", "raiz", 1000.0),
            no_de_posicao("G", "g", "raiz", 2000.0),
        ];
        let sem_do_meio = [
            no_de_posicao("G", "g", "raiz", 0.0),
            no_de_posicao("G", "g", "raiz", 2000.0),
        ];
        let d = maior_deslocamento_de_no(&antes, &sem_do_meio).expect("casou");
        assert!(perto(d, 0.0, TOL_MM), "{d} mm");
        let movido = [
            no_de_posicao("G", "g", "raiz", 0.0),
            no_de_posicao("G", "g", "raiz", 302000.0),
        ];
        let d = maior_deslocamento_de_no(&antes, &movido).expect("casou");
        assert!(perto(d, 300000.0, TOL_MM), "{d} mm");
    }

    /// Item 3 da correção 4, ponta a ponta com a cena montada à mão: três irmãos de mesma identidade
    /// (A, D, B), com D só de triângulo degenerado; um componente vazio; um nó oculto; uma face
    /// duplicada em B. `inspecao` tira o degenerado, a duplicata, o oculto e o vazio. A lista depois
    /// é menor, a posição continua conferida (diferença abaixo de 0,05 mm), e um nó movido 300 m
    /// aparece como desvio acima de 1 mm.
    #[test]
    fn limpeza_de_verdade_encurta_a_lista_e_a_posicao_continua_conferida() {
        use importador::candidatas::Triangulo;
        use importador::cena::{Formato, Malha, No};

        let tri = |posicoes: [[f64; 3]; 3]| Triangulo {
            posicoes,
            uvs: None,
            uv_para_veio: true,
            material: None,
        };
        let cheio = tri([[0.0, 0.0, 0.0], [600.0, 0.0, 0.0], [0.0, 300.0, 0.0]]);
        let menor = tri([[0.0, 0.0, 0.0], [300.0, 0.0, 0.0], [0.0, 200.0, 0.0]]);
        let degenerado = tri([[0.0, 0.0, 0.0], [100.0, 0.0, 0.0], [100.0, 0.0, 0.0]]);
        let no = |nome: Option<&str>,
                  guid: &str,
                  pai: Option<usize>,
                  filhos: Vec<usize>,
                  malha: Option<usize>,
                  x: f64,
                  visivel: bool| {
            let mut matriz = IDENTIDADE;
            matriz[12] = x;
            No {
                indice_origem: 0,
                nome: nome.map(str::to_string),
                pai,
                filhos,
                matriz_local: matriz,
                matriz_global: matriz,
                malha,
                extras: Some(json!({"skp": {"guid": guid, "visivel": visivel}})),
                candidata: None,
                corpos: Vec::new(),
            }
        };
        let cena = Cena {
            formato: Formato::Glb,
            nos: vec![
                // 0: raiz. 1, 3, 5: A, D e B, irmãos de mesma identidade. 2, 4, 6: as caixas
                // filhas. 7: componente vazio. 8: nó oculto.
                no(None, "", None, vec![1, 3, 5, 7, 8], None, 0.0, true),
                no(Some("Peca"), "g-peca", Some(0), vec![2], Some(0), 0.0, true),
                no(Some("Filho"), "fa", Some(1), Vec::new(), Some(1), 0.0, true),
                no(
                    Some("Peca"),
                    "g-peca",
                    Some(0),
                    vec![4],
                    Some(2),
                    1000.0,
                    true,
                ),
                no(
                    Some("Filho"),
                    "fd",
                    Some(3),
                    Vec::new(),
                    Some(3),
                    1000.0,
                    true,
                ),
                no(
                    Some("Peca"),
                    "g-peca",
                    Some(0),
                    vec![6],
                    Some(4),
                    2000.0,
                    true,
                ),
                no(
                    Some("Filho"),
                    "fb",
                    Some(5),
                    Vec::new(),
                    Some(5),
                    2000.0,
                    true,
                ),
                no(Some("Vazio"), "gv", Some(0), Vec::new(), None, 0.0, true),
                no(
                    Some("Oculto"),
                    "go",
                    Some(0),
                    Vec::new(),
                    Some(6),
                    0.0,
                    false,
                ),
            ],
            raizes: vec![0],
            malhas: vec![
                Malha {
                    nome: None,
                    triangulos: vec![cheio],
                    extras: None,
                },
                Malha {
                    nome: None,
                    triangulos: vec![menor],
                    extras: None,
                },
                Malha {
                    nome: None,
                    triangulos: vec![degenerado],
                    extras: None,
                },
                Malha {
                    nome: None,
                    triangulos: vec![degenerado],
                    extras: None,
                },
                Malha {
                    nome: None,
                    // Face duplicada: a mesma face duas vezes.
                    triangulos: vec![cheio, cheio],
                    extras: None,
                },
                Malha {
                    nome: None,
                    triangulos: vec![menor],
                    extras: None,
                },
                Malha {
                    nome: None,
                    triangulos: vec![cheio],
                    extras: None,
                },
            ],
            materiais: Vec::new(),
            texturas: Vec::new(),
            mm_por_unidade: 1.0,
            unidade_informada: true,
            eixo_para_cima: Eixo::Z,
            avisos: Vec::new(),
            ocorrencias: Vec::new(),
            gerador: None,
            extras: None,
            medicao_incompleta: None,
        };

        let antes = lista_de_posicoes(&cena, None);
        let regras = inspecao::RegrasDeInspecao::padrao();
        let laudo = inspecao::inspecionar(&cena, &regras);
        let (limpa, feitas) = inspecao::corrigir(&cena, &laudo, &regras);
        for codigo in [Codigo::B02, Codigo::B03, Codigo::B15] {
            assert!(
                feitas.iter().any(|f| f.codigo == codigo),
                "a limpeza não fez {codigo:?}: {:?}",
                feitas.iter().map(|f| f.codigo).collect::<Vec<_>>()
            );
        }

        let depois = lista_de_posicoes(&limpa, None);
        assert!(
            depois.len() < antes.len(),
            "{} nós depois, {} antes",
            depois.len(),
            antes.len()
        );
        let d = maior_deslocamento_de_no(&antes, &depois)
            .expect("a limpeza não pode deixar nó sem par");
        assert!(perto(d, 0.0, TOL_MM), "{d} mm");

        let mut movida = limpa.clone();
        let a = movida
            .nos
            .iter()
            .position(|n| n.nome.as_deref() == Some("Peca") && n.malha.is_some())
            .expect("a peça A na cena limpa");
        movida.nos[a].matriz_global[12] += 300_000.0;
        let depois_movida = lista_de_posicoes(&movida, None);
        let d = maior_deslocamento_de_no(&antes, &depois_movida).expect("comparada");
        assert!(d > 1.0, "{d} mm: um nó 300 m depois tem de aparecer");
    }

    /// Item 4 da correção 4: peça com faces próprias e um filho dentro, com a instância na raiz a
    /// 20 000 000 mm da origem (mais de 10 km). O B07 recentra, e o pai e o filho voltam ao lugar:
    /// sem desvio e sem aviso. A geometria do componente fica perto da origem dele.
    #[test]
    fn b07_com_pai_e_filho_longe_da_origem_recentra_sem_desvio_nem_aviso() {
        let m = medir_projeto(&geracao::skp_peca_longe_com_filho(false), "projeto-1.skp")
            .expect("medir a peça longe");
        assert!(
            m.recentrado,
            "o B07 tem de recentrar a cena (mais de 10 km)"
        );
        let d = m.maior_deslocamento_mm.expect("a comparação foi feita");
        assert!(d < TOL_MM, "{d} mm");
        assert!(
            !m.pendencias.iter().any(|p| p == AVISO_DESLOCAMENTO),
            "{:?}",
            m.pendencias
        );
        assert!(
            !m.pendencias.iter().any(|p| p.contains("não conferida")),
            "{:?}",
            m.pendencias
        );
    }

    /// A geometria do componente está a 20 000 000 mm da origem dele. O escritor do `.glb` centraliza
    /// a malha e compensa o filho (o defeito que fazia o filho sair do lugar foi corrigido), então a
    /// peça não anda: o desvio fica abaixo de 0,05 mm e não há aviso. O aviso fica como vigia.
    #[test]
    fn b07_com_geometria_longe_no_local_do_componente_nao_avisa() {
        let m = medir_projeto(&geracao::skp_peca_longe_com_filho(true), "projeto-1.skp")
            .expect("medir a peça longe no local");
        let d = m.maior_deslocamento_mm.expect("a comparação foi feita");
        assert!(d < 0.05, "{d} mm");
        assert!(
            !m.pendencias.iter().any(|p| p == AVISO_DESLOCAMENTO),
            "{:?}",
            m.pendencias
        );
    }

    /// Item 8: círculo de 400 pontos. O contorno simplificado nunca se afasta mais de 0,05 mm dos
    /// pontos originais, e o índice guarda números com no máximo 2 casas.
    #[test]
    fn circulo_de_400_pontos_simplificado_fica_a_0_05_mm_e_o_indice_tem_2_casas() {
        fn distancia_ao_segmento(p: P2, a: P2, b: P2) -> f64 {
            let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
            let c2 = dx * dx + dy * dy;
            let t = if c2 <= 1e-12 {
                0.0
            } else {
                (((p[0] - a[0]) * dx + (p[1] - a[1]) * dy) / c2).clamp(0.0, 1.0)
            };
            let (x, y) = (a[0] + t * dx - p[0], a[1] + t * dy - p[1]);
            (x * x + y * y).sqrt()
        }
        // Raio de 50 mm: tirar um ponto afasta o contorno só 0,006 mm, então a simplificação atua.
        // Com 500 mm, tirar um ponto afastaria 0,06 mm (acima de 0,05) e nada sairia.
        let n = 400;
        let raio = 50.0_f64;
        let pontos: Vec<P2> = (0..n)
            .map(|k| {
                let t = 2.0 * std::f64::consts::PI * k as f64 / n as f64;
                [raio * t.cos(), raio * t.sin()]
            })
            .collect();
        let simples = simplifica_anel(&pontos, TOLERANCIA_DO_CONTORNO_MM);
        assert!(simples.len() > 3 && simples.len() < n, "{}", simples.len());
        for p in &pontos {
            let d = (0..simples.len())
                .map(|i| distancia_ao_segmento(*p, simples[i], simples[(i + 1) % simples.len()]))
                .fold(f64::INFINITY, f64::min);
            assert!(d <= TOLERANCIA_DO_CONTORNO_MM + 1e-9, "afastou {d} mm");
        }

        let mut bloco = bloco_de_teste(2.0 * raio, 2.0 * raio, 700.0);
        bloco.contorno = pontos.clone();
        bloco.minimo = retangulo_minimo(&pontos);
        let (indice, simplificados) = indice_proposto(&[bloco]);
        assert_eq!(simplificados, 1, "o contorno foi simplificado");
        let contorno = indice["blocos"][0]["contorno"]
            .as_array()
            .expect("contorno");
        assert!(
            contorno.len() <= MAX_PONTOS_DO_CONTORNO,
            "{}",
            contorno.len()
        );
        let duas_casas = |v: f64| (v * 100.0 - (v * 100.0).round()).abs() < 1e-6;
        for ponto in contorno {
            for c in ponto.as_array().expect("ponto") {
                assert!(duas_casas(c.as_f64().expect("número")), "{c}");
            }
        }
        assert!(duas_casas(
            indice["blocos"][0]["z_max"].as_f64().expect("z")
        ));
    }

    #[test]
    fn vista_mostra_tudo_numa_caixa_so_e_o_relogio_separa_os_dois_tempos() {
        let m = medir_projeto(
            &skp_de_caixas(
                &[("Simples", [600.0, 600.0, 600.0], Colocacao::na_origem())],
                false,
            ),
            "projeto-1.skp",
        )
        .expect("medir");
        assert_eq!(m.vista_a_menos, 0, "a vista mostra todos os triângulos");
        assert!(!m.vista_omitiu);
        assert!(m.segundos_preparar > 0.0 && m.segundos_medir >= 0.0);
    }

    /// Um nó filho de pai oculto não vira bloco, mesmo com triângulos. A cena é montada à mão.
    #[test]
    fn filho_de_pai_oculto_nao_vira_bloco_com_cena_montada_a_mao() {
        use importador::candidatas::Triangulo;
        use importador::cena::{Formato, Malha, No};
        let tri = Triangulo {
            posicoes: [[0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0]],
            uvs: None,
            uv_para_veio: true,
            material: None,
        };
        let no = |pai: Option<usize>,
                  filhos: Vec<usize>,
                  malha: Option<usize>,
                  extras: Option<Value>| {
            No {
                indice_origem: 0,
                nome: None,
                pai,
                filhos,
                matriz_local: IDENTIDADE,
                matriz_global: IDENTIDADE,
                malha,
                extras,
                candidata: None,
                corpos: Vec::new(),
            }
        };
        let cena = Cena {
            formato: Formato::Glb,
            nos: vec![
                // 0: raiz; 1: pai oculto (sem malha); 2: filho do oculto, com um triângulo;
                // 3: visível, com dois triângulos.
                no(None, vec![1, 3], None, None),
                no(
                    Some(0),
                    vec![2],
                    None,
                    Some(json!({"skp": {"visivel": false}})),
                ),
                no(Some(1), Vec::new(), Some(0), None),
                no(Some(0), Vec::new(), Some(1), None),
            ],
            raizes: vec![0],
            malhas: vec![
                Malha {
                    nome: None,
                    triangulos: vec![tri],
                    extras: None,
                },
                Malha {
                    nome: None,
                    triangulos: vec![tri, tri],
                    extras: None,
                },
            ],
            materiais: Vec::new(),
            texturas: Vec::new(),
            mm_por_unidade: 1.0,
            unidade_informada: true,
            eixo_para_cima: Eixo::Z,
            avisos: Vec::new(),
            ocorrencias: Vec::new(),
            gerador: None,
            extras: None,
            medicao_incompleta: None,
        };
        let blocos = medir_blocos(&cena, None);
        assert_eq!(blocos.iter().map(|b| b.indice).collect::<Vec<_>>(), vec![3]);
        assert_eq!(
            triangulos_visiveis(&cena, 0),
            2,
            "o filho do pai oculto não conta"
        );
    }

    #[test]
    fn pasta_temporaria_e_unica_por_chamada() {
        let a = pasta_temporaria("unica");
        let b = pasta_temporaria("unica");
        assert_ne!(a, b);
        let _ = std::fs::remove_dir_all(a);
        let _ = std::fs::remove_dir_all(b);
    }
}
