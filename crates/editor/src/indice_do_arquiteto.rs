//! Índice de blocos do arquivo do arquiteto: só a conta. Dada a cena de um arquivo 3D importado,
//! lista os blocos com nome, contorno em planta, altura, material e impressão. Não muda a cena,
//! o projeto nem a tela, e não grava nada: quem chama decide o que fazer com o índice.
//!
//! A árvore é percorrida de trás para a frente, sem recursão: cada nó entrega ao pai só o casco
//! dos pontos, a altura, a contagem de triângulos e a área por material da sua subárvore.

use std::collections::BTreeMap;
use std::sync::Arc;

use importador::Cena;
use importador::candidatas::Triangulo;
use importador::cena::{Malha, No};
use inspecao::{Codigo, CorrecaoFeita};
use modelo::{
    BlocoDoArquiteto, ErroDoIndice, IndiceDeBlocos, MAX_BLOCOS_DO_INDICE, MAX_CARACTERES_DO_BLOCO,
    MAX_PONTOS_DO_CONTORNO, MaterialDoBloco, PontoPlanta, Vetor3D,
};
use serde_json::Value;
use sha2::{Digest, Sha256};

/// Quantos pontos entram num lote antes de o casco do nó ser reduzido.
const TAMANHO_DO_LOTE: usize = 4096;
const PREFIXO_DA_MALHA: &[u8] = b"axiordos:bloco:malha:v1\0";
const PREFIXO_DO_NO: &[u8] = b"axiordos:bloco:no:v1\0";
const PREFIXO_DO_BLOCO: &[u8] = b"axiordos:bloco:v1\0";

/// Matriz 4x4 em ordem coluna-maior.
type Mat = [f64; 16];
type P2 = [f64; 2];
type P3 = [f64; 3];
type Digesto = [u8; 32];

/// Soma dos recentros B07 (mm, eixos do projeto, Z para cima): ponto no arquivo original = ponto da
/// malha guardada + isto. Só conta as correções `B07` com `dados_extras.deslocamento_mm` de três
/// números finitos (o que não for assim é ignorado). Sem B07 válida, zero.
pub fn deslocamento_da_importacao(cena: &Cena, correcoes: &[CorrecaoFeita]) -> Vetor3D {
    let mut soma: Option<P3> = None;
    for correcao in correcoes.iter().filter(|c| c.codigo == Codigo::B07) {
        if let Some(d) = deslocamento_da_correcao(correcao) {
            let s = soma.unwrap_or([0.0; 3]);
            soma = Some([s[0] + d[0], s[1] + d[1], s[2] + d[2]]);
        }
    }
    let Some(s) = soma else {
        return Vetor3D::novo(0.0, 0.0, 0.0);
    };
    let g = girar(&vista3d::rotacao_do_eixo_para_cima(cena), s);
    Vetor3D::novo(
        sem_menos_zero(g[0]),
        sem_menos_zero(g[1]),
        sem_menos_zero(g[2]),
    )
}

/// Índice de blocos da cena. `deslocamento` é o de [`deslocamento_da_importacao`]. Mm por unidade
/// não finito ou menor ou igual a zero dá o índice vazio. Acima de 100.000 blocos, para de montar e
/// devolve o erro de [`IndiceDeBlocos::novo`] (`blocos demais`).
pub fn indice_de_blocos_da_cena(
    cena: &Cena,
    deslocamento: Vetor3D,
) -> Result<IndiceDeBlocos, ErroDoIndice> {
    let mm = cena.mm_por_unidade;
    if !(mm.is_finite() && mm > 0.0) {
        return IndiceDeBlocos::novo(Vec::new());
    }
    let ctx = Contexto::novo(cena, mm, [deslocamento.x, deslocamento.y, deslocamento.z]);
    let por_no = recolher_blocos(cena, &ctx)?;
    IndiceDeBlocos::novo(ordenar_blocos(cena, por_no))
}

/// O que a remessa grava do índice de um arquivo: o índice, o deslocamento usado, o JSON dele e o SHA-256 do
/// JSON. Vem de [`indice_pronto`] e fica guardado na importação (ver `Importacao::indice_do_arquiteto`).
#[derive(Clone, Debug)]
pub struct IndicePronto {
    pub indice: Arc<IndiceDeBlocos>,
    pub deslocamento: Vetor3D,
    pub bytes: Arc<[u8]>,
    pub hash: String,
}

/// O índice pronto de uma cena com as correções dela: o deslocamento, o índice, o JSON e o hash. O erro é a
/// mensagem do erro do índice, ou `o arquivo não tem nenhuma peça 3D` quando o índice vem vazio.
pub fn indice_pronto(cena: &Cena, correcoes: &[CorrecaoFeita]) -> Result<IndicePronto, String> {
    let deslocamento = deslocamento_da_importacao(cena, correcoes);
    let indice = indice_de_blocos_da_cena(cena, deslocamento).map_err(|e| e.to_string())?;
    if indice.blocos.is_empty() {
        return Err("o arquivo não tem nenhuma peça 3D".into());
    }
    let bytes = indice.para_json().map_err(|e| e.to_string())?;
    let hash = crate::recurso_arquivo::hash_sha256(&bytes);
    Ok(IndicePronto {
        indice: Arc::new(indice),
        deslocamento,
        bytes: Arc::from(bytes),
        hash,
    })
}

/// O que a conta precisa da cena inteira, calculado uma vez.
struct Contexto {
    mm: f64,
    rotacao: [[f64; 3]; 3],
    deslocamento: P3,
    /// Nó oculto, ou com um ancestral oculto: sai do índice com tudo o que está abaixo.
    escondido: Vec<bool>,
    /// Impressão de cada malha (o mesmo índice de `Cena::malhas`), calculada uma vez.
    impressoes_das_malhas: Vec<Digesto>,
}

impl Contexto {
    fn novo(cena: &Cena, mm: f64, deslocamento: P3) -> Self {
        Self {
            mm,
            rotacao: vista3d::rotacao_do_eixo_para_cima(cena),
            deslocamento,
            escondido: escondidos(cena),
            impressoes_das_malhas: cena
                .malhas
                .iter()
                .map(|m| impressao_da_malha(m, mm))
                .collect(),
        }
    }
}

/// O que um nó entrega ao pai: pontos (o casco, em planta), altura, triângulos e área por material.
struct Subarvore {
    pontos: Vec<P2>,
    tris: u32,
    z: (f64, f64),
    /// Área, em mm², de cada material (índice em `Cena::materiais`), em ordem crescente.
    areas: BTreeMap<usize, f64>,
    /// Com quantos pontos o casco é refeito de novo. Depois de cada redução vira o dobro do que sobrou (nunca
    /// menos de `TAMANHO_DO_LOTE`): o casco de um disco não encolhe, e sem isso cada lote seguinte refazia o
    /// casco inteiro (tempo quadrático no número de lados).
    proximo_limite: usize,
}

impl Default for Subarvore {
    fn default() -> Self {
        Self {
            pontos: Vec::new(),
            tris: 0,
            z: (f64::INFINITY, f64::NEG_INFINITY),
            areas: BTreeMap::new(),
            proximo_limite: TAMANHO_DO_LOTE,
        }
    }
}

impl Subarvore {
    fn adicionar_triangulo(&mut self, pts: &[P3; 3], material: Option<usize>) {
        self.tris = self.tris.saturating_add(1);
        for p in pts {
            self.pontos.push([p[0], p[1]]);
            self.z = (self.z.0.min(p[2]), self.z.1.max(p[2]));
        }
        if let Some(mi) = material {
            *self.areas.entry(mi).or_insert(0.0) += area_do_triangulo(pts);
        }
    }

    fn reduzir(&mut self) {
        self.pontos = casco_convexo(&self.pontos);
        self.proximo_limite = TAMANHO_DO_LOTE.max(self.pontos.len().saturating_mul(2));
    }

    fn absorver(&mut self, outro: Subarvore) {
        self.pontos.extend(outro.pontos);
        if self.pontos.len() >= self.proximo_limite {
            self.reduzir();
        }
        self.tris = self.tris.saturating_add(outro.tris);
        self.z = (self.z.0.min(outro.z.0), self.z.1.max(outro.z.1));
        for (mi, area) in outro.areas {
            *self.areas.entry(mi).or_insert(0.0) += area;
        }
    }
}

/// Percorre os nós de trás para a frente (cada filho vem depois do pai na lista, então já foi visto
/// quando o pai é tratado). Devolve, por nó, o bloco (sem o pai ainda) ou `None`.
fn recolher_blocos(
    cena: &Cena,
    ctx: &Contexto,
) -> Result<Vec<Option<BlocoDoArquiteto>>, ErroDoIndice> {
    let n = cena.nos.len();
    let mut subarvores: Vec<Subarvore> = (0..n).map(|_| Subarvore::default()).collect();
    let mut corpos: Vec<Option<Digesto>> = vec![None; n];
    let mut saida: Vec<Option<BlocoDoArquiteto>> = vec![None; n];
    let mut achados = 0usize;
    for d in (0..n).rev() {
        if ctx.escondido[d] {
            continue;
        }
        let mut acu = std::mem::take(&mut subarvores[d]);
        somar_triangulos(cena, ctx, d, &mut acu);
        acu.reduzir();
        if acu.tris > 0 {
            achados += 1;
            if achados > MAX_BLOCOS_DO_INDICE {
                return Err(ErroDoIndice::Invalido {
                    bloco: None,
                    motivo: "blocos demais",
                });
            }
            let corpo = corpo_do_no(cena, ctx, d, &corpos);
            saida[d] = Some(montar_bloco(cena, d, &acu, corpo));
            corpos[d] = Some(corpo);
        }
        if let Some(p) = pai_valido(cena, d) {
            subarvores[p].absorver(acu);
        }
    }
    Ok(saida)
}

/// Põe nos triângulos válidos do próprio nó (o que a malha dele tem), com a matriz global dele.
fn somar_triangulos(cena: &Cena, ctx: &Contexto, d: usize, acu: &mut Subarvore) {
    let no = &cena.nos[d];
    let Some(malha) = no.malha.and_then(|m| cena.malhas.get(m)) else {
        return;
    };
    for tri in &malha.triangulos {
        let Some(pts) = pontos_do_triangulo(&no.matriz_global, tri, ctx) else {
            continue;
        };
        let material = tri.material.filter(|&mi| mi < cena.materiais.len());
        acu.adicionar_triangulo(&pts, material);
        if acu.pontos.len() >= acu.proximo_limite {
            acu.reduzir();
        }
    }
}

/// Os três vértices no sistema do projeto (mm, Z para cima, com o deslocamento). `None` se algum
/// vértice não for finito: o triângulo inteiro sai.
fn pontos_do_triangulo(g: &Mat, tri: &Triangulo, ctx: &Contexto) -> Option<[P3; 3]> {
    let mut saida = [[0.0; 3]; 3];
    for (k, p) in tri.posicoes.iter().enumerate() {
        let w = transformar(g, *p);
        let em_mm = [w[0] * ctx.mm, w[1] * ctx.mm, w[2] * ctx.mm];
        let o = girar(&ctx.rotacao, em_mm);
        let q = [
            o[0] + ctx.deslocamento[0],
            o[1] + ctx.deslocamento[1],
            o[2] + ctx.deslocamento[2],
        ];
        if !q.iter().all(|c| c.is_finite()) {
            return None;
        }
        saida[k] = q;
    }
    Some(saida)
}

fn montar_bloco(cena: &Cena, d: usize, acu: &Subarvore, corpo: Digesto) -> BlocoDoArquiteto {
    let no = &cena.nos[d];
    BlocoDoArquiteto {
        no: u32::try_from(d).unwrap_or(u32::MAX),
        pai: None,
        nome: texto_limpo(no.nome.as_deref().unwrap_or("")),
        guid: texto_do_skp(no, "guid"),
        definicao: texto_do_skp(no, "definicao"),
        etiqueta: texto_do_skp(no, "etiqueta"),
        material: material_do_bloco(cena, &acu.areas),
        contorno: contorno_do_bloco(&acu.pontos),
        z_min: arredonda_mm(acu.z.0),
        z_max: arredonda_mm(acu.z.1),
        triangulos: acu.tris,
        impressao: impressao_do_bloco(&no.matriz_global, &corpo),
    }
}

/// Corpo do nó: a impressão da malha dele (ou nada) e, em ordem, o que cada filho com bloco tem
/// (a matriz local quantizada e o corpo do filho). A ordem dos filhos no arquivo não entra.
fn corpo_do_no(cena: &Cena, ctx: &Contexto, d: usize, corpos: &[Option<Digesto>]) -> Digesto {
    let no = &cena.nos[d];
    let mut filhos: Vec<([i64; 12], Digesto)> = Vec::new();
    for &c in &no.filhos {
        if c <= d {
            continue;
        }
        if let Some(Some(corpo)) = corpos.get(c) {
            let quantizada = matriz_quantizada(&cena.nos[c].matriz_local, ctx.mm);
            filhos.push((quantizada, *corpo));
        }
    }
    filhos.sort();
    let mut h = Sha256::new();
    h.update(PREFIXO_DO_NO);
    match no.malha.and_then(|m| ctx.impressoes_das_malhas.get(m)) {
        Some(impressao) => {
            h.update([1u8]);
            h.update(impressao);
        }
        None => h.update([0u8]),
    }
    for (quantizada, corpo) in &filhos {
        for valor in quantizada {
            h.update(valor.to_le_bytes());
        }
        h.update(corpo);
    }
    h.finalize().into()
}

/// Impressão da malha: independe da posição e da escala do nó, só da geometria (vértices locais
/// em décimos de mm). Triângulo com vértice não finito fica fora.
fn impressao_da_malha(malha: &Malha, mm: f64) -> Digesto {
    let mut tris: Vec<[[i64; 3]; 3]> = Vec::new();
    for tri in &malha.triangulos {
        if !tri.posicoes.iter().flatten().all(|c| c.is_finite()) {
            continue;
        }
        let mut t = [[0i64; 3]; 3];
        for (k, v) in tri.posicoes.iter().enumerate() {
            t[k] = v.map(|c| arredonda_i64(c * mm * 10.0));
        }
        t.sort();
        tris.push(t);
    }
    tris.sort();
    let mut h = Sha256::new();
    h.update(PREFIXO_DA_MALHA);
    for t in &tris {
        for v in t {
            for c in v {
                h.update(c.to_le_bytes());
            }
        }
    }
    h.finalize().into()
}

/// Impressão do bloco: o corpo, as três normas das colunas 3x3 da matriz global e se ela espelha.
/// Mover e girar não mudam; esticar, escalar e espelhar mudam.
fn impressao_do_bloco(g: &Mat, corpo: &Digesto) -> String {
    let mut h = Sha256::new();
    h.update(PREFIXO_DO_BLOCO);
    h.update(corpo);
    for c in 0..3 {
        h.update(arredonda_i64(norma_da_coluna(g, c) * 10_000.0).to_le_bytes());
    }
    h.update([u8::from(determinante(g) < 0.0)]);
    let digesto: Digesto = h.finalize().into();
    digesto.iter().map(|b| format!("{b:02x}")).collect()
}

/// A matriz local quantizada: as 9 entradas da 3x3 (coluna-maior) × 10.000, e a translação em mm
/// × 10. Doze números inteiros.
fn matriz_quantizada(m: &Mat, mm: f64) -> [i64; 12] {
    let mut q = [0i64; 12];
    for c in 0..3 {
        for l in 0..3 {
            q[c * 3 + l] = arredonda_i64(m[c * 4 + l] * 10_000.0);
        }
    }
    for l in 0..3 {
        q[9 + l] = arredonda_i64(m[12 + l] * mm * 10.0);
    }
    q
}

/// O contorno do bloco: o casco, reduzido a 64 pontos de apoio se passar disso, arredondado a
/// 0,001 mm, sem pontos repetidos vizinhos (inclusive o último igual ao primeiro).
fn contorno_do_bloco(pontos: &[P2]) -> Vec<PontoPlanta> {
    let casco: Vec<P2> = if pontos.len() > MAX_PONTOS_DO_CONTORNO {
        reduzir_a_direcoes(pontos)
    } else {
        pontos.to_vec()
    };
    let mut saida: Vec<PontoPlanta> = Vec::with_capacity(casco.len());
    for p in casco {
        let q = PontoPlanta::novo(arredonda_mm(p[0]), arredonda_mm(p[1]));
        if saida.last() != Some(&q) {
            saida.push(q);
        }
    }
    while saida.len() > 1 && saida.first() == saida.last() {
        saida.pop();
    }
    saida
}

/// Para cada uma das 64 direções igualmente espaçadas, o ponto de maior produto escalar (empate:
/// o de menor posição no casco). Sem repetir, na ordem do casco.
fn reduzir_a_direcoes(casco: &[P2]) -> Vec<P2> {
    let mut escolhidos: Vec<usize> = Vec::with_capacity(MAX_PONTOS_DO_CONTORNO);
    for k in 0..MAX_PONTOS_DO_CONTORNO {
        let angulo = k as f64 * std::f64::consts::TAU / MAX_PONTOS_DO_CONTORNO as f64;
        let (seno, cosseno) = angulo.sin_cos();
        let mut melhor = 0usize;
        let mut melhor_valor = f64::NEG_INFINITY;
        for (i, p) in casco.iter().enumerate() {
            let valor = p[0] * cosseno + p[1] * seno;
            if valor > melhor_valor {
                melhor = i;
                melhor_valor = valor;
            }
        }
        if !escolhidos.contains(&melhor) {
            escolhidos.push(melhor);
        }
    }
    escolhidos.sort_unstable();
    escolhidos.into_iter().map(|i| casco[i]).collect()
}

/// O material de maior área na subárvore. Empate: o de menor índice (o mapa vai em ordem crescente).
fn material_do_bloco(cena: &Cena, areas: &BTreeMap<usize, f64>) -> Option<MaterialDoBloco> {
    let mut melhor: Option<(usize, f64)> = None;
    for (&mi, &area) in areas {
        if melhor.is_none_or(|(_, a)| area > a) {
            melhor = Some((mi, area));
        }
    }
    let (mi, _) = melhor?;
    let material = cena.materiais.get(mi)?;
    Some(MaterialDoBloco {
        nome: texto_limpo(material.nome.as_deref().unwrap_or("")),
        cor: cor_rgb(material.cor_base),
    })
}

/// Ordena os blocos pela ordem dos nós e aponta o pai: o bloco mais próximo acima na árvore.
fn ordenar_blocos(cena: &Cena, por_no: Vec<Option<BlocoDoArquiteto>>) -> Vec<BlocoDoArquiteto> {
    let mut mais_proximo: Vec<Option<u32>> = Vec::with_capacity(por_no.len());
    let mut blocos = Vec::new();
    for (d, bloco) in por_no.into_iter().enumerate() {
        let pai = pai_valido(cena, d).and_then(|p| mais_proximo[p]);
        match bloco {
            Some(mut b) => {
                let posicao = u32::try_from(blocos.len()).unwrap_or(u32::MAX);
                b.pai = pai;
                mais_proximo.push(Some(posicao));
                blocos.push(b);
            }
            None => mais_proximo.push(pai),
        }
    }
    blocos
}

/// Quais nós saem do índice: os ocultos e tudo o que está abaixo deles. Pai antes do filho.
fn escondidos(cena: &Cena) -> Vec<bool> {
    let mut saida: Vec<bool> = Vec::with_capacity(cena.nos.len());
    for (d, no) in cena.nos.iter().enumerate() {
        let herdado = pai_valido(cena, d).is_some_and(|p| saida[p]);
        saida.push(herdado || oculto(no));
    }
    saida
}

/// O pai do nó, se ele aponta para um nó antes dele (a ordem pré-ordem). Pai fora da ordem é
/// tratado como raiz, sem pânico.
fn pai_valido(cena: &Cena, d: usize) -> Option<usize> {
    cena.nos.get(d)?.pai.filter(|&p| p < d)
}

fn oculto(no: &No) -> bool {
    no.extras
        .as_ref()
        .and_then(|e| e.get("skp"))
        .and_then(|s| s.get("visivel"))
        .and_then(Value::as_bool)
        == Some(false)
}

/// Um texto do `extras.skp` do nó, limpo; vazio vira `None`.
fn texto_do_skp(no: &No, chave: &str) -> Option<String> {
    let texto = no.extras.as_ref()?.get("skp")?.get(chave)?.as_str()?;
    let limpo = texto_limpo(texto);
    (!limpo.is_empty()).then_some(limpo)
}

/// Caractere de controle vira espaço, depois `trim`, depois corta em 300 caracteres.
fn texto_limpo(texto: &str) -> String {
    texto
        .chars()
        .map(|c| if c.is_control() { ' ' } else { c })
        .collect::<String>()
        .trim()
        .chars()
        .take(MAX_CARACTERES_DO_BLOCO)
        .collect()
}

fn deslocamento_da_correcao(c: &CorrecaoFeita) -> Option<P3> {
    let arr = c
        .dados_extras
        .as_ref()?
        .get("deslocamento_mm")?
        .as_array()?;
    if arr.len() != 3 {
        return None;
    }
    let mut v = [0.0; 3];
    for (i, valor) in arr.iter().enumerate() {
        let n = valor.as_f64()?;
        if !n.is_finite() {
            return None;
        }
        v[i] = n;
    }
    Some(v)
}

/// Cor base (0 a 1) em RGB de 0 a 255: arredondado; não finito vale 0.
fn cor_rgb(cor: [f64; 4]) -> [u8; 3] {
    [cor[0], cor[1], cor[2]].map(|v| {
        if v.is_finite() {
            (v * 255.0).round().clamp(0.0, 255.0) as u8
        } else {
            0
        }
    })
}

/// Casco convexo pela cadeia monótona de Andrew. Não finitos saem; repetidos e colineares também.
fn casco_convexo(pontos: &[P2]) -> Vec<P2> {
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

fn area_do_triangulo(p: &[P3; 3]) -> f64 {
    let u = [p[1][0] - p[0][0], p[1][1] - p[0][1], p[1][2] - p[0][2]];
    let v = [p[2][0] - p[0][0], p[2][1] - p[0][1], p[2][2] - p[0][2]];
    let c = [
        u[1] * v[2] - u[2] * v[1],
        u[2] * v[0] - u[0] * v[2],
        u[0] * v[1] - u[1] * v[0],
    ];
    0.5 * (c[0] * c[0] + c[1] * c[1] + c[2] * c[2]).sqrt()
}

/// Leva um ponto pela matriz (coluna-maior, com translação).
fn transformar(m: &Mat, p: P3) -> P3 {
    let mut r = [0.0; 3];
    for (l, valor) in r.iter_mut().enumerate() {
        *valor = m[l] * p[0] + m[4 + l] * p[1] + m[8 + l] * p[2] + m[12 + l];
    }
    r
}

fn girar(r: &[[f64; 3]; 3], v: P3) -> P3 {
    [0, 1, 2].map(|l| r[l][0] * v[0] + r[l][1] * v[1] + r[l][2] * v[2])
}

fn norma_da_coluna(m: &Mat, c: usize) -> f64 {
    (m[c * 4] * m[c * 4] + m[c * 4 + 1] * m[c * 4 + 1] + m[c * 4 + 2] * m[c * 4 + 2]).sqrt()
}

/// Determinante da parte 3x3 (coluna-maior).
fn determinante(m: &Mat) -> f64 {
    m[0] * (m[5] * m[10] - m[9] * m[6]) - m[4] * (m[1] * m[10] - m[9] * m[2])
        + m[8] * (m[1] * m[6] - m[5] * m[2])
}

/// Arredonda a 0,001 mm, sem -0.
fn arredonda_mm(v: f64) -> f64 {
    sem_menos_zero((v * 1000.0).round() / 1000.0)
}

fn sem_menos_zero(v: f64) -> f64 {
    if v == 0.0 { 0.0 } else { v }
}

fn arredonda_i64(v: f64) -> i64 {
    v.round() as i64
}
