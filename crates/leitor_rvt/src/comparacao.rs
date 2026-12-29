//! Comparador de fidelidade do leitor de Revit (prova R0).
//!
//! Mede se o IFC tirado de um `.rvt` pela biblioteca `rvt` (**teste**) diz as mesmas medidas que o
//! IFC exportado pelo próprio Revit do mesmo arquivo (**referência**). Os dois já passaram pelo
//! `leitor_ifc`; aqui só se compara o que ele entregou.
//!
//! # Alinhamento
//!
//! O Revit exporta com norte verdadeiro: o `IfcSite` tem um placement girado. Cada lado volta ao
//! sistema interno pela **inversa** do placement do `IfcSite` (lido do texto STEP, com a cadeia de
//! pais). A caixa de cada elemento é calculada depois de girar os vértices de volta. A caixa
//! pronta nunca é girada.
//!
//! Vários `IfcSite` (o Revit exporta partes do terreno como sítios extras): vale o único que o
//! `IfcProject` agrega direto; se não houver um só, sobe de cada `IfcBuilding` pela agregação até
//! um `IfcSite`, e todos têm de dar o mesmo. Senão, erro com o motivo.
//!
//! # Casamento
//!
//! A referência é o denominador. Para cada elemento medido da referência, em ordem determinística:
//! 1. mesmo GlobalId, mesmo grupo, centro a menos de `casar_centro` e mesmo nível;
//! 2. sem par pelo GlobalId: pares por posição (mesmo grupo, mesmo nível, centro a menos de
//!    `casar_centro`), do mais próximo, um para um;
//! 3. senão, o motivo: `SemForma`, `NivelDiferente`, `CentroLonge` ou `Ausente`.
//!
//! Um elemento do teste cujo GlobalId é de **outro** elemento da referência do mesmo grupo não casa
//! por posição nem entra como candidato por proximidade. O candidato por proximidade (sem o mesmo
//! GlobalId) a mais de [`DISTANCIA_CANDIDATO_MAXIMA`] não conta: a referência fica `Ausente`.
//!
//! "Grupo" é o tipo medido: parede (IFCWALL e IFCWALLSTANDARDCASE), laje, porta, janela e cômodo.
//!
//! # Erro silencioso
//!
//! Casado com envelope acima de `envelope`, ou não casado por `NivelDiferente` / `CentroLonge`,
//! cujo GlobalId do **teste** não está em `aproximados`. É a medida errada que ninguém avisou.
//!
//! # Reprovação e avisos
//!
//! Reprova: pavimento divergente; menos de 95% das paredes no mesmo espaço (ver
//! [`crate::mesmo_espaco`]; parede a mais conta como erro); classe, fora parede, com menos de 95% dos
//! elementos da referência casados; classe, fora parede, com elemento casado fora do envelope,
//! marcado como aproximado ou não; erro silencioso fora de parede; paredes nativas fora da
//! tolerância; e paredes nativas sem nenhum par quando a referência tem parede medida (grupo
//! `parede` com `referencia > 0`), mesmo que nenhum lado tenha parede nativa ("sem dado"). Não
//! reprova, mas sai como aviso: elemento do teste sem par na referência (`a_mais`), e parede que mudou
//! de pavimento (a medida "mesmo espaço" não olha o pavimento).
//!
//! A medida antiga das paredes (casamento uma a uma, envelope e erro silencioso) continua calculada e
//! publicada, só como informação: ela reprova o canto repartido de outro jeito, que ocupa o mesmo
//! espaço.

use std::collections::{BTreeMap, BTreeSet, HashMap};

use leitor_ifc::{Conversao, Leitura, MalhaLida};

use crate::mesmo_espaco::{self, MesmoEspaco, Solido};

/// Tipos medidos: nome do tipo e as classes IFC que entram nele.
const GRUPOS: [(&str, &[&str]); 5] = [
    ("parede", &["IFCWALL", "IFCWALLSTANDARDCASE"]),
    ("laje", &["IFCSLAB"]),
    ("porta", &["IFCDOOR"]),
    ("janela", &["IFCWINDOW"]),
    ("cômodo", &["IFCSPACE"]),
];

/// Índice do grupo de paredes em [`GRUPOS`].
const GRUPO_PAREDE: usize = 0;

/// Elementos sólidos da obra que podem ocupar a sobra de uma parede (o Revit recorta a parede neles).
const SOLIDOS_DA_OBRA: &[&str] = &[
    "IFCCOLUMN",
    "IFCCOLUMNSTANDARDCASE",
    "IFCBEAM",
    "IFCBEAMSTANDARDCASE",
    "IFCSLAB",
    "IFCSLABSTANDARDCASE",
    "IFCSLABELEMENTEDCASE",
    "IFCFOOTING",
    "IFCROOF",
];

/// Proporção mínima de casados (nas paredes, das que estão no mesmo espaço), em por cento (regra do
/// plano: 95%).
const PROPORCAO_MINIMA_PERCENTO: usize = 95;

/// Quantos erros silenciosos, ausentes e paredes a saída lista. O total conta todos.
pub const LISTA_MAXIMA: usize = 200;

/// Profundidade máxima de placements encadeados e de relações de pai.
const PROFUNDIDADE_MAXIMA: u32 = 64;

/// Distância máxima, em mm, do candidato por proximidade (sem o mesmo GlobalId). Mais longe que
/// isto é outro elemento: a referência fica `Ausente`, sem erro silencioso.
const DISTANCIA_CANDIDATO_MAXIMA: f64 = 1000.0;

/// Tolerância, em mm, da diferença de `Elevation` em relação ao pavimento casado mais baixo.
const TOLERANCIA_ATRIBUTO_MM: f64 = 1.0;

/// Fonte dos elementos sem `BodySource`.
const SEM_FONTE: &str = "sem fonte";

/// Nomes das seis coordenadas da caixa, na ordem de `Caixa::min` e depois `Caixa::max`.
const COORDENADAS: [&str; 6] = ["x mín", "y mín", "z mín", "x máx", "y máx", "z máx"];

/// Um dos dois lados da comparação: o `leitor_ifc` já leu o texto e converteu o modelo.
pub struct Lado<'a> {
    pub leitura: &'a Leitura,
    pub conversao: &'a Conversao,
}

/// Limites da comparação, em milímetros. O padrão é o do plano.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Tolerancias {
    /// Distância entre centros para casar por posição (menor que este valor).
    pub casar_centro: f64,
    /// Diferença máxima do envelope de um casado (ou de um aproximado que fica de fora).
    pub envelope: f64,
    /// Diferença máxima de eixo e de comprimento de parede nativa.
    pub eixo: f64,
    /// Diferença máxima de cota de pavimento, e de distância entre pavimentos.
    pub nivel: f64,
}

impl Default for Tolerancias {
    fn default() -> Self {
        Self {
            casar_centro: 50.0,
            envelope: 5.0,
            eixo: 5.0,
            nivel: 1.0,
        }
    }
}

/// Distribuição das diferenças de envelope dos casados. Faixas: até 1, de 1 a 5, de 5 a 10,
/// de 10 a 50 e acima de 50 mm.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Distribuicao {
    pub ate_1: usize,
    pub de_1_a_5: usize,
    pub de_5_a_10: usize,
    pub de_10_a_50: usize,
    pub acima_de_50: usize,
    /// Maior diferença (0 quando não há casados).
    pub maximo: f64,
    /// Mediana (`None` quando não há casados).
    pub mediana: Option<f64>,
}

/// Contagem de um grupo medido. O denominador de casamento é `referencia`.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Grupo {
    pub nome: &'static str,
    /// Elementos medidos da referência (com malha): o denominador.
    pub referencia: usize,
    /// Elementos medidos do teste (com malha).
    pub teste: usize,
    pub casados: usize,
    /// Casados que estão marcados como aproximados.
    pub casados_aproximados: usize,
    /// Casados com envelope acima da tolerância (marcados ou não).
    pub fora_envelope: usize,
    /// Dos `fora_envelope`, os marcados como aproximados.
    pub fora_envelope_aproximados: usize,
    /// Elementos do teste com malha que ficaram sem par.
    pub a_mais: usize,
    /// Não casados da referência, por motivo.
    pub nao_casados: BTreeMap<&'static str, usize>,
    /// Elementos da referência sem malha: fora do denominador, mas contados.
    pub referencia_sem_forma: usize,
    /// Elementos do teste sem malha.
    pub teste_sem_forma: usize,
}

/// Medida errada que nenhum aviso cobriu.
#[derive(Debug, Clone, PartialEq)]
pub struct ErroSilencioso {
    /// GlobalId do elemento do **teste**.
    pub guid: String,
    pub classe: &'static str,
    pub motivo: String,
}

/// O que aconteceu com a lista de `aproximados`.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Aproximados {
    pub total: usize,
    /// Aproximados casados com envelope dentro da tolerância.
    pub casados_ate_5mm: usize,
    /// Aproximados sem par no teste.
    pub sem_par: usize,
}

/// Diferenças de uma parede nativa que existe nos dois lados.
#[derive(Debug, Clone, PartialEq)]
pub struct DiferencaParede {
    /// Id da parede (o mesmo nos dois lados quando é o mesmo GlobalId).
    pub id: String,
    pub comprimento: f64,
    pub espessura: f64,
    pub altura: f64,
    /// Maior distância entre pontas, aceitando sentido trocado.
    pub eixo: f64,
}

/// Paredes nativas dos dois lados, e por que as outras não viraram nativas.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct ParedesNativas {
    pub nas_dois: usize,
    pub so_teste: usize,
    pub so_referencia: usize,
    /// Paredes que têm malha nos dois lados.
    pub malha_nos_dois: usize,
    /// Nativas nos dois lados com eixo ou comprimento acima da tolerância.
    pub fora_de_tolerancia: usize,
    pub diferencas: Vec<DiferencaParede>,
    /// Paredes do teste em `pendentes_de_referencia`, por motivo (texto do `Display`).
    pub pendentes_teste: BTreeMap<String, usize>,
    /// Paredes da referência em `pendentes_de_referencia`, por motivo (texto do `Display`).
    pub pendentes_referencia: BTreeMap<String, usize>,
}

/// Uma linha da tabela de pavimentos: cota pelo placement e `Elevation`, dos dois lados, em mm.
/// `None` quando o pavimento não existe daquele lado.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct LinhaPavimento {
    pub nome: String,
    pub cota_teste: Option<f64>,
    pub cota_referencia: Option<f64>,
    pub atributo_teste: Option<f64>,
    pub atributo_referencia: Option<f64>,
}

/// Atributo `Elevation` dos pavimentos casados: quantos batem, de quantos foram comparados. A
/// comparação é pela diferença em relação ao casado mais baixo de cada lado, tolerância 1 mm.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct AtributosElevacao {
    pub batem: usize,
    pub de: usize,
}

/// Resultado de uma comparação.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Resultado {
    /// Um por grupo medido, na ordem de [`GRUPOS`].
    pub grupos: Vec<Grupo>,
    /// Contagem de cada classe IFC lida: (teste, referência).
    pub contagens: BTreeMap<String, (usize, usize)>,
    /// Pavimentos que não batem (cota, nome, ausência ou conferência com a conversão).
    pub pavimentos_divergentes: Vec<String>,
    /// Cota e `Elevation` de cada pavimento, dos dois lados. A reprovação usa só a cota.
    pub pavimentos_tabela: Vec<LinhaPavimento>,
    pub atributos_elevacao: AtributosElevacao,
    /// Diferença máxima de envelope usada na comparação, em mm (a reprovação por classe a cita).
    pub envelope_mm: f64,
    /// Avisos que não reprovam: elementos do teste sem par na referência, por classe, e paredes que
    /// mudaram de pavimento. Saem logo depois das reprovações.
    pub avisos: Vec<String>,
    /// Até [`LISTA_MAXIMA`] erros silenciosos.
    pub erros_silenciosos: Vec<ErroSilencioso>,
    /// Todos os erros silenciosos.
    pub erros_silenciosos_total: usize,
    pub erros_por_classe: BTreeMap<&'static str, usize>,
    /// Todos os erros silenciosos, pelo `BodySource` do elemento do teste (`sem fonte` quando não há).
    pub erros_silenciosos_por_fonte: BTreeMap<String, usize>,
    /// Até [`LISTA_MAXIMA`] referências sem par: (classe, GlobalId da referência, `Ausente` ou
    /// `SemForma`).
    pub ausentes: Vec<(&'static str, String, &'static str)>,
    /// Todas as referências sem par (`Ausente` e `SemForma`).
    pub ausentes_total: usize,
    pub aproximados: Aproximados,
    pub distribuicao: Distribuicao,
    pub paredes: ParedesNativas,
    /// Paredes pelo espaço que ocupam: é a medida que aprova ou reprova as paredes.
    pub mesmo_espaco: MesmoEspaco,
}

impl Resultado {
    /// Erros silenciosos que reprovam: todos menos os de parede, que são informação.
    pub fn erros_silenciosos_que_reprovam(&self) -> usize {
        self.erros_por_classe
            .iter()
            .filter(|(classe, _)| **classe != GRUPOS[GRUPO_PAREDE].0)
            .map(|(_, n)| n)
            .sum()
    }

    /// Paredes no mesmo espaço abaixo da proporção mínima. `None` quando passam ou não há parede.
    fn reprovacao_do_mesmo_espaco(&self) -> Option<String> {
        let m = &self.mesmo_espaco;
        if m.referencia == 0 || m.certas * 100 >= PROPORCAO_MINIMA_PERCENTO * m.total() {
            return None;
        }
        let mut texto = format!(
            "{}: {} de {} no mesmo espaço ({:.1}%), abaixo de {}%",
            GRUPOS[GRUPO_PAREDE].0,
            m.certas,
            m.total(),
            m.percentual().unwrap_or(0.0),
            PROPORCAO_MINIMA_PERCENTO
        );
        if m.a_mais > 0 {
            texto += &format!("; {} a mais no teste", m.a_mais);
        }
        if m.sobrepostas_a_outro_elemento > 0 {
            texto += &format!(
                "; {} sobreposta(s) a outro elemento, fora das certas",
                m.sobrepostas_a_outro_elemento
            );
        }
        Some(texto)
    }

    /// Motivos de reprovação. Vazio quando o par é aprovado.
    pub fn reprovacoes(&self) -> Vec<String> {
        let mut motivos = self.pavimentos_divergentes.clone();
        for (gi, g) in self.grupos.iter().enumerate() {
            if g.referencia == 0 {
                motivos.push(format!(
                    "{}: sem dado, a referência não tem nenhum elemento medido desta classe",
                    g.nome
                ));
            } else if gi == GRUPO_PAREDE {
                motivos.extend(self.reprovacao_do_mesmo_espaco());
            } else if g.casados * 100 < PROPORCAO_MINIMA_PERCENTO * g.referencia {
                motivos.push(format!(
                    "{}: {} de {} casados ({:.1}%), abaixo de {}%",
                    g.nome,
                    g.casados,
                    g.referencia,
                    100.0 * g.casados as f64 / g.referencia as f64,
                    PROPORCAO_MINIMA_PERCENTO
                ));
            }
            if g.fora_envelope > 0 && gi != GRUPO_PAREDE {
                let marcados = if g.fora_envelope_aproximados == 1 {
                    "marcado como aproximado"
                } else {
                    "marcados como aproximados"
                };
                motivos.push(format!(
                    "{}: {} de {} casados fora de {} mm ({} {marcados})",
                    g.nome,
                    g.fora_envelope,
                    g.casados,
                    self.envelope_mm,
                    g.fora_envelope_aproximados
                ));
            }
        }
        let parede_medida = self
            .grupos
            .get(GRUPO_PAREDE)
            .is_some_and(|g| g.referencia > 0);
        if self.paredes.nas_dois == 0 && parede_medida {
            motivos.push(
                "paredes nativas: sem dado, eixo e comprimento não foram medidos".to_string(),
            );
        }
        let silenciosos = self.erros_silenciosos_que_reprovam();
        if silenciosos > 0 {
            motivos.push(format!(
                "{silenciosos} erro(s) silencioso(s): medida fora da tolerância sem aviso"
            ));
        }
        if self.paredes.fora_de_tolerancia > 0 {
            motivos.push(format!(
                "{} parede(s) nativa(s) com eixo ou comprimento acima da tolerância",
                self.paredes.fora_de_tolerancia
            ));
        }
        motivos
    }
}

impl Distribuicao {
    fn de(mut valores: Vec<f64>) -> Distribuicao {
        valores.sort_by(f64::total_cmp);
        let mut d = Distribuicao::default();
        for &v in &valores {
            if v <= 1.0 {
                d.ate_1 += 1;
            } else if v <= 5.0 {
                d.de_1_a_5 += 1;
            } else if v <= 10.0 {
                d.de_5_a_10 += 1;
            } else if v <= 50.0 {
                d.de_10_a_50 += 1;
            } else {
                d.acima_de_50 += 1;
            }
        }
        let n = valores.len();
        d.maximo = valores.last().copied().unwrap_or(0.0);
        d.mediana = match n {
            0 => None,
            _ if n % 2 == 1 => Some(valores[n / 2]),
            _ => Some((valores[n / 2 - 1] + valores[n / 2]) / 2.0),
        };
        d
    }
}

/// Transformação rígida: `p -> r * p + t`.
#[derive(Debug, Clone, Copy)]
struct Transf {
    r: [[f64; 3]; 3],
    t: [f64; 3],
}

impl Transf {
    const IDENTIDADE: Transf = Transf {
        r: [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]],
        t: [0.0; 3],
    };

    fn aplicar(&self, p: [f64; 3]) -> [f64; 3] {
        let mut q = self.t;
        for (qi, linha) in q.iter_mut().zip(self.r.iter()) {
            *qi += linha[0] * p[0] + linha[1] * p[1] + linha[2] * p[2];
        }
        q
    }

    /// `pai ∘ local`: primeiro aplica `local`, depois `pai`.
    fn encadear(pai: &Transf, local: &Transf) -> Transf {
        Transf {
            r: mult(&pai.r, &local.r),
            t: pai.aplicar(local.t),
        }
    }

    fn inversa(&self) -> Transf {
        let mut r = [[0.0; 3]; 3];
        for (i, linha) in r.iter_mut().enumerate() {
            for (j, c) in linha.iter_mut().enumerate() {
                *c = self.r[j][i];
            }
        }
        let mut t = [0.0; 3];
        for (i, ti) in t.iter_mut().enumerate() {
            *ti = -(0..3).map(|j| r[i][j] * self.t[j]).sum::<f64>();
        }
        Transf { r, t }
    }
}

fn mult(a: &[[f64; 3]; 3], b: &[[f64; 3]; 3]) -> [[f64; 3]; 3] {
    let mut m = [[0.0; 3]; 3];
    for (i, linha) in m.iter_mut().enumerate() {
        for (j, c) in linha.iter_mut().enumerate() {
            *c = (0..3).map(|k| a[i][k] * b[k][j]).sum();
        }
    }
    m
}

/// Caixa alinhada aos eixos, em mm, no sistema interno.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Caixa {
    min: [f64; 3],
    max: [f64; 3],
}

impl Caixa {
    fn centro(&self) -> [f64; 3] {
        std::array::from_fn(|k| (self.min[k] + self.max[k]) / 2.0)
    }
}

/// Maior diferença absoluta entre as seis coordenadas (min e max), e o nome da coordenada que a
/// tem. Em empate, vale a primeira na ordem de [`COORDENADAS`].
fn maior_diferenca(a: &Caixa, b: &Caixa) -> (f64, &'static str) {
    let mut melhor = (0.0, COORDENADAS[0]);
    for (k, (x, y)) in a
        .min
        .iter()
        .zip(&b.min)
        .chain(a.max.iter().zip(&b.max))
        .enumerate()
    {
        let d = (x - y).abs();
        if d > melhor.0 {
            melhor = (d, COORDENADAS[k]);
        }
    }
    melhor
}

fn dist_centro(a: &Caixa, b: &Caixa) -> f64 {
    a.centro()
        .iter()
        .zip(b.centro().iter())
        .map(|(x, y)| (x - y).powi(2))
        .sum::<f64>()
        .sqrt()
}

fn bits(c: &Caixa) -> [u64; 3] {
    c.centro().map(f64::to_bits)
}

/// Elemento medido de um lado.
#[derive(Debug, Clone)]
struct Item {
    guid: String,
    grupo: usize,
    /// Índice do pavimento em [`Visao::pavimentos`].
    nivel: Option<usize>,
    /// `None`: sem malha.
    caixa: Option<Caixa>,
}

#[derive(Debug, Clone)]
struct Pavimento {
    guid: String,
    /// Nome que o `leitor_ifc` dá ao pavimento em `conversao.niveis` (ver [`nome_do_nivel`]).
    nome_conversao: String,
    /// Nome do pavimento, como está no STEP.
    nome: String,
    /// Cota do placement, no sistema interno (zero no `IfcSite`), em mm.
    cota: f64,
    /// `Elevation` do IFCBUILDINGSTOREY, em mm (`None` quando `$`).
    elevacao: Option<f64>,
}

/// Nome que o `leitor_ifc` dá a pavimento sem nome (nem `Name` nem `LongName`).
const NOME_SEM_NIVEL: &str = "Nível sem nome";

#[derive(Debug, Clone)]
struct ParedeNativa {
    ini: [f64; 2],
    fim: [f64; 2],
    comprimento: f64,
    espessura: f64,
    altura: f64,
}

/// Tudo o que a comparação precisa de um lado.
struct Visao {
    itens: Vec<Item>,
    pavimentos: Vec<Pavimento>,
    /// `conversao.niveis`: nome e elevação (mm) de cada pavimento.
    niveis_conversao: Vec<(String, f64)>,
    paredes: BTreeMap<String, ParedeNativa>,
    /// Ids (texto do `Id`) das paredes cujo GlobalId é válido e aparece uma só vez entre as paredes
    /// do arquivo. Só estas paredes casam pelo Id (ver `comparar_paredes`).
    paredes_de_guid_unico: BTreeSet<String>,
    contagens: BTreeMap<String, usize>,
    /// GlobalId do elemento -> `BodySource`. Sem entrada, o elemento é "sem fonte".
    fontes: HashMap<String, String>,
    /// Paredes com malha, no sistema interno.
    paredes_solidas: Vec<Solido>,
    /// Elementos de [`SOLIDOS_DA_OBRA`] com malha, no sistema interno.
    outros_solidos: Vec<Solido>,
}

/// Compara o teste com a referência. Erro quando a leitura não serve para medir (valor não finito,
/// placement que não se lê, referência sem nenhum elemento medido, eixo Z do site inclinado,
/// cadeia de placements longa demais, sítio que não se identifica).
pub fn comparar(
    teste: Lado<'_>,
    referencia: Lado<'_>,
    aproximados: &BTreeSet<String>,
    tolerancias: &Tolerancias,
) -> Result<Resultado, String> {
    let t = visao(&teste)?;
    let r = visao(&referencia)?;
    if !r.itens.iter().any(|i| i.caixa.is_some()) {
        return Err(
            "a referência não tem nenhum elemento medido com malha (parede, laje, porta, janela ou cômodo)"
                .to_string(),
        );
    }

    let (mapa, mut pavimentos_divergentes) =
        casar_pavimentos(&r.pavimentos, &t.pavimentos, tolerancias.nivel);
    pavimentos_divergentes.extend(conferir_conversao(&t, tolerancias.nivel, "teste"));
    pavimentos_divergentes.extend(conferir_conversao(&r, tolerancias.nivel, "referência"));
    let pavimentos_tabela = tabela_pavimentos(&r.pavimentos, &t.pavimentos, &mapa);
    let atributos_elevacao = comparar_elevacoes(&r.pavimentos, &t.pavimentos, &mapa);

    let mut grupos = Vec::new();
    let mut erros = Vec::new();
    let mut envelopes = Vec::new();
    let mut casados_teste = BTreeSet::new();
    let mut ausentes = Vec::new();
    let mut aproximados_ok = 0;
    for gi in 0..GRUPOS.len() {
        let s = casar_grupo(gi, &r, &t, &mapa, tolerancias, aproximados);
        grupos.push(s.grupo);
        erros.extend(s.erros);
        envelopes.extend(s.envelopes);
        casados_teste.extend(s.casados_teste);
        ausentes.extend(s.ausentes);
        aproximados_ok += s.aproximados_ok;
    }

    let erros_silenciosos_total = erros.len();
    let erros_por_classe = contar_por_classe(&erros);
    let mut erros_silenciosos_por_fonte: BTreeMap<String, usize> = BTreeMap::new();
    for e in &erros {
        let fonte = t
            .fontes
            .get(&e.guid)
            .cloned()
            .unwrap_or_else(|| SEM_FONTE.to_string());
        *erros_silenciosos_por_fonte.entry(fonte).or_insert(0) += 1;
    }
    erros.truncate(LISTA_MAXIMA);
    let ausentes_total = ausentes.len();
    ausentes.truncate(LISTA_MAXIMA);
    let aproximados_info = Aproximados {
        total: aproximados.len(),
        casados_ate_5mm: aproximados_ok,
        sem_par: aproximados
            .iter()
            .filter(|g| !casados_teste.contains(*g))
            .count(),
    };

    let mut paredes = comparar_paredes(&t, &r, tolerancias.eixo);
    let (mesmo_espaco, pares_de_parede) = mesmo_espaco::medir(
        t.paredes_solidas,
        r.paredes_solidas,
        &r.outros_solidos,
        tolerancias.casar_centro,
        tolerancias.envelope,
    );
    paredes.pendentes_teste = pendentes_de_parede(teste.conversao);
    paredes.pendentes_referencia = pendentes_de_parede(referencia.conversao);

    let mut avisos: Vec<String> = grupos
        .iter()
        .filter(|g| g.a_mais > 0)
        .map(|g| format!("{}: {} no teste sem par na referência", g.nome, g.a_mais))
        .collect();
    let mudaram = paredes_em_outro_pavimento(&pares_de_parede, &r.itens, &t.itens, &mapa);
    if mudaram > 0 {
        avisos.push(format!(
            "{}: {mudaram} em pavimento diferente do da referência",
            GRUPOS[GRUPO_PAREDE].0
        ));
    }

    Ok(Resultado {
        grupos,
        contagens: juntar_contagens(&t.contagens, &r.contagens),
        pavimentos_divergentes,
        pavimentos_tabela,
        atributos_elevacao,
        envelope_mm: tolerancias.envelope,
        avisos,
        erros_silenciosos: erros,
        erros_silenciosos_total,
        erros_por_classe,
        erros_silenciosos_por_fonte,
        ausentes,
        ausentes_total,
        aproximados: aproximados_info,
        distribuicao: Distribuicao::de(envelopes),
        paredes,
        mesmo_espaco,
    })
}

struct SaidaGrupo {
    grupo: Grupo,
    envelopes: Vec<f64>,
    erros: Vec<ErroSilencioso>,
    casados_teste: Vec<String>,
    aproximados_ok: usize,
    ausentes: Vec<(&'static str, String, &'static str)>,
}

fn casar_grupo(
    gi: usize,
    r: &Visao,
    t: &Visao,
    mapa: &[Option<usize>],
    tol: &Tolerancias,
    aproximados: &BTreeSet<String>,
) -> SaidaGrupo {
    let nome = GRUPOS[gi].0;
    let mut rs: Vec<(&Item, Caixa)> = r
        .itens
        .iter()
        .filter(|i| i.grupo == gi)
        .filter_map(|i| i.caixa.map(|c| (i, c)))
        .collect();
    let mut ts: Vec<(&Item, Caixa)> = t
        .itens
        .iter()
        .filter(|i| i.grupo == gi)
        .filter_map(|i| i.caixa.map(|c| (i, c)))
        .collect();
    rs.sort_by(|a, b| (a.0.guid.as_str(), bits(&a.1)).cmp(&(b.0.guid.as_str(), bits(&b.1))));
    ts.sort_by(|a, b| (a.0.guid.as_str(), bits(&a.1)).cmp(&(b.0.guid.as_str(), bits(&b.1))));
    let tsem: Vec<&Item> = t
        .itens
        .iter()
        .filter(|i| i.grupo == gi && i.caixa.is_none())
        .collect();
    let rsem = r
        .itens
        .iter()
        .filter(|i| i.grupo == gi && i.caixa.is_none())
        .count();
    // GlobalIds de todos os elementos da referência deste grupo, com ou sem malha.
    let guids_ref: BTreeSet<&str> = r
        .itens
        .iter()
        .filter(|i| i.grupo == gi)
        .map(|i| i.guid.as_str())
        .collect();

    let mut grupo = Grupo {
        nome,
        referencia: rs.len(),
        teste: ts.len(),
        referencia_sem_forma: rsem,
        teste_sem_forma: tsem.len(),
        ..Grupo::default()
    };

    let mut por_guid: HashMap<&str, Vec<usize>> = HashMap::new();
    for (ti, (item, _)) in ts.iter().enumerate() {
        por_guid.entry(item.guid.as_str()).or_default().push(ti);
    }
    let mut usado = vec![false; ts.len()];
    let mut par: Vec<Option<usize>> = vec![None; rs.len()];

    // Passo 1: mesmo GlobalId, centro perto e mesmo nível.
    for (ri, (ri_item, rc)) in rs.iter().enumerate() {
        let Some(cands) = por_guid.get(ri_item.guid.as_str()) else {
            continue;
        };
        let achado = cands.iter().copied().find(|&ti| {
            !usado[ti]
                && mesmo_nivel(mapa, ri_item, ts[ti].0)
                && dist_centro(rc, &ts[ti].1) < tol.casar_centro
        });
        if let Some(ti) = achado {
            par[ri] = Some(ti);
            usado[ti] = true;
        }
    }

    // Passo 2: pares por posição, do mais próximo, um para um. Elemento do teste com GlobalId de
    // outro elemento da referência não entra.
    let mut pares: Vec<(f64, usize, usize)> = Vec::new();
    for (ri, (ri_item, rc)) in rs.iter().enumerate() {
        if par[ri].is_some() {
            continue;
        }
        for (ti, (ti_item, tc)) in ts.iter().enumerate() {
            if usado[ti]
                || !mesmo_nivel(mapa, ri_item, ti_item)
                || de_outro_elemento(&guids_ref, &ri_item.guid, &ti_item.guid)
            {
                continue;
            }
            let d = dist_centro(rc, tc);
            if d < tol.casar_centro {
                pares.push((d, ri, ti));
            }
        }
    }
    pares.sort_by(|a, b| {
        a.0.total_cmp(&b.0)
            .then_with(|| rs[a.1].0.guid.cmp(&rs[b.1].0.guid))
            .then_with(|| ts[a.2].0.guid.cmp(&ts[b.2].0.guid))
            .then_with(|| bits(&rs[a.1].1).cmp(&bits(&rs[b.1].1)))
            .then_with(|| bits(&ts[a.2].1).cmp(&bits(&ts[b.2].1)))
    });
    for (_, ri, ti) in pares {
        if par[ri].is_none() && !usado[ti] {
            par[ri] = Some(ti);
            usado[ti] = true;
        }
    }

    // Casados: envelope e erro silencioso.
    let mut envelopes = Vec::new();
    let mut erros = Vec::new();
    let mut casados_teste = Vec::new();
    let mut aproximados_ok = 0;
    for (ri, p) in par.iter().enumerate() {
        let Some(ti) = *p else {
            continue;
        };
        grupo.casados += 1;
        let (env, lado) = maior_diferenca(&rs[ri].1, &ts[ti].1);
        let guid = ts[ti].0.guid.clone();
        let aprox = aproximados.contains(&guid);
        if aprox {
            grupo.casados_aproximados += 1;
        }
        envelopes.push(env);
        if aprox && env <= tol.envelope {
            aproximados_ok += 1;
        }
        if env > tol.envelope {
            grupo.fora_envelope += 1;
            if aprox {
                grupo.fora_envelope_aproximados += 1;
            } else {
                erros.push(ErroSilencioso {
                    guid: guid.clone(),
                    classe: nome,
                    motivo: format!("envelope de {env:.1} mm ({lado})"),
                });
            }
        }
        casados_teste.push(guid);
    }

    // Não casados da referência: o motivo, e o candidato do teste para o erro silencioso.
    let mut reservado = vec![false; ts.len()];
    let mut ausentes = Vec::new();
    for (ri, (ri_item, rc)) in rs.iter().enumerate() {
        if par[ri].is_some() {
            continue;
        }
        if tsem.iter().any(|x| x.guid == ri_item.guid) {
            contar(&mut grupo.nao_casados, "SemForma");
            ausentes.push((nome, ri_item.guid.clone(), "SemForma"));
            continue;
        }
        let mesmo_guid = por_guid
            .get(ri_item.guid.as_str())
            .and_then(|v| v.iter().copied().find(|&ti| !usado[ti] && !reservado[ti]));
        let (ti, por_proximidade) = match mesmo_guid {
            Some(ti) => (ti, false),
            None => {
                let perto = (0..ts.len())
                    .filter(|&ti| {
                        !usado[ti] && !reservado[ti] && !guids_ref.contains(ts[ti].0.guid.as_str())
                    })
                    .min_by(|&a, &b| {
                        dist_centro(rc, &ts[a].1).total_cmp(&dist_centro(rc, &ts[b].1))
                    });
                match perto {
                    Some(ti) => (ti, true),
                    None => {
                        contar(&mut grupo.nao_casados, "Ausente");
                        ausentes.push((nome, ri_item.guid.clone(), "Ausente"));
                        continue;
                    }
                }
            }
        };
        let d = dist_centro(rc, &ts[ti].1);
        if por_proximidade && d >= DISTANCIA_CANDIDATO_MAXIMA {
            contar(&mut grupo.nao_casados, "Ausente");
            ausentes.push((nome, ri_item.guid.clone(), "Ausente"));
            continue;
        }
        reservado[ti] = true;
        let motivo = if !mesmo_nivel(mapa, ri_item, ts[ti].0) {
            "NivelDiferente"
        } else if d >= tol.casar_centro {
            "CentroLonge"
        } else {
            "Ausente"
        };
        contar(&mut grupo.nao_casados, motivo);
        if motivo == "Ausente" {
            ausentes.push((nome, ri_item.guid.clone(), "Ausente"));
            continue;
        }
        let guid = ts[ti].0.guid.clone();
        if !aproximados.contains(&guid) {
            let (_, lado) = maior_diferenca(&rs[ri].1, &ts[ti].1);
            erros.push(ErroSilencioso {
                guid,
                classe: nome,
                motivo: format!("{motivo} a {d:.1} mm ({lado})"),
            });
        }
    }

    grupo.a_mais = ts.len() - grupo.casados;
    SaidaGrupo {
        grupo,
        envelopes,
        erros,
        casados_teste,
        aproximados_ok,
        ausentes,
    }
}

/// O elemento do teste tem um GlobalId que é de outro elemento da referência do grupo: não casa com
/// `ref_guid`, nem por posição, nem como candidato por proximidade.
fn de_outro_elemento(refs: &BTreeSet<&str>, ref_guid: &str, teste_guid: &str) -> bool {
    teste_guid != ref_guid && refs.contains(teste_guid)
}

fn contar(m: &mut BTreeMap<&'static str, usize>, motivo: &'static str) {
    *m.entry(motivo).or_insert(0) += 1;
}

fn contar_por_classe(erros: &[ErroSilencioso]) -> BTreeMap<&'static str, usize> {
    let mut m = BTreeMap::new();
    for e in erros {
        contar(&mut m, e.classe);
    }
    m
}

fn mesmo_nivel(mapa: &[Option<usize>], r: &Item, t: &Item) -> bool {
    match (r.nivel, t.nivel) {
        (None, None) => true,
        (Some(a), Some(b)) => mapa.get(a).copied().flatten() == Some(b),
        _ => false,
    }
}

/// Dos pares de parede (GlobalIds da referência e do teste), quantos não estão no mesmo pavimento. Com
/// GlobalId repetido no arquivo, basta um dos elementos estar no pavimento certo.
fn paredes_em_outro_pavimento(
    pares: &[(String, String)],
    referencia: &[Item],
    teste: &[Item],
    mapa: &[Option<usize>],
) -> usize {
    fn por_guid(itens: &[Item]) -> HashMap<&str, Vec<&Item>> {
        let mut m: HashMap<&str, Vec<&Item>> = HashMap::new();
        for i in itens.iter().filter(|i| i.grupo == GRUPO_PAREDE) {
            m.entry(i.guid.as_str()).or_default().push(i);
        }
        m
    }
    let (r, t) = (por_guid(referencia), por_guid(teste));
    pares
        .iter()
        .filter(|(gr, gt)| {
            let (Some(ir), Some(it)) = (r.get(gr.as_str()), t.get(gt.as_str())) else {
                return false;
            };
            !ir.iter()
                .any(|a| it.iter().any(|b| mesmo_nivel(mapa, a, b)))
        })
        .count()
}

fn juntar_contagens(
    t: &BTreeMap<String, usize>,
    r: &BTreeMap<String, usize>,
) -> BTreeMap<String, (usize, usize)> {
    let mut m = BTreeMap::new();
    for k in t.keys().chain(r.keys()) {
        m.entry(k.clone()).or_insert((
            t.get(k).copied().unwrap_or(0),
            r.get(k).copied().unwrap_or(0),
        ));
    }
    m
}

fn dist2(a: [f64; 2], b: [f64; 2]) -> f64 {
    ((a[0] - b[0]).powi(2) + (a[1] - b[1]).powi(2)).sqrt()
}

/// Maior distância entre pontas, aceitando sentido trocado.
fn eixo_entre(a: &ParedeNativa, b: &ParedeNativa) -> f64 {
    let direto = dist2(a.ini, b.ini).max(dist2(a.fim, b.fim));
    let trocado = dist2(a.ini, b.fim).max(dist2(a.fim, b.ini));
    direto.min(trocado)
}

/// Id de um GlobalId do IFC, como o `leitor_ifc` o dá ao objeto (texto do `Id`: UUID minúsculo com
/// hífens). `None` se o GlobalId é inválido: 22 caracteres do alfabeto, e o primeiro até `3`. É o
/// mesmo algoritmo de `bytes_do_guid` do `leitor_ifc`; este pacote não depende de `modelo`.
fn id_do_guid(guid: &str) -> Option<String> {
    const ALFABETO: &[u8; 64] = b"0123456789ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz_$";
    if guid.len() != 22 {
        return None;
    }
    let mut n: u128 = 0;
    for (i, c) in guid.bytes().enumerate() {
        let v = ALFABETO.iter().position(|&a| a == c)? as u128;
        if i == 0 && v > 3 {
            return None;
        }
        n = (n << 6) | v;
    }
    let a = (n >> 96) as u32;
    let b = (n >> 80) as u16;
    let c = (n >> 64) as u16;
    let d = (n >> 48) as u16;
    let e = (n & 0xffff_ffff_ffff) as u64;
    Some(format!("{a:08x}-{b:04x}-{c:04x}-{d:04x}-{e:012x}"))
}

/// A parede de `id` tem par nos dois lados: o Id veio de um GlobalId válido e único entre as
/// paredes de cada arquivo.
fn pareia_pelo_guid(t: &Visao, r: &Visao, id: &str) -> bool {
    t.paredes_de_guid_unico.contains(id) && r.paredes_de_guid_unico.contains(id)
}

/// Pareia as paredes nativas pelo Id, e só quando `pareia_pelo_guid`. Sem GlobalId válido e único,
/// o conversor dá um Id pelo número do registro STEP, que não diz qual parede é: nesses casos a
/// parede não pareia e conta em `so_teste` (do teste) ou `so_referencia` (da referência).
fn comparar_paredes(t: &Visao, r: &Visao, tol: f64) -> ParedesNativas {
    let mut p = ParedesNativas::default();
    for (id, pt) in &t.paredes {
        match r.paredes.get(id).filter(|_| pareia_pelo_guid(t, r, id)) {
            Some(pr) => {
                p.nas_dois += 1;
                let eixo = eixo_entre(pt, pr);
                let comprimento = (pt.comprimento - pr.comprimento).abs();
                if eixo > tol || comprimento > tol {
                    p.fora_de_tolerancia += 1;
                }
                p.diferencas.push(DiferencaParede {
                    id: id.clone(),
                    comprimento,
                    espessura: (pt.espessura - pr.espessura).abs(),
                    altura: (pt.altura - pr.altura).abs(),
                    eixo,
                });
            }
            None => p.so_teste += 1,
        }
    }
    p.so_referencia = r
        .paredes
        .keys()
        .filter(|k| !(t.paredes.contains_key(*k) && pareia_pelo_guid(t, r, k)))
        .count();
    let malha_teste: BTreeSet<&str> = t
        .itens
        .iter()
        .filter(|i| i.grupo == GRUPO_PAREDE && i.caixa.is_some())
        .map(|i| i.guid.as_str())
        .collect();
    p.malha_nos_dois = r
        .itens
        .iter()
        .filter(|i| {
            i.grupo == GRUPO_PAREDE && i.caixa.is_some() && malha_teste.contains(i.guid.as_str())
        })
        .count();
    p
}

/// Paredes que o conversor mandou para `pendentes_de_referencia`, por motivo (texto do `Display`).
fn pendentes_de_parede(conversao: &Conversao) -> BTreeMap<String, usize> {
    let mut m = BTreeMap::new();
    for p in &conversao.pendentes_de_referencia {
        if matches!(p.tipo_ifc.as_str(), "IFCWALL" | "IFCWALLSTANDARDCASE") {
            *m.entry(p.motivo.to_string()).or_insert(0) += 1;
        }
    }
    m
}

/// Pareia os pavimentos: primeiro pelo GlobalId; os que sobram, por nome e cota dentro da tolerância.
/// Devolve, para cada pavimento da referência, o índice do par no teste, e os avisos.
fn casar_pavimentos(
    r: &[Pavimento],
    t: &[Pavimento],
    tol: f64,
) -> (Vec<Option<usize>>, Vec<String>) {
    let mut mapa: Vec<Option<usize>> = vec![None; r.len()];
    let mut usado = vec![false; t.len()];
    for (i, p) in r.iter().enumerate() {
        if p.guid.is_empty() {
            continue;
        }
        if let Some(j) = (0..t.len()).find(|&j| !usado[j] && t[j].guid == p.guid) {
            mapa[i] = Some(j);
            usado[j] = true;
        }
    }
    for (i, p) in r.iter().enumerate() {
        if mapa[i].is_some() {
            continue;
        }
        if let Some(j) = (0..t.len())
            .find(|&j| !usado[j] && t[j].nome == p.nome && (t[j].cota - p.cota).abs() <= tol)
        {
            mapa[i] = Some(j);
            usado[j] = true;
        }
    }
    let mut avisos = Vec::new();
    for (i, p) in r.iter().enumerate() {
        match mapa[i] {
            Some(j) => {
                if (p.cota - t[j].cota).abs() > tol {
                    avisos.push(format!(
                        "pavimento '{}': cota de {:.1} mm na referência e {:.1} mm no teste",
                        p.nome, p.cota, t[j].cota
                    ));
                }
            }
            None => avisos.push(format!("pavimento '{}' só na referência", p.nome)),
        }
    }
    for (j, q) in t.iter().enumerate() {
        if !usado[j] {
            avisos.push(format!("pavimento '{}' só no teste", q.nome));
        }
    }
    (mapa, avisos)
}

/// Tabela de pavimentos: os casados (na ordem da referência), e os que só existem no teste.
fn tabela_pavimentos(
    r: &[Pavimento],
    t: &[Pavimento],
    mapa: &[Option<usize>],
) -> Vec<LinhaPavimento> {
    let mut usado = vec![false; t.len()];
    for j in mapa.iter().flatten() {
        usado[*j] = true;
    }
    let mut linhas = Vec::new();
    for (i, p) in r.iter().enumerate() {
        let tp = mapa[i].map(|j| &t[j]);
        linhas.push(LinhaPavimento {
            nome: p.nome.clone(),
            cota_teste: tp.map(|q| q.cota),
            cota_referencia: Some(p.cota),
            atributo_teste: tp.and_then(|q| q.elevacao),
            atributo_referencia: p.elevacao,
        });
    }
    for (j, q) in t.iter().enumerate() {
        if !usado[j] {
            linhas.push(LinhaPavimento {
                nome: q.nome.clone(),
                cota_teste: Some(q.cota),
                cota_referencia: None,
                atributo_teste: q.elevacao,
                atributo_referencia: None,
            });
        }
    }
    linhas
}

/// `Elevation` dos pavimentos casados. A base é UM par: o de menor `Elevation` na referência, entre
/// os pares com `Elevation` dos dois lados (empate: nome e GUID, para não depender da ordem dos
/// pavimentos). Cada lado é comparado pela diferença em relação à própria base; conta quantos pares,
/// fora a base, batem dentro de [`TOLERANCIA_ATRIBUTO_MM`]. A base bate sempre, então não entra na
/// conta. Não reprova: a reprovação segue a cota do placement.
fn comparar_elevacoes(
    r: &[Pavimento],
    t: &[Pavimento],
    mapa: &[Option<usize>],
) -> AtributosElevacao {
    let pares: Vec<(&Pavimento, &Pavimento)> = mapa
        .iter()
        .enumerate()
        .filter_map(|(i, j)| (*j).map(|j| (&r[i], &t[j])))
        .collect();
    // (índice do par, `Elevation` da referência, `Elevation` do teste), só dos pares com os dois.
    let com_elevacao: Vec<(usize, f64, f64)> = pares
        .iter()
        .enumerate()
        .filter_map(|(k, (a, b))| Some((k, a.elevacao?, b.elevacao?)))
        .collect();
    let Some(&(base, base_r, base_t)) = com_elevacao.iter().min_by(|x, y| {
        x.1.total_cmp(&y.1)
            .then_with(|| pares[x.0].0.nome.cmp(&pares[y.0].0.nome))
            .then_with(|| pares[x.0].0.guid.cmp(&pares[y.0].0.guid))
    }) else {
        return AtributosElevacao::default();
    };
    let mut out = AtributosElevacao::default();
    for &(k, ea, eb) in &com_elevacao {
        if k == base {
            continue;
        }
        out.de += 1;
        if ((ea - base_r) - (eb - base_t)).abs() <= TOLERANCIA_ATRIBUTO_MM {
            out.batem += 1;
        }
    }
    out
}

/// Índice do pavimento da conversão que corresponde a `p`, pelo nome que o `leitor_ifc` dá a ele
/// (`nome_conversao`). O primeiro livre com esse nome.
fn achar_nivel_convertido(v: &Visao, usados: &[bool], p: &Pavimento) -> Option<usize> {
    (0..v.niveis_conversao.len())
        .find(|&j| !usados[j] && v.niveis_conversao[j].0 == p.nome_conversao)
}

/// Nome do pavimento como o `leitor_ifc` o põe em `conversao.niveis`: `Name` decodificado; vazio
/// (ou `$`) vale `LongName`; vazio também, "Nível sem nome". Espaços nas pontas ficam.
fn nome_do_nivel(c: &[String]) -> String {
    let nome = texto_arg(c, 2);
    if !nome.trim().is_empty() {
        return nome;
    }
    let longo = texto_arg(c, 7);
    if !longo.trim().is_empty() {
        return longo;
    }
    NOME_SEM_NIVEL.to_string()
}

/// Confere as diferenças de cota entre pavimentos com `conversao.niveis`. Compara diferenças, não
/// cotas absolutas: o zero vertical é diferente em cada lado.
fn conferir_conversao(v: &Visao, tol: f64, lado: &str) -> Vec<String> {
    let mut avisos = Vec::new();
    if v.pavimentos.is_empty() {
        return avisos;
    }
    let mut usados = vec![false; v.niveis_conversao.len()];
    let mut conv: Vec<Option<f64>> = Vec::new();
    for p in &v.pavimentos {
        let achado = achar_nivel_convertido(v, &usados, p);
        match achado {
            Some(j) => {
                usados[j] = true;
                conv.push(Some(v.niveis_conversao[j].1));
            }
            None => {
                avisos.push(format!(
                    "{lado}: pavimento '{}' não aparece na conversão",
                    p.nome
                ));
                conv.push(None);
            }
        }
    }
    let Some(base_c) = conv[0] else {
        avisos.push(format!(
            "{lado}: o pavimento mais baixo não aparece na conversão, sem base para conferir"
        ));
        return avisos;
    };
    let base_p = v.pavimentos[0].cota;
    for (p, c) in v.pavimentos.iter().zip(conv.iter()) {
        if let Some(c) = c {
            let dp = p.cota - base_p;
            let dc = c - base_c;
            if (dp - dc).abs() > tol {
                avisos.push(format!(
                    "{lado}: pavimento '{}': a {dp:.1} mm do mais baixo pelo placement e {dc:.1} mm pela conversão",
                    p.nome
                ));
            }
        }
    }
    avisos
}

/// Lê um lado: alinha o sistema interno, pavimentos, elementos medidos e paredes nativas.
fn visao(lado: &Lado<'_>) -> Result<Visao, String> {
    let escala = lado.leitura.relatorio.escala_metros;
    if !(escala.is_finite() && escala > 0.0) {
        return Err(format!("escala de comprimento inválida: {escala}"));
    }
    let escala_mm = escala * 1000.0;
    let indice = indexar(lado.leitura.texto.as_slice())?;
    let rel = relacoes(&indice)?;
    let site = transformacao_do_sitio(&indice, escala_mm, &rel)?;
    let inv = site.inversa();

    let pavs = pavimentos_do_lado(&indice, escala_mm, &site)?;
    let pav_por_id: HashMap<u32, usize> = pavs
        .iter()
        .enumerate()
        .map(|(k, (id, _))| (*id, k))
        .collect();
    let fontes = fontes_por_guid(&indice)?;

    let mut malhas: HashMap<&str, &MalhaLida> = HashMap::new();
    for m in &lado.leitura.malhas {
        malhas.entry(m.global_id.as_str()).or_insert(m);
    }

    let mut itens = Vec::new();
    for (gi, (_, classes)) in GRUPOS.iter().enumerate() {
        for classe in classes.iter() {
            for &id in indice.ids(classe) {
                let (_, c) = indice.campos(id)?;
                let guid = texto_arg(&c, 0);
                let nivel = nivel_de(&rel, &pav_por_id, id, 0);
                let caixa = match malhas.get(guid.as_str()) {
                    Some(m) => caixa_da_malha(m, &inv)?,
                    None => None,
                };
                itens.push(Item {
                    guid,
                    grupo: gi,
                    nivel,
                    caixa,
                });
            }
        }
    }

    let mut paredes_solidas = Vec::new();
    let mut outros_solidos = Vec::new();
    for m in &lado.leitura.malhas {
        let classe = m.tipo_ifc.to_ascii_uppercase();
        let destino = if GRUPOS[GRUPO_PAREDE].1.contains(&classe.as_str()) {
            &mut paredes_solidas
        } else if SOLIDOS_DA_OBRA.contains(&classe.as_str()) {
            &mut outros_solidos
        } else {
            continue;
        };
        destino.extend(solido_da_malha(m, classe, &inv)?);
    }

    let (dx, dy) = lado.conversao.relatorio.deslocamento_mm;
    let mut paredes = BTreeMap::new();
    for (id, p) in &lado.conversao.paredes {
        let ini = inv.aplicar([p.inicio.x + dx, p.inicio.y + dy, 0.0]);
        let fim = inv.aplicar([p.fim.x + dx, p.fim.y + dy, 0.0]);
        let ini = [ini[0], ini[1]];
        let fim = [fim[0], fim[1]];
        conferir_finitos(&[ini[0], ini[1], fim[0], fim[1], p.espessura, p.altura])?;
        paredes.insert(
            id.to_string(),
            ParedeNativa {
                ini,
                fim,
                comprimento: dist2(ini, fim),
                espessura: p.espessura,
                altura: p.altura,
            },
        );
    }

    let niveis_conversao = lado
        .conversao
        .niveis
        .iter()
        .map(|(_, n)| (n.nome.clone(), n.elevacao))
        .collect();

    let paredes_de_guid_unico = {
        let mut vezes_por_guid: BTreeMap<&str, usize> = BTreeMap::new();
        for i in itens.iter().filter(|i| i.grupo == GRUPO_PAREDE) {
            *vezes_por_guid.entry(i.guid.as_str()).or_insert(0) += 1;
        }
        vezes_por_guid
            .iter()
            .filter(|(_, vezes)| **vezes == 1)
            .filter_map(|(guid, _)| id_do_guid(guid))
            .collect()
    };

    Ok(Visao {
        itens,
        pavimentos: pavs.into_iter().map(|(_, p)| p).collect(),
        niveis_conversao,
        paredes,
        paredes_de_guid_unico,
        contagens: indice.contagens(),
        fontes,
        paredes_solidas,
        outros_solidos,
    })
}

fn conferir_finitos(valores: &[f64]) -> Result<(), String> {
    if valores.iter().all(|v| v.is_finite()) {
        Ok(())
    } else {
        Err("valor não finito no modelo lido".to_string())
    }
}

/// Caixa no sistema interno: os vértices voltam pela inversa do site, e só então se mede.
fn caixa_da_malha(m: &MalhaLida, inv: &Transf) -> Result<Option<Caixa>, String> {
    let n = m.posicoes.len() / 3;
    if n == 0 {
        return Ok(None);
    }
    let mut min = [f64::INFINITY; 3];
    let mut max = [f64::NEG_INFINITY; 3];
    for i in 0..n {
        let p = inv.aplicar(m.ponto_mm(i));
        for (k, &v) in p.iter().enumerate() {
            if !v.is_finite() {
                return Err(format!(
                    "vértice não finito na malha do GlobalId {}",
                    m.global_id
                ));
            }
            min[k] = min[k].min(v);
            max[k] = max[k].max(v);
        }
    }
    Ok(Some(Caixa { min, max }))
}

/// A malha no sistema interno, triângulo a triângulo. `None` sem triângulo.
fn solido_da_malha(m: &MalhaLida, classe: String, inv: &Transf) -> Result<Option<Solido>, String> {
    let mut triangulos = Vec::with_capacity(m.triangulos());
    for t in m.indices.as_chunks::<3>().0 {
        let v = [t[0], t[1], t[2]].map(|i| inv.aplicar(m.ponto_mm(i as usize)));
        conferir_finitos(v.as_flattened())?;
        triangulos.push(v);
    }
    Ok(Solido::novo(m.global_id.clone(), classe, triangulos))
}

fn pavimentos_do_lado(
    indice: &Indice<'_>,
    escala_mm: f64,
    site: &Transf,
) -> Result<Vec<(u32, Pavimento)>, String> {
    let mut lista = Vec::new();
    for &id in indice.ids("IFCBUILDINGSTOREY") {
        let (_, c) = indice.campos(id)?;
        let guid = texto_arg(&c, 0);
        let nome = texto_arg(&c, 2);
        let mundo = placement_opcional(indice, &c, 5, escala_mm)?;
        let cota = mundo.t[2] - site.t[2];
        conferir_finitos(&[cota])?;
        let elevacao = elevacao_de(&c, escala_mm)?;
        let nome_conversao = nome_do_nivel(&c);
        lista.push((
            id,
            Pavimento {
                guid,
                nome,
                nome_conversao,
                cota,
                elevacao,
            },
        ));
    }
    lista.sort_by(|a, b| {
        a.1.cota
            .total_cmp(&b.1.cota)
            .then_with(|| a.1.nome.cmp(&b.1.nome))
            .then_with(|| a.1.guid.cmp(&b.1.guid))
    });
    Ok(lista)
}

/// `Elevation` do IFCBUILDINGSTOREY (índice 9), em mm. `$` vale ausente.
fn elevacao_de(c: &[String], escala_mm: f64) -> Result<Option<f64>, String> {
    match c.get(9).map(String::as_str) {
        None | Some("$") => Ok(None),
        Some(t) => {
            let v: f64 = t
                .parse()
                .map_err(|_| format!("Elevation de pavimento não é número: {t}"))?;
            conferir_finitos(&[v])?;
            Ok(Some(v * escala_mm))
        }
    }
}

/// O `IfcSite` do projeto, com a transformação dele. Sem `IfcSite`, a identidade.
fn transformacao_do_sitio(
    indice: &Indice<'_>,
    escala_mm: f64,
    rel: &Relacoes,
) -> Result<Transf, String> {
    let Some(id) = sitio_do_projeto(indice, rel)? else {
        return Ok(Transf::IDENTIDADE);
    };
    let (_, c) = indice.campos(id)?;
    placement_opcional(indice, &c, 5, escala_mm)
}

/// O `IfcSite` do projeto. Um só, é ele. Vários: o único que o `IfcProject` agrega direto; se não
/// houver um só assim, sobe de cada `IfcBuilding` pela agregação até um `IfcSite`, e todos têm de
/// dar o mesmo. Senão, erro com o motivo.
fn sitio_do_projeto(indice: &Indice<'_>, rel: &Relacoes) -> Result<Option<u32>, String> {
    match indice.ids("IFCSITE") {
        [] => Ok(None),
        [id] => Ok(Some(*id)),
        extras => {
            let diretos = sites_do_projeto(indice)?;
            if diretos.len() == 1 {
                return Ok(diretos.into_iter().next());
            }
            let total = extras.len();
            let edificios = indice.ids("IFCBUILDING");
            if edificios.is_empty() {
                return Err(format!(
                    "o arquivo tem {total} IfcSite e nenhum IfcBuilding para dizer qual é o do projeto"
                ));
            }
            let mut achados = BTreeSet::new();
            for &edificio in edificios {
                match subir_ate_site(indice, rel, edificio) {
                    Some(site) => {
                        achados.insert(site);
                    }
                    None => {
                        return Err(format!(
                            "o arquivo tem {total} IfcSite e o IfcBuilding #{edificio} não chega a nenhum deles pela agregação"
                        ));
                    }
                }
            }
            if achados.len() == 1 {
                Ok(achados.into_iter().next())
            } else {
                Err(format!(
                    "o arquivo tem {total} IfcSite e os IfcBuilding apontam para {} deles diferentes",
                    achados.len()
                ))
            }
        }
    }
}

/// IfcSite agregados diretamente pelo IfcProject (índice 4 do relacionamento é o pai).
fn sites_do_projeto(indice: &Indice<'_>) -> Result<BTreeSet<u32>, String> {
    let projetos: BTreeSet<u32> = indice.ids("IFCPROJECT").iter().copied().collect();
    let mut sites = BTreeSet::new();
    for &id in indice.ids("IFCRELAGGREGATES") {
        let (_, c) = indice.campos(id)?;
        if !projetos.contains(&ref_arg(&c, 4)?) {
            continue;
        }
        for filho in refs_de(arg(&c, 5)?)? {
            if indice.tipo(filho) == Some("IFCSITE") {
                sites.insert(filho);
            }
        }
    }
    Ok(sites)
}

/// Sobe pela agregação a partir do edifício até achar um IfcSite. `None` se a cadeia não chega.
fn subir_ate_site(indice: &Indice<'_>, rel: &Relacoes, edificio: u32) -> Option<u32> {
    let mut atual = edificio;
    for _ in 0..=PROFUNDIDADE_MAXIMA {
        let pai = *rel.pai.get(&atual)?;
        if indice.tipo(pai) == Some("IFCSITE") {
            return Some(pai);
        }
        atual = pai;
    }
    None
}

/// Placement de um atributo; `$` vale a identidade.
fn placement_opcional(
    indice: &Indice<'_>,
    c: &[String],
    i: usize,
    escala_mm: f64,
) -> Result<Transf, String> {
    if e_nulo(arg(c, i)?) {
        return Ok(Transf::IDENTIDADE);
    }
    placement(indice, ref_arg(c, i)?, escala_mm, 0)
}

/// Placement mundo de um `IfcLocalPlacement`: a cadeia de pais é composta até a raiz. Cada nível
/// é avaliado uma vez só; a profundidade conta a cadeia inteira.
fn placement(
    indice: &Indice<'_>,
    id: u32,
    escala_mm: f64,
    profundidade: u32,
) -> Result<Transf, String> {
    if profundidade > PROFUNDIDADE_MAXIMA {
        return Err("cadeia de placements profunda demais".to_string());
    }
    let (tipo, c) = indice.campos(id)?;
    if tipo != "IFCLOCALPLACEMENT" {
        return Err(format!(
            "placement #{id} é {tipo}; só IFCLOCALPLACEMENT é lido"
        ));
    }
    let pai = if e_nulo(arg(&c, 0)?) {
        Transf::IDENTIDADE
    } else {
        placement(indice, ref_arg(&c, 0)?, escala_mm, profundidade + 1)?
    };
    let local = eixo3d(indice, ref_arg(&c, 1)?, escala_mm)?;
    Ok(Transf::encadear(&pai, &local))
}

/// `IfcAxis2Placement3D` em mm. Eixo Z tem de ser vertical; eixo X tem de estar no plano.
fn eixo3d(indice: &Indice<'_>, id: u32, escala_mm: f64) -> Result<Transf, String> {
    let (tipo, c) = indice.campos(id)?;
    if tipo != "IFCAXIS2PLACEMENT3D" {
        return Err(format!(
            "#{id} é {tipo}; só IFCAXIS2PLACEMENT3D é lido (placement 2D ou em grade não entra)"
        ));
    }
    let loc = vetor(indice, ref_arg(&c, 0)?)?;
    let origem = [loc[0], loc[1], loc[2]];
    if !e_nulo(arg(&c, 1)?) {
        let z = vetor(indice, ref_arg(&c, 1)?)?;
        if z[0].abs() > 1e-9 || z[1].abs() > 1e-9 || z[2] <= 0.0 {
            return Err("placement com eixo Z inclinado ou invertido: não lido".to_string());
        }
    }
    let (dx, dy) = if e_nulo(arg(&c, 2)?) {
        (1.0, 0.0)
    } else {
        let x = vetor(indice, ref_arg(&c, 2)?)?;
        if x[2].abs() > 1e-9 {
            return Err("placement com eixo X fora do plano: não lido".to_string());
        }
        let n = (x[0] * x[0] + x[1] * x[1]).sqrt();
        if n <= 1e-12 {
            return Err("placement com eixo X nulo".to_string());
        }
        (x[0] / n, x[1] / n)
    };
    // Colunas: X = (dx, dy, 0), Y = Z x X = (-dy, dx, 0), Z = (0, 0, 1).
    Ok(Transf {
        r: [[dx, -dy, 0.0], [dy, dx, 0.0], [0.0, 0.0, 1.0]],
        t: [
            origem[0] * escala_mm,
            origem[1] * escala_mm,
            origem[2] * escala_mm,
        ],
    })
}

/// Ponto ou direção: 2 ou 3 números. Dimensão 2 vale z zero.
fn vetor(indice: &Indice<'_>, id: u32) -> Result<[f64; 3], String> {
    let (tipo, c) = indice.campos(id)?;
    if tipo != "IFCCARTESIANPOINT" && tipo != "IFCDIRECTION" {
        return Err(format!("#{id} é {tipo}; esperado ponto ou direção"));
    }
    let v = numeros_de(arg(&c, 0)?)?;
    if !(2..=3).contains(&v.len()) {
        return Err(format!("#{id}: {} coordenadas, esperado 2 ou 3", v.len()));
    }
    let z = v.get(2).copied().unwrap_or(0.0);
    conferir_finitos(&[v[0], v[1], z])?;
    Ok([v[0], v[1], z])
}

/// Relações espaciais: quem contém quem, e quem agrega quem.
struct Relacoes {
    contem: HashMap<u32, u32>,
    pai: HashMap<u32, u32>,
}

fn relacoes(indice: &Indice<'_>) -> Result<Relacoes, String> {
    let mut contem = HashMap::new();
    for &id in indice.ids("IFCRELCONTAINEDINSPATIALSTRUCTURE") {
        let (_, c) = indice.campos(id)?;
        let estrutura = ref_arg(&c, 5)?;
        for filho in refs_de(arg(&c, 4)?)? {
            contem.insert(filho, estrutura);
        }
    }
    let mut pai = HashMap::new();
    for &id in indice.ids("IFCRELAGGREGATES") {
        let (_, c) = indice.campos(id)?;
        let parente = ref_arg(&c, 4)?;
        for filho in refs_de(arg(&c, 5)?)? {
            pai.insert(filho, parente);
        }
    }
    Ok(Relacoes { contem, pai })
}

/// Pavimento de um elemento: o que o contém; se o contêiner não é pavimento, sobe pelo contêiner;
/// e, na falta, a parte agregada herda o nível do pai.
fn nivel_de(
    rel: &Relacoes,
    pavimentos: &HashMap<u32, usize>,
    id: u32,
    profundidade: u32,
) -> Option<usize> {
    if profundidade > PROFUNDIDADE_MAXIMA {
        return None;
    }
    if let Some(&estrutura) = rel.contem.get(&id) {
        if let Some(&k) = pavimentos.get(&estrutura) {
            return Some(k);
        }
        if let Some(k) = nivel_de(rel, pavimentos, estrutura, profundidade + 1) {
            return Some(k);
        }
    }
    let &pai = rel.pai.get(&id)?;
    nivel_de(rel, pavimentos, pai, profundidade + 1)
}

/// Fonte de cada elemento: o `BodySource` do Revit, lido do texto IFC. Caminho:
/// IFCPROPERTYSINGLEVALUE, depois IFCPROPERTYSET, depois IFCRELDEFINESBYPROPERTIES, até o elemento.
/// Elemento sem `BodySource` não entra no mapa.
fn fontes_por_guid(indice: &Indice<'_>) -> Result<HashMap<String, String>, String> {
    let mut valor_da_propriedade: HashMap<u32, String> = HashMap::new();
    for &id in indice.ids("IFCPROPERTYSINGLEVALUE") {
        let (_, c) = indice.campos(id)?;
        if texto_arg(&c, 0) != "BodySource" {
            continue;
        }
        let valor = c.get(2).and_then(|t| texto_do_valor(t)).unwrap_or_default();
        if !valor.is_empty() {
            valor_da_propriedade.insert(id, valor);
        }
    }
    let mut fonte_do_conjunto: HashMap<u32, String> = HashMap::new();
    for &id in indice.ids("IFCPROPERTYSET") {
        let (_, c) = indice.campos(id)?;
        for prop in refs_de(arg(&c, 4)?)? {
            if let Some(valor) = valor_da_propriedade.get(&prop) {
                fonte_do_conjunto.insert(id, valor.clone());
                break;
            }
        }
    }
    let mut fontes = HashMap::new();
    for &id in indice.ids("IFCRELDEFINESBYPROPERTIES") {
        let (_, c) = indice.campos(id)?;
        let Some(fonte) = fonte_do_conjunto.get(&ref_arg(&c, 5)?) else {
            continue;
        };
        for objeto in refs_de(arg(&c, 4)?)? {
            let (_, co) = indice.campos(objeto)?;
            let guid = texto_arg(&co, 0);
            if !guid.is_empty() {
                fontes.insert(guid, fonte.clone());
            }
        }
    }
    Ok(fontes)
}

/// Índice do texto STEP: cada registro com o tipo e o intervalo dos argumentos.
struct Indice<'a> {
    texto: &'a [u8],
    registros: HashMap<u32, (&'a str, usize, usize)>,
    por_tipo: HashMap<&'a str, Vec<u32>>,
}

impl<'a> Indice<'a> {
    fn campos(&self, id: u32) -> Result<(&'a str, Vec<String>), String> {
        let &(tipo, ini, fim) = self
            .registros
            .get(&id)
            .ok_or_else(|| format!("registro #{id} não existe"))?;
        let corpo = String::from_utf8_lossy(&self.texto[ini..fim]);
        Ok((tipo, dividir(&corpo)))
    }

    /// Tipo do registro, sem ler os argumentos. `None` se o registro não existe ou é complexo.
    fn tipo(&self, id: u32) -> Option<&'a str> {
        self.registros.get(&id).map(|r| r.0)
    }

    fn ids(&self, tipo: &str) -> &[u32] {
        match self.por_tipo.get(tipo) {
            Some(v) => v.as_slice(),
            None => &[],
        }
    }

    fn contagens(&self) -> BTreeMap<String, usize> {
        self.por_tipo
            .iter()
            .map(|(t, ids)| (t.to_string(), ids.len()))
            .collect()
    }
}

/// Lê a seção DATA: registros `#n=TIPO(...);`, com aspas e parênteses respeitados. Registro
/// complexo não é lido; uma classe medida dentro dele faz o arquivo ser recusado.
fn indexar(texto: &[u8]) -> Result<Indice<'_>, String> {
    let inicio = achar(texto, 0, b"DATA;").ok_or("o arquivo não tem a seção DATA")? + 5;
    let fim = achar(texto, inicio, b"ENDSEC;").unwrap_or(texto.len());
    let mut indice = Indice {
        texto,
        registros: HashMap::new(),
        por_tipo: HashMap::new(),
    };
    let mut i = inicio;
    loop {
        i = pular_espacos(texto, i);
        if i >= fim {
            break;
        }
        if texto[i] != b'#' {
            return Err(format!("byte {i}: registro esperado"));
        }
        let (id, j) = ler_id(texto, i + 1)?;
        let j = pular_espacos(texto, j);
        if texto.get(j) != Some(&b'=') {
            return Err(format!("registro #{id}: '=' esperado"));
        }
        let j = pular_espacos(texto, j + 1);
        if texto.get(j) == Some(&b'(') {
            let fecha = fechar(texto, j)?;
            let complexo = &texto[j..fecha];
            if GRUPOS
                .iter()
                .flat_map(|(_, cs)| cs.iter())
                .any(|c| achar(complexo, 0, c.as_bytes()).is_some())
            {
                return Err(format!(
                    "registro #{id}: registro complexo com classe medida, não lido"
                ));
            }
            i = fim_do_registro(texto, fecha + 1, id)?;
            continue;
        }
        let mut k = j;
        while k < texto.len() && (texto[k].is_ascii_alphanumeric() || texto[k] == b'_') {
            k += 1;
        }
        if k == j {
            return Err(format!("registro #{id}: nome de tipo esperado"));
        }
        let tipo = std::str::from_utf8(&texto[j..k])
            .map_err(|_| format!("registro #{id}: nome de tipo inválido"))?;
        let abre = pular_espacos(texto, k);
        if texto.get(abre) != Some(&b'(') {
            return Err(format!("registro #{id}: '(' esperado"));
        }
        let fecha = fechar(texto, abre)?;
        let proximo = fim_do_registro(texto, fecha + 1, id)?;
        indice.registros.insert(id, (tipo, abre + 1, fecha));
        indice.por_tipo.entry(tipo).or_default().push(id);
        i = proximo;
    }
    Ok(indice)
}

fn fim_do_registro(texto: &[u8], k: usize, id: u32) -> Result<usize, String> {
    let j = pular_espacos(texto, k);
    if texto.get(j) != Some(&b';') {
        return Err(format!("registro #{id}: ';' esperado"));
    }
    Ok(j + 1)
}

/// Posição do ')' que fecha o '(' em `abre`, com aspas respeitadas.
fn fechar(texto: &[u8], abre: usize) -> Result<usize, String> {
    let mut nivel = 0usize;
    let mut aspas = false;
    let mut k = abre;
    while k < texto.len() {
        let c = texto[k];
        if aspas {
            if c == b'\'' {
                aspas = false;
            }
        } else {
            match c {
                b'\'' => aspas = true,
                b'(' => nivel += 1,
                b')' => {
                    nivel -= 1;
                    if nivel == 0 {
                        return Ok(k);
                    }
                }
                _ => {}
            }
        }
        k += 1;
    }
    Err(format!("parênteses sem fechamento (byte {abre})"))
}

fn ler_id(texto: &[u8], k: usize) -> Result<(u32, usize), String> {
    let mut j = k;
    while j < texto.len() && texto[j].is_ascii_digit() {
        j += 1;
    }
    let numero = std::str::from_utf8(&texto[k..j])
        .ok()
        .and_then(|s| s.parse::<u32>().ok())
        .ok_or_else(|| format!("byte {k}: número de registro esperado"))?;
    Ok((numero, j))
}

fn pular_espacos(texto: &[u8], mut i: usize) -> usize {
    while i < texto.len() && texto[i].is_ascii_whitespace() {
        i += 1;
    }
    i
}

fn achar(texto: &[u8], desde: usize, padrao: &[u8]) -> Option<usize> {
    texto
        .get(desde..)?
        .windows(padrao.len())
        .position(|w| w == padrao)
        .map(|k| k + desde)
}

/// Divide os argumentos no nível de cima: vírgulas fora de aspas e de parênteses.
fn dividir(corpo: &str) -> Vec<String> {
    let mut partes = Vec::new();
    let mut atual = String::new();
    let mut nivel = 0i32;
    let mut aspas = false;
    for c in corpo.chars() {
        if aspas {
            atual.push(c);
            if c == '\'' {
                aspas = false;
            }
            continue;
        }
        match c {
            '\'' => {
                aspas = true;
                atual.push(c);
            }
            '(' => {
                nivel += 1;
                atual.push(c);
            }
            ')' => {
                nivel -= 1;
                atual.push(c);
            }
            ',' if nivel == 0 => {
                partes.push(atual.trim().to_string());
                atual.clear();
            }
            _ => atual.push(c),
        }
    }
    if !partes.is_empty() || !atual.trim().is_empty() {
        partes.push(atual.trim().to_string());
    }
    partes
}

fn arg(c: &[String], i: usize) -> Result<&str, String> {
    c.get(i)
        .map(String::as_str)
        .ok_or_else(|| format!("faltou o atributo {i}"))
}

fn ref_arg(c: &[String], i: usize) -> Result<u32, String> {
    ref_de(arg(c, i)?).ok_or_else(|| format!("atributo {i} não é referência"))
}

fn texto_arg(c: &[String], i: usize) -> String {
    c.get(i).and_then(|t| texto_de(t)).unwrap_or_default()
}

fn e_nulo(t: &str) -> bool {
    t == "$"
}

fn ref_de(t: &str) -> Option<u32> {
    t.strip_prefix('#')?.parse().ok()
}

fn lista_de(t: &str) -> Option<Vec<String>> {
    let s = t.strip_prefix('(')?.strip_suffix(')')?;
    Some(dividir(s))
}

fn refs_de(t: &str) -> Result<Vec<u32>, String> {
    lista_de(t)
        .ok_or_else(|| format!("{t}: lista esperada"))?
        .iter()
        .map(|x| ref_de(x).ok_or_else(|| format!("{x}: referência esperada")))
        .collect()
}

fn texto_de(t: &str) -> Option<String> {
    let s = t.strip_prefix('\'')?.strip_suffix('\'')?;
    Some(decodificar_step(s))
}

/// Decodifica o texto de um atributo STEP (o que está entre as aspas): `''` vira `'`, `\\` vira `\`,
/// `\X\HH` é o byte HH (U+00HH), `\X2\...\X0\` são unidades UTF-16 de 4 dígitos (pares substitutos
/// juntados; o que não forma caractere vira U+FFFD), `\X4\...\X0\` são pontos de código de 8
/// dígitos, `\S\c` é `c` + 128 e `\P?\` (código de página) some. Escape malformado fica como veio.
fn decodificar_step(t: &str) -> String {
    let cs: Vec<char> = t.chars().collect();
    let mut out = String::with_capacity(t.len());
    let mut i = 0;
    while i < cs.len() {
        if cs[i] == '\'' && cs.get(i + 1) == Some(&'\'') {
            out.push('\'');
            i += 2;
        } else if cs[i] == '\\' {
            if let Some((trecho, prox)) = escape_step(&cs, i) {
                out.push_str(&trecho);
                i = prox;
            } else {
                out.push('\\');
                i += 1;
            }
        } else {
            out.push(cs[i]);
            i += 1;
        }
    }
    out
}

/// O escape que começa em `cs[i]` (uma barra invertida): o texto que ele vale e a posição logo
/// depois dele. `None` quando não é um escape conhecido ou não fecha.
fn escape_step(cs: &[char], i: usize) -> Option<(String, usize)> {
    match &cs[i..] {
        ['\\', '\\', ..] => Some(("\\".to_string(), i + 2)),
        ['\\', 'X', '\\', a, b, ..] => {
            let v = hex(&[*a, *b])?;
            Some((char::from_u32(v)?.to_string(), i + 5))
        }
        ['\\', 'X', '2', '\\', ..] => bloco_step(cs, i + 4, 4),
        ['\\', 'X', '4', '\\', ..] => bloco_step(cs, i + 4, 8),
        ['\\', 'S', '\\', c, ..] => {
            let v = u32::from(*c).checked_add(128)?;
            Some((char::from_u32(v)?.to_string(), i + 4))
        }
        ['\\', 'P', p, '\\', ..] if p.is_ascii_alphabetic() => Some((String::new(), i + 4)),
        _ => None,
    }
}

/// Corpo de `\X2\` (largura 4) ou `\X4\` (largura 8), a partir de `j`, até `\X0\`.
fn bloco_step(cs: &[char], mut j: usize, largura: usize) -> Option<(String, usize)> {
    const FIM: [char; 4] = ['\\', 'X', '0', '\\'];
    let mut valores: Vec<u32> = Vec::new();
    while !cs.get(j..).is_some_and(|r| r.starts_with(&FIM)) {
        valores.push(hex(cs.get(j..j + largura)?)?);
        j += largura;
    }
    let texto: String = if largura == 4 {
        let unidades: Vec<u16> = valores.iter().map(|&v| v as u16).collect();
        char::decode_utf16(unidades)
            .map(|r| r.unwrap_or('\u{FFFD}'))
            .collect()
    } else {
        valores
            .iter()
            .map(|&v| char::from_u32(v).unwrap_or('\u{FFFD}'))
            .collect()
    };
    Some((texto, j + FIM.len()))
}

/// Valor de dígitos hexadecimais (um trecho não vazio). `None` se algum caractere não é hexadecimal.
fn hex(cs: &[char]) -> Option<u32> {
    cs.iter()
        .try_fold(0u32, |acc, c| Some(acc * 16 + c.to_digit(16)?))
}

/// Texto de um valor IFC como `IFCLABEL('Modelo')` ou `'Modelo'`: o que está entre as aspas.
fn texto_do_valor(t: &str) -> Option<String> {
    let a = t.find('\'')?;
    let b = t.rfind('\'')?;
    (b > a).then(|| t[a + 1..b].replace("''", "'"))
}

fn numeros_de(t: &str) -> Result<Vec<f64>, String> {
    lista_de(t)
        .ok_or_else(|| format!("{t}: lista de números esperada"))?
        .iter()
        .map(|x| {
            x.parse::<f64>()
                .map_err(|_| format!("número inválido: {x}"))
        })
        .collect()
}

#[cfg(test)]
mod testes_decodificar {
    use super::decodificar_step;

    #[test]
    fn aspas_duplas_viram_uma() {
        assert_eq!(decodificar_step("A''B"), "A'B");
    }

    #[test]
    fn barra_dupla_vira_uma() {
        assert_eq!(decodificar_step(r"A\\B"), r"A\B");
    }

    #[test]
    fn byte_iso_8859_1() {
        assert_eq!(decodificar_step(r"T\X\E9rreo"), "Térreo");
    }

    #[test]
    fn utf16_com_acento() {
        assert_eq!(decodificar_step(r"T\X2\00E9\X0\rreo"), "Térreo");
    }

    #[test]
    fn utf16_par_substituto_junta() {
        assert_eq!(decodificar_step(r"\X2\D83DDE00\X0\"), "\u{1F600}");
    }

    #[test]
    fn utf16_substituto_sozinho_vira_substituto() {
        assert_eq!(decodificar_step(r"a\X2\D83D\X0\b"), "a\u{FFFD}b");
    }

    #[test]
    fn utf32() {
        assert_eq!(decodificar_step(r"\X4\0001F600\X0\"), "\u{1F600}");
    }

    #[test]
    fn utf32_fora_da_faixa_vira_substituto() {
        assert_eq!(decodificar_step(r"\X4\00110000\X0\"), "\u{FFFD}");
    }

    #[test]
    fn s_soma_128() {
        assert_eq!(decodificar_step(r"\S\A"), "Á");
    }

    #[test]
    fn pagina_de_codigo_some() {
        assert_eq!(decodificar_step(r"\PA\Casa"), "Casa");
    }

    #[test]
    fn escape_malformado_fica_como_veio() {
        for t in [
            r"\X2\00E\X0\",
            r"\X2\00E9",
            r"\X2\",
            r"\X\G1",
            r"\X4\1\X0\",
            r"\S\",
            r"fim\",
            r"\Q\x",
            r"\X0\",
            r"\P1\x",
        ] {
            assert_eq!(decodificar_step(t), t, "{t}");
        }
    }

    #[test]
    fn texto_sem_escape_fica_igual() {
        assert_eq!(decodificar_step("Térreo, Nível 2"), "Térreo, Nível 2");
    }
}
