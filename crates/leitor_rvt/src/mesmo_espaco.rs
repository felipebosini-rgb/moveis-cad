//! Medida "mesmo espaço" das paredes: a parede do teste enche o mesmo lugar que a da referência?
//!
//! A medida antiga compara a caixa de cada parede, uma a uma. Dois programas podem repartir o canto
//! de outro jeito (a parede A vai até a face de fora e a B para nela, ou o contrário): as caixas
//! diferem e o conjunto é o mesmo. Aqui se compara o espaço ocupado.
//!
//! # Definição
//!
//! Uma parede da referência está **certa** quando a do teste tem base e topo dentro de
//! [`TOLERANCIA_ALTURA_MM`] e, em toda a altura:
//! - o que falta nela está dentro de outra parede do teste;
//! - o que sobra nela está dentro de outra parede da referência.
//!
//! Falta ou sobra só conta quando nela cabe um disco com mais de [`TOLERANCIA_MM`] de diâmetro, numa
//! altura maior que [`TOLERANCIA_MM`]. O disco não tem direção: a tolerância é a mesma em parede
//! diagonal e em qualquer alinhamento. Portas e janelas entram como estão na malha.
//!
//! # Conta
//!
//! - **Cortes.** Um corte horizontal no meio de cada faixa entre cotas distintas dos vértices das duas
//!   paredes e, quando há outra parede (ou elemento) por perto, também das cotas dela. Entre duas
//!   cotas o corte de faces verticais é sempre o mesmo. Faixa com face inclinada é dividida em
//!   passos de até [`PASSO_INCLINADO_MM`]: nela, erro com 20 mm ou mais de altura nunca passa.
//! - **Cheio e vazio.** Pelo sentido das faces (número de voltas), e não por par e ímpar: sólidos
//!   que se cruzam na mesma parede somam, e furo (casca virada para dentro) fica vazio.
//! - **Disco.** Cada corte vira linhas paralelas à parede, a cada [`PASSO_LINHA_MM`], com começo e fim
//!   exatos. O disco é testado nas linhas. Quando a resposta depende do passo, o trecho é refeito
//!   com [`PASSO_FINO_MM`]. Resultado: até 10,0 mm sempre passa, e 10,1 mm ou mais nunca passa. O
//!   décimo de folga existe porque as malhas vêm em `f32`: um rebaixo de projeto com 10 mm exatos não
//!   pode depender do arredondamento. Base, topo e altura do erro têm a mesma folga.
//!
//! # Parede fina
//!
//! Numa parede em que não cabe disco nenhum com mais de [`TOLERANCIA_MM`] (chapa ou revestimento de até
//! 10 mm, reto ou em L), a conta acima não vê nem a parede inteira fora do lugar. Quando um dos lados do
//! par é assim, a caixa também decide: medida na direção da parede da referência, cada uma das seis faces
//! tem de estar a até [`TOLERANCIA_MM`]. Fora disso o motivo é [`Motivo::FinaForaDoLugar`]. Limites: um
//! vão a mais ou a menos numa parede fina não muda a caixa e não é visto, e o canto repartido de outro
//! jeito reprova a parede fina.
//!
//! Parte fina de uma parede normal (ressalto, aba) continua dentro da tolerância. O que uma aba comprida
//! muda na caixa aparece em [`MesmoEspaco::maior_envelope_certas_mm`].
//!
//! # O que conta como erro
//!
//! Parede ausente, parede a mais no teste e malha aberta (ou com faces viradas) contam sempre como
//! erro. A parede de malha aberta também não cobre a falta nem a sobra das outras. As paredes a mais
//! entram no denominador: a proporção é `certas / (referência + a mais)`.
//!
//! Parede cuja única diferença é uma sobra dentro de outro elemento sólido da referência (pilar, viga,
//! laje e afins) fica em categoria própria, [`Motivo::SobrepostaAOutroElemento`]: **não** é certa.
//!
//! Paredes do mesmo lado que ocupam o mesmo espaço são contadas em pares, dos dois lados. A
//! sobreposição não reprova: mostra material contado em dobro, que a medida acima não vê. Sobreposição de
//! até [`TOLERANCIA_MM`] de largura, como a de paredes finas, não é contada.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::sync::atomic::{AtomicUsize, Ordering};

/// Largura e altura, em mm, até onde uma falta ou uma sobra é aceita.
pub const TOLERANCIA_MM: f64 = 10.0;

/// Diferença máxima, em mm, de base e de topo da parede.
pub const TOLERANCIA_ALTURA_MM: f64 = 5.0;

/// Passo das linhas de cada corte, em mm.
pub const PASSO_LINHA_MM: f64 = 0.5;

/// Passo das linhas quando o primeiro não decide, em mm.
pub const PASSO_FINO_MM: f64 = 0.05;

/// Altura máxima, em mm, de uma faixa de corte com face inclinada.
pub const PASSO_INCLINADO_MM: f64 = 5.0;

/// Cotas a menos disto, em mm, são a mesma, e fresta entre sólidos da mesma parede até esta largura não
/// existe. Também é a maior deriva horizontal que uma face pode ter
/// dentro de uma faixa sem que ela conte como inclinada.
const MESMA_COTA_MM: f64 = 0.5;

/// Folga, em mm, das medidas comparadas direto com um limite (altura do erro, base, topo e caixa da
/// parede fina): o arredondamento não pode decidir. É a mesma do disco no passo fino.
const FOLGA_MM: f64 = PASSO_FINO_MM;

/// Fresta de malha até esta largura, em mm, não é abertura: o recorte de vãos do IFC de referência
/// deixa lascas assim, e elas não mudam uma medida com tolerância de [`TOLERANCIA_MM`].
const FRESTA_MM: f64 = TOLERANCIA_MM;

/// Por que a parede não está certa.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Motivo {
    /// A parede da referência não existe no teste (ou não tem forma nele).
    Ausente,
    /// A parede do teste não existe na referência.
    AMais,
    /// A malha de um dos lados é aberta ou tem faces viradas: não dá para medir.
    MalhaAberta,
    /// Base ou topo fora da tolerância.
    Altura,
    /// Um dos lados é fino demais para o disco, e a caixa está fora da tolerância.
    FinaForaDoLugar,
    /// Só falta material.
    Falta,
    /// Só sobra material, fora de qualquer parede e de qualquer elemento sólido da referência.
    Sobra,
    /// Falta de um lado e sobra do outro.
    FaltaESobra,
    /// Só sobra, e a sobra inteira cai em paredes e em outros elementos sólidos da referência.
    SobrepostaAOutroElemento,
}

impl Motivo {
    /// Texto da saída.
    pub fn texto(self) -> &'static str {
        match self {
            Motivo::Ausente => "ausente",
            Motivo::AMais => "a mais",
            Motivo::MalhaAberta => "malha aberta",
            Motivo::Altura => "altura",
            Motivo::FinaForaDoLugar => "fina fora do lugar",
            Motivo::Falta => "falta",
            Motivo::Sobra => "sobra",
            Motivo::FaltaESobra => "falta e sobra",
            Motivo::SobrepostaAOutroElemento => "sobreposta a outro elemento",
        }
    }
}

/// Uma parede que não está certa, com o tamanho do erro, sem teto.
#[derive(Debug, Clone, PartialEq)]
pub struct ParedeErrada {
    /// GlobalId da referência; na parede a mais, o do teste.
    pub guid: String,
    pub motivo: Motivo,
    /// Comprimento, em mm, do maior trecho errado (na maior direção horizontal dele). Na parede
    /// ausente, a mais, de malha aberta ou fina, o comprimento da parede inteira.
    pub comprimento_mm: f64,
    /// Diâmetro, em mm, do maior disco que cabe no erro. `None` quando não há trecho medido.
    pub largura_mm: Option<f64>,
    /// Maior diferença entre as seis coordenadas das caixas, em mm. `None` sem par. Na parede fina, a
    /// maior entre a das caixas e a medida na direção da parede.
    pub envelope_mm: Option<f64>,
    /// Quanto a base e o topo do teste estão acima (+) ou abaixo (-) dos da referência, em mm. Só em
    /// [`Motivo::Altura`].
    pub base_topo_mm: Option<[f64; 2]>,
    /// Classes IFC dos elementos que ocupam a sobra (só em [`Motivo::SobrepostaAOutroElemento`]).
    pub elementos: BTreeSet<String>,
}

/// Resultado da medida "mesmo espaço".
#[derive(Debug, Clone, PartialEq, Default)]
pub struct MesmoEspaco {
    /// Paredes da referência com malha.
    pub referencia: usize,
    /// Paredes do teste com malha.
    pub teste: usize,
    /// Paredes da referência no mesmo espaço.
    pub certas: usize,
    /// Das certas, as que têm a caixa fora da tolerância do envelope: o canto foi repartido de outro
    /// jeito, e o comprimento da parede sozinha não serve de medida.
    pub certas_com_outra_caixa: usize,
    /// Maior diferença de envelope entre as certas, em mm. `None` sem nenhuma certa.
    pub maior_envelope_certas_mm: Option<f64>,
    /// Paredes do teste sem par: contam como erro e entram no denominador.
    pub a_mais: usize,
    /// Só sobram dentro de outro elemento sólido da referência. Não entram nas certas.
    pub sobrepostas_a_outro_elemento: usize,
    pub malhas_abertas_teste: usize,
    pub malhas_abertas_referencia: usize,
    /// Paredes do teste, de malha fechada, em que não cabe disco com mais de [`TOLERANCIA_MM`]: a caixa
    /// decide.
    pub finas_teste: usize,
    /// O mesmo, na referência.
    pub finas_referencia: usize,
    /// Pares de paredes do teste que ocupam o mesmo espaço.
    pub sobreposicoes_teste: usize,
    /// Pares de paredes da referência que ocupam o mesmo espaço.
    pub sobreposicoes_referencia: usize,
    /// Todas as que não estão certas, do maior trecho para o menor.
    pub erradas: Vec<ParedeErrada>,
}

impl MesmoEspaco {
    /// Denominador: paredes da referência mais as que o teste tem a mais.
    pub fn total(&self) -> usize {
        self.referencia + self.a_mais
    }

    /// Certas sobre o total, em por cento. `None` sem nenhuma parede.
    pub fn percentual(&self) -> Option<f64> {
        (self.total() > 0).then(|| 100.0 * self.certas as f64 / self.total() as f64)
    }

    /// Quantas erradas por motivo.
    pub fn por_motivo(&self) -> BTreeMap<Motivo, usize> {
        let mut m = BTreeMap::new();
        for e in &self.erradas {
            *m.entry(e.motivo).or_insert(0) += 1;
        }
        m
    }

    /// Maior trecho errado, em comprimento (mm). Zero sem nenhuma errada.
    pub fn maior_comprimento_mm(&self) -> f64 {
        self.erradas
            .iter()
            .map(|e| e.comprimento_mm)
            .fold(0.0, f64::max)
    }

    /// Maior diferença de envelope entre as erradas com par (mm). `None` quando nenhuma tem par.
    pub fn maior_envelope_mm(&self) -> Option<f64> {
        self.erradas
            .iter()
            .filter_map(|e| e.envelope_mm)
            .reduce(f64::max)
    }
}

/// Um elemento com a malha no sistema interno, em mm.
#[derive(Debug, Clone)]
pub(crate) struct Solido {
    guid: String,
    classe: String,
    triangulos: Vec<[[f64; 3]; 3]>,
    min: [f64; 3],
    max: [f64; 3],
    /// Cotas distintas dos vértices, em ordem.
    cotas: Vec<f64>,
    /// Faces inclinadas: cota de baixo, cota de cima e quanto o corte anda na horizontal por mm de
    /// altura.
    inclinadas: Vec<(f64, f64, f64)>,
    /// +1 com as faces para fora, -1 com a malha toda virada.
    sentido: i32,
}

impl Solido {
    /// `None` quando a malha não tem triângulo.
    pub(crate) fn novo(
        guid: String,
        classe: String,
        triangulos: Vec<[[f64; 3]; 3]>,
    ) -> Option<Self> {
        let primeiro = triangulos.first()?[0];
        let (mut min, mut max) = (primeiro, primeiro);
        for p in triangulos.iter().flatten() {
            for k in 0..3 {
                min[k] = min[k].min(p[k]);
                max[k] = max[k].max(p[k]);
            }
        }
        // Volume com sinal, em relação a um ponto da própria malha.
        let volume: f64 = triangulos
            .iter()
            .map(|[a, b, c]| {
                let (a, b, c) = (
                    menos(*a, primeiro),
                    menos(*b, primeiro),
                    menos(*c, primeiro),
                );
                interno(a, vetorial(b, c))
            })
            .sum();
        let mut cotas: Vec<f64> = triangulos.iter().flatten().map(|p| p[2]).collect();
        cotas.sort_by(f64::total_cmp);
        cotas.dedup();
        let inclinadas = triangulos
            .iter()
            .filter_map(|t| {
                let n = normal(t);
                let z = t.map(|p| p[2]);
                let (z0, z1) = (z[0].min(z[1]).min(z[2]), z[0].max(z[1]).max(z[2]));
                let deriva = n[2].abs() / n[0].hypot(n[1]);
                // Triângulo sem área dá NaN, e face deitada não atravessa faixa nenhuma.
                (deriva.is_finite()
                    && z1 - z0 > MESMA_COTA_MM
                    && deriva * (z1 - z0) > MESMA_COTA_MM)
                    .then_some((z0, z1, deriva))
            })
            .collect();
        Some(Self {
            guid,
            classe,
            inclinadas,
            triangulos,
            min,
            max,
            cotas,
            sentido: if volume < 0.0 { -1 } else { 1 },
        })
    }

    fn centro(&self) -> [f64; 3] {
        std::array::from_fn(|k| (self.min[k] + self.max[k]) / 2.0)
    }

    /// As caixas se cruzam (encostar conta)?
    fn encosta(&self, outro: &Solido) -> bool {
        (0..3).all(|k| self.min[k] <= outro.max[k] && outro.min[k] <= self.max[k])
    }

    /// Alguma face anda mais que [`MESMA_COTA_MM`] na horizontal entre as cotas `a` e `b`?
    fn inclinado_em(&self, a: f64, b: f64) -> bool {
        self.inclinadas
            .iter()
            .any(|&(z0, z1, deriva)| (z1.min(b) - z0.max(a)) * deriva > MESMA_COTA_MM)
    }

    fn envelope(&self, outro: &Solido) -> f64 {
        (0..3)
            .map(|k| {
                (self.min[k] - outro.min[k])
                    .abs()
                    .max((self.max[k] - outro.max[k]).abs())
            })
            .fold(0.0, f64::max)
    }

    /// Maior diferença entre as seis faces das caixas, com os lados ao longo de `u` e atravessados a ele.
    fn envelope_na_direcao(&self, outro: &Solido, u: [f64; 2]) -> f64 {
        let v = [-u[1], u[0]];
        let mut maior = (self.min[2] - outro.min[2])
            .abs()
            .max((self.max[2] - outro.max[2]).abs());
        // `extremos` mede atravessado ao eixo dado: com `u`, a espessura; com `v`, o comprimento.
        for eixo in [u, v] {
            let (a, b) = (extremos(self, eixo), extremos(outro, eixo));
            maior = maior.max((a.0 - b.0).abs()).max((a.1 - b.1).abs());
        }
        maior
    }

    /// Não cabe nela nenhum disco com mais de [`TOLERANCIA_MM`]: inteira fora do lugar, não apareceria no
    /// exame.
    fn fina(&self) -> bool {
        let sozinha = Exame {
            parede: self,
            cobertura: Vec::new(),
            dentro_de: None,
        };
        sozinha.maior_erro(TOLERANCIA_MM, false).is_none()
    }

    /// Direção da parede: ao longo da maior face vertical.
    fn direcao(&self) -> [f64; 2] {
        let mut melhor = (0.0, [1.0, 0.0]);
        for t in &self.triangulos {
            let n = normal(t);
            let plano = n[0].hypot(n[1]);
            // O empate fica com o primeiro: não depende da ordem dos registros, só da malha.
            if plano > melhor.0 * (1.0 + 1e-6) {
                melhor = (plano, [-n[1] / plano, n[0] / plano]);
            }
        }
        melhor.1
    }

    /// Comprimento da parede na maior direção horizontal, no sistema dela.
    fn comprimento(&self) -> f64 {
        let u = self.direcao();
        let (mut min, mut max) = ([f64::INFINITY; 2], [f64::NEG_INFINITY; 2]);
        for p in self.triangulos.iter().flatten() {
            let q = girar(u, *p);
            for k in 0..2 {
                min[k] = min[k].min(q[k]);
                max[k] = max[k].max(q[k]);
            }
        }
        (max[0] - min[0]).max(max[1] - min[1])
    }
}

fn menos(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    std::array::from_fn(|k| a[k] - b[k])
}

fn interno(a: [f64; 3], b: [f64; 3]) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

fn vetorial(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}

/// Normal para fora, com o dobro da área.
fn normal(t: &[[f64; 3]; 3]) -> [f64; 3] {
    vetorial(menos(t[1], t[0]), menos(t[2], t[0]))
}

/// Ponto no sistema da parede: x ao longo de `u`, y à esquerda.
fn girar(u: [f64; 2], p: [f64; 3]) -> [f64; 2] {
    [u[0] * p[0] + u[1] * p[1], -u[1] * p[0] + u[0] * p[1]]
}

// ---- Cortes e linhas ----

/// Trechos cheios de uma linha: começo e fim, em ordem e sem se tocar.
type Trechos = Vec<(f64, f64)>;

/// Uma faixa de altura e a cota do corte que a representa.
#[derive(Debug, Clone, Copy)]
struct Faixa {
    corte: f64,
    altura: f64,
}

/// Linhas paralelas à parede: `y = inicio + i * passo`.
#[derive(Debug, Clone, Copy)]
struct Grade {
    inicio: f64,
    passo: f64,
    linhas: usize,
}

impl Grade {
    /// Linhas de `y0` a `y1`, fora de cota redonda para não correr em cima de uma face.
    fn nova(y0: f64, y1: f64, passo: f64) -> Grade {
        Grade {
            inicio: y0 + 0.37 * passo,
            passo,
            linhas: ((y1 - y0) / passo).max(0.0) as usize + 1,
        }
    }

    fn y(&self, i: usize) -> f64 {
        self.inicio + i as f64 * self.passo
    }
}

/// Aresta do contorno de um corte, com y crescente.
struct Aresta {
    y0: f64,
    y1: f64,
    x0: f64,
    /// Quanto x anda por mm de y.
    inclinacao: f64,
    /// +1 entra no sólido (no sentido de x), -1 sai.
    sinal: i32,
}

/// Contorno do sólido na cota `z`, no sistema de `u`.
fn contorno(s: &Solido, u: [f64; 2], z: f64) -> Vec<Aresta> {
    let mut lados = Vec::new();
    for t in &s.triangulos {
        let acima = t.map(|p| p[2] > z);
        if acima[0] == acima[1] && acima[1] == acima[2] {
            continue;
        }
        let (mut sobe, mut desce) = ([0.0; 2], [0.0; 2]);
        for k in 0..3 {
            let j = (k + 1) % 3;
            if acima[k] == acima[j] {
                continue;
            }
            // Do ponto de baixo para o de cima, para a aresta dar o mesmo ponto nas duas faces.
            let (a, b) = if acima[j] { (t[k], t[j]) } else { (t[j], t[k]) };
            let f = (z - a[2]) / (b[2] - a[2]);
            let p = girar(u, [a[0] + f * (b[0] - a[0]), a[1] + f * (b[1] - a[1]), z]);
            if acima[j] {
                sobe = p;
            } else {
                desce = p;
            }
        }
        // Do ponto em que a face desce ao ponto em que ela sobe, o cheio fica à esquerda.
        let (a, b, sinal) = if sobe[1] < desce[1] {
            (sobe, desce, 1)
        } else {
            (desce, sobe, -1)
        };
        if b[1] > a[1] {
            lados.push(Aresta {
                y0: a[1],
                y1: b[1],
                x0: a[0],
                inclinacao: (b[0] - a[0]) / (b[1] - a[1]),
                sinal: sinal * s.sentido,
            });
        }
    }
    lados
}

/// Trechos de uma linha, e se ela está boa: o contorno fecha e nenhum trecho está pelo avesso.
struct Linha {
    cheios: Trechos,
    fecha: bool,
    /// Maior trecho com número de voltas negativo: casca virada fora de um cheio.
    avesso: f64,
}

fn linha<'a>(lados: impl IntoIterator<Item = &'a Aresta>, y: f64) -> Linha {
    let mut cruza: Vec<(f64, i32)> = lados
        .into_iter()
        .filter(|l| l.y0 <= y && y < l.y1)
        .map(|l| (l.x0 + (y - l.y0) * l.inclinacao, l.sinal))
        .collect();
    cruza.sort_by(|a, b| a.0.total_cmp(&b.0));
    let mut l = Linha {
        cheios: Vec::new(),
        fecha: true,
        avesso: 0.0,
    };
    let mut voltas = 0;
    let mut antes = f64::NEG_INFINITY;
    for (x, sinal) in cruza {
        match voltas {
            v if v > 0 => juntar(&mut l.cheios, (antes, x)),
            v if v < 0 => l.avesso = l.avesso.max(x - antes),
            _ => {}
        }
        voltas += sinal;
        antes = x;
    }
    l.fecha = voltas == 0;
    l
}

/// Põe o trecho no fim da lista. Fresta de até [`MESMA_COTA_MM`] some.
fn juntar(lista: &mut Trechos, t: (f64, f64)) {
    match lista.last_mut() {
        Some(u) if t.0 - u.1 <= MESMA_COTA_MM => u.1 = u.1.max(t.1),
        _ => lista.push(t),
    }
}

/// Linhas do sólido na cota `z`. Linha que passa numa fresta da malha (o contorno não fecha) recebe o
/// que há em comum entre as linhas boas mais próximas dos dois lados, a até [`FRESTA_MM`]. Vazio
/// de até [`MESMA_COTA_MM`] entre dois cheios é encontro de sólidos da mesma parede e é fechado.
fn linhas(s: &Solido, u: [f64; 2], z: f64, g: &Grade) -> Vec<Trechos> {
    let mut saida: Vec<Trechos> = vec![Vec::new(); g.linhas];
    if z <= s.min[2] || z >= s.max[2] {
        return saida;
    }
    let mut lados = contorno(s, u, z);
    lados.sort_by(|a, b| a.y0.total_cmp(&b.y0));
    let mut abertas = Vec::new();
    // Lados que a linha pode cruzar: entram quando ela chega ao começo e saem depois do fim.
    let mut ativos: Vec<&Aresta> = Vec::new();
    let mut entrar = lados.iter().peekable();
    for (i, destino) in saida.iter_mut().enumerate() {
        let y = g.y(i);
        ativos.retain(|l| y < l.y1);
        while let Some(l) = entrar.next_if(|l| l.y0 <= y) {
            if y < l.y1 {
                ativos.push(l);
            }
        }
        if ativos.is_empty() {
            continue;
        }
        let direta = linha(ativos.iter().copied(), y);
        let boa = if direta.fecha {
            Some(direta)
        } else {
            [0.11, -0.13]
                .iter()
                .map(|d| linha(&lados, y + d * g.passo))
                .find(|l| l.fecha)
        };
        match boa {
            Some(l) => *destino = l.cheios,
            None => abertas.push(i),
        }
    }
    let alcance = (FRESTA_MM / g.passo) as usize;
    for &i in &abertas {
        let boa = |k: &usize| abertas.binary_search(k).is_err();
        let antes = (i.saturating_sub(alcance)..i).rev().find(boa);
        let depois = (i + 1..saida.len().min(i + alcance + 1)).find(boa);
        if let (Some(a), Some(b)) = (antes, depois) {
            saida[i] = comum(&saida[a], &saida[b]);
        }
    }
    // Vazio de até `MESMA_COTA_MM` com cheio dos dois lados.
    let vazio = (MESMA_COTA_MM / g.passo).round().max(1.0) as usize;
    let mut fechadas = Vec::new();
    for i in 0..saida.len() {
        for antes in 1..=vazio.min(i) {
            let (a, b) = (i - antes, i + vazio + 1 - antes);
            // Linha igual a uma das duas já tem tudo o que elas têm em comum.
            if b < saida.len() && saida[i] != saida[a] && saida[i] != saida[b] {
                let ponte = comum(&saida[a], &saida[b]);
                if !ponte.is_empty() {
                    fechadas.push((i, ponte));
                }
            }
        }
    }
    for (i, ponte) in fechadas {
        saida[i] = uniao(&saida[i], &ponte);
    }
    saida
}

/// A malha tem uma abertura, ou face virada, com mais de [`FRESTA_MM`] nos dois sentidos?
///
/// Varre o sólido com linhas nas três direções da parede (ao longo, na espessura e na altura). Numa
/// malha fechada toda linha entra e sai o mesmo número de vezes. Uma face que falta é atravessada de
/// frente por alguma das três direções, e a linha que passa por ela não fecha.
fn malha_aberta(s: &Solido) -> bool {
    let u = s.direcao();
    let na_parede = |p: [f64; 3]| {
        let [x, y] = girar(u, p);
        [x, y, p[2]]
    };
    // Trocas em ciclo não mudam o sentido das faces.
    [[0, 1, 2], [1, 2, 0], [2, 0, 1]].iter().any(|eixos| {
        let t = s
            .triangulos
            .iter()
            .map(|t| {
                t.map(|p| {
                    let q = na_parede(p);
                    eixos.map(|k: usize| q[k])
                })
            })
            .collect();
        Solido::novo(String::new(), String::new(), t).is_none_or(|s| secao_aberta(&s))
    })
}

/// Em mais de [`FRESTA_MM`] de altura, linhas seguidas em mais de [`FRESTA_MM`] não fecham (ou têm pedaço
/// pelo avesso)? As linhas correm em x, de 5 em 5 mm.
fn secao_aberta(s: &Solido) -> bool {
    const PASSO: f64 = 5.0;
    const SEGUIDAS: usize = (FRESTA_MM / PASSO) as usize + 1;
    const EM_X: [f64; 2] = [1.0, 0.0];
    let g = Grade::nova(s.min[1], s.max[1], PASSO);
    let mut altura_ruim = 0.0;
    faixas(&[s], s.min[2], s.max[2], false).iter().any(|f| {
        let lados = contorno(s, EM_X, f.corte);
        let mut seguidas = 0;
        let ruim = (0..g.linhas).any(|i| {
            let ruim = [0.0, 0.03, -0.05].iter().all(|d| {
                let l = linha(&lados, g.y(i) + d * PASSO);
                !l.fecha || l.avesso > TOLERANCIA_MM
            });
            seguidas = if ruim { seguidas + 1 } else { 0 };
            seguidas >= SEGUIDAS
        });
        altura_ruim = if ruim { altura_ruim + f.altura } else { 0.0 };
        altura_ruim > FRESTA_MM
    })
}

/// Menor e maior y do sólido no sistema de `u`.
fn extremos(s: &Solido, u: [f64; 2]) -> (f64, f64) {
    s.triangulos
        .iter()
        .flatten()
        .map(|p| girar(u, *p)[1])
        .fold((f64::INFINITY, f64::NEG_INFINITY), |(a, b), y| {
            (a.min(y), b.max(y))
        })
}

/// Faixas entre as cotas distintas dos sólidos, de `z0` a `z1`. Com `dividir`, a faixa com face
/// inclinada sai em passos de até [`PASSO_INCLINADO_MM`].
fn faixas(solidos: &[&Solido], z0: f64, z1: f64, dividir: bool) -> Vec<Faixa> {
    let mut cotas: Vec<f64> = solidos
        .iter()
        .flat_map(|s| s.cotas.iter().copied())
        .filter(|&z| z >= z0 - MESMA_COTA_MM && z <= z1 + MESMA_COTA_MM)
        .collect();
    cotas.sort_by(f64::total_cmp);
    // Grupos de cotas iguais: a primeira e a última de cada um.
    let mut grupos: Vec<(f64, f64)> = Vec::new();
    for z in cotas {
        match grupos.last_mut() {
            Some(g) if z - g.0 <= MESMA_COTA_MM => g.1 = z,
            _ => grupos.push((z, z)),
        }
    }
    let mut saida = Vec::new();
    for par in grupos.windows(2) {
        let (a, b) = (par[0].1, par[1].0);
        let altura = (par[1].0 + par[1].1 - par[0].0 - par[0].1) / 2.0;
        let partes = if dividir && solidos.iter().any(|s| s.inclinado_em(a, b)) {
            (altura / PASSO_INCLINADO_MM).ceil().max(1.0) as usize
        } else {
            1
        };
        for i in 0..partes {
            saida.push(Faixa {
                corte: a + (b - a) * (i as f64 + 0.5) / partes as f64,
                altura: altura / partes as f64,
            });
        }
    }
    saida
}

// ---- Contas com trechos ----

fn comum(a: &[(f64, f64)], b: &[(f64, f64)]) -> Trechos {
    let (mut i, mut j) = (0, 0);
    let mut saida = Vec::new();
    while i < a.len() && j < b.len() {
        let (ini, fim) = (a[i].0.max(b[j].0), a[i].1.min(b[j].1));
        if fim > ini {
            saida.push((ini, fim));
        }
        if a[i].1 < b[j].1 {
            i += 1;
        } else {
            j += 1;
        }
    }
    saida
}

fn uniao(a: &[(f64, f64)], b: &[(f64, f64)]) -> Trechos {
    let mut todos: Trechos = a.iter().chain(b).copied().collect();
    todos.sort_by(|x, y| x.0.total_cmp(&y.0));
    let mut saida = Vec::new();
    for t in todos {
        juntar(&mut saida, t);
    }
    saida
}

fn tirar(a: &[(f64, f64)], b: &[(f64, f64)]) -> Trechos {
    let mut saida = Vec::new();
    for &(mut ini, fim) in a {
        for &(c, d) in b {
            if d <= ini {
                continue;
            }
            if c >= fim {
                break;
            }
            if c > ini {
                saida.push((ini, c));
            }
            ini = ini.max(d);
        }
        if fim > ini {
            saida.push((ini, fim));
        }
    }
    saida
}

/// Encolhe cada trecho em `m` dos dois lados.
fn encolher(a: &[(f64, f64)], m: f64) -> Trechos {
    a.iter()
        .map(|&(i, f)| (i + m, f - m))
        .filter(|(i, f)| f > i)
        .collect()
}

/// Onde cabe o centro de um disco de raio `r` dentro da região, linha a linha. `salto` usa só uma
/// linha a cada tantas (disco grande não precisa de todas).
fn centros(regiao: &[Trechos], passo: f64, r: f64, salto: usize) -> Vec<Trechos> {
    let salto = salto.max(1);
    let meia = (r / passo) as usize;
    let mut saida: Vec<Trechos> = vec![Vec::new(); regiao.len()];
    let mut i = meia;
    while i + meia < regiao.len() {
        let mut cabe = encolher(&regiao[i], r);
        let mut j = salto;
        while j <= meia && !cabe.is_empty() {
            let dy = j as f64 * passo;
            let m = (r * r - dy * dy).max(0.0).sqrt();
            for k in [i - j, i + j] {
                cabe = comum(&cabe, &encolher(&regiao[k], m));
            }
            j += salto;
        }
        saida[i] = cabe;
        i += salto;
    }
    saida
}

fn tem(linhas: &[Trechos]) -> bool {
    linhas.iter().any(|l| !l.is_empty())
}

/// Maior lado (no sistema da parede) entre os pedaços ligados dos centros, com o raio de volta.
fn maior_comprimento(centros: &[Trechos], passo: f64, r: f64) -> f64 {
    // Cada trecho é um nó; trechos que se tocam em linhas vizinhas são do mesmo pedaço.
    let nos: Vec<(usize, (f64, f64))> = centros
        .iter()
        .enumerate()
        .flat_map(|(i, l)| l.iter().map(move |&t| (i, t)))
        .collect();
    let mut dono: Vec<usize> = (0..nos.len()).collect();
    fn raiz(dono: &mut [usize], mut k: usize) -> usize {
        while dono[k] != k {
            dono[k] = dono[dono[k]];
            k = dono[k];
        }
        k
    }
    let mut anterior = 0..0;
    let mut k = 0;
    while k < nos.len() {
        let linha = nos[k].0;
        let fim = k + centros[linha].len();
        for a in k..fim {
            for b in anterior.clone() {
                let (ta, tb) = (nos[a].1, nos[b].1);
                if nos[b].0 + 1 == linha && ta.0 <= tb.1 && tb.0 <= ta.1 {
                    let (ra, rb) = (raiz(&mut dono, a), raiz(&mut dono, b));
                    dono[ra] = rb;
                }
            }
        }
        anterior = k..fim;
        k = fim;
    }
    let mut caixas: BTreeMap<usize, (f64, f64, usize, usize)> = BTreeMap::new();
    for (k, &(i, t)) in nos.iter().enumerate() {
        let c = caixas.entry(raiz(&mut dono, k)).or_insert((t.0, t.1, i, i));
        *c = (c.0.min(t.0), c.1.max(t.1), c.2.min(i), c.3.max(i));
    }
    caixas
        .values()
        .map(|c| (c.1 - c.0).max((c.3 - c.2) as f64 * passo) + 2.0 * r)
        .fold(0.0, f64::max)
}

// ---- Exame de uma parede ----

/// O maior erro achado numa parede.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Trecho {
    comprimento: f64,
    largura: f64,
}

/// A região examinada: o que há em `parede`, fora de `cobertura` e, com `dentro_de`, só o que está
/// também dentro desse sólido.
struct Exame<'a> {
    parede: &'a Solido,
    cobertura: Vec<&'a Solido>,
    dentro_de: Option<&'a Solido>,
}

impl Exame<'_> {
    fn faixas(&self) -> Vec<Faixa> {
        let mut todos = vec![self.parede];
        todos.extend(self.cobertura.iter().copied());
        todos.extend(self.dentro_de);
        let (mut z0, mut z1) = (self.parede.min[2], self.parede.max[2]);
        if let Some(s) = self.dentro_de {
            (z0, z1) = (z0.max(s.min[2]), z1.min(s.max[2]));
        }
        faixas(&todos, z0, z1, true)
            .into_iter()
            .filter(|f| f.corte > z0 && f.corte < z1)
            .collect()
    }

    /// De que y a que y há o que examinar.
    fn extremos(&self, u: [f64; 2]) -> (f64, f64) {
        let (y0, y1) = extremos(self.parede, u);
        match self.dentro_de.map(|s| extremos(s, u)) {
            Some((a, b)) => (y0.max(a), y1.min(b)),
            None => (y0, y1),
        }
    }

    /// A região no corte `z`, nas linhas de `g`.
    fn regiao(&self, u: [f64; 2], z: f64, g: &Grade) -> Vec<Trechos> {
        let mut r = linhas(self.parede, u, z, g);
        if let Some(s) = self.dentro_de {
            for (a, b) in r.iter_mut().zip(linhas(s, u, z, g)) {
                *a = comum(a, &b);
            }
        }
        for s in &self.cobertura {
            if !tem(&r) {
                break;
            }
            for (a, b) in r.iter_mut().zip(linhas(s, u, z, g)) {
                if !b.is_empty() {
                    *a = tirar(a, &b);
                }
            }
        }
        r
    }

    /// O maior erro com mais de [`TOLERANCIA_MM`] de largura e mais de `altura_minima` de altura.
    /// Sem `medir`, para no primeiro.
    fn maior_erro(&self, altura_minima: f64, medir: bool) -> Option<Trecho> {
        let u = self.parede.direcao();
        let (y0, y1) = self.extremos(u);
        if y1 - y0 <= TOLERANCIA_MM {
            return None;
        }
        let faixas = self.faixas();
        let g = Grade::nova(y0, y1, PASSO_LINHA_MM);
        let raio = TOLERANCIA_MM / 2.0;
        // Raio menor em meio passo: disco com o centro entre duas linhas ainda é achado.
        let folgado = raio - g.passo / 2.0;
        let regioes: Vec<Option<Vec<Trechos>>> = faixas
            .iter()
            .map(|f| {
                let r = self.regiao(u, f.corte, &g);
                tem(&centros(&r, g.passo, folgado, 1)).then_some(r)
            })
            .collect();

        let mut maior: Option<Trecho> = None;
        for inicio in 0..faixas.len() {
            // Menor janela de faixas seguidas, a partir desta, mais alta que o aceito.
            let mut altura = 0.0;
            let mut fim = inicio;
            while fim < faixas.len() && regioes[fim].is_some() && altura <= altura_minima + FOLGA_MM
            {
                altura += faixas[fim].altura;
                fim += 1;
            }
            if altura <= altura_minima + FOLGA_MM {
                continue;
            }
            let mut janela = regioes[inicio].clone().unwrap_or_default();
            for r in regioes[inicio + 1..fim].iter().flatten() {
                for (a, b) in janela.iter_mut().zip(r) {
                    *a = comum(a, b);
                }
            }
            let cabem = centros(&janela, g.passo, folgado, 1);
            if !tem(&cabem) {
                continue;
            }
            let certo = tem(&centros(&janela, g.passo, raio + g.passo / 2.0, 1));
            if !certo && !self.confirma(u, &faixas[inicio..fim], &g, &cabem) {
                continue;
            }
            let comprimento = maior_comprimento(&cabem, g.passo, folgado);
            if !medir {
                return Some(Trecho {
                    comprimento,
                    largura: TOLERANCIA_MM,
                });
            }
            let m = maior.get_or_insert(Trecho {
                comprimento: 0.0,
                largura: TOLERANCIA_MM,
            });
            m.comprimento = m.comprimento.max(comprimento);
            m.largura = maior_largura(&janela, g.passo, m.largura);
        }
        maior
    }

    /// Refaz, com o passo fino, só a parte em que o passo normal deixou dúvida.
    fn confirma(&self, u: [f64; 2], janela: &[Faixa], g: &Grade, cabem: &[Trechos]) -> bool {
        let raio = TOLERANCIA_MM / 2.0;
        let margem = raio + g.passo;
        let mut i = 0;
        while i < cabem.len() {
            if cabem[i].is_empty() {
                i += 1;
                continue;
            }
            let inicio = i;
            while i < cabem.len() && !cabem[i].is_empty() {
                i += 1;
            }
            let fina = Grade::nova(g.y(inicio) - margem, g.y(i - 1) + margem, PASSO_FINO_MM);
            let mut regiao: Option<Vec<Trechos>> = None;
            for f in janela {
                let r = self.regiao(u, f.corte, &fina);
                regiao = Some(match regiao {
                    None => r,
                    Some(antes) => antes.iter().zip(&r).map(|(a, b)| comum(a, b)).collect(),
                });
            }
            let regiao = regiao.unwrap_or_default();
            if tem(&centros(&regiao, fina.passo, raio + fina.passo / 2.0, 1)) {
                return true;
            }
        }
        false
    }
}

/// Diâmetro do maior disco da região, quando passa de `menor` (senão, `menor`). Precisão de 1 mm ou
/// de 5%, o que for maior: serve para dizer o tamanho do erro, não para decidir.
fn maior_largura(regiao: &[Trechos], passo: f64, menor: f64) -> f64 {
    let cabe = |d: f64| {
        let r = d / 2.0;
        let salto = (r / passo / 20.0) as usize;
        tem(&centros(regiao, passo, r, salto))
    };
    let (mut sim, mut nao) = (menor, menor + 1.0);
    while cabe(nao) {
        sim = nao;
        nao *= 1.5;
    }
    while nao - sim > (0.05 * sim).max(1.0) {
        let meio = (sim + nao) / 2.0;
        if cabe(meio) {
            sim = meio;
        } else {
            nao = meio;
        }
    }
    sim
}

// ---- A medida ----

/// Pares (índice do teste) de cada parede da referência: o mesmo GlobalId, a mais próxima se ele se
/// repete; sem ele, por posição, centro a menos de `casar_centro`, do mais próximo. Parede do teste
/// com o GlobalId de outra da referência não casa por posição.
fn parear(teste: &[Solido], referencia: &[Solido], casar_centro: f64) -> Vec<Option<usize>> {
    let distancia = |a: &Solido, b: &Solido| {
        let d = menos(a.centro(), b.centro());
        interno(d, d).sqrt()
    };
    let guids: BTreeSet<&str> = referencia.iter().map(|s| s.guid.as_str()).collect();
    let mut por_guid: HashMap<&str, Vec<usize>> = HashMap::new();
    for (i, s) in teste.iter().enumerate() {
        por_guid.entry(s.guid.as_str()).or_default().push(i);
    }
    let mut candidatos: Vec<(bool, f64, usize, usize)> = Vec::new();
    for (r, sr) in referencia.iter().enumerate() {
        for &t in por_guid.get(sr.guid.as_str()).into_iter().flatten() {
            candidatos.push((false, distancia(sr, &teste[t]), r, t));
        }
        for (t, st) in teste.iter().enumerate() {
            if !guids.contains(st.guid.as_str()) {
                let d = distancia(sr, st);
                if d < casar_centro {
                    candidatos.push((true, d, r, t));
                }
            }
        }
    }
    // Primeiro o GlobalId; dentro de cada tipo, do mais próximo.
    candidatos.sort_by(|a, b| {
        a.0.cmp(&b.0)
            .then(a.1.total_cmp(&b.1))
            .then((a.2, a.3).cmp(&(b.2, b.3)))
    });
    let mut par = vec![None; referencia.len()];
    let mut usado = vec![false; teste.len()];
    for (_, _, r, t) in candidatos {
        if par[r].is_none() && !usado[t] {
            par[r] = Some(t);
            usado[t] = true;
        }
    }
    par
}

/// `f` de 0 a `n`, em ordem, repartido entre os núcleos da máquina. O resultado não depende de quantos
/// são.
fn em_paralelo<T: Send>(n: usize, f: impl Fn(usize) -> T + Sync) -> Vec<T> {
    let nucleos = std::thread::available_parallelism().map_or(1, |k| k.get());
    let proximo = AtomicUsize::new(0);
    let mut feitos: Vec<(usize, T)> = std::thread::scope(|escopo| {
        let tarefas: Vec<_> = (0..nucleos.min(n))
            .map(|_| {
                escopo.spawn(|| {
                    let mut meus = Vec::new();
                    loop {
                        let i = proximo.fetch_add(1, Ordering::Relaxed);
                        if i >= n {
                            return meus;
                        }
                        meus.push((i, f(i)));
                    }
                })
            })
            .collect();
        tarefas
            .into_iter()
            .flat_map(|t| match t.join() {
                Ok(meus) => meus,
                Err(panico) => std::panic::resume_unwind(panico),
            })
            .collect()
    });
    feitos.sort_by_key(|(i, _)| *i);
    feitos.into_iter().map(|(_, t)| t).collect()
}

/// Pares de paredes do mesmo lado que ocupam o mesmo espaço.
fn sobreposicoes(paredes: &[Solido], aberta: &[bool]) -> usize {
    em_paralelo(paredes.len(), |i| {
        let a = &paredes[i];
        (i + 1..paredes.len())
            .filter(|&j| !aberta[i] && !aberta[j] && a.encosta(&paredes[j]))
            .filter(|&j| {
                let exame = Exame {
                    parede: a,
                    cobertura: Vec::new(),
                    dentro_de: Some(&paredes[j]),
                };
                exame.maior_erro(TOLERANCIA_MM, false).is_some()
            })
            .count()
    })
    .into_iter()
    .sum()
}

/// Mede as paredes dos dois lados. `outros` são os elementos sólidos da referência que não são parede.
/// `casar_centro` e `envelope` são os da comparação. Devolve também os GlobalIds de cada par (referência,
/// teste).
pub(crate) fn medir(
    mut teste: Vec<Solido>,
    mut referencia: Vec<Solido>,
    outros: &[Solido],
    casar_centro: f64,
    envelope: f64,
) -> (MesmoEspaco, Vec<(String, String)>) {
    // Ordem que não depende da ordem dos registros.
    for lado in [&mut teste, &mut referencia] {
        lado.sort_by(|a, b| {
            (a.guid.as_str(), a.min.map(f64::to_bits))
                .cmp(&(b.guid.as_str(), b.min.map(f64::to_bits)))
        });
    }
    let teste_aberta = em_paralelo(teste.len(), |i| malha_aberta(&teste[i]));
    let ref_aberta = em_paralelo(referencia.len(), |i| malha_aberta(&referencia[i]));
    let teste_fina = em_paralelo(teste.len(), |i| !teste_aberta[i] && teste[i].fina());
    let ref_fina = em_paralelo(referencia.len(), |i| !ref_aberta[i] && referencia[i].fina());
    let par = parear(&teste, &referencia, casar_centro);

    let mut m = MesmoEspaco {
        referencia: referencia.len(),
        teste: teste.len(),
        malhas_abertas_teste: teste_aberta.iter().filter(|a| **a).count(),
        malhas_abertas_referencia: ref_aberta.iter().filter(|a| **a).count(),
        finas_teste: teste_fina.iter().filter(|f| **f).count(),
        finas_referencia: ref_fina.iter().filter(|f| **f).count(),
        sobreposicoes_teste: sobreposicoes(&teste, &teste_aberta),
        sobreposicoes_referencia: sobreposicoes(&referencia, &ref_aberta),
        ..MesmoEspaco::default()
    };
    let exames = em_paralelo(referencia.len(), |r| match par[r] {
        None => Some(inteira(&referencia[r], Motivo::Ausente, None)),
        Some(t) if ref_aberta[r] || teste_aberta[t] => {
            let diferenca = referencia[r].envelope(&teste[t]);
            Some(inteira(
                &referencia[r],
                Motivo::MalhaAberta,
                Some(diferenca),
            ))
        }
        Some(t) => examinar(
            &referencia[r],
            &teste[t],
            ref_fina[r] || teste_fina[t],
            (&teste, &teste_aberta),
            (&referencia, &ref_aberta),
            outros,
        ),
    });
    for ((exame, sr), t) in exames.into_iter().zip(&referencia).zip(&par) {
        match (exame, t) {
            (Some(errada), _) => m.erradas.push(errada),
            (None, t) => {
                m.certas += 1;
                if let Some(t) = t {
                    let diferenca = sr.envelope(&teste[*t]);
                    if diferenca > envelope {
                        m.certas_com_outra_caixa += 1;
                    }
                    let maior = m.maior_envelope_certas_mm.get_or_insert(0.0);
                    *maior = maior.max(diferenca);
                }
            }
        }
    }
    m.sobrepostas_a_outro_elemento = m
        .por_motivo()
        .get(&Motivo::SobrepostaAOutroElemento)
        .copied()
        .unwrap_or(0);
    let usadas: BTreeSet<usize> = par.iter().flatten().copied().collect();
    for (t, st) in teste.iter().enumerate() {
        if !usadas.contains(&t) {
            m.a_mais += 1;
            m.erradas.push(inteira(st, Motivo::AMais, None));
        }
    }
    m.erradas.sort_by(|a, b| {
        b.comprimento_mm
            .total_cmp(&a.comprimento_mm)
            .then_with(|| a.guid.cmp(&b.guid))
            .then(a.motivo.cmp(&b.motivo))
    });
    let pares = par
        .iter()
        .zip(&referencia)
        .filter_map(|(t, sr)| t.map(|t| (sr.guid.clone(), teste[t].guid.clone())))
        .collect();
    (m, pares)
}

/// Examina um par de paredes com malha fechada. `fina`: um dos lados é fino demais para o exame.
/// `None`: está certa.
fn examinar(
    sr: &Solido,
    st: &Solido,
    fina: bool,
    (teste, teste_aberta): (&[Solido], &[bool]),
    (referencia, ref_aberta): (&[Solido], &[bool]),
    outros: &[Solido],
) -> Option<ParedeErrada> {
    let base_topo = [st.min[2] - sr.min[2], st.max[2] - sr.max[2]];
    let fora_de_altura = base_topo
        .iter()
        .any(|d| d.abs() > TOLERANCIA_ALTURA_MM + FOLGA_MM);
    // Na direção da parede, para a tolerância ser a mesma em parede diagonal.
    let caixa_da_fina = fina.then(|| sr.envelope_na_direcao(st, sr.direcao()));
    let fina_fora = caixa_da_fina.is_some_and(|d| d > TOLERANCIA_MM + FOLGA_MM);
    // Base ou topo fora: o trecho errado pode ter menos altura que o aceito no meio da parede.
    let altura_minima = if fora_de_altura {
        TOLERANCIA_ALTURA_MM
    } else {
        TOLERANCIA_MM
    };
    let falta = erro_da_parede(sr, st, teste, teste_aberta, altura_minima);
    let sobra = erro_da_parede(st, sr, referencia, ref_aberta, altura_minima);
    let mut elementos = BTreeSet::new();
    let motivo = match (fora_de_altura, falta, sobra) {
        (true, ..) => Motivo::Altura,
        _ if fina_fora => Motivo::FinaForaDoLugar,
        (_, Some(_), Some(_)) => Motivo::FaltaESobra,
        (_, Some(_), None) => Motivo::Falta,
        (_, None, Some(_)) => {
            elementos = ocupantes(st, referencia, ref_aberta, outros);
            if elementos.is_empty() {
                Motivo::Sobra
            } else {
                Motivo::SobrepostaAOutroElemento
            }
        }
        (false, None, None) => return None,
    };
    let trechos = || [falta, sobra].into_iter().flatten();
    Some(ParedeErrada {
        guid: sr.guid.clone(),
        motivo,
        comprimento_mm: trechos()
            .map(|t| t.comprimento)
            .chain(fina.then(|| sr.comprimento()))
            .fold(0.0, f64::max),
        largura_mm: trechos().map(|t| t.largura).reduce(f64::max),
        envelope_mm: Some(sr.envelope(st).max(caixa_da_fina.unwrap_or(0.0))),
        base_topo_mm: (motivo == Motivo::Altura).then_some(base_topo),
        elementos,
    })
}

/// Parede errada por inteiro.
fn inteira(s: &Solido, motivo: Motivo, envelope_mm: Option<f64>) -> ParedeErrada {
    ParedeErrada {
        guid: s.guid.clone(),
        motivo,
        comprimento_mm: s.comprimento(),
        largura_mm: None,
        envelope_mm,
        base_topo_mm: None,
        elementos: BTreeSet::new(),
    }
}

/// O que `parede` tem fora do par e de todas as outras paredes do lado dele (`lado`).
fn erro_da_parede(
    parede: &Solido,
    par: &Solido,
    lado: &[Solido],
    aberta: &[bool],
    altura_minima: f64,
) -> Option<Trecho> {
    // Sem diferença do próprio par não há o que cobrir: é o caso da maioria.
    let sozinha = Exame {
        parede,
        cobertura: vec![par],
        dentro_de: None,
    };
    sozinha.maior_erro(altura_minima, false)?;
    Exame {
        parede,
        cobertura: vizinhos(parede, lado, aberta),
        dentro_de: None,
    }
    .maior_erro(altura_minima, true)
}

fn vizinhos<'a>(parede: &Solido, lado: &'a [Solido], aberta: &[bool]) -> Vec<&'a Solido> {
    lado.iter()
        .zip(aberta)
        .filter(|(s, aberta)| !**aberta && s.encosta(parede))
        .map(|(s, _)| s)
        .collect()
}

/// Classes dos elementos da referência que enchem a sobra da parede do teste. Vazio quando a sobra
/// não fica inteira dentro deles.
fn ocupantes(
    parede: &Solido,
    referencia: &[Solido],
    ref_aberta: &[bool],
    outros: &[Solido],
) -> BTreeSet<String> {
    let perto: Vec<&Solido> = outros
        .iter()
        .filter(|s| s.encosta(parede) && !malha_aberta(s))
        .collect();
    let paredes = vizinhos(parede, referencia, ref_aberta);
    let mut cobertura = paredes.clone();
    cobertura.extend(perto.iter().copied());
    let tudo = Exame {
        parede,
        cobertura,
        dentro_de: None,
    };
    if tudo.maior_erro(TOLERANCIA_MM, false).is_some() {
        return BTreeSet::new();
    }
    perto
        .into_iter()
        .filter(|s| {
            Exame {
                parede,
                cobertura: paredes.clone(),
                dentro_de: Some(s),
            }
            .maior_erro(TOLERANCIA_MM, false)
            .is_some()
        })
        .map(|s| s.classe.clone())
        .collect()
}

#[cfg(test)]
mod testes {
    use super::*;

    /// Caixa em triângulos, com as faces para fora.
    fn caixa(min: [f64; 3], max: [f64; 3]) -> Vec<[[f64; 3]; 3]> {
        let v = |i: usize| -> [f64; 3] {
            std::array::from_fn(|k| if (i >> k) & 1 == 1 { max[k] } else { min[k] })
        };
        [
            [0, 2, 1],
            [1, 2, 3],
            [0, 1, 4],
            [1, 5, 4],
            [1, 3, 5],
            [3, 7, 5],
            [3, 2, 7],
            [2, 6, 7],
            [2, 0, 6],
            [0, 4, 6],
            [4, 5, 6],
            [5, 7, 6],
        ]
        .iter()
        .map(|t| t.map(v))
        .collect()
    }

    fn virar(t: Vec<[[f64; 3]; 3]>) -> Vec<[[f64; 3]; 3]> {
        t.into_iter().map(|[a, b, c]| [b, a, c]).collect()
    }

    fn solido(t: Vec<[[f64; 3]; 3]>) -> Solido {
        Solido::novo("g".into(), "IFCWALL".into(), t).expect("com triângulos")
    }

    /// Trechos do meio da altura e do meio da espessura.
    fn meio(s: &Solido) -> Trechos {
        let y = (s.min[1] + s.max[1]) / 2.0;
        linha(&contorno(s, [1.0, 0.0], 500.0), y).cheios
    }

    #[test]
    fn malha_toda_virada_vale_como_cheia() {
        let direta = solido(caixa([0.0; 3], [2000.0, 200.0, 1000.0]));
        let virada = solido(virar(caixa([0.0; 3], [2000.0, 200.0, 1000.0])));
        assert_eq!(meio(&direta), vec![(0.0, 2000.0)]);
        assert_eq!(meio(&virada), vec![(0.0, 2000.0)]);
        assert!(!malha_aberta(&virada));
    }

    #[test]
    fn casca_virada_dentro_do_solido_e_vazio() {
        let mut t = caixa([0.0; 3], [2000.0, 200.0, 1000.0]);
        t.extend(virar(caixa([500.0, 50.0, 100.0], [900.0, 150.0, 900.0])));
        let s = solido(t);
        assert_eq!(meio(&s), vec![(0.0, 500.0), (900.0, 2000.0)]);
        assert!(!malha_aberta(&s));
    }

    #[test]
    fn casca_virada_fora_do_solido_e_recusada() {
        let mut t = caixa([0.0; 3], [2000.0, 200.0, 1000.0]);
        t.extend(virar(caixa([2500.0, 0.0, 0.0], [2900.0, 200.0, 1000.0])));
        assert!(malha_aberta(&solido(t)));
    }

    #[test]
    fn abertura_ate_a_fresta_nao_recusa_a_malha() {
        // O topo termina antes da ponta: um vão de `fresta` mm por toda a espessura.
        let com = |fresta: f64| {
            let mut t = caixa([0.0; 3], [2000.0, 200.0, 1000.0]);
            t.truncate(10);
            let x = 2000.0 - fresta;
            t.push([[0.0, 0.0, 1000.0], [x, 0.0, 1000.0], [0.0, 200.0, 1000.0]]);
            t.push([[x, 0.0, 1000.0], [x, 200.0, 1000.0], [0.0, 200.0, 1000.0]]);
            solido(t)
        };
        assert!(!malha_aberta(&com(8.0)));
        assert!(malha_aberta(&com(30.0)));
    }

    #[test]
    fn contas_com_trechos() {
        let a = [(0.0, 10.0), (20.0, 30.0)];
        let b = [(5.0, 25.0)];
        assert_eq!(comum(&a, &b), vec![(5.0, 10.0), (20.0, 25.0)]);
        assert_eq!(uniao(&a, &b), vec![(0.0, 30.0)]);
        assert_eq!(tirar(&a, &b), vec![(0.0, 5.0), (25.0, 30.0)]);
        assert_eq!(tirar(&[(0.0, 30.0)], &a), vec![(10.0, 20.0)]);
        assert_eq!(encolher(&a, 5.0), vec![]);
    }

    #[test]
    fn comprimento_e_do_maior_pedaco_ligado() {
        // Dois pedaços: um de 3 linhas que se tocam em degrau, outro sozinho.
        let centros = vec![
            vec![(0.0, 10.0)],
            vec![(8.0, 30.0)],
            vec![(29.0, 50.0), (100.0, 120.0)],
        ];
        assert_eq!(maior_comprimento(&centros, 0.5, 5.0), 60.0);
    }

    #[test]
    fn em_paralelo_devolve_na_ordem() {
        assert_eq!(
            em_paralelo(1000, |i| i * 2),
            (0..1000).map(|i| i * 2).collect::<Vec<_>>()
        );
        assert!(em_paralelo(0, |i| i).is_empty());
    }
}
