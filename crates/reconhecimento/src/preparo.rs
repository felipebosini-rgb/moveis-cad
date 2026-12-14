//! Etapa de preparação do `Documento2D` (regras PRE-01 a PRE-07):
//! - PRE-01: detecção/conversão de unidade para mm;
//! - PRE-02: seleção entre espaço do modelo e prancha (escala de janela);
//! - PRE-03: explosão recursiva de blocos (`Insercao`) até 8 níveis;
//! - PRE-04: descarte de camadas desligadas ou congeladas;
//! - PRE-05: extração de segmentos (>= 1 mm), arcos, textos, cotas e blocos inseridos;
//! - PRE-06: deduplicação (<= 0,5 mm) e junção colinear (<= 0,1°, <= 0,5 mm);
//! - PRE-07: índice espacial pronto para buscas rápidas.

use std::collections::{BTreeMap, HashMap};

use modelo::{Bloco, Cota, Documento2D, Entidade2D, Forma2D, PontoPlanta, TipoCota, Vetor3D};

use crate::indice::Caixa2D;
use crate::normalizacao::normalizar_identificador;
use crate::perfil::{ClasseCamada, PerfilDeReconhecimento};
use crate::tipos::{Aviso, CodigoAviso, ReferenciaEntidade};
use crate::{MAX_COORDENADA_MM, MAX_ENTIDADES_EXPLODIDAS};

const MAX_PROFUNDIDADE_BLOCO: usize = 8;
const COMP_MIN_SEGMENTO_MM: f64 = 1.0;
const TOL_DEDUP_MM: f64 = 0.5;
const TOL_ANGULO_COLINEAR_GRAUS: f64 = 0.1;

/// Transformação afim 2D (escala + rotação + translação) aplicada ao explodir blocos.
#[derive(Clone, Copy, Debug)]
struct Transform2D {
    a: f64,
    b: f64,
    c: f64,
    d: f64,
    tx: f64,
    ty: f64,
}

impl Transform2D {
    fn escala_uniforme(fator: f64) -> Self {
        Transform2D {
            a: fator,
            b: 0.0,
            c: 0.0,
            d: fator,
            tx: 0.0,
            ty: 0.0,
        }
    }

    fn de_insercao(pos: Vetor3D, escala: Vetor3D, rotacao_graus: f64, base: Vetor3D) -> Self {
        let rad = rotacao_graus.to_radians();
        let cos = rad.cos();
        let sin = rad.sin();
        let a = cos * escala.x;
        let b = -sin * escala.y;
        let c = sin * escala.x;
        let d = cos * escala.y;
        // Translação já desconta o ponto base do bloco transformado.
        let bx = a * base.x + b * base.y;
        let by = c * base.x + d * base.y;
        Transform2D {
            a,
            b,
            c,
            d,
            tx: pos.x - bx,
            ty: pos.y - by,
        }
    }

    fn compor(self, filha: Transform2D) -> Self {
        Transform2D {
            a: self.a * filha.a + self.b * filha.c,
            b: self.a * filha.b + self.b * filha.d,
            c: self.c * filha.a + self.d * filha.c,
            d: self.c * filha.b + self.d * filha.d,
            tx: self.a * filha.tx + self.b * filha.ty + self.tx,
            ty: self.c * filha.tx + self.d * filha.ty + self.ty,
        }
    }

    fn aplicar_ponto(self, x: f64, y: f64) -> PontoPlanta {
        PontoPlanta::novo(
            self.a * x + self.b * y + self.tx,
            self.c * x + self.d * y + self.ty,
        )
    }

    fn escala_media(self) -> f64 {
        let sx = self.a.hypot(self.c);
        let sy = self.b.hypot(self.d);
        0.5 * (sx + sy)
    }

    fn espelhada(self) -> bool {
        (self.a * self.d - self.b * self.c) < 0.0
    }

    fn angulo_eixo_x_graus(self) -> f64 {
        self.c.atan2(self.a).to_degrees()
    }
}

/// Segmento reto já em milímetros, após explosão, filtragem e fusão colinear.
#[derive(Clone, Debug)]
pub struct SegmentoExtraido {
    pub inicio: PontoPlanta,
    pub fim: PontoPlanta,
    pub camada: String,
    pub classe: ClasseCamada,
    pub refs: Vec<ReferenciaEntidade>,
    pub de_hachura: bool,
}

impl SegmentoExtraido {
    pub fn comprimento(&self) -> f64 {
        (self.fim.x - self.inicio.x).hypot(self.fim.y - self.inicio.y)
    }

    pub fn caixa(&self) -> Caixa2D {
        Caixa2D::de_segmento(self.inicio.x, self.inicio.y, self.fim.x, self.fim.y)
    }
}

/// Arco extraído já em milímetros (de `Forma2D::Arco` ou vértice com `bojo` de `Polilinha`).
#[derive(Clone, Debug)]
pub struct ArcoExtraido {
    pub centro: PontoPlanta,
    pub raio: f64,
    /// Ângulo inicial em graus `[0, 360)`.
    pub angulo_inicio_graus: f64,
    /// Varredura positiva em graus `(0, 360]` no sentido anti-horário.
    pub varredura_graus: f64,
    pub camada: String,
    pub classe: ClasseCamada,
    pub referencia: ReferenciaEntidade,
}

/// Texto (`TEXT`, `MTEXT` ou `ATTRIB`) já em milímetros e com códigos de formatação limpos.
#[derive(Clone, Debug)]
pub struct TextoExtraido {
    pub posicao: PontoPlanta,
    pub texto: String,
    pub altura: f64,
    pub camada: String,
    pub referencia: ReferenciaEntidade,
    pub de_atributo_bloco: bool,
}

/// Cota linear ou alinhada extraída em milímetros (para PRE-01 e COT-01).
#[derive(Clone, Debug)]
pub struct CotaExtraida {
    pub ponto13: PontoPlanta,
    pub ponto14: PontoPlanta,
    pub medida_mm: f64,
    /// Direção da cota no desenho já convertido, em graus (a medida da cota é tomada nela).
    pub rotacao_graus: f64,
    pub texto_sobrescrito: String,
    pub referencia: ReferenciaEntidade,
}

/// Inserção de bloco de abertura (ou outro bloco relevante) com caixa envolvente em mm.
#[derive(Clone, Debug)]
pub struct BlocoInserido {
    pub nome: String,
    pub camada: String,
    pub posicao: PontoPlanta,
    pub classe: ClasseCamada,
    pub caixa: Caixa2D,
    pub atributos: Vec<(String, String)>,
    pub referencia: ReferenciaEntidade,
}

/// Polilinha fechada extraída em milímetros (usada por TER-01).
#[derive(Clone, Debug)]
pub struct PolilinhaFechadaExtraida {
    pub pontos: Vec<PontoPlanta>,
    pub camada: String,
    pub referencia: ReferenciaEntidade,
}

/// Saída completa da preparação do desenho (entrada para D1 paredes e D2 aberturas/cômodos/cotas).
#[derive(Clone, Debug)]
pub struct DesenhoPreparado {
    pub unidade_usada: f64,
    pub escala_usada: f64,
    pub unidade_incerta: bool,
    pub segmentos: Vec<SegmentoExtraido>,
    pub arcos: Vec<ArcoExtraido>,
    pub textos: Vec<TextoExtraido>,
    pub cotas: Vec<CotaExtraida>,
    pub blocos_inseridos: Vec<BlocoInserido>,
    pub polilinhas_fechadas: Vec<PolilinhaFechadaExtraida>,
    pub avisos: Vec<Aviso>,
    pub abortado: bool,
}

/// Executa PRE-01 a PRE-06 sobre `doc` usando `perfil`.
pub fn preparar_documento(doc: &Documento2D, perfil: &PerfilDeReconhecimento) -> DesenhoPreparado {
    let mut avisos = Vec::new();

    // PRE-02: escolher espaço do modelo ou prancha
    let (entidades_raiz, escala_usada) = escolher_espaco(doc, &mut avisos);

    // PRE-01: fator de unidade para mm
    let (unidade_usada, unidade_incerta) = detectar_unidade(doc, entidades_raiz, &mut avisos);

    let fator_total = unidade_usada * escala_usada;

    // PRE-04: mapa de camadas desligadas ou congeladas
    let mut camadas_ocultas: HashMap<String, bool> = HashMap::new();
    for c in &doc.camadas {
        if !c.ligada || c.congelada {
            camadas_ocultas.insert(normalizar_identificador(&c.nome), true);
        }
    }

    // Mapa de blocos por nome normalizado
    let mut blocos_mapa: HashMap<String, &Bloco> = HashMap::new();
    for b in &doc.blocos {
        blocos_mapa.insert(normalizar_identificador(&b.nome), b);
    }

    let mut ctx = ContextoExtracao {
        perfil,
        camadas_ocultas: &camadas_ocultas,
        blocos_mapa: &blocos_mapa,
        segmentos: Vec::new(),
        arcos: Vec::new(),
        textos: Vec::new(),
        cotas: Vec::new(),
        blocos_inseridos: Vec::new(),
        polilinhas_fechadas: Vec::new(),
        entidades_processadas: 0,
        ocultas_ignoradas: 0,
        hachuras_nao_decompostas: 0,
        erro_limite: false,
        erro_valor: false,
    };

    let tf_raiz = Transform2D::escala_uniforme(fator_total);
    let mut caminho = Vec::new();

    for (idx, ent) in entidades_raiz.iter().enumerate() {
        ctx.processar_entidade(ent, idx, &mut caminho, tf_raiz, None, 0);
        if ctx.erro_limite || ctx.erro_valor {
            break;
        }
    }

    if ctx.erro_limite {
        avisos.push(Aviso {
            codigo: CodigoAviso::LimiteExcedido,
            mensagem: format!(
                "desenho excede o limite de {MAX_ENTIDADES_EXPLODIDAS} entidades após explodir blocos"
            ),
            contagem: Some(ctx.entidades_processadas),
            comprimento_total_mm: None,
        });
        return DesenhoPreparado {
            unidade_usada,
            escala_usada,
            unidade_incerta,
            segmentos: Vec::new(),
            arcos: Vec::new(),
            textos: Vec::new(),
            cotas: Vec::new(),
            blocos_inseridos: Vec::new(),
            polilinhas_fechadas: Vec::new(),
            avisos,
            abortado: true,
        };
    }

    if ctx.erro_valor {
        avisos.push(Aviso {
            codigo: CodigoAviso::ValorInvalido,
            mensagem: "desenho contém valores NaN, infinitos ou coordenadas acima de 1e9 mm"
                .to_string(),
            contagem: None,
            comprimento_total_mm: None,
        });
        return DesenhoPreparado {
            unidade_usada,
            escala_usada,
            unidade_incerta,
            segmentos: Vec::new(),
            arcos: Vec::new(),
            textos: Vec::new(),
            cotas: Vec::new(),
            blocos_inseridos: Vec::new(),
            polilinhas_fechadas: Vec::new(),
            avisos,
            abortado: true,
        };
    }

    if ctx.ocultas_ignoradas > 0 {
        avisos.push(Aviso {
            codigo: CodigoAviso::CamadasOcultasIgnoradas,
            mensagem: format!(
                "{} entidades em camadas desligadas ou congeladas foram ignoradas",
                ctx.ocultas_ignoradas
            ),
            contagem: Some(ctx.ocultas_ignoradas),
            comprimento_total_mm: None,
        });
    }

    if ctx.hachuras_nao_decompostas > 0 {
        avisos.push(Aviso {
            codigo: CodigoAviso::HachuraNaoDecomposta,
            mensagem: format!(
                "{} hachuras em camadas de parede não puderam ser decompostas",
                ctx.hachuras_nao_decompostas
            ),
            contagem: Some(ctx.hachuras_nao_decompostas),
            comprimento_total_mm: None,
        });
    }

    // PRE-06: deduplicação e junção colinear determinísticas
    let segmentos = deduplicar_e_fundir_colineares(ctx.segmentos);

    DesenhoPreparado {
        unidade_usada,
        escala_usada,
        unidade_incerta,
        segmentos,
        arcos: ctx.arcos,
        textos: ctx.textos,
        cotas: ctx.cotas,
        blocos_inseridos: ctx.blocos_inseridos,
        polilinhas_fechadas: ctx.polilinhas_fechadas,
        avisos,
        abortado: false,
    }
}

/// PRE-02: escolhe espaço do modelo ou a folha com mais linhas se modelo < 20 e folha > 200.
fn escolher_espaco<'a>(doc: &'a Documento2D, avisos: &mut Vec<Aviso>) -> (&'a [Entidade2D], f64) {
    let linhas_modelo = contar_linhas_simples(&doc.modelo);
    if linhas_modelo < 20 {
        let melhor_folha = doc
            .folhas
            .iter()
            .map(|f| (contar_linhas_simples(&f.entidades), f))
            .filter(|(n, _)| *n > 200)
            .max_by_key(|(n, _)| *n);

        if let Some((_, folha)) = melhor_folha {
            let escala_janela = folha
                .entidades
                .iter()
                .find_map(|e| match &e.forma {
                    Forma2D::Janela(j) if j.numero != 1 && j.estado != 0 && j.escala() > 1e-6 => {
                        Some(1.0 / j.escala())
                    }
                    _ => None,
                })
                .unwrap_or(1.0);
            avisos.push(Aviso {
                codigo: CodigoAviso::PlantaNaPrancha,
                mensagem: format!("planta lida do espaço do papel com escala 1:{escala_janela:.0}"),
                contagem: None,
                comprimento_total_mm: None,
            });
            return (&folha.entidades, escala_janela);
        }
    }
    (&doc.modelo, 1.0)
}

fn contar_linhas_simples(entidades: &[Entidade2D]) -> usize {
    entidades
        .iter()
        .map(|e| match &e.forma {
            Forma2D::Linha(_) => 1,
            Forma2D::Polilinha(p) => p.vertices.len().saturating_sub(1),
            Forma2D::Insercao(_) => 4,
            _ => 0,
        })
        .sum()
}

/// PRE-01: determina o fator para milímetros.
///
/// Com `$INSUNITS` 4, 5 ou 6 a unidade é a do cabeçalho. Com 0 ou outro valor, a votação das
/// cotas decide quando um fator chega a 60% (ver `votar_unidade`). Se nenhum chega, o palpite é a
/// estimativa anterior ao I8 (`estimar_unidade_anterior`), sempre com o aviso `UNIDADE_INCERTA`
/// e os itens como dúvida, para a tela pedir confirmação. Votação ambígua (mais de um fator com
/// 60%, como a razão 1) usa o mesmo palpite (R4). Desvio deliberado da especificação
/// (PRE-01 manda mm sem palpite): sem palpite, um DWG real sem INSUNITS em cm caía para mm e
/// saía com 61 paredes em vez de 163.
fn detectar_unidade(
    doc: &Documento2D,
    entidades: &[Entidade2D],
    avisos: &mut Vec<Aviso>,
) -> (f64, bool) {
    match doc.unidade {
        4 => return (1.0, false),    // milímetros
        5 => return (10.0, false),   // centímetros
        6 => return (1000.0, false), // metros
        _ => {}
    }

    match votar_unidade(entidades) {
        // Um fator só: a votação decide.
        Votacao::Decidida(fator) => (fator, false),
        // Mais de um fator com 60%: a razão 1 (cm com cotas em cm, m com cotas em m) não se decide.
        // Palpite pela estimativa anterior, com aviso (R4: mm sem palpite perdia as paredes de um
        // desenho em metros).
        Votacao::Ambigua => {
            let palpite = estimar_unidade_anterior(entidades);
            avisos.push(Aviso {
                codigo: CodigoAviso::UnidadeIncerta,
                mensagem: format!(
                    "unidade do desenho não informada e as cotas não decidem; palpite de {} pela medida das cotas, confirmar",
                    nome_da_unidade(palpite)
                ),
                contagem: None,
                comprimento_total_mm: None,
            });
            (palpite, true)
        }
        // Nenhum fator chega a 60%: o palpite é a estimativa anterior, com aviso sempre.
        Votacao::SemAcordo => {
            let palpite = estimar_unidade_anterior(entidades);
            avisos.push(Aviso {
                codigo: CodigoAviso::UnidadeIncerta,
                mensagem: format!(
                    "unidade do desenho não informada e as cotas não chegam a 60% de acordo; palpite de {} pela medida das cotas, confirmar",
                    nome_da_unidade(palpite)
                ),
                contagem: None,
                comprimento_total_mm: None,
            });
            (palpite, true)
        }
    }
}

/// Resultado da votação de PRE-01 pelas cotas com texto numérico.
enum Votacao {
    /// Um fator (1, 10 ou 1000) bate em pelo menos 60% dos votos, ±2%.
    Decidida(f64),
    /// Mais de um fator chega a 60% (a mesma razão lida de jeitos diferentes).
    Ambigua,
    /// Nenhum fator chega a 60% (ou não há cota com texto numérico).
    SemAcordo,
}

/// PRE-01, votação: a cota linear ou alinhada com texto numérico vota pela razão entre o valor
/// escrito e a distância geométrica entre ponto13 e ponto14. Um fator f (1, 10 ou 1000) é aceito
/// quando a razão bate com `f / u` (±2%), onde `u` é a unidade do texto (mm, cm ou m), em pelo
/// menos 60% dos votos. Por isso um mesmo voto pode ser lido de mais de um jeito.
fn votar_unidade(entidades: &[Entidade2D]) -> Votacao {
    let mut razoes = Vec::new();
    for ent in entidades {
        if let Forma2D::Cota(c) = &ent.forma
            && matches!(c.tipo, TipoCota::Linear | TipoCota::Alinhada)
        {
            let dx = c.ponto14.x - c.ponto13.x;
            let dy = c.ponto14.y - c.ponto13.y;
            let dist = dx.hypot(dy);
            if dist > 1e-6
                && dist.is_finite()
                && let Some(val) = extrair_numero_cota(&c.texto)
                && val > 1e-6
                && val.is_finite()
            {
                razoes.push(val / dist);
            }
        }
    }
    if razoes.is_empty() {
        return Votacao::SemAcordo;
    }

    let aceitos: Vec<f64> = [1.0_f64, 10.0, 1000.0]
        .into_iter()
        .filter(|&f| {
            let batem = razoes
                .iter()
                .filter(|&&r| {
                    [1.0_f64, 10.0, 1000.0]
                        .iter()
                        .any(|&u| ((r - f / u) / (f / u)).abs() <= 0.02)
                })
                .count();
            (batem as f64) / (razoes.len() as f64) >= 0.60
        })
        .collect();
    match aceitos.as_slice() {
        [] => Votacao::SemAcordo,
        [unico] => Votacao::Decidida(*unico),
        _ => Votacao::Ambigua,
    }
}

/// Estimativa anterior ao I8, usada só como palpite quando a votação não chega a 60%. Cota com
/// texto numérico: texto < 50 é lido como metros, o resto como mm, e a razão é com a distância.
/// Cota sem texto: se a medida que ela mostra bate com a distância (razão 1 ±5%), o tamanho decide:
/// menos de 25 mm é m, menos de 600 é cm, o resto mm. Vence o primeiro fator de 1, 10 e 1000 com
/// 60% dos votos (±2%). Sem voto, mm.
fn estimar_unidade_anterior(entidades: &[Entidade2D]) -> f64 {
    let mut razoes = Vec::new();
    for ent in entidades {
        if let Forma2D::Cota(c) = &ent.forma
            && matches!(c.tipo, TipoCota::Linear | TipoCota::Alinhada)
        {
            let dx = c.ponto14.x - c.ponto13.x;
            let dy = c.ponto14.y - c.ponto13.y;
            let dist = dx.hypot(dy);
            if dist > 1e-6 && dist.is_finite() {
                if let Some(val) = extrair_numero_cota(&c.texto)
                    && val > 1e-6
                {
                    let em_mm = if val < 50.0 { val * 1000.0 } else { val };
                    razoes.push(em_mm / dist);
                } else if c.medida > 1e-6 && c.medida.is_finite() {
                    let razao = c.medida / dist;
                    if (razao - 1.0).abs() < 0.05 {
                        if dist < 25.0 {
                            razoes.push(1000.0);
                        } else if dist < 600.0 {
                            razoes.push(10.0);
                        } else {
                            razoes.push(1.0);
                        }
                    }
                }
            }
        }
    }

    for candidato in [1.0_f64, 10.0, 1000.0] {
        let batem = razoes
            .iter()
            .filter(|&&r| ((r - candidato) / candidato).abs() <= 0.02)
            .count();
        if !razoes.is_empty() && (batem as f64) / (razoes.len() as f64) >= 0.60 {
            return candidato;
        }
    }
    1.0
}

fn nome_da_unidade(fator: f64) -> &'static str {
    if fator == 10.0 {
        "centímetros"
    } else if fator == 1000.0 {
        "metros"
    } else {
        "milímetros"
    }
}

pub fn extrair_numero_cota(texto: &str) -> Option<f64> {
    let limpo = limpar_texto_cad(texto);
    let mut buf = String::new();
    let mut achou = false;
    for ch in limpo.chars() {
        if ch.is_ascii_digit() {
            buf.push(ch);
            achou = true;
        } else if (ch == '.' || ch == ',') && achou && !buf.contains('.') {
            buf.push('.');
        } else if achou {
            break;
        }
    }
    if achou { buf.parse::<f64>().ok() } else { None }
}

/// Remove códigos de formatação comuns de MTEXT (`\P`, `{\...;...}`, `\H...;`, `\C...;`).
pub fn limpar_texto_cad(bruto: &str) -> String {
    let mut saida = String::with_capacity(bruto.len());
    let chars: Vec<char> = bruto.chars().collect();
    let mut i = 0;
    while i < chars.len() {
        match chars[i] {
            '{' | '}' => {
                i += 1;
            }
            '\\' if i + 1 < chars.len() => {
                let prox = chars[i + 1];
                match prox {
                    'P' | 'p' => {
                        saida.push(' ');
                        i += 2;
                    }
                    '~' => {
                        saida.push(' ');
                        i += 2;
                    }
                    '\\' | '{' | '}' => {
                        saida.push(prox);
                        i += 2;
                    }
                    // Códigos terminados por ';' como \fArial|...; \H2.5; \C1; \W0.8;
                    'f' | 'F' | 'H' | 'h' | 'C' | 'c' | 'W' | 'w' | 'Q' | 'q' | 'T' | 't' | 'A'
                    | 'a' => {
                        i += 2;
                        while i < chars.len() && chars[i] != ';' {
                            i += 1;
                        }
                        if i < chars.len() && chars[i] == ';' {
                            i += 1;
                        }
                    }
                    _ => {
                        i += 2;
                    }
                }
            }
            c => {
                saida.push(c);
                i += 1;
            }
        }
    }
    saida.split_whitespace().collect::<Vec<_>>().join(" ")
}

struct ContextoExtracao<'a> {
    perfil: &'a PerfilDeReconhecimento,
    camadas_ocultas: &'a HashMap<String, bool>,
    blocos_mapa: &'a HashMap<String, &'a Bloco>,
    segmentos: Vec<SegmentoExtraido>,
    arcos: Vec<ArcoExtraido>,
    textos: Vec<TextoExtraido>,
    cotas: Vec<CotaExtraida>,
    blocos_inseridos: Vec<BlocoInserido>,
    polilinhas_fechadas: Vec<PolilinhaFechadaExtraida>,
    entidades_processadas: usize,
    ocultas_ignoradas: usize,
    hachuras_nao_decompostas: usize,
    erro_limite: bool,
    erro_valor: bool,
}

impl<'a> ContextoExtracao<'a> {
    fn camada_efetiva(&self, ent: &Entidade2D, camada_pai: Option<&str>) -> String {
        if ent.comuns.camada == "0"
            && let Some(pai) = camada_pai
        {
            return pai.to_string();
        }
        ent.comuns.camada.clone()
    }

    fn ponto_valido(p: PontoPlanta) -> bool {
        p.x.is_finite()
            && p.y.is_finite()
            && p.x.abs() <= MAX_COORDENADA_MM
            && p.y.abs() <= MAX_COORDENADA_MM
    }

    fn empurrar_segmento(
        &mut self,
        p1: PontoPlanta,
        p2: PontoPlanta,
        camada: &str,
        classe: ClasseCamada,
        referencia: ReferenciaEntidade,
        de_hachura: bool,
    ) {
        if !Self::ponto_valido(p1) || !Self::ponto_valido(p2) {
            self.erro_valor = true;
            return;
        }
        let comp = (p2.x - p1.x).hypot(p2.y - p1.y);
        if comp < COMP_MIN_SEGMENTO_MM {
            return;
        }
        self.segmentos.push(SegmentoExtraido {
            inicio: p1,
            fim: p2,
            camada: camada.to_string(),
            classe,
            refs: vec![referencia],
            de_hachura,
        });
    }

    fn processar_entidade(
        &mut self,
        ent: &Entidade2D,
        indice_local: usize,
        caminho_blocos: &mut Vec<usize>,
        tf: Transform2D,
        camada_pai: Option<&str>,
        profundidade: usize,
    ) {
        self.entidades_processadas += 1;
        if self.entidades_processadas > MAX_ENTIDADES_EXPLODIDAS {
            self.erro_limite = true;
            return;
        }

        if ent.comuns.invisivel {
            self.ocultas_ignoradas += 1;
            return;
        }

        let camada = self.camada_efetiva(ent, camada_pai);
        if self
            .camadas_ocultas
            .contains_key(&normalizar_identificador(&camada))
        {
            self.ocultas_ignoradas += 1;
            return;
        }

        let classe = self.perfil.classificar_camada(&camada);
        let referencia = ReferenciaEntidade {
            indice: if caminho_blocos.is_empty() {
                indice_local
            } else {
                caminho_blocos[0]
            },
            caminho_blocos: if caminho_blocos.is_empty() {
                Vec::new()
            } else {
                let mut c = caminho_blocos[1..].to_vec();
                c.push(indice_local);
                c
            },
        };

        match &ent.forma {
            Forma2D::Linha(l) => {
                if !l.inicio.x.is_finite()
                    || !l.inicio.y.is_finite()
                    || !l.fim.x.is_finite()
                    || !l.fim.y.is_finite()
                {
                    self.erro_valor = true;
                    return;
                }
                let p1 = tf.aplicar_ponto(l.inicio.x, l.inicio.y);
                let p2 = tf.aplicar_ponto(l.fim.x, l.fim.y);
                self.empurrar_segmento(p1, p2, &camada, classe, referencia, false);
            }
            Forma2D::Polilinha(poli) => {
                let n = poli.vertices.len();
                if n < 2 {
                    return;
                }
                if n >= 3 {
                    let mut pts_fechada = Vec::with_capacity(n);
                    let mut ok = true;
                    for v in &poli.vertices {
                        if !v.x.is_finite() || !v.y.is_finite() {
                            ok = false;
                            break;
                        }
                        let pt = tf.aplicar_ponto(v.x, v.y);
                        if !Self::ponto_valido(pt) {
                            ok = false;
                            break;
                        }
                        pts_fechada.push(pt);
                    }
                    if ok && pts_fechada.len() >= 3 {
                        let fecha_por_vertice = pts_fechada.len() >= 4
                            && (pts_fechada[0].x - pts_fechada.last().unwrap().x)
                                .hypot(pts_fechada[0].y - pts_fechada.last().unwrap().y)
                                <= 1.0;
                        if poli.fechada || fecha_por_vertice {
                            if fecha_por_vertice {
                                pts_fechada.pop();
                            }
                            if pts_fechada.len() >= 3 {
                                self.polilinhas_fechadas.push(PolilinhaFechadaExtraida {
                                    pontos: pts_fechada,
                                    camada: camada.clone(),
                                    referencia: referencia.clone(),
                                });
                            }
                        }
                    }
                }
                let total_arestas = if poli.fechada { n } else { n - 1 };
                for i in 0..total_arestas {
                    let v1 = poli.vertices[i];
                    let v2 = poli.vertices[(i + 1) % n];
                    if !v1.x.is_finite()
                        || !v1.y.is_finite()
                        || !v1.bojo.is_finite()
                        || !v2.x.is_finite()
                        || !v2.y.is_finite()
                    {
                        self.erro_valor = true;
                        return;
                    }
                    let p1 = tf.aplicar_ponto(v1.x, v1.y);
                    let p2 = tf.aplicar_ponto(v2.x, v2.y);
                    if v1.bojo.abs() > 1e-4 {
                        if let Some(arco) = arco_de_bojo(
                            p1,
                            p2,
                            if tf.espelhada() { -v1.bojo } else { v1.bojo },
                            &camada,
                            classe,
                            referencia.clone(),
                        ) {
                            self.arcos.push(arco);
                        }
                    } else {
                        self.empurrar_segmento(p1, p2, &camada, classe, referencia.clone(), false);
                    }
                }
            }
            Forma2D::Arco(a) => {
                if !a.centro.x.is_finite()
                    || !a.centro.y.is_finite()
                    || !a.raio.is_finite()
                    || !a.angulo_inicio.is_finite()
                    || !a.angulo_fim.is_finite()
                {
                    self.erro_valor = true;
                    return;
                }
                let centro = tf.aplicar_ponto(a.centro.x, a.centro.y);
                let raio = a.raio.abs() * tf.escala_media();
                if !Self::ponto_valido(centro) || !raio.is_finite() || raio > MAX_COORDENADA_MM {
                    self.erro_valor = true;
                    return;
                }
                if raio >= COMP_MIN_SEGMENTO_MM {
                    let mut varredura = (a.angulo_fim - a.angulo_inicio).rem_euclid(360.0);
                    if varredura <= 1e-6 {
                        varredura = 360.0;
                    }
                    let rot = tf.angulo_eixo_x_graus();
                    let ang_ini = if tf.espelhada() {
                        (rot - a.angulo_fim).rem_euclid(360.0)
                    } else {
                        (a.angulo_inicio + rot).rem_euclid(360.0)
                    };
                    self.arcos.push(ArcoExtraido {
                        centro,
                        raio,
                        angulo_inicio_graus: ang_ini,
                        varredura_graus: varredura,
                        camada,
                        classe,
                        referencia,
                    });
                }
            }
            Forma2D::Texto(t) => {
                if !t.posicao.x.is_finite() || !t.posicao.y.is_finite() {
                    self.erro_valor = true;
                    return;
                }
                let pos_orig = if t.usa_ponto_alinhamento() {
                    t.ponto_alinhamento
                } else {
                    t.posicao
                };
                let p = tf.aplicar_ponto(pos_orig.x, pos_orig.y);
                if !Self::ponto_valido(p) {
                    self.erro_valor = true;
                    return;
                }
                let limpo = limpar_texto_cad(&t.valor);
                if !limpo.is_empty() {
                    self.textos.push(TextoExtraido {
                        posicao: p,
                        texto: limpo,
                        altura: (t.altura.abs() * tf.escala_media()).max(0.0),
                        camada,
                        referencia,
                        de_atributo_bloco: false,
                    });
                }
            }
            Forma2D::TextoMultilinha(t) => {
                if !t.posicao.x.is_finite() || !t.posicao.y.is_finite() {
                    self.erro_valor = true;
                    return;
                }
                let p = tf.aplicar_ponto(t.posicao.x, t.posicao.y);
                if !Self::ponto_valido(p) {
                    self.erro_valor = true;
                    return;
                }
                let limpo = limpar_texto_cad(&t.valor);
                if !limpo.is_empty() {
                    self.textos.push(TextoExtraido {
                        posicao: p,
                        texto: limpo,
                        altura: (t.altura.abs() * tf.escala_media()).max(0.0),
                        camada,
                        referencia,
                        de_atributo_bloco: false,
                    });
                }
            }
            Forma2D::Cota(c) => {
                if !c.ponto13.x.is_finite()
                    || !c.ponto13.y.is_finite()
                    || !c.ponto14.x.is_finite()
                    || !c.ponto14.y.is_finite()
                    || !c.medida.is_finite()
                {
                    self.erro_valor = true;
                    return;
                }
                if matches!(c.tipo, TipoCota::Linear | TipoCota::Alinhada) {
                    let p13 = tf.aplicar_ponto(c.ponto13.x, c.ponto13.y);
                    let p14 = tf.aplicar_ponto(c.ponto14.x, c.ponto14.y);
                    if !Self::ponto_valido(p13) || !Self::ponto_valido(p14) {
                        self.erro_valor = true;
                        return;
                    }
                    let medida_mm = c.medida * tf.escala_media();
                    // A direção da cota passa pela mesma transformação dos pontos (bloco girado).
                    // Linear: a direção é a rotação do grupo 50, transformada pelo bloco. Alinhada não
                    // tem grupo 50 (rotação fica 0): a direção da cota é a reta entre as pontas.
                    let rotacao_graus = if c.tipo == TipoCota::Alinhada {
                        (p14.y - p13.y).atan2(p14.x - p13.x).to_degrees()
                    } else {
                        let rad = c.rotacao.to_radians();
                        let (ux, uy) = (rad.cos(), rad.sin());
                        (tf.c * ux + tf.d * uy)
                            .atan2(tf.a * ux + tf.b * uy)
                            .to_degrees()
                    };
                    self.cotas.push(CotaExtraida {
                        ponto13: p13,
                        ponto14: p14,
                        medida_mm,
                        rotacao_graus,
                        texto_sobrescrito: limpar_texto_cad(&c.texto),
                        referencia,
                    });
                }
            }
            Forma2D::Hachura(h) => {
                // PAR-06: decompõe contornos poligonais de hachura em camadas de parede
                if classe == ClasseCamada::Parede {
                    let mut decomposta = false;
                    for contorno in &h.contornos {
                        if contorno.e_polilinha() && contorno.vertices.len() >= 3 {
                            let vertices = &contorno.vertices;
                            let n = vertices.len();
                            let arestas = if contorno.fechado { n } else { n - 1 };
                            for i in 0..arestas {
                                let v1 = vertices[i];
                                let v2 = vertices[(i + 1) % n];
                                let p1 = tf.aplicar_ponto(v1.x, v1.y);
                                let p2 = tf.aplicar_ponto(v2.x, v2.y);
                                self.empurrar_segmento(
                                    p1,
                                    p2,
                                    &camada,
                                    classe,
                                    referencia.clone(),
                                    true,
                                );
                            }
                            decomposta = true;
                        }
                    }
                    if !decomposta {
                        self.hachuras_nao_decompostas += 1;
                    }
                }
            }
            Forma2D::Insercao(ins) => {
                if !ins.posicao.x.is_finite()
                    || !ins.posicao.y.is_finite()
                    || !ins.escala.x.is_finite()
                    || !ins.escala.y.is_finite()
                    || !ins.rotacao.is_finite()
                {
                    self.erro_valor = true;
                    return;
                }
                // Extrai atributos de bloco como textos
                let mut atributos = Vec::new();
                for atr in &ins.atributos {
                    let limpo = limpar_texto_cad(&atr.texto.valor);
                    if !limpo.is_empty() {
                        atributos.push((atr.etiqueta.clone(), limpo.clone()));
                        let p = tf.aplicar_ponto(atr.texto.posicao.x, atr.texto.posicao.y);
                        if Self::ponto_valido(p) {
                            self.textos.push(TextoExtraido {
                                posicao: p,
                                texto: limpo,
                                altura: (atr.texto.altura.abs() * tf.escala_media()).max(0.0),
                                camada: camada.clone(),
                                referencia: referencia.clone(),
                                de_atributo_bloco: true,
                            });
                        }
                    }
                }

                if profundidade >= MAX_PROFUNDIDADE_BLOCO {
                    return;
                }

                let pos_ins = tf.aplicar_ponto(ins.posicao.x, ins.posicao.y);
                let classe_bloco = self.perfil.classificar_bloco(&ins.nome_bloco);
                let chave = normalizar_identificador(&ins.nome_bloco);
                let Some(bloco) = self.blocos_mapa.get(&chave).copied() else {
                    if Self::ponto_valido(pos_ins) {
                        self.blocos_inseridos.push(BlocoInserido {
                            nome: ins.nome_bloco.clone(),
                            camada: camada.clone(),
                            posicao: pos_ins,
                            classe: classe_bloco,
                            caixa: Caixa2D {
                                min_x: pos_ins.x,
                                min_y: pos_ins.y,
                                max_x: pos_ins.x,
                                max_y: pos_ins.y,
                            },
                            atributos,
                            referencia,
                        });
                    }
                    return;
                };

                let tf_local = Transform2D::de_insercao(
                    ins.posicao,
                    ins.escala,
                    ins.rotacao,
                    bloco.ponto_base,
                );
                let tf_filha = tf.compor(tf_local);

                let seg_antes = self.segmentos.len();
                let arc_antes = self.arcos.len();

                caminho_blocos.push(indice_local);
                for (sub_idx, sub_ent) in bloco.entidades.iter().enumerate() {
                    self.processar_entidade(
                        sub_ent,
                        sub_idx,
                        caminho_blocos,
                        tf_filha,
                        Some(&camada),
                        profundidade + 1,
                    );
                    if self.erro_limite || self.erro_valor {
                        caminho_blocos.pop();
                        return;
                    }
                }
                caminho_blocos.pop();

                let caixa =
                    calcular_caixa_slice(&self.segmentos[seg_antes..], &self.arcos[arc_antes..])
                        .unwrap_or(Caixa2D {
                            min_x: pos_ins.x,
                            min_y: pos_ins.y,
                            max_x: pos_ins.x,
                            max_y: pos_ins.y,
                        });
                if Self::ponto_valido(pos_ins) {
                    self.blocos_inseridos.push(BlocoInserido {
                        nome: ins.nome_bloco.clone(),
                        camada: camada.clone(),
                        posicao: pos_ins,
                        classe: classe_bloco,
                        caixa,
                        atributos,
                        referencia,
                    });
                }
            }
            _ => {}
        }
    }
}

fn calcular_caixa_slice(segs: &[SegmentoExtraido], arcos: &[ArcoExtraido]) -> Option<Caixa2D> {
    let mut min_x = f64::INFINITY;
    let mut min_y = f64::INFINITY;
    let mut max_x = f64::NEG_INFINITY;
    let mut max_y = f64::NEG_INFINITY;

    for s in segs {
        min_x = min_x.min(s.inicio.x).min(s.fim.x);
        min_y = min_y.min(s.inicio.y).min(s.fim.y);
        max_x = max_x.max(s.inicio.x).max(s.fim.x);
        max_y = max_y.max(s.inicio.y).max(s.fim.y);
    }
    for a in arcos {
        min_x = min_x.min(a.centro.x - a.raio);
        min_y = min_y.min(a.centro.y - a.raio);
        max_x = max_x.max(a.centro.x + a.raio);
        max_y = max_y.max(a.centro.y + a.raio);
    }
    if min_x.is_finite() {
        Some(Caixa2D {
            min_x,
            min_y,
            max_x,
            max_y,
        })
    } else {
        None
    }
}

fn arco_de_bojo(
    p1: PontoPlanta,
    p2: PontoPlanta,
    bojo: f64,
    camada: &str,
    classe: ClasseCamada,
    referencia: ReferenciaEntidade,
) -> Option<ArcoExtraido> {
    let dx = p2.x - p1.x;
    let dy = p2.y - p1.y;
    let corda = dx.hypot(dy);
    if corda < COMP_MIN_SEGMENTO_MM {
        return None;
    }
    let theta = 4.0 * bojo.atan();
    let sin_meio = (theta * 0.5).sin();
    if sin_meio.abs() < 1e-6 {
        return None;
    }
    let raio = (corda / (2.0 * sin_meio)).abs();
    let dist_centro = raio * (theta * 0.5).cos();
    let mx = 0.5 * (p1.x + p2.x);
    let my = 0.5 * (p1.y + p2.y);
    let sinal = if bojo >= 0.0 { 1.0 } else { -1.0 };
    let nx = -dy / corda * sinal;
    let ny = dx / corda * sinal;
    let centro = PontoPlanta::novo(mx + nx * dist_centro, my + ny * dist_centro);
    let a1 = (p1.y - centro.y)
        .atan2(p1.x - centro.x)
        .to_degrees()
        .rem_euclid(360.0);
    let a2 = (p2.y - centro.y)
        .atan2(p2.x - centro.x)
        .to_degrees()
        .rem_euclid(360.0);
    let (ang_ini, varredura) = if bojo >= 0.0 {
        (a1, (a2 - a1).rem_euclid(360.0))
    } else {
        (a2, (a1 - a2).rem_euclid(360.0))
    };
    Some(ArcoExtraido {
        centro,
        raio,
        angulo_inicio_graus: ang_ini,
        varredura_graus: varredura,
        camada: camada.to_string(),
        classe,
        referencia,
    })
}

/// PRE-06: deduplica segmentos (<= 0,5 mm) e funde colineares (<= 0,1°, <= 0,5 mm) de forma
/// determinística em O(N log N) agrupando por classe + ângulo quantizado + offset perpendicular.
fn deduplicar_e_fundir_colineares(mut segs: Vec<SegmentoExtraido>) -> Vec<SegmentoExtraido> {
    if segs.is_empty() {
        return segs;
    }

    // Normaliza orientação de cada segmento para ângulo em [0, 180) graus.
    for s in &mut segs {
        let dx = s.fim.x - s.inicio.x;
        let dy = s.fim.y - s.inicio.y;
        if dx < -1e-9 || (dx.abs() <= 1e-9 && dy < 0.0) {
            std::mem::swap(&mut s.inicio, &mut s.fim);
        }
    }

    // Agrupa por (classe, balde_angulo_0_1_grau) em BTreeMap para ordem determinística.
    // Um segmento entra num grupo já existente no balde vizinho (módulo 180°), para que
    // colineares logo acima e logo abaixo da fronteira de balde se fundam.
    const BALDES_VOLTA: i64 = 1800;
    let mut grupos: BTreeMap<(ClasseCamada, i64), Vec<SegmentoExtraido>> = BTreeMap::new();
    for s in segs {
        let ang = (s.fim.y - s.inicio.y)
            .atan2(s.fim.x - s.inicio.x)
            .to_degrees()
            .rem_euclid(180.0);
        // Balde de 0,1° (com 180° voltando para 0°)
        let balde = (ang / TOL_ANGULO_COLINEAR_GRAUS).round() as i64;
        let balde = balde.rem_euclid(BALDES_VOLTA);
        let candidatos = [
            balde,
            (balde - 1).rem_euclid(BALDES_VOLTA),
            (balde + 1).rem_euclid(BALDES_VOLTA),
        ];
        let chave = candidatos
            .into_iter()
            .find(|b| grupos.contains_key(&(s.classe, *b)))
            .unwrap_or(balde);
        grupos.entry((s.classe, chave)).or_default().push(s);
    }

    let mut resultado = Vec::new();

    for ((classe, _balde), mut lista) in grupos {
        // Direção de referência do grupo: ângulo médio ponderado pelo comprimento
        let (mut sum_x, mut sum_y) = (0.0, 0.0);
        for s in &lista {
            sum_x += s.fim.x - s.inicio.x;
            sum_y += s.fim.y - s.inicio.y;
        }
        let norm = sum_x.hypot(sum_y).max(1e-9);
        let ux = sum_x / norm;
        let uy = sum_y / norm;
        let nx = -uy;
        let ny = ux;

        // Ordena por (offset perpendicular, projeção inicial, projeção final)
        lista.sort_by(|a, b| {
            let oa = 0.5 * ((a.inicio.x + a.fim.x) * nx + (a.inicio.y + a.fim.y) * ny);
            let ob = 0.5 * ((b.inicio.x + b.fim.x) * nx + (b.inicio.y + b.fim.y) * ny);
            let ta = a.inicio.x * ux + a.inicio.y * uy;
            let tb = b.inicio.x * ux + b.inicio.y * uy;
            oa.total_cmp(&ob).then_with(|| ta.total_cmp(&tb))
        });

        // Agrupa segmentos com offset perpendicular dentro de TOL_DEDUP_MM
        let mut faixas: Vec<Vec<SegmentoExtraido>> = Vec::new();
        let mut offsets_faixa: Vec<f64> = Vec::new();
        for s in lista {
            let off = 0.5 * ((s.inicio.x + s.fim.x) * nx + (s.inicio.y + s.fim.y) * ny);
            if let Some(ultimo_off) = offsets_faixa.last_mut()
                && (off - *ultimo_off).abs() <= TOL_DEDUP_MM
            {
                faixas.last_mut().expect("faixa").push(s);
            } else {
                offsets_faixa.push(off);
                faixas.push(vec![s]);
            }
        }

        // Dentro de cada faixa, funde intervalos sobrepostos ou tocando (gap <= 0,5 mm)
        for mut faixa in faixas {
            faixa.sort_by(|a, b| {
                let ta0 = (a.inicio.x * ux + a.inicio.y * uy).min(a.fim.x * ux + a.fim.y * uy);
                let tb0 = (b.inicio.x * ux + b.inicio.y * uy).min(b.fim.x * ux + b.fim.y * uy);
                let ta1 = (a.inicio.x * ux + a.inicio.y * uy).max(a.fim.x * ux + a.fim.y * uy);
                let tb1 = (b.inicio.x * ux + b.inicio.y * uy).max(b.fim.x * ux + b.fim.y * uy);
                ta0.total_cmp(&tb0).then_with(|| ta1.total_cmp(&tb1))
            });

            type AcumuladorColinear = (f64, f64, f64, f64, String, Vec<ReferenciaEntidade>, bool);
            let mut atual: Option<AcumuladorColinear> = None;

            for s in faixa {
                let p1 = s.inicio.x * ux + s.inicio.y * uy;
                let p2 = s.fim.x * ux + s.fim.y * uy;
                let (t0, t1) = if p1 <= p2 { (p1, p2) } else { (p2, p1) };
                let off = 0.5 * ((s.inicio.x + s.fim.x) * nx + (s.inicio.y + s.fim.y) * ny);
                let peso = (t1 - t0).max(1.0);

                match &mut atual {
                    Some((cur_t0, cur_t1, cur_off_sum, cur_peso, _cam, refs, de_hach))
                        if t0 <= *cur_t1 + TOL_DEDUP_MM =>
                    {
                        if t1 > *cur_t1 {
                            *cur_t1 = t1;
                        }
                        if t0 < *cur_t0 {
                            *cur_t0 = t0;
                        }
                        *cur_off_sum += off * peso;
                        *cur_peso += peso;
                        *de_hach = *de_hach && s.de_hachura;
                        for r in s.refs {
                            if !refs.contains(&r) {
                                refs.push(r);
                            }
                        }
                    }
                    _ => {
                        if let Some((ct0, ct1, off_sum, peso_tot, cam, mut refs, de_hach)) =
                            atual.take()
                        {
                            refs.sort();
                            refs.dedup();
                            let off_m = off_sum / peso_tot;
                            resultado.push(SegmentoExtraido {
                                inicio: PontoPlanta::novo(
                                    ux * ct0 + nx * off_m,
                                    uy * ct0 + ny * off_m,
                                ),
                                fim: PontoPlanta::novo(
                                    ux * ct1 + nx * off_m,
                                    uy * ct1 + ny * off_m,
                                ),
                                camada: cam,
                                classe,
                                refs,
                                de_hachura: de_hach,
                            });
                        }
                        atual = Some((t0, t1, off * peso, peso, s.camada, s.refs, s.de_hachura));
                    }
                }
            }

            if let Some((ct0, ct1, off_sum, peso_tot, cam, mut refs, de_hach)) = atual {
                refs.sort();
                refs.dedup();
                let off_m = off_sum / peso_tot;
                resultado.push(SegmentoExtraido {
                    inicio: PontoPlanta::novo(ux * ct0 + nx * off_m, uy * ct0 + ny * off_m),
                    fim: PontoPlanta::novo(ux * ct1 + nx * off_m, uy * ct1 + ny * off_m),
                    camada: cam,
                    classe,
                    refs,
                    de_hachura: de_hach,
                });
            }
        }
    }

    // Ordenação final determinística dos segmentos
    resultado.sort_by(|a, b| {
        a.inicio
            .x
            .total_cmp(&b.inicio.x)
            .then_with(|| a.inicio.y.total_cmp(&b.inicio.y))
            .then_with(|| a.fim.x.total_cmp(&b.fim.x))
            .then_with(|| a.fim.y.total_cmp(&b.fim.y))
    });

    resultado
}

/// Apenas para evitar aviso de import não usado quando `Cota` é referenciada em módulos futuros.
#[allow(dead_code)]
fn _marca_cota(_: &Cota) {}
