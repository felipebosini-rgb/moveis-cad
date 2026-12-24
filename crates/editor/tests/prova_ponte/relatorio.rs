//! Relatório anônimo da prova B0 (ver `prova_ponte_reais.rs`).
//!
//! Só contagens, porcentagens, bytes e segundos. Projetos por número (a posição no gabarito).
//! Nunca nome, medida em mm de cliente nem coordenada. Denominador zero sai como "sem dados".
//! Revisão (`revisao_de`) tem linha própria, marcada "(revisão, fora do total)", e fica fora dos
//! totais das seções 1, 2 e 3. Projeto que não abre sai como "não entrou (categoria)": os móveis
//! dele contam como não atingidos na seção 3, e o relatório segue.

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use crate::gabarito::{self, Gabarito, Movel, Projeto};
use crate::medida::{
    self, BlocoMedido, Medicao, P2, P3, caixa_na_direcao, contorno_convexo, retangulo_minimo,
};

/// Limite do critério do plano (item 3), em mm.
const LIMITE_DO_PLANO_MM: f64 = 5.0;
/// Os limites que o relatório mostra para o critério do plano, em mm.
const LIMITES_DO_CRITERIO_MM: [f64; 3] = [1.0, 5.0, 20.0];
/// Acima deste número de cópias de uma definição num lado, os blocos dela contam como ambíguos.
pub const LIMITE_COPIAS_DA_DEFINICAO: usize = 2000;
/// Marca de candidato ambíguo sem lista (definição grande, item 8). Nunca é índice de verdade.
const AMBIGUO: usize = usize::MAX;

/// Abertura de um projeto: a medição, ou a categoria de por que ele não entrou.
pub type Abertura = Result<Medicao, String>;

/// O relatório, e quantos projetos entraram (o teste falha depois de gravar se for zero).
pub struct Preparado {
    pub relatorio: String,
    pub abriram: usize,
}

/// A classe de um móvel no item 1. As quatro são exclusivas, nesta ordem de prioridade.
/// `NaoMedido` é o móvel de um projeto que não entrou: não tem classe.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Classe {
    SemBloco,
    Compartilhado,
    Varios,
    UmSo,
    NaoMedido,
}

/// Os arquivos `.skp` da pasta, por nome. Essa ordem é a do inventário (`inventario-<n>.csv`).
pub fn listar_skps(pasta: &Path) -> Result<Vec<String>, String> {
    let entradas = std::fs::read_dir(pasta).map_err(|_| "a pasta não pôde ser lida".to_string())?;
    let mut nomes: Vec<String> = entradas
        .filter_map(|e| e.ok())
        .filter(|e| e.path().is_file())
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .filter(|n| {
            n.rsplit_once('.')
                .is_some_and(|(_, ext)| ext.eq_ignore_ascii_case("skp"))
        })
        .collect();
    nomes.sort();
    Ok(nomes)
}

/// Lê o gabarito e os `.skp` da pasta, um projeto de cada vez, e devolve o relatório. Um projeto
/// que não abre não derruba nada: sai no relatório como "não entrou (categoria)". Os erros do
/// gabarito (estrutura, blocos) continuam sendo erro, com a posição e sem nome.
pub fn preparar_e_gerar(pasta: &Path, gabarito: &Gabarito) -> Result<Preparado, String> {
    let skps = listar_skps(pasta)?;
    gabarito::validar_estrutura(gabarito, &skps)?;
    let mut aberturas: Vec<Abertura> = Vec::with_capacity(gabarito.projetos.len());
    for (k, projeto) in gabarito.projetos.iter().enumerate() {
        let n = k + 1;
        let abertura = match std::fs::read(pasta.join(&projeto.arquivo)) {
            Err(erro) => Err(format!("ler: {:?}", erro.kind())),
            Ok(bytes) => medida::medir_projeto(&bytes, &format!("projeto-{n}.skp")),
        };
        aberturas.push(abertura);
    }
    for (k, projeto) in gabarito.projetos.iter().enumerate() {
        if let Ok(medicao) = &aberturas[k] {
            let ancestrais: BTreeMap<usize, Vec<usize>> = medicao
                .blocos
                .iter()
                .map(|b| (b.indice, b.ancestrais.clone()))
                .collect();
            gabarito::validar_blocos(k + 1, projeto, &ancestrais)?;
        }
    }
    let abriram = aberturas.iter().filter(|a| a.is_ok()).count();
    Ok(Preparado {
        relatorio: gerar(gabarito, &aberturas),
        abriram,
    })
}

fn l(out: &mut String, texto: impl AsRef<str>) {
    out.push_str(texto.as_ref());
    out.push('\n');
}

/// Número com vírgula decimal, como se escreve em português.
fn decimal(x: f64, casas: usize) -> String {
    format!("{x:.casas$}").replace('.', ",")
}

/// "n de d (p%)", ou "sem dados" quando d é zero.
fn frac(n: usize, d: usize) -> String {
    if d == 0 {
        "sem dados".to_string()
    } else {
        format!("{n} de {d} ({}%)", decimal(100.0 * n as f64 / d as f64, 1))
    }
}

/// Bytes: abaixo de 0,1 MB, em KB inteiros; acima, em MB com 1 casa (MB = 1 000 000 bytes).
pub fn bytes_legiveis(bytes: u64) -> String {
    if bytes < 100_000 {
        format!("{} KB", (bytes as f64 / 1000.0).round() as u64)
    } else {
        format!("{} MB", decimal(bytes as f64 / 1_000_000.0, 1))
    }
}

/// Contagem grande: a partir de 1 000, em milhares com 1 casa ("12,3 mil").
pub fn em_milhares(n: u64) -> String {
    if n < 1000 {
        n.to_string()
    } else {
        format!("{} mil", decimal(n as f64 / 1000.0, 1))
    }
}

/// O veredito do critério do plano (itens 2 e 3). Sai só do critério com as três cotas (`num_c`
/// de `den_c`) e exige que um bloco só sobre todos os móveis (`num_a` de `den_a`) chegue a 80%.
/// A comparação com 80% é em inteiros. Sem móvel com as três cotas: "sem dados suficientes".
pub fn veredito_do_plano(num_c: usize, den_c: usize, num_a: usize, den_a: usize) -> String {
    if den_c == 0 {
        return "sem dados suficientes".to_string();
    }
    let c_ok = num_c * 5 >= den_c * 4;
    let a_ok = den_a > 0 && num_a * 5 >= den_a * 4;
    match (c_ok, a_ok) {
        (true, true) => format!("atinge {num_c} em {den_c}"),
        (false, _) => format!("não atinge ({num_c} em {den_c})"),
        (true, false) => format!(
            "não atinge: {num_c} em {den_c} com as três cotas, mas só {num_a} de {den_a} móveis são um bloco só (menos de 80%)"
        ),
    }
}

/// Um projeto do gabarito, com o que o relatório lê. Sem medição, `classes` é só `NaoMedido`.
struct Medido<'a> {
    numero: usize,
    projeto: &'a Projeto,
    revisao: bool,
    medicao: Option<&'a Medicao>,
    /// Categoria de por que não entrou (vazia quando entrou).
    falha: String,
    mapa: BTreeMap<usize, &'a BlocoMedido>,
    classes: Vec<Classe>,
}

impl Medido<'_> {
    /// O número do projeto na tabela, com a marca quando é revisão (fora do total).
    fn rotulo(&self) -> String {
        if self.revisao {
            format!("{} (revisão, fora do total)", self.numero)
        } else {
            self.numero.to_string()
        }
    }
}

/// A classe de cada móvel. Compartilhado: algum bloco dele é o de outro móvel, ou ancestral ou
/// descendente de um bloco de outro móvel.
pub fn classes(moveis: &[Movel], mapa: &BTreeMap<usize, &BlocoMedido>) -> Vec<Classe> {
    moveis
        .iter()
        .enumerate()
        .map(|(i, m)| {
            if m.blocos.is_empty() {
                return Classe::SemBloco;
            }
            let compartilhado = m.blocos.iter().any(|&b| {
                moveis.iter().enumerate().any(|(j, outro)| {
                    j != i
                        && outro.blocos.iter().any(|&c| {
                            b == c
                                || mapa[&c].ancestrais.contains(&b)
                                || mapa[&b].ancestrais.contains(&c)
                        })
                })
            });
            if compartilhado {
                Classe::Compartilhado
            } else if m.blocos.len() > 1 {
                Classe::Varios
            } else {
                Classe::UmSo
            }
        })
        .collect()
}

/// A posição da classe nas contagens da seção 1 (`NaoMedido` não entra nelas).
fn indice_da_classe(c: Classe) -> Option<usize> {
    match c {
        Classe::SemBloco => Some(0),
        Classe::Compartilhado => Some(1),
        Classe::Varios => Some(2),
        Classe::UmSo => Some(3),
        Classe::NaoMedido => None,
    }
}

fn medidos<'a>(gabarito: &'a Gabarito, aberturas: &'a [Abertura]) -> Vec<Medido<'a>> {
    gabarito
        .projetos
        .iter()
        .zip(aberturas)
        .enumerate()
        .map(|(k, (projeto, abertura))| {
            let revisao = projeto.revisao_de.is_some();
            match abertura {
                Ok(medicao) => {
                    let mapa: BTreeMap<usize, &BlocoMedido> =
                        medicao.blocos.iter().map(|b| (b.indice, b)).collect();
                    let classes = classes(&projeto.moveis, &mapa);
                    Medido {
                        numero: k + 1,
                        projeto,
                        revisao,
                        medicao: Some(medicao),
                        falha: String::new(),
                        mapa,
                        classes,
                    }
                }
                Err(categoria) => Medido {
                    numero: k + 1,
                    projeto,
                    revisao,
                    medicao: None,
                    falha: categoria.clone(),
                    mapa: BTreeMap::new(),
                    classes: vec![Classe::NaoMedido; projeto.moveis.len()],
                },
            }
        })
        .collect()
}

/// Os projetos que entram nos totais: medidos e que não são revisão.
fn totais<'m, 'a>(ms: &'m [Medido<'a>]) -> impl Iterator<Item = &'m Medido<'a>> {
    ms.iter().filter(|m| !m.revisao && m.medicao.is_some())
}

/// Os blocos do projeto que estão em algum móvel, sem repetir.
fn blocos_dos_moveis<'a>(m: &Medido<'a>) -> Vec<&'a BlocoMedido> {
    let indices: BTreeSet<usize> = m
        .projeto
        .moveis
        .iter()
        .flat_map(|mv| mv.blocos.iter().copied())
        .collect();
    indices
        .iter()
        .filter_map(|i| m.mapa.get(i).copied())
        .collect()
}

/// A caixa de um móvel com blocos: o contorno de todos juntos, nos dois métodos.
struct Caixa {
    /// Retângulo mínimo: (largura, profundidade), largura >= profundidade.
    minimo: (f64, f64),
    /// Eixos do primeiro bloco: (X do nó, Y do nó).
    eixo: (f64, f64),
    altura: f64,
}

fn caixa_do_movel(blocos: &[&BlocoMedido]) -> Caixa {
    let pontos: Vec<P2> = blocos
        .iter()
        .flat_map(|b| b.contorno.iter().copied())
        .collect();
    let contorno = contorno_convexo(&pontos);
    let minimo = retangulo_minimo(&contorno);
    let eixos = caixa_na_direcao(&contorno, blocos[0].eixos.u);
    let z_min = blocos.iter().map(|b| b.z_min).fold(f64::INFINITY, f64::min);
    let z_max = blocos
        .iter()
        .map(|b| b.z_max)
        .fold(f64::NEG_INFINITY, f64::max);
    Caixa {
        minimo: (minimo.lado_u, minimo.lado_v),
        eixo: (eixos.lado_u, eixos.lado_v),
        altura: z_max - z_min,
    }
}

/// Erro (medida menos prancha) por dimensão cotada. Largura e profundidade: a correspondência
/// de menor soma de erros absolutos (direta ou trocada); com uma só cotada, a de menor erro.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Erros {
    pub largura: Option<f64>,
    pub profundidade: Option<f64>,
    pub altura: Option<f64>,
}

pub fn erros(m: &Movel, (a, b): (f64, f64), altura: f64) -> Erros {
    let (largura, profundidade) = match (m.largura, m.profundidade) {
        (Some(l), Some(p)) => {
            let direta = (a - l).abs() + (b - p).abs();
            let trocada = (b - l).abs() + (a - p).abs();
            if direta <= trocada {
                (Some(a - l), Some(b - p))
            } else {
                (Some(b - l), Some(a - p))
            }
        }
        (Some(l), None) => {
            let (x, y) = (a - l, b - l);
            (Some(if x.abs() <= y.abs() { x } else { y }), None)
        }
        (None, Some(p)) => {
            let (x, y) = (a - p, b - p);
            (None, Some(if x.abs() <= y.abs() { x } else { y }))
        }
        (None, None) => (None, None),
    };
    Erros {
        largura,
        profundidade,
        altura: m.altura.map(|h| altura - h),
    }
}

fn tem_cota(m: &Movel) -> bool {
    m.largura.is_some() || m.profundidade.is_some() || m.altura.is_some()
}

fn tres_cotas(m: &Movel) -> bool {
    m.largura.is_some() && m.profundidade.is_some() && m.altura.is_some()
}

/// Arredonda o erro a 0,01 mm antes de comparar (item 2). O `.skp` guarda f32: 1205 mm contra a
/// cota 1200 volta como 5,0000x, e sem isso o acerta de 5 mm não contaria.
fn centesimos(v: f64) -> f64 {
    (v * 100.0).round() / 100.0
}

/// Todas as cotas dentro de `limite` (em mm, em valor absoluto, a 0,01 mm).
fn dentro_de(e: Erros, limite: f64) -> bool {
    [e.largura, e.profundidade, e.altura]
        .into_iter()
        .flatten()
        .all(|v| centesimos(v).abs() <= limite)
}

/// Faixas exclusivas de erro absoluto, e os lados (caixa maior e menor, acima de 5 mm).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Faixas {
    pub medidos: usize,
    pub ate_1: usize,
    pub de_1_a_5: usize,
    pub de_5_a_20: usize,
    pub acima_de_20: usize,
    pub maior_5: usize,
    pub menor_5: usize,
}

impl Faixas {
    pub fn somar(&mut self, erro: f64) {
        // A 0,01 mm, como em `dentro_de` (item 2): a faixa e o lado saem do mesmo número.
        let erro = centesimos(erro);
        self.medidos += 1;
        let abs = erro.abs();
        if abs <= 1.0 {
            self.ate_1 += 1;
        } else if abs <= 5.0 {
            self.de_1_a_5 += 1;
        } else if abs <= 20.0 {
            self.de_5_a_20 += 1;
        } else {
            self.acima_de_20 += 1;
        }
        if erro > 5.0 {
            self.maior_5 += 1;
        }
        if erro < -5.0 {
            self.menor_5 += 1;
        }
    }

    fn juntar(&mut self, outro: &Faixas) {
        self.medidos += outro.medidos;
        self.ate_1 += outro.ate_1;
        self.de_1_a_5 += outro.de_1_a_5;
        self.de_5_a_20 += outro.de_5_a_20;
        self.acima_de_20 += outro.acima_de_20;
        self.maior_5 += outro.maior_5;
        self.menor_5 += outro.menor_5;
    }
}

/// O item 2 de um projeto (ou a soma deles).
#[derive(Debug, Default)]
struct Caixas {
    comparados: usize,
    em_l: usize,
    sem_cota: usize,
    sem_bloco_com_cota: usize,
    /// [método][dimensão]; método 0 = retângulo mínimo, 1 = eixos do nó; dimensão 0 = largura,
    /// 1 = profundidade, 2 = altura.
    tabela: [[Faixas; 3]; 2],
}

impl Caixas {
    fn somar(&mut self, outro: &Caixas) {
        self.comparados += outro.comparados;
        self.em_l += outro.em_l;
        self.sem_cota += outro.sem_cota;
        self.sem_bloco_com_cota += outro.sem_bloco_com_cota;
        for (metodo, linhas) in outro.tabela.iter().enumerate() {
            for (dim, faixas) in linhas.iter().enumerate() {
                self.tabela[metodo][dim].juntar(faixas);
            }
        }
    }
}

/// O item 2 de um projeto medido.
fn analisar_caixas(m: &Medido) -> Caixas {
    let mut c = Caixas::default();
    for mv in &m.projeto.moveis {
        if mv.em_l {
            c.em_l += 1;
            continue;
        }
        if !tem_cota(mv) {
            c.sem_cota += 1;
            continue;
        }
        if mv.blocos.is_empty() {
            c.sem_bloco_com_cota += 1;
            continue;
        }
        let blocos: Vec<&BlocoMedido> = mv.blocos.iter().map(|i| m.mapa[i]).collect();
        let caixa = caixa_do_movel(&blocos);
        c.comparados += 1;
        let por_metodo = [
            erros(mv, caixa.minimo, caixa.altura),
            erros(mv, caixa.eixo, caixa.altura),
        ];
        for (metodo, e) in por_metodo.iter().enumerate() {
            for (dim, valor) in [e.largura, e.profundidade, e.altura].iter().enumerate() {
                if let Some(v) = valor {
                    c.tabela[metodo][dim].somar(*v);
                }
            }
        }
    }
    c
}

/// O critério do plano por projeto (seção 3), e as contagens que sustentam o veredito.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct Plano {
    /// Todos os móveis (com L e sem cota).
    todos: usize,
    /// Móveis com um bloco só dele, em qualquer caso (sobre todos os móveis).
    um_so: usize,
    /// Sem L e com alguma cota (o denominador do contrato).
    com_cota: usize,
    /// Sem L e com as três cotas (o denominador do plano).
    tres: usize,
    /// Móveis de projeto que não entrou (contam como não atingidos).
    sem_medir: usize,
    /// Um bloco só e todas as cotas dentro do limite: [1 mm, 5 mm, 20 mm].
    acerta_contrato: [usize; 3],
    /// Igual, mas só entre os móveis com as três cotas.
    acerta_tres: [usize; 3],
    /// Acertos de 5 mm do contrato, por número de cotas (1, 2 e 3).
    cinco_por_cotas: [usize; 3],
}

impl Plano {
    fn somar(&mut self, o: &Plano) {
        self.todos += o.todos;
        self.um_so += o.um_so;
        self.com_cota += o.com_cota;
        self.tres += o.tres;
        self.sem_medir += o.sem_medir;
        for t in 0..3 {
            self.acerta_contrato[t] += o.acerta_contrato[t];
            self.acerta_tres[t] += o.acerta_tres[t];
            self.cinco_por_cotas[t] += o.cinco_por_cotas[t];
        }
    }
}

fn plano_de(m: &Medido) -> Plano {
    let mut p = Plano::default();
    for (k, mv) in m.projeto.moveis.iter().enumerate() {
        p.todos += 1;
        let tem = tem_cota(mv);
        let tres = tres_cotas(mv);
        if m.medicao.is_none() {
            p.sem_medir += 1;
            if !mv.em_l && tem {
                p.com_cota += 1;
                if tres {
                    p.tres += 1;
                }
            }
            continue;
        }
        if m.classes[k] == Classe::UmSo {
            p.um_so += 1;
        }
        if mv.em_l || !tem {
            continue;
        }
        p.com_cota += 1;
        if tres {
            p.tres += 1;
        }
        if m.classes[k] != Classe::UmSo {
            continue;
        }
        let blocos: Vec<&BlocoMedido> = mv.blocos.iter().map(|i| m.mapa[i]).collect();
        let caixa = caixa_do_movel(&blocos);
        let e = erros(mv, caixa.minimo, caixa.altura);
        let ncotas = [mv.largura, mv.profundidade, mv.altura]
            .iter()
            .flatten()
            .count();
        for (t, limite) in LIMITES_DO_CRITERIO_MM.iter().enumerate() {
            if dentro_de(e, *limite) {
                p.acerta_contrato[t] += 1;
                if tres {
                    p.acerta_tres[t] += 1;
                }
                if *limite == LIMITE_DO_PLANO_MM {
                    p.cinco_por_cotas[ncotas - 1] += 1;
                }
            }
        }
    }
    p
}

/// O critério de um casamento do item 4. Posição e impressão+posição usam a grade de 1 mm, em 3D.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Criterio {
    Guid,
    Definicao,
    Nome,
    DefinicaoEtiqueta,
    Impressao,
    Posicao,
    ImpressaoPosicao,
    DefinicaoMaisPerto,
}

pub const CRITERIOS: [(Criterio, &str); 8] = [
    (Criterio::Guid, "guid"),
    (Criterio::Definicao, "definição"),
    (Criterio::Nome, "nome"),
    (Criterio::DefinicaoEtiqueta, "definição + etiqueta"),
    (Criterio::Impressao, "impressão"),
    (Criterio::Posicao, "posição (até 1 mm)"),
    (Criterio::ImpressaoPosicao, "impressão + posição"),
    (Criterio::DefinicaoMaisPerto, "definição + mais perto"),
];

/// A chave de um bloco para os critérios de texto. Vazia, ou nome gerado, é sem chave.
pub fn chave(b: &BlocoMedido, c: Criterio) -> Option<String> {
    let nao_vazio = |s: &str| {
        if s.is_empty() {
            None
        } else {
            Some(s.to_string())
        }
    };
    match c {
        Criterio::Guid => nao_vazio(&b.guid),
        Criterio::Definicao | Criterio::DefinicaoMaisPerto => nao_vazio(&b.definicao),
        Criterio::Nome => {
            if b.nome_gerado {
                None
            } else {
                nao_vazio(&b.nome)
            }
        }
        Criterio::DefinicaoEtiqueta => {
            nao_vazio(&b.definicao).map(|d| format!("{d}\u{1f}{}", b.etiqueta))
        }
        Criterio::Impressao => Some(b.impressao.clone()),
        Criterio::Posicao | Criterio::ImpressaoPosicao => None,
    }
}

/// Se o bloco tem chave no critério (posição sempre tem: é o centro).
fn tem_chave(b: &BlocoMedido, c: Criterio) -> bool {
    match c {
        Criterio::Posicao | Criterio::ImpressaoPosicao => true,
        _ => chave(b, c).is_some(),
    }
}

fn dist3(a: P3, b: P3) -> f64 {
    ((a[0] - b[0]).powi(2) + (a[1] - b[1]).powi(2) + (a[2] - b[2]).powi(2)).sqrt()
}

/// Os candidatos de cada bloco da origem no destino. No máximo dois por bloco (basta para único
/// ou ambíguo), para que vinte mil cópias da mesma chave não virem vinte mil candidatos.
pub fn candidatos(
    origem: &[&BlocoMedido],
    destino: &[&BlocoMedido],
    c: Criterio,
) -> Vec<Vec<usize>> {
    match c {
        Criterio::Posicao => candidatos_por_posicao(origem, destino, false),
        Criterio::ImpressaoPosicao => candidatos_por_posicao(origem, destino, true),
        Criterio::DefinicaoMaisPerto => candidatos_mais_perto(origem, destino),
        _ => candidatos_por_chave(origem, destino, c),
    }
}

/// Posição: centros a até 1 mm, em 3D, na grade de células de 1 mm (9 células de vizinhança em
/// cada eixo, para o vizinho da borda não escapar). Com `com_impressao`, a impressão também tem
/// de bater.
fn candidatos_por_posicao(
    origem: &[&BlocoMedido],
    destino: &[&BlocoMedido],
    com_impressao: bool,
) -> Vec<Vec<usize>> {
    let celula = |p: P3| {
        (
            p[0].floor() as i64,
            p[1].floor() as i64,
            p[2].floor() as i64,
        )
    };
    let mut grade: BTreeMap<(i64, i64, i64), Vec<usize>> = BTreeMap::new();
    for (j, d) in destino.iter().enumerate() {
        grade.entry(celula(d.centro_3d())).or_default().push(j);
    }
    origem
        .iter()
        .map(|o| {
            let centro = o.centro_3d();
            let (cx, cy, cz) = celula(centro);
            let mut achados: Vec<usize> = Vec::new();
            'busca: for dx in -1..=1 {
                for dy in -1..=1 {
                    for dz in -1..=1 {
                        let Some(js) = grade.get(&(cx + dx, cy + dy, cz + dz)) else {
                            continue;
                        };
                        for &j in js {
                            let d = destino[j];
                            let perto = dist3(centro, d.centro_3d()) <= 1.0;
                            let mesma_impressao = !com_impressao || o.impressao == d.impressao;
                            if perto && mesma_impressao {
                                achados.push(j);
                                if achados.len() == 2 {
                                    break 'busca;
                                }
                            }
                        }
                    }
                }
            }
            achados.sort();
            achados
        })
        .collect()
}

/// Chave de texto: os blocos com a mesma chave. Até dois por chave e por bloco.
fn candidatos_por_chave(
    origem: &[&BlocoMedido],
    destino: &[&BlocoMedido],
    c: Criterio,
) -> Vec<Vec<usize>> {
    let mut por_chave: BTreeMap<String, Vec<usize>> = BTreeMap::new();
    for (j, d) in destino.iter().enumerate() {
        if let Some(k) = chave(d, c) {
            let lista = por_chave.entry(k).or_default();
            if lista.len() < 2 {
                lista.push(j);
            }
        }
    }
    origem
        .iter()
        .map(|o| {
            chave(o, c)
                .and_then(|k| por_chave.get(&k).cloned())
                .unwrap_or_default()
        })
        .collect()
}

/// Definição + mais perto (item 8): dentro da mesma definição, o candidato é o bloco do outro lado
/// mais perto em 3D. Empate exato: dois candidatos (ambíguo). Definição com mais de 2.000 cópias
/// de um lado: `AMBIGUO`, nos dois lados. Definição ausente do outro lado: sem candidato.
fn candidatos_mais_perto(origem: &[&BlocoMedido], destino: &[&BlocoMedido]) -> Vec<Vec<usize>> {
    let mut grupo_destino: BTreeMap<&str, Vec<usize>> = BTreeMap::new();
    for (j, d) in destino.iter().enumerate() {
        if !d.definicao.is_empty() {
            grupo_destino
                .entry(d.definicao.as_str())
                .or_default()
                .push(j);
        }
    }
    let mut copias_origem: BTreeMap<&str, usize> = BTreeMap::new();
    for o in origem {
        if !o.definicao.is_empty() {
            *copias_origem.entry(o.definicao.as_str()).or_insert(0) += 1;
        }
    }
    origem
        .iter()
        .map(|o| {
            if o.definicao.is_empty() {
                return Vec::new();
            }
            let Some(js) = grupo_destino.get(o.definicao.as_str()) else {
                return Vec::new();
            };
            let copias_aqui = copias_origem
                .get(o.definicao.as_str())
                .copied()
                .unwrap_or(0);
            if js.len() > LIMITE_COPIAS_DA_DEFINICAO || copias_aqui > LIMITE_COPIAS_DA_DEFINICAO {
                return vec![AMBIGUO, AMBIGUO];
            }
            let centro = o.centro_3d();
            let mut melhor = f64::INFINITY;
            let mut achados: Vec<usize> = Vec::new();
            for &j in js {
                let dist = dist3(centro, destino[j].centro_3d());
                if dist < melhor {
                    melhor = dist;
                    achados.clear();
                    achados.push(j);
                } else if dist == melhor {
                    achados.push(j);
                }
            }
            achados.truncate(2);
            achados
        })
        .collect()
}

/// O resumo "todos os blocos" de um critério entre duas revisões.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Resumo {
    pub total_a: usize,
    pub total_b: usize,
    pub sem_chave_a: usize,
    pub sem_chave_b: usize,
    /// Pares em que cada um é o único candidato do outro.
    pub casam: usize,
    pub ambiguos_a: usize,
    pub ambiguos_b: usize,
    pub so_um_lado_a: usize,
    pub so_um_lado_b: usize,
    /// Candidato único sem reciprocidade: o outro bloco prefere outro (correções-2, item 1).
    pub nao_mutuo_a: usize,
    pub nao_mutuo_b: usize,
    /// Blocos contados como ambíguos por definição com mais de 2.000 cópias (item 8).
    pub grandes_a: usize,
    pub grandes_b: usize,
}

#[cfg(test)]
impl Resumo {
    /// Soma dos blocos do lado A em cada classe: tem de dar `total_a` (a partição do item 1).
    pub fn soma_a(&self) -> usize {
        self.sem_chave_a + self.casam + self.ambiguos_a + self.so_um_lado_a + self.nao_mutuo_a
    }

    /// O mesmo do lado B: tem de dar `total_b`.
    pub fn soma_b(&self) -> usize {
        self.sem_chave_b + self.casam + self.ambiguos_b + self.so_um_lado_b + self.nao_mutuo_b
    }
}

/// O resumo a partir de candidatos já calculados (uma vez por critério).
pub fn resumo_com(
    a: &[&BlocoMedido],
    b: &[&BlocoMedido],
    ca: &[Vec<usize>],
    cb: &[Vec<usize>],
    c: Criterio,
) -> Resumo {
    let mut r = Resumo {
        total_a: a.len(),
        total_b: b.len(),
        grandes_a: ca.iter().filter(|x| x.first() == Some(&AMBIGUO)).count(),
        grandes_b: cb.iter().filter(|x| x.first() == Some(&AMBIGUO)).count(),
        ..Default::default()
    };
    // Cada bloco cai em uma só classe, nesta ordem: sem chave; só num lado (sem candidato);
    // ambíguo (mais de um candidato, ou o candidato único tem outro candidato); casa (o candidato
    // único tem este bloco como único candidato, em par mútuo); não mútuo (o resto). A soma dá o
    // total de cada lado (`Resumo::soma_a` e `soma_b`).
    for (i, x) in a.iter().enumerate() {
        if !tem_chave(x, c) {
            r.sem_chave_a += 1;
            continue;
        }
        match ca[i].as_slice() {
            [] => r.so_um_lado_a += 1,
            [j] => {
                if cb[*j].len() > 1 {
                    r.ambiguos_a += 1;
                } else if cb[*j] == [i] {
                    r.casam += 1;
                } else {
                    r.nao_mutuo_a += 1;
                }
            }
            _ => r.ambiguos_a += 1,
        }
    }
    for (j, y) in b.iter().enumerate() {
        if !tem_chave(y, c) {
            r.sem_chave_b += 1;
            continue;
        }
        match cb[j].as_slice() {
            [] => r.so_um_lado_b += 1,
            // Par mútuo (`ca[*i] == [j]`) já foi contado como casa, do lado A.
            [i] => {
                if ca[*i].len() > 1 {
                    r.ambiguos_b += 1;
                } else if ca[*i] != [j] {
                    r.nao_mutuo_b += 1;
                }
            }
            _ => r.ambiguos_b += 1,
        }
    }
    r
}

/// O resultado de um critério contra o gabarito (móveis de um bloco só nas duas pontas, e os
/// que só existem numa delas).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ContraGabarito {
    pub certo: usize,
    pub errado: usize,
    pub ambiguo: usize,
    pub nao_casou: usize,
    /// Móvel que só existe numa revisão e não casou com nada.
    pub sumido_ou_novo_reconhecido: usize,
    /// Móvel que só existe numa revisão e tem candidatos, mas não é um par único mútuo.
    pub sumido_ou_novo_ambiguo: usize,
    /// Móvel que só existe numa revisão e casou, em par único mútuo, com um bloco da outra.
    pub casado_por_engano: usize,
    /// Móvel de vários blocos, ou sem bloco, e os que não são de um bloco só: fica fora.
    pub fora_da_comparacao: usize,
}

/// Compara um critério com o gabarito. `la` e `lb` são os blocos de cada revisão; `ca` e `cb`
/// são os candidatos de cada lado (calculados uma vez por critério); as classes são dos móveis.
#[allow(clippy::too_many_arguments)]
pub fn contra_o_gabarito(
    ga: &Projeto,
    gb: &Projeto,
    la: &[&BlocoMedido],
    lb: &[&BlocoMedido],
    ca: &[Vec<usize>],
    cb: &[Vec<usize>],
    classes_a: &[Classe],
    classes_b: &[Classe],
) -> ContraGabarito {
    let pos_a: BTreeMap<usize, usize> = la.iter().enumerate().map(|(i, b)| (b.indice, i)).collect();
    let pos_b: BTreeMap<usize, usize> = lb.iter().enumerate().map(|(j, b)| (b.indice, j)).collect();
    let id_b: BTreeMap<&str, usize> = gb
        .moveis
        .iter()
        .enumerate()
        .map(|(k, m)| (m.id.as_str(), k))
        .collect();
    let id_a: BTreeSet<&str> = ga.moveis.iter().map(|m| m.id.as_str()).collect();
    let mut r = ContraGabarito::default();

    for (k, ma) in ga.moveis.iter().enumerate() {
        let Some(&kb) = id_b.get(ma.id.as_str()) else {
            // Só existe em A.
            if classes_a[k] != Classe::UmSo {
                r.fora_da_comparacao += 1;
                continue;
            }
            let Some(&i) = ma.blocos.first().and_then(|b| pos_a.get(b)) else {
                r.fora_da_comparacao += 1;
                continue;
            };
            so_numa_revisao(&ca[i], cb, i, &mut r);
            continue;
        };
        let mb = &gb.moveis[kb];
        if classes_a[k] != Classe::UmSo || classes_b[kb] != Classe::UmSo {
            r.fora_da_comparacao += 1;
            continue;
        }
        let (Some(&i), Some(&j_gabarito)) = (pos_a.get(&ma.blocos[0]), pos_b.get(&mb.blocos[0]))
        else {
            r.fora_da_comparacao += 1;
            continue;
        };
        if ca[i].is_empty() {
            r.nao_casou += 1;
        } else if ca[i].len() > 1 || cb[ca[i][0]].len() > 1 {
            r.ambiguo += 1;
        } else if cb[ca[i][0]] != [i] {
            // Candidato único sem reciprocidade: não casa, nem certo nem errado (correções-2, item 1).
            r.nao_casou += 1;
        } else if ca[i][0] == j_gabarito {
            r.certo += 1;
        } else {
            r.errado += 1;
        }
    }
    for (k, mb) in gb.moveis.iter().enumerate() {
        if id_a.contains(mb.id.as_str()) {
            continue;
        }
        // Só existe em B.
        if classes_b[k] != Classe::UmSo {
            r.fora_da_comparacao += 1;
            continue;
        }
        let Some(&j) = pos_b.get(&mb.blocos[0]) else {
            r.fora_da_comparacao += 1;
            continue;
        };
        so_numa_revisao(&cb[j], ca, j, &mut r);
    }
    r
}

/// Um móvel que só existe numa revisão (item 9 e correções-2). `cands` são os candidatos do outro
/// lado para este bloco (`i`); `recip` são os candidatos de cada bloco do outro lado. Sem
/// candidato, ou com um único que não é par mútuo: "sumido ou novo reconhecido". Par único mútuo:
/// "casado por engano". Candidato disputado (mais de um, ou o outro bloco também disputado):
/// "sumido ou novo ambíguo".
fn so_numa_revisao(cands: &[usize], recip: &[Vec<usize>], i: usize, r: &mut ContraGabarito) {
    match cands {
        [] => r.sumido_ou_novo_reconhecido += 1,
        [j] => {
            if recip[*j].len() > 1 {
                r.sumido_ou_novo_ambiguo += 1;
            } else if recip[*j] == [i] {
                r.casado_por_engano += 1;
            } else {
                r.sumido_ou_novo_reconhecido += 1;
            }
        }
        _ => r.sumido_ou_novo_ambiguo += 1,
    }
}

/// Um projeto sem os blocos que um bloco de cima embrulha (item 6), com os móveis apontados para
/// o de cima. `blocos_fora` diz quantos saíram da lista.
struct SemEmbrulho<'a> {
    blocos: Vec<&'a BlocoMedido>,
    projeto: Projeto,
    classes: Vec<Classe>,
    blocos_fora: usize,
    moveis_levados: usize,
}

/// Os blocos que um bloco de cima embrulha: sem triângulo próprio, com um único filho-bloco que
/// tem todos os triângulos dele. Devolve, para cada bloco absorvido, o de cima da cadeia.
pub fn embrulhos(blocos: &[BlocoMedido]) -> BTreeMap<usize, usize> {
    let por_indice: BTreeMap<usize, &BlocoMedido> = blocos.iter().map(|b| (b.indice, b)).collect();
    let mut filhos: BTreeMap<usize, Vec<usize>> = BTreeMap::new();
    for b in blocos {
        if let Some(pai) = b.pai {
            filhos.entry(pai).or_default().push(b.indice);
        }
    }
    let mut absorvido_por: BTreeMap<usize, usize> = BTreeMap::new();
    for b in blocos {
        if b.proprios != 0 {
            continue;
        }
        let Some(fs) = filhos.get(&b.indice) else {
            continue;
        };
        if fs.len() != 1 {
            continue;
        }
        let filho = por_indice[&fs[0]];
        if filho.triangulos == b.triangulos {
            absorvido_por.insert(filho.indice, b.indice);
        }
    }
    let mut topo = BTreeMap::new();
    for &filho in absorvido_por.keys() {
        let mut de_cima = absorvido_por[&filho];
        while let Some(&mais_acima) = absorvido_por.get(&de_cima) {
            de_cima = mais_acima;
        }
        topo.insert(filho, de_cima);
    }
    topo
}

/// Os móveis com os blocos de baixo de um embrulho trocados pelo de cima (`topo` mapeia cada bloco
/// absorvido ao de cima). Devolve os móveis e quantos mudaram.
fn levar_ao_topo(moveis: &[Movel], topo: &BTreeMap<usize, usize>) -> (Vec<Movel>, usize) {
    let mut levados = 0;
    let novos: Vec<Movel> = moveis
        .iter()
        .map(|mv| {
            let mut blocos: Vec<usize> = Vec::new();
            for &b in &mv.blocos {
                let x = topo.get(&b).copied().unwrap_or(b);
                if !blocos.contains(&x) {
                    blocos.push(x);
                }
            }
            if blocos != mv.blocos {
                levados += 1;
            }
            let mut novo = mv.clone();
            novo.blocos = blocos;
            novo
        })
        .collect();
    (novos, levados)
}

fn sem_embrulho<'a>(m: &Medido<'a>, medicao: &'a Medicao) -> SemEmbrulho<'a> {
    let topo = embrulhos(&medicao.blocos);
    let blocos: Vec<&BlocoMedido> = medicao
        .blocos
        .iter()
        .filter(|b| !topo.contains_key(&b.indice))
        .collect();
    let (moveis, moveis_levados) = levar_ao_topo(&m.projeto.moveis, &topo);
    let projeto = Projeto {
        arquivo: m.projeto.arquivo.clone(),
        revisao_de: m.projeto.revisao_de.clone(),
        moveis,
    };
    let classes = classes(&projeto.moveis, &m.mapa);
    SemEmbrulho {
        blocos,
        projeto,
        classes,
        blocos_fora: topo.len(),
        moveis_levados,
    }
}

fn secao_pendencias(out: &mut String, ms: &[Medido]) {
    l(out, "## Pendências");
    let mut achou = false;
    for m in ms {
        if m.medicao.is_none() {
            achou = true;
            l(
                out,
                format!("- projeto {}: não entrou ({})", m.numero, m.falha),
            );
        }
        if let Some(medicao) = m.medicao {
            for p in &medicao.pendencias {
                achou = true;
                l(out, format!("- projeto {}: {p}", m.numero));
            }
        }
    }
    if !achou {
        l(out, "Nenhuma.");
    }
    l(out, "");
}

fn secao_um(out: &mut String, ms: &[Medido]) {
    l(out, "## 1. Um móvel é um bloco?");
    l(out, "");
    l(
        out,
        "| Projeto | Móveis | Sem bloco | Compartilhado | Vários blocos | Um bloco só |",
    );
    l(out, "|---|---|---|---|---|---|");
    let mut total = [0usize; 4];
    let mut total_moveis = 0usize;
    for m in ms {
        if m.medicao.is_none() {
            l(
                out,
                format!(
                    "| {} | {} | não entrou ({}) | | | |",
                    m.rotulo(),
                    m.classes.len(),
                    m.falha
                ),
            );
            continue;
        }
        let mut conta = [0usize; 4];
        for c in &m.classes {
            if let Some(i) = indice_da_classe(*c) {
                conta[i] += 1;
            }
        }
        if !m.revisao {
            for (t, v) in total.iter_mut().zip(conta) {
                *t += v;
            }
            total_moveis += m.classes.len();
        }
        l(
            out,
            format!(
                "| {} | {} | {} | {} | {} | {} |",
                m.rotulo(),
                m.classes.len(),
                conta[0],
                conta[1],
                conta[2],
                conta[3]
            ),
        );
    }
    l(
        out,
        format!(
            "| Total | {total_moveis} | {} | {} | {} | {} |",
            total[0], total[1], total[2], total[3]
        ),
    );
    l(out, "");
    // Só os projetos que não são revisão entram no total; a revisão que não abriu tem linha à parte.
    let sem_medir: usize = ms
        .iter()
        .filter(|m| m.medicao.is_none() && !m.revisao)
        .map(|m| m.classes.len())
        .sum();
    let sem_medir_revisoes: usize = ms
        .iter()
        .filter(|m| m.medicao.is_none() && m.revisao)
        .map(|m| m.classes.len())
        .sum();
    l(
        out,
        format!("Móveis sem medir: {sem_medir} (fora das contagens acima)."),
    );
    l(
        out,
        format!("Móveis sem medir nas revisões: {sem_medir_revisoes} (fora do total)."),
    );
    l(out, "");

    let mut niveis: BTreeMap<usize, usize> = BTreeMap::new();
    for m in totais(ms) {
        for b in blocos_dos_moveis(m) {
            *niveis.entry(b.profundidade).or_insert(0) += 1;
        }
    }
    l(
        out,
        "Blocos dos móveis, por nível abaixo da raiz (o clique pega o nível 1):",
    );
    if niveis.is_empty() {
        l(out, "- sem dados");
    }
    // Contagem de blocos: em milhares a partir de mil, como as da seção 4 (item 4).
    for (nivel, n) in &niveis {
        l(out, format!("- nível {nivel}: {}", em_milhares(*n as u64)));
    }
    let soltos: u64 = totais(ms)
        .filter_map(|m| m.medicao)
        .map(|md| md.triangulos_soltos_raiz)
        .sum();
    let triangulos: u64 = totais(ms)
        .filter_map(|m| m.medicao)
        .map(|md| md.triangulos)
        .sum();
    // Só a porcentagem (item 4): a contagem exata de triângulos não sai na seção 1.
    l(
        out,
        format!(
            "Triângulos soltos nas raízes: {}",
            porcentagem(soltos, triangulos)
        ),
    );
    l(out, "");
}

/// "p%" com 1 casa, ou "sem dados" quando o total é zero (nunca NaN).
fn porcentagem(n: u64, d: u64) -> String {
    if d == 0 {
        "sem dados".to_string()
    } else {
        format!("{}%", decimal(100.0 * n as f64 / d as f64, 1))
    }
}

fn linha_faixas(nome: &str, f: &Faixas) -> String {
    format!(
        "| {nome} | {} | {} | {} | {} | {} | {} | {} |",
        f.medidos, f.ate_1, f.de_1_a_5, f.de_5_a_20, f.acima_de_20, f.maior_5, f.menor_5
    )
}

fn secao_dois(out: &mut String, ms: &[Medido]) {
    l(out, "## 2. A caixa acerta?");
    l(out, "");
    l(
        out,
        "| Projeto | Comparados | Em L | Sem cota | Com cota e sem bloco |",
    );
    l(out, "|---|---|---|---|---|");
    let mut c = Caixas::default();
    for m in ms {
        if m.medicao.is_none() {
            l(
                out,
                format!("| {} | não entrou ({}) | | | |", m.rotulo(), m.falha),
            );
            continue;
        }
        let por_projeto = analisar_caixas(m);
        l(
            out,
            format!(
                "| {} | {} | {} | {} | {} |",
                m.rotulo(),
                por_projeto.comparados,
                por_projeto.em_l,
                por_projeto.sem_cota,
                por_projeto.sem_bloco_com_cota
            ),
        );
        if !m.revisao {
            c.somar(&por_projeto);
        }
    }
    l(out, "");
    l(
        out,
        format!(
            "Comparados (sem em L, com bloco e alguma cota): {}. Em L (só contagem): {}. Sem nenhuma cota: {}. Com cota e sem bloco (fora da tabela): {}.",
            c.comparados, c.em_l, c.sem_cota, c.sem_bloco_com_cota
        ),
    );
    l(out, "");
    let nomes_dim = ["largura", "profundidade", "altura"];
    let nomes_metodo = ["retângulo mínimo", "eixos do nó"];
    for (metodo, nome_metodo) in nomes_metodo.iter().enumerate() {
        l(out, format!("### Método: {nome_metodo}"));
        l(out, "");
        l(
            out,
            "| Dimensão | Medidos | até 1 mm | de 1 a 5 mm | de 5 a 20 mm | acima de 20 mm | caixa maior (> 5 mm) | caixa menor (> 5 mm) |",
        );
        l(out, "|---|---|---|---|---|---|---|---|");
        for (dim, nome_dim) in nomes_dim.iter().enumerate() {
            l(out, linha_faixas(nome_dim, &c.tabela[metodo][dim]));
        }
        l(out, "");
    }
}

fn secao_tres(out: &mut String, ms: &[Medido]) {
    let mut total = Plano::default();
    let mut linhas_a = Vec::new();
    let mut linhas_b = Vec::new();
    for m in ms.iter() {
        let p = plano_de(m);
        if !m.revisao {
            total.somar(&p);
        }
        linhas_a.push(format!(
            "| {} | {} | {} | {} | {} | {} |",
            m.rotulo(),
            p.todos,
            p.um_so,
            p.com_cota,
            p.tres,
            p.sem_medir
        ));
        linhas_b.push(format!(
            "| {} | {} | {} | {} | {} | {} | {} |",
            m.rotulo(),
            frac(p.acerta_contrato[0], p.com_cota),
            frac(p.acerta_contrato[1], p.com_cota),
            frac(p.acerta_contrato[2], p.com_cota),
            frac(p.acerta_tres[0], p.tres),
            frac(p.acerta_tres[1], p.tres),
            frac(p.acerta_tres[2], p.tres)
        ));
    }
    l(out, "## 3. Critério do plano");
    l(out, "");
    l(
        out,
        "Denominadores (todos os móveis; sem L e com alguma cota; com as três cotas; sem medir):",
    );
    l(out, "");
    l(
        out,
        "| Projeto | Todos os móveis | Um bloco só (sobre todos) | Sem L, com cota | Com as três cotas | Sem medir |",
    );
    l(out, "|---|---|---|---|---|---|");
    for linha in &linhas_a {
        l(out, linha);
    }
    l(
        out,
        format!(
            "| Total | {} | {} | {} | {} | {} |",
            total.todos, total.um_so, total.com_cota, total.tres, total.sem_medir
        ),
    );
    l(out, "");
    l(
        out,
        "Acertos (um bloco só e todas as cotas dentro do limite):",
    );
    l(out, "");
    l(
        out,
        "| Projeto | até 1 mm | até 5 mm | até 20 mm | três cotas: até 1 mm | três cotas: até 5 mm | três cotas: até 20 mm |",
    );
    l(out, "|---|---|---|---|---|---|---|");
    for linha in &linhas_b {
        l(out, linha);
    }
    l(
        out,
        format!(
            "| Total | {} | {} | {} | {} | {} | {} |",
            frac(total.acerta_contrato[0], total.com_cota),
            frac(total.acerta_contrato[1], total.com_cota),
            frac(total.acerta_contrato[2], total.com_cota),
            frac(total.acerta_tres[0], total.tres),
            frac(total.acerta_tres[1], total.tres),
            frac(total.acerta_tres[2], total.tres)
        ),
    );
    l(out, "");
    l(
        out,
        format!(
            "Acertos de 5 mm (contrato) por número de cotas: 1 cota: {}; 2 cotas: {}; 3 cotas: {}.",
            total.cinco_por_cotas[0], total.cinco_por_cotas[1], total.cinco_por_cotas[2]
        ),
    );
    l(out, "");
    for (t, limite) in LIMITES_DO_CRITERIO_MM.iter().enumerate() {
        let marca = if *limite == LIMITE_DO_PLANO_MM {
            " (o critério do plano)"
        } else {
            ""
        };
        l(
            out,
            format!(
                "- até {limite} mm{marca}: contrato (sem L, com alguma cota) {}; com as três cotas {}",
                frac(total.acerta_contrato[t], total.com_cota),
                frac(total.acerta_tres[t], total.tres)
            ),
        );
    }
    let veredito = veredito_do_plano(total.acerta_tres[1], total.tres, total.um_so, total.todos);
    l(out, "");
    l(
        out,
        format!(
            "Veredito do plano (até 5 mm, com as três cotas, e um bloco só em pelo menos 80% de todos os móveis): {veredito}. Frações: com as três cotas {}; um bloco só sobre todos os móveis {}.",
            frac(total.acerta_tres[1], total.tres),
            frac(total.um_so, total.todos)
        ),
    );
    l(
        out,
        format!(
            "Móveis sem medir (contam como não atingidos): {}.",
            total.sem_medir
        ),
    );
    l(out, "");
}

fn secao_quatro(out: &mut String, ms: &[Medido]) {
    l(out, "## 4. As revisões se casam?");
    l(out, "");
    let pares: Vec<(usize, usize)> = ms
        .iter()
        .enumerate()
        .filter_map(|(kb, m)| {
            let original = m.projeto.revisao_de.as_ref()?;
            let ka = ms.iter().position(|q| &q.projeto.arquivo == original)?;
            Some((ka, kb))
        })
        .collect();
    if pares.is_empty() {
        l(out, "Nenhum par de revisões no gabarito.");
        l(out, "");
        return;
    }
    for (ka, kb) in pares {
        let (a, b) = (&ms[ka], &ms[kb]);
        l(
            out,
            format!("### Par: projeto {} → projeto {}", a.numero, b.numero),
        );
        l(out, "");
        let (Some(ma), Some(mb)) = (a.medicao, b.medicao) else {
            l(out, "par não medido (um dos dois projetos não entrou)");
            l(out, "");
            continue;
        };
        let sa = sem_embrulho(a, ma);
        let sb = sem_embrulho(b, mb);
        l(
            out,
            format!(
                "Cadeias de embrulho: saíram da lista {} blocos em A e {} em B; móveis levados ao bloco de cima: {} em A e {} em B.",
                em_milhares(sa.blocos_fora as u64),
                em_milhares(sb.blocos_fora as u64),
                sa.moveis_levados,
                sb.moveis_levados
            ),
        );
        l(out, "");
        l(
            out,
            "Todos os blocos (cada bloco cai em uma só coluna de cada lado; a soma dá o total):",
        );
        l(out, "");
        l(
            out,
            "| Chave | Blocos A | Sem chave A | Blocos B | Sem chave B | Casam | Ambíguos A | Ambíguos B | Só num lado A | Só num lado B | Não mútuo A | Não mútuo B |",
        );
        l(out, "|---|---|---|---|---|---|---|---|---|---|---|---|");
        let mut contra_linhas: Vec<String> = Vec::new();
        let mut grandes = (0usize, 0usize);
        for (c, nome) in CRITERIOS {
            // Candidatos uma vez por critério: a tabela e a comparação com o gabarito usam os mesmos.
            let ca = candidatos(&sa.blocos, &sb.blocos, c);
            let cb = candidatos(&sb.blocos, &sa.blocos, c);
            let r = resumo_com(&sa.blocos, &sb.blocos, &ca, &cb, c);
            if c == Criterio::DefinicaoMaisPerto {
                grandes = (r.grandes_a, r.grandes_b);
            }
            // Contagens de blocos: sempre em milhares a partir de mil (item 4).
            let m = |n: usize| em_milhares(n as u64);
            l(
                out,
                format!(
                    "| {nome} | {} | {} | {} | {} | {} | {} | {} | {} | {} | {} | {} |",
                    m(r.total_a),
                    m(r.sem_chave_a),
                    m(r.total_b),
                    m(r.sem_chave_b),
                    m(r.casam),
                    m(r.ambiguos_a),
                    m(r.ambiguos_b),
                    m(r.so_um_lado_a),
                    m(r.so_um_lado_b),
                    m(r.nao_mutuo_a),
                    m(r.nao_mutuo_b)
                ),
            );
            let g = contra_o_gabarito(
                &sa.projeto,
                &sb.projeto,
                &sa.blocos,
                &sb.blocos,
                &ca,
                &cb,
                &sa.classes,
                &sb.classes,
            );
            contra_linhas.push(format!(
                "| {nome} | {} | {} | {} | {} | {} | {} | {} | {} |",
                g.certo,
                g.errado,
                g.ambiguo,
                g.nao_casou,
                g.sumido_ou_novo_reconhecido,
                g.sumido_ou_novo_ambiguo,
                g.casado_por_engano,
                g.fora_da_comparacao
            ));
        }
        l(out, "");
        l(
            out,
            format!(
                "Blocos contados como ambíguos por definição com mais de {LIMITE_COPIAS_DA_DEFINICAO} cópias de um lado: A {}, B {}.",
                em_milhares(grandes.0 as u64),
                em_milhares(grandes.1 as u64)
            ),
        );
        l(out, "");
        l(
            out,
            "Contra o gabarito (móveis de um bloco só nas duas pontas; e os que só existem numa delas):",
        );
        l(out, "");
        l(
            out,
            "| Chave | Certo | Errado | Ambíguo | Não casou | Sumido ou novo reconhecido | Sumido ou novo ambíguo | Casado por engano | Fora da comparação |",
        );
        l(out, "|---|---|---|---|---|---|---|---|---|");
        for linha in contra_linhas {
            l(out, linha);
        }
        l(out, "");
    }
}

fn secao_cinco(out: &mut String, ms: &[Medido]) {
    l(out, "## 5. Peso");
    l(out, "");
    for m in ms {
        l(
            out,
            format!(
                "### Projeto {}{}",
                m.numero,
                if m.revisao { " (revisão)" } else { "" }
            ),
        );
        let Some(md) = m.medicao else {
            l(out, format!("- não entrou ({})", m.falha));
            l(out, "");
            continue;
        };
        l(
            out,
            format!(
                "- nós: {}; blocos: {}; profundidade máxima: {}",
                em_milhares(md.nos as u64),
                em_milhares(md.blocos.len() as u64),
                md.profundidade_max
            ),
        );
        l(
            out,
            format!(
                "- triângulos: {}; triângulos soltos nas raízes: {}",
                em_milhares(md.triangulos),
                em_milhares(md.triangulos_soltos_raiz)
            ),
        );
        l(
            out,
            format!(
                "- bytes do .skp: {}; bytes dos recursos: {}",
                bytes_legiveis(md.bytes_skp),
                bytes_legiveis(md.bytes_recursos)
            ),
        );
        l(
            out,
            format!(
                "- bytes que o .axarq ganha: {}; original também guardado: {}",
                bytes_legiveis(md.bytes_axarq),
                if md.precisa_guardar_original {
                    "sim"
                } else {
                    "não"
                }
            ),
        );
        l(
            out,
            format!(
                "- índice: {} cru, {} no zip; blocos com contorno simplificado: {}",
                bytes_legiveis(md.bytes_indice_cru),
                bytes_legiveis(md.bytes_indice_zip),
                em_milhares(md.contornos_simplificados as u64)
            ),
        );
        l(
            out,
            format!(
                "- recentrado pelo B07: {}",
                if md.recentrado { "sim" } else { "não" }
            ),
        );
        l(
            out,
            format!(
                "- tempo para preparar: {} s; medir (só da prova): {} s",
                decimal(md.segundos_preparar, 2),
                decimal(md.segundos_medir, 2)
            ),
        );
        l(
            out,
            format!(
                "- vista: {} triângulos; a vista mostra a menos: {} (por qualquer motivo); teto omitiu objetos: {}; triângulos omitidos: {}",
                em_milhares(md.vista_triangulos),
                em_milhares(md.vista_a_menos),
                if md.vista_omitiu { "sim" } else { "não" },
                em_milhares(md.vista_triangulos_omitidos)
            ),
        );
        l(
            out,
            format!(
                "- nós fora da cena limpa (ocultos, pelo achado B15 do laudo): {}",
                match md.nos_fora_da_cena_limpa {
                    Some(n) => em_milhares(n),
                    None => "sem laudo".to_string(),
                }
            ),
        );
        l(
            out,
            format!(
                "- quarentena: {} códigos, {} partes",
                md.quarentena_codigos, md.quarentena_partes
            ),
        );
        let decisoes: Vec<String> = md
            .decisoes
            .iter()
            .map(|(codigo, n)| format!("{codigo} x{n}"))
            .collect();
        if decisoes.is_empty() {
            l(out, "- decisões pedidas: nenhuma");
        } else {
            l(out, format!("- decisões pedidas: {}", decisoes.join(", ")));
        }
        l(out, "");
    }
}

/// O relatório inteiro. `aberturas[k]` é o projeto `k` do gabarito: a medição, ou a categoria.
pub fn gerar(gabarito: &Gabarito, aberturas: &[Abertura]) -> String {
    let ms = medidos(gabarito, aberturas);
    let revisoes = ms.iter().filter(|m| m.revisao).count();
    let mut out = String::new();
    l(&mut out, "# Prova B0: relatório anônimo");
    l(&mut out, "");
    l(
        &mut out,
        format!(
            "Projetos: {} ({revisoes} são revisões, fora dos totais das seções 1, 2 e 3). Número do projeto = posição no gabarito. Sem nomes, medidas de cliente ou coordenadas: só contagens, porcentagens, bytes e segundos.",
            ms.len()
        ),
    );
    l(&mut out, "");
    secao_pendencias(&mut out, &ms);
    secao_um(&mut out, &ms);
    secao_dois(&mut out, &ms);
    secao_tres(&mut out, &ms);
    secao_quatro(&mut out, &ms);
    secao_cinco(&mut out, &ms);
    out
}

#[cfg(test)]
mod testes {
    use super::*;
    use crate::gabarito::ler;
    use crate::medida::geracao::{
        Colocacao, pasta_temporaria, skp_com_marcas, skp_de_caixas, skp_peca_em_l,
    };

    #[allow(clippy::too_many_arguments)]
    fn bloco(
        indice: usize,
        ancestrais: &[usize],
        guid: &str,
        definicao: &str,
        nome: &str,
        etiqueta: &str,
        impressao: &str,
        centro: P2,
    ) -> BlocoMedido {
        bloco_3d(
            indice,
            ancestrais,
            guid,
            definicao,
            nome,
            etiqueta,
            impressao,
            [centro[0], centro[1], 350.0],
        )
    }

    /// Um bloco com o centro 3D dado (a caixa vai de z = centro - 350 a z = centro + 350).
    #[allow(clippy::too_many_arguments)]
    fn bloco_3d(
        indice: usize,
        ancestrais: &[usize],
        guid: &str,
        definicao: &str,
        nome: &str,
        etiqueta: &str,
        impressao: &str,
        centro: P3,
    ) -> BlocoMedido {
        let r = crate::medida::Retangulo {
            lado_u: 100.0,
            lado_v: 50.0,
            centro: [centro[0], centro[1]],
            u: [1.0, 0.0],
        };
        BlocoMedido {
            indice,
            // `ancestrais` vai do pai até a raiz: o pai é o primeiro.
            pai: ancestrais.first().copied(),
            profundidade: ancestrais.len(),
            ancestrais: ancestrais.to_vec(),
            nome: nome.to_string(),
            nome_gerado: false,
            definicao: definicao.to_string(),
            etiqueta: etiqueta.to_string(),
            guid: guid.to_string(),
            triangulos: 12,
            proprios: 12,
            material: None,
            contorno: vec![[0.0, 0.0]],
            minimo: r,
            eixos: r,
            z_min: centro[2] - 350.0,
            z_max: centro[2] + 350.0,
            impressao: impressao.to_string(),
        }
    }

    /// Revisão A e revisão B da tabela de casamento: um igual, um movido, um redimensionado,
    /// um novo, um sumido, e duas cópias da mesma definição em cada revisão.
    fn revisoes() -> (Vec<BlocoMedido>, Vec<BlocoMedido>) {
        let a = vec![
            bloco(1, &[], "G1", "D1", "N1", "E", "I1", [0.0, 0.0]),
            bloco(2, &[], "G2", "D2", "N2", "E", "I2", [100.0, 0.0]),
            bloco(3, &[], "G3", "D3", "N3", "E", "I3", [200.0, 0.0]),
            bloco(4, &[], "G4", "D4", "N4", "E", "I4", [300.0, 0.0]),
            bloco(5, &[], "", "DC", "", "E", "IC", [400.0, 0.0]),
            bloco(6, &[], "", "DC", "", "E", "IC", [500.0, 0.0]),
        ];
        let b = vec![
            bloco(11, &[], "G1", "D1", "N1", "E", "I1", [0.0, 0.0]),
            bloco(12, &[], "G2", "D2", "N2", "E", "I2", [150.0, 0.0]),
            bloco(13, &[], "G3", "D3", "N3", "E", "I3x", [200.0, 0.0]),
            bloco(14, &[], "G9", "D9", "N9", "E", "I9", [700.0, 0.0]),
            bloco(15, &[], "", "DC", "", "E", "IC", [400.0, 0.0]),
            bloco(16, &[], "", "DC", "", "E", "IC", [500.0, 0.0]),
        ];
        (a, b)
    }

    fn refs(v: &[BlocoMedido]) -> Vec<&BlocoMedido> {
        v.iter().collect()
    }

    /// O resumo de um critério, com os candidatos calculados aqui (como a tabela faz).
    fn resumo_de(a: &[&BlocoMedido], b: &[&BlocoMedido], c: Criterio) -> Resumo {
        let ca = candidatos(a, b, c);
        let cb = candidatos(b, a, c);
        resumo_com(a, b, &ca, &cb, c)
    }

    #[test]
    fn classes_sao_exclusivas_e_seguem_a_prioridade() {
        let blocos = [
            bloco(5, &[], "", "", "", "", "", [0.0, 0.0]),
            bloco(10, &[5], "", "", "", "", "", [0.0, 0.0]),
            bloco(20, &[1], "", "", "", "", "", [0.0, 0.0]),
            bloco(21, &[1], "", "", "", "", "", [0.0, 0.0]),
            bloco(30, &[1], "", "", "", "", "", [0.0, 0.0]),
        ];
        let mapa: BTreeMap<usize, &BlocoMedido> = blocos.iter().map(|b| (b.indice, b)).collect();
        let moveis = ler(r#"{"projetos":[{"arquivo":"x.skp","moveis":[
                {"id":"sem","blocos":[]},
                {"id":"filho","blocos":[10]},
                {"id":"varios","blocos":[20,21]},
                {"id":"um","blocos":[30]},
                {"id":"pai","blocos":[5]}
            ]}]}"#)
        .expect("gabarito de teste");
        let c = classes(&moveis.projetos[0].moveis, &mapa);
        assert_eq!(
            c,
            vec![
                Classe::SemBloco,
                Classe::Compartilhado,
                Classe::Varios,
                Classe::UmSo,
                Classe::Compartilhado
            ]
        );
    }

    #[test]
    fn mesmo_bloco_em_dois_moveis_e_compartilhado() {
        let blocos = [bloco(30, &[], "", "", "", "", "", [0.0, 0.0])];
        let mapa: BTreeMap<usize, &BlocoMedido> = blocos.iter().map(|b| (b.indice, b)).collect();
        let moveis = ler(r#"{"projetos":[{"arquivo":"x.skp","moveis":[
                {"id":"a","blocos":[30]},{"id":"b","blocos":[30]}
            ]}]}"#)
        .expect("gabarito de teste");
        assert_eq!(
            classes(&moveis.projetos[0].moveis, &mapa),
            vec![Classe::Compartilhado, Classe::Compartilhado]
        );
    }

    #[test]
    fn correspondencia_trocada_ganha_quando_e_a_de_menor_erro() {
        let m = ler(r#"{"projetos":[{"arquivo":"x.skp","moveis":[
            {"id":"m","largura":600.0,"profundidade":1200.0,"altura":null,"blocos":[]}
        ]}]}"#)
        .expect("gabarito de teste");
        let mv = &m.projetos[0].moveis[0];
        let e = erros(mv, (1200.0, 600.0), 700.0);
        assert_eq!(e.largura, Some(0.0));
        assert_eq!(e.profundidade, Some(0.0));
        assert_eq!(e.altura, None);
    }

    #[test]
    fn com_uma_so_cota_fica_a_correspondencia_de_menor_erro() {
        let m = ler(r#"{"projetos":[{"arquivo":"x.skp","moveis":[
            {"id":"m","largura":600.0,"profundidade":null,"altura":null,"blocos":[]}
        ]}]}"#)
        .expect("gabarito de teste");
        let e = erros(&m.projetos[0].moveis[0], (1200.0, 600.0), 700.0);
        assert_eq!(e.largura, Some(0.0));
        assert_eq!(e.profundidade, None);
    }

    #[test]
    fn veredito_do_plano_atinge_nao_atinge_e_sem_dados() {
        assert_eq!(veredito_do_plano(8, 10, 10, 10), "atinge 8 em 10");
        assert!(veredito_do_plano(7, 9, 9, 9).starts_with("não atinge"));
        assert_eq!(veredito_do_plano(0, 0, 0, 0), "sem dados suficientes");
        // O critério com as três cotas passa, mas um bloco só sobre todos os móveis fica abaixo de 80%.
        let v = veredito_do_plano(9, 10, 7, 10);
        assert!(
            v.starts_with("não atinge: 9 em 10") && v.contains("só 7 de 10"),
            "{v}"
        );
        assert!(!v.contains("NaN"));
    }

    #[test]
    fn bytes_e_milhares_arredondam_como_o_relatorio_pede() {
        assert_eq!(bytes_legiveis(50_000), "50 KB");
        assert_eq!(bytes_legiveis(2_500_000), "2,5 MB");
        assert_eq!(em_milhares(999), "999");
        assert_eq!(em_milhares(1234), "1,2 mil");
    }

    #[test]
    fn revisoes_casam_com_a_contagem_certa_por_chave() {
        let (a, b) = revisoes();
        let (ra, rb) = (refs(&a), refs(&b));
        let guid = resumo_de(&ra, &rb, Criterio::Guid);
        assert_eq!((guid.total_a, guid.total_b), (6, 6));
        assert_eq!((guid.sem_chave_a, guid.sem_chave_b), (2, 2));
        assert_eq!((guid.casam, guid.ambiguos_a, guid.ambiguos_b), (3, 0, 0));
        assert_eq!((guid.so_um_lado_a, guid.so_um_lado_b), (1, 1));

        let definicao = resumo_de(&ra, &rb, Criterio::Definicao);
        assert_eq!(definicao.sem_chave_a, 0);
        assert_eq!(
            (definicao.casam, definicao.ambiguos_a, definicao.ambiguos_b),
            (3, 2, 2)
        );
        assert_eq!((definicao.so_um_lado_a, definicao.so_um_lado_b), (1, 1));

        let impressao = resumo_de(&ra, &rb, Criterio::Impressao);
        assert_eq!((impressao.casam, impressao.ambiguos_a), (2, 2));
        assert_eq!((impressao.so_um_lado_a, impressao.so_um_lado_b), (2, 2));

        let posicao = resumo_de(&ra, &rb, Criterio::Posicao);
        assert_eq!((posicao.casam, posicao.ambiguos_a), (4, 0));
        assert_eq!((posicao.so_um_lado_a, posicao.so_um_lado_b), (2, 2));

        let ip = resumo_de(&ra, &rb, Criterio::ImpressaoPosicao);
        assert_eq!((ip.casam, ip.ambiguos_a), (3, 0));
        assert_eq!((ip.so_um_lado_a, ip.so_um_lado_b), (3, 3));
    }

    #[test]
    fn contra_o_gabarito_separa_certo_errado_e_sumido_novo() {
        let (a, b) = revisoes();
        let (ra, rb) = (refs(&a), refs(&b));
        let ga = ler(r#"{"projetos":[{"arquivo":"a.skp","moveis":[
            {"id":"m1","blocos":[1]},{"id":"m2","blocos":[2]},{"id":"m3","blocos":[3]},
            {"id":"m4","blocos":[4]},{"id":"m5","blocos":[5]},{"id":"m6","blocos":[6]}
        ]}]}"#)
        .expect("a");
        let gb = ler(
            r#"{"projetos":[{"arquivo":"b.skp","revisao_de":"a.skp","moveis":[
            {"id":"m1","blocos":[11]},{"id":"m2","blocos":[12]},{"id":"m3","blocos":[13]},
            {"id":"m5","blocos":[15]},{"id":"m6","blocos":[16]},{"id":"m9","blocos":[14]}
        ]}]}"#,
        )
        .expect("b");
        let mapa_a: BTreeMap<usize, &BlocoMedido> = a.iter().map(|x| (x.indice, x)).collect();
        let mapa_b: BTreeMap<usize, &BlocoMedido> = b.iter().map(|x| (x.indice, x)).collect();
        let ca_cls = classes(&ga.projetos[0].moveis, &mapa_a);
        let cb_cls = classes(&gb.projetos[0].moveis, &mapa_b);
        let ca = candidatos(&ra, &rb, Criterio::Guid);
        let cb = candidatos(&rb, &ra, Criterio::Guid);
        let g = contra_o_gabarito(
            &ga.projetos[0],
            &gb.projetos[0],
            &ra,
            &rb,
            &ca,
            &cb,
            &ca_cls,
            &cb_cls,
        );
        assert_eq!(g.certo, 3, "m1, m2, m3 casam certo pelo guid");
        assert_eq!(g.nao_casou, 2, "m5 e m6 não têm guid");
        assert_eq!(g.sumido_ou_novo_reconhecido, 2, "m4 sumido e m9 novo");
        assert_eq!(g.casado_por_engano, 0);

        // O móvel m2 some do gabarito de B, mas o guid dele ainda casa: casado por engano.
        let gb2 = ler(
            r#"{"projetos":[{"arquivo":"b.skp","revisao_de":"a.skp","moveis":[
            {"id":"m1","blocos":[11]},{"id":"m3","blocos":[13]}
        ]}]}"#,
        )
        .expect("b2");
        let g2 = contra_o_gabarito(
            &ga.projetos[0],
            &gb2.projetos[0],
            &ra,
            &rb,
            &ca,
            &cb,
            &ca_cls,
            &classes(&gb2.projetos[0].moveis, &mapa_b),
        );
        assert_eq!(
            g2.casado_por_engano, 1,
            "m2 casou com um bloco que não é dele"
        );
    }

    #[test]
    fn movel_so_numa_revisao_com_dois_candidatos_e_sumido_ou_novo_ambiguo() {
        let a = vec![bloco(1, &[], "G9", "D", "N", "E", "I", [0.0, 0.0])];
        let b = vec![
            bloco(11, &[], "G9", "D", "N", "E", "I", [0.0, 0.0]),
            bloco(12, &[], "G9", "D", "N", "E", "I", [0.0, 0.0]),
        ];
        let ga = ler(r#"{"projetos":[{"arquivo":"a.skp","moveis":[{"id":"x","blocos":[1]}]}]}"#)
            .expect("a");
        let gb = ler(r#"{"projetos":[{"arquivo":"b.skp","revisao_de":"a.skp","moveis":[]}]}"#)
            .expect("b");
        let (ra, rb) = (refs(&a), refs(&b));
        let mapa_a: BTreeMap<usize, &BlocoMedido> = a.iter().map(|x| (x.indice, x)).collect();
        let ca_cls = classes(&ga.projetos[0].moveis, &mapa_a);
        let ca = candidatos(&ra, &rb, Criterio::Guid);
        let cb = candidatos(&rb, &ra, Criterio::Guid);
        let g = contra_o_gabarito(
            &ga.projetos[0],
            &gb.projetos[0],
            &ra,
            &rb,
            &ca,
            &cb,
            &ca_cls,
            &[],
        );
        assert_eq!(g.sumido_ou_novo_ambiguo, 1, "dois candidatos: ambíguo");
        assert_eq!(g.sumido_ou_novo_reconhecido, 0);
        assert_eq!(g.casado_por_engano, 0);
    }

    #[test]
    fn caixa_do_movel_com_dois_blocos_mede_o_contorno_de_todos_juntos() {
        let mut a = bloco(1, &[], "", "", "", "", "", [0.0, 0.0]);
        a.contorno = vec![[0.0, 0.0], [600.0, 0.0], [600.0, 300.0], [0.0, 300.0]];
        a.z_min = 0.0;
        a.z_max = 700.0;
        let mut b = bloco(2, &[], "", "", "", "", "", [0.0, 0.0]);
        b.contorno = vec![[600.0, 0.0], [1200.0, 0.0], [1200.0, 300.0], [600.0, 300.0]];
        b.z_min = 0.0;
        b.z_max = 700.0;
        let c = caixa_do_movel(&[&a, &b]);
        assert!((c.minimo.0 - 1200.0).abs() < 1e-6);
        assert!((c.minimo.1 - 300.0).abs() < 1e-6);
        assert!((c.altura - 700.0).abs() < 1e-6);
    }

    #[test]
    fn faixas_sao_exclusivas_e_marcam_o_lado() {
        let mut f = Faixas::default();
        for e in [0.5, -1.0, 3.0, -5.0, 12.0, 25.0, -30.0] {
            f.somar(e);
        }
        assert_eq!(
            (f.ate_1, f.de_1_a_5, f.de_5_a_20, f.acima_de_20),
            (2, 2, 1, 2)
        );
        assert_eq!((f.maior_5, f.menor_5), (2, 1));
    }

    #[test]
    fn gerar_sem_projetos_nao_imprime_nan() {
        let g = ler(r#"{"projetos":[]}"#).expect("vazio");
        let texto = gerar(&g, &[]);
        assert!(!texto.contains("NaN"), "{texto}");
        assert!(texto.contains("sem dados"), "{texto}");
    }

    #[test]
    fn embrulho_de_grupo_que_embrulha_grupo_conta_um_bloco_so() {
        // G1 (de cima) não tem faces; G2 é o único filho-bloco dele; B é o único filho de G2.
        let g1 = {
            let mut x = bloco_3d(1, &[], "", "", "", "", "", [0.0, 0.0, 350.0]);
            x.triangulos = 12;
            x.proprios = 0;
            x
        };
        let g2 = {
            let mut x = bloco_3d(2, &[1], "", "", "", "", "", [0.0, 0.0, 350.0]);
            x.proprios = 0;
            x
        };
        let b = bloco_3d(3, &[2, 1], "", "", "", "", "", [0.0, 0.0, 350.0]);
        let blocos = vec![g1, g2, b];
        let topo = embrulhos(&blocos);
        assert_eq!(topo.len(), 2, "G2 e B saem da lista");
        // Sobra só o de cima, e ele não fica ambíguo consigo mesmo.
        let restantes: Vec<&BlocoMedido> = blocos
            .iter()
            .filter(|x| !topo.contains_key(&x.indice))
            .collect();
        assert_eq!(restantes.len(), 1, "um bloco só");
        let r = resumo_de(&restantes, &restantes, Criterio::Posicao);
        assert_eq!(
            r.ambiguos_a, 0,
            "o grupo que embrulha grupo não fica ambíguo"
        );
        assert_eq!(topo.get(&2), Some(&1));
        assert_eq!(topo.get(&3), Some(&1), "o de baixo leva ao de cima");
    }

    #[test]
    fn posicao_3d_casa_aereo_sobre_balcao_e_nao_casa_o_que_sobe_200() {
        // Balcão e aéreo no mesmo lugar em planta; o aéreo fica 1400 mm acima.
        let a1 = bloco_3d(1, &[], "", "", "", "", "", [0.0, 0.0, 350.0]);
        let a2 = bloco_3d(2, &[], "", "", "", "", "", [0.0, 0.0, 1750.0]);
        let b1 = bloco_3d(11, &[], "", "", "", "", "", [0.0, 0.0, 350.0]);
        let b2 = bloco_3d(12, &[], "", "", "", "", "", [0.0, 0.0, 1750.0]);
        let (ra, rb) = (vec![&a1, &a2], vec![&b1, &b2]);
        let r = resumo_de(&ra, &rb, Criterio::Posicao);
        assert_eq!((r.casam, r.ambiguos_a), (2, 0), "cada um casa com o seu");

        let b2_subiu = bloco_3d(12, &[], "", "", "", "", "", [0.0, 0.0, 1950.0]);
        let rb2 = vec![&b1, &b2_subiu];
        let r2 = resumo_de(&ra, &rb2, Criterio::Posicao);
        assert_eq!(r2.casam, 1, "o aéreo que subiu 200 mm não casa por posição");
        assert_eq!(r2.so_um_lado_a, 1);
        assert_eq!(r2.so_um_lado_b, 1);
    }

    #[test]
    fn posicao_vizinho_na_borda_da_celula_casa_ate_1_mm() {
        let a = bloco_3d(1, &[], "", "", "", "", "", [0.999, 0.0, 350.0]);
        let b = bloco_3d(2, &[], "", "", "", "", "", [1.001, 0.0, 350.0]);
        assert_eq!(candidatos(&[&a], &[&b], Criterio::Posicao), vec![vec![0]]);
        let longe = bloco_3d(3, &[], "", "", "", "", "", [1.5, 0.0, 350.0]);
        let a0 = bloco_3d(4, &[], "", "", "", "", "", [0.0, 0.0, 350.0]);
        assert_eq!(
            candidatos(&[&a0], &[&longe], Criterio::Posicao),
            vec![Vec::<usize>::new()]
        );
    }

    #[test]
    fn dezenas_de_milhares_de_copias_da_mesma_chave_terminam() {
        let a: Vec<BlocoMedido> = (0..20_000)
            .map(|i| bloco(i + 1, &[], "G", "D", "N", "E", "I", [0.0, 0.0]))
            .collect();
        let b: Vec<BlocoMedido> = (0..20_000)
            .map(|i| bloco(i + 100_000, &[], "G", "D", "N", "E", "I", [0.0, 0.0]))
            .collect();
        let (ra, rb) = (refs(&a), refs(&b));
        for (c, nome) in CRITERIOS {
            let r = resumo_de(&ra, &rb, c);
            assert_eq!(r.ambiguos_a, 20_000, "{nome}: todos ambíguos de A");
            assert_eq!(r.ambiguos_b, 20_000, "{nome}: todos ambíguos de B");
            assert_eq!(r.casam, 0, "{nome}: nenhum par único");
        }
    }

    #[test]
    fn definicao_mais_perto_casa_par_mutuo_e_empate_exato_e_ambiguo() {
        let a = vec![
            bloco_3d(1, &[], "", "X", "", "", "", [0.0, 0.0, 350.0]),
            bloco_3d(2, &[], "", "X", "", "", "", [10.0, 0.0, 350.0]),
        ];
        let b = vec![
            bloco_3d(11, &[], "", "X", "", "", "", [0.5, 0.0, 350.0]),
            bloco_3d(12, &[], "", "X", "", "", "", [9.5, 0.0, 350.0]),
        ];
        let r = resumo_de(&refs(&a), &refs(&b), Criterio::DefinicaoMaisPerto);
        assert_eq!((r.casam, r.ambiguos_a, r.ambiguos_b), (2, 0, 0));

        let a2 = vec![bloco_3d(1, &[], "", "X", "", "", "", [0.0, 0.0, 350.0])];
        let b2 = vec![
            bloco_3d(11, &[], "", "X", "", "", "", [1.0, 0.0, 350.0]),
            bloco_3d(12, &[], "", "X", "", "", "", [-1.0, 0.0, 350.0]),
        ];
        let r2 = resumo_de(&refs(&a2), &refs(&b2), Criterio::DefinicaoMaisPerto);
        assert_eq!(
            (r2.ambiguos_a, r2.ambiguos_b, r2.casam),
            (1, 2, 0),
            "empate exato"
        );
    }

    #[test]
    fn definicao_com_mais_de_2000_copias_conta_como_ambigua_e_diz_quantas() {
        let a: Vec<BlocoMedido> = (0..2001)
            .map(|i| {
                bloco_3d(
                    i + 1,
                    &[],
                    "",
                    "GRANDE",
                    "",
                    "",
                    "",
                    [i as f64 * 10.0, 0.0, 350.0],
                )
            })
            .collect();
        let b = vec![bloco_3d(
            9001,
            &[],
            "",
            "GRANDE",
            "",
            "",
            "",
            [0.0, 0.0, 350.0],
        )];
        let r = resumo_de(&refs(&a), &refs(&b), Criterio::DefinicaoMaisPerto);
        assert_eq!(r.grandes_a, 2001);
        assert_eq!(r.ambiguos_a, 2001);
        assert_eq!(r.grandes_b, 1, "o único do outro lado também fica ambíguo");
        assert_eq!(r.casam, 0);
    }

    #[test]
    fn anonimato_do_relatorio_nao_traz_marca_numero_do_cliente_nem_centro() {
        let pasta = pasta_temporaria("anonimato");
        let bytes = skp_de_caixas(
            &[(
                "SEGREDO-definicao",
                [1237.0, 583.0, 691.0],
                Colocacao {
                    origem_mm: [4321.0, 765.0, 0.0],
                    ..Colocacao::na_origem()
                },
            )],
            false,
        );
        std::fs::write(pasta.join("SEGREDO-arquivo.skp"), &bytes).expect("gravar o .skp");
        let medido = medida::medir_projeto(&bytes, "projeto-1.skp").expect("medir");
        let indice = medido.blocos[0].indice;
        let texto = format!(
            r#"{{"projetos":[{{"arquivo":"SEGREDO-arquivo.skp","moveis":[
                {{"id":"SEGREDO-m1","largura":1234.5,"profundidade":600.0,"altura":700.0,"blocos":[{indice}]}}
            ]}}]}}"#
        );
        let gabarito = ler(&texto).expect("gabarito de teste");
        let preparado = preparar_e_gerar(&pasta, &gabarito).expect("relatório");
        let _ = std::fs::remove_dir_all(&pasta);
        assert_eq!(preparado.abriram, 1);
        for proibido in [
            "SEGREDO", "1234", "1235", "1237", "583", "691", "4321", "4939",
        ] {
            assert!(
                !preparado.relatorio.contains(proibido),
                "{proibido}: {}",
                preparado.relatorio
            );
        }
        assert!(preparado.relatorio.contains("Projeto 1"));
    }

    #[test]
    fn projeto_corrompido_de_nome_marcado_nao_derruba_e_nao_ecoa_o_nome() {
        let pasta = pasta_temporaria("corrompido");
        std::fs::write(
            pasta.join("SEGREDO-x.skp"),
            b"SEGREDO lixo que nao e modelo",
        )
        .expect("gravar");
        let texto = r#"{"projetos":[{"arquivo":"SEGREDO-x.skp","moveis":[
            {"id":"SEGREDO-m1","largura":1234.5,"profundidade":null,"altura":null,"blocos":[]}
        ]}]}"#;
        let gabarito = ler(texto).expect("gabarito");
        let preparado = preparar_e_gerar(&pasta, &gabarito).expect("o relatório sai mesmo assim");
        let _ = std::fs::remove_dir_all(&pasta);
        assert_eq!(preparado.abriram, 0);
        assert!(
            preparado.relatorio.contains("não entrou ("),
            "{}",
            preparado.relatorio
        );
        assert!(
            !preparado.relatorio.contains("SEGREDO"),
            "{}",
            preparado.relatorio
        );
        assert!(
            !preparado.relatorio.contains("1234"),
            "{}",
            preparado.relatorio
        );
    }

    /// Gabarito de um par em que a revisão não abre: a seção 4 diz "par não medido".
    #[test]
    fn par_com_um_lado_que_nao_abriu_e_par_nao_medido() {
        let pasta = pasta_temporaria("par");
        let bytes = skp_de_caixas(
            &[("Caixa", [600.0, 600.0, 600.0], Colocacao::na_origem())],
            false,
        );
        std::fs::write(pasta.join("a.skp"), &bytes).expect("gravar");
        std::fs::write(pasta.join("b-rev.skp"), b"lixo").expect("gravar");
        let texto = r#"{"projetos":[
            {"arquivo":"a.skp","moveis":[{"id":"m1","largura":600.0,"profundidade":600.0,"altura":600.0,"blocos":[1]}]},
            {"arquivo":"b-rev.skp","revisao_de":"a.skp","moveis":[]}
        ]}"#;
        let gabarito = ler(texto).expect("gabarito");
        let preparado = preparar_e_gerar(&pasta, &gabarito).expect("relatório");
        let _ = std::fs::remove_dir_all(&pasta);
        assert!(
            preparado.relatorio.contains("par não medido"),
            "{}",
            preparado.relatorio
        );
    }

    /// Ponta a ponta das seções 1, 2 e 3: um .skp gerado com cada caso (certo, erro de 12 mm, em L,
    /// sem bloco, compartilhado, uma cota só, sem cota), um arquivo corrompido e uma revisão.
    #[test]
    fn ponta_a_ponta_das_secoes_1_2_e_3_com_linhas_exatas() {
        let pasta = pasta_temporaria("ponta-a-ponta");
        let a = skp_de_caixas(
            &[
                ("Certo", [1000.0, 500.0, 700.0], Colocacao::na_origem()),
                (
                    "Erro",
                    [1200.0, 600.0, 700.0],
                    Colocacao {
                        origem_mm: [2000.0, 0.0, 0.0],
                        ..Colocacao::na_origem()
                    },
                ),
                (
                    "SemCota",
                    [300.0, 300.0, 300.0],
                    Colocacao {
                        origem_mm: [4000.0, 0.0, 0.0],
                        ..Colocacao::na_origem()
                    },
                ),
                (
                    "UmaCota",
                    [1200.0, 600.0, 700.0],
                    Colocacao {
                        origem_mm: [6000.0, 0.0, 0.0],
                        ..Colocacao::na_origem()
                    },
                ),
            ],
            false,
        );
        let indice_de = |bytes: &[u8], definicao: &str| -> usize {
            medida::medir_projeto(bytes, "projeto-1.skp")
                .expect("medir")
                .blocos
                .iter()
                .find(|b| b.definicao == definicao)
                .expect("bloco da definição")
                .indice
        };
        let (ic, ie, is, iu) = (
            indice_de(&a, "Certo"),
            indice_de(&a, "Erro"),
            indice_de(&a, "SemCota"),
            indice_de(&a, "UmaCota"),
        );
        let l_em_l = skp_peca_em_l(true, false);
        let ip = medida::medir_projeto(&l_em_l, "projeto-2.skp")
            .expect("medir a peça em L")
            .blocos
            .iter()
            .find(|b| b.profundidade == 1)
            .expect("a peça")
            .indice;
        std::fs::write(pasta.join("a.skp"), &a).expect("gravar");
        std::fs::write(pasta.join("l.skp"), &l_em_l).expect("gravar");
        std::fs::write(pasta.join("corrompido.skp"), b"isto nao e um modelo").expect("gravar");
        std::fs::write(pasta.join("a-rev.skp"), &a).expect("gravar");
        let moveis_de_a = format!(
            r#"[
                {{"id":"certo","largura":1000.0,"profundidade":500.0,"altura":700.0,"blocos":[{ic}]}},
                {{"id":"erro","largura":1188.0,"profundidade":600.0,"altura":700.0,"blocos":[{ie}]}},
                {{"id":"sem-bloco","largura":500.0,"profundidade":null,"altura":null,"blocos":[]}},
                {{"id":"compartilhado","largura":1000.0,"profundidade":500.0,"altura":700.0,"blocos":[{ic}]}},
                {{"id":"uma-cota","largura":600.0,"profundidade":null,"altura":null,"blocos":[{iu}]}},
                {{"id":"sem-cota","largura":null,"profundidade":null,"altura":null,"blocos":[{is}]}}
            ]"#
        );
        let texto = format!(
            r#"{{"projetos":[
                {{"arquivo":"a.skp","moveis":{moveis_de_a}}},
                {{"arquivo":"l.skp","moveis":[{{"id":"em-l","largura":null,"profundidade":null,"altura":null,"em_l":true,"blocos":[{ip}]}}]}},
                {{"arquivo":"corrompido.skp","moveis":[{{"id":"x","largura":100.0,"profundidade":null,"altura":null,"blocos":[]}}]}},
                {{"arquivo":"a-rev.skp","revisao_de":"a.skp","moveis":{moveis_de_a}}}
            ]}}"#
        );
        let gabarito = ler(&texto).expect("gabarito de teste");
        let preparado = preparar_e_gerar(&pasta, &gabarito).expect("relatório");
        let _ = std::fs::remove_dir_all(&pasta);
        let r = preparado.relatorio;
        assert_eq!(
            preparado.abriram, 3,
            "a, l e a revisão abrem; o corrompido não"
        );

        // Seção 1: o projeto 1 tem 1 sem bloco, 2 compartilhados e 3 de um bloco só; a revisão
        // aparece à parte e não entra no total.
        assert!(r.contains("| 1 | 6 | 1 | 2 | 0 | 3 |"), "{r}");
        assert!(
            r.contains("| 4 (revisão, fora do total) | 6 | 1 | 2 | 0 | 3 |"),
            "{r}"
        );
        assert!(r.contains("| Total | 7 | 1 | 2 | 0 | 4 |"), "{r}");
        assert!(r.contains("| 3 | 1 | não entrou ("), "{r}");
        assert!(r.contains("Móveis sem medir: 1"), "{r}");
        assert!(r.contains("- nível 1: 5"), "{r}");

        // Seção 2: quatro comparados no projeto 1; o móvel em L só conta como em L.
        assert!(r.contains("| 1 | 4 | 0 | 1 | 1 |"), "{r}");
        assert!(r.contains("| 2 | 0 | 1 | 0 | 0 |"), "{r}");
        assert!(
            r.contains("| 4 (revisão, fora do total) | 4 | 0 | 1 | 1 |"),
            "{r}"
        );
        assert!(
            r.contains("Comparados (sem em L, com bloco e alguma cota): 4. Em L (só contagem): 1. Sem nenhuma cota: 1. Com cota e sem bloco (fora da tabela): 1."),
            "{r}"
        );
        assert!(r.contains("| largura | 4 | 3 | 0 | 1 | 0 | 1 | 0 |"), "{r}");
        assert!(
            r.contains("| profundidade | 3 | 3 | 0 | 0 | 0 | 0 | 0 |"),
            "{r}"
        );

        // Seção 3: o erro de 12 mm entra, o de 20 mm acerta; a linha de veredito tem as duas frações.
        assert!(r.contains("| 1 | 6 | 3 | 5 | 3 | 0 |"), "{r}");
        assert!(r.contains("| 3 | 1 | 0 | 1 | 0 | 1 |"), "{r}");
        assert!(r.contains("| 1 | 1 de 5 (20,0%) | 1 de 5 (20,0%) | 2 de 5 (40,0%) | 0 de 3 (0,0%) | 0 de 3 (0,0%) | 1 de 3 (33,3%) |"), "{r}");
        assert!(
            r.contains(
                "Acertos de 5 mm (contrato) por número de cotas: 1 cota: 1; 2 cotas: 0; 3 cotas: 0."
            ),
            "{r}"
        );
        assert!(r.contains("não atinge (0 em 3)"), "{r}");
        assert!(
            r.contains("um bloco só sobre todos os móveis 4 de 8 (50,0%)"),
            "{r}"
        );
        assert!(
            r.contains("Móveis sem medir (contam como não atingidos): 1."),
            "{r}"
        );
        assert!(r.contains("### Par: projeto 1 → projeto 4"), "{r}");
        assert!(r.contains("- projeto 3: não entrou (abrir: "), "{r}");
    }

    /// Um par de revisões com o mesmo bloco no mesmo lugar: uma recentrada pelo B07 (tem uma peça
    /// a 10 km) e outra não. Casa por posição, porque o deslocamento volta nas medidas.
    #[test]
    fn par_com_uma_recentrada_pelo_b07_e_outra_nao_casa_por_posicao() {
        let no_lugar = Colocacao {
            origem_mm: [600.0, 300.0, 0.0],
            ..Colocacao::na_origem()
        };
        // O B07 olha o centro da caixa envolvente da cena: a peça a 30 km puxa esse centro
        // para além de 10 km, e só então a cena é recentrada.
        let longe = Colocacao {
            origem_mm: [30_000_000.0, 2_000_000.0, 0.0],
            ..Colocacao::na_origem()
        };
        let rev1 = skp_de_caixas(
            &[("Caixa rev", [1200.0, 600.0, 700.0], no_lugar.clone())],
            false,
        );
        let rev2 = skp_de_caixas(
            &[
                ("Caixa rev", [1200.0, 600.0, 700.0], no_lugar),
                ("Longe", [400.0, 400.0, 400.0], longe),
            ],
            false,
        );
        let m1 = medida::medir_projeto(&rev1, "projeto-1.skp").expect("medir a revisão 1");
        let m2 = medida::medir_projeto(&rev2, "projeto-2.skp").expect("medir a revisão 2");
        assert_eq!(
            (m1.recentrado, m2.recentrado),
            (false, true),
            "só a revisão com a peça a 10 km recentra"
        );
        let a = m1
            .blocos
            .iter()
            .find(|b| b.definicao == "Caixa rev")
            .expect("caixa na revisão 1");
        let b = m2
            .blocos
            .iter()
            .find(|b| b.definicao == "Caixa rev")
            .expect("caixa na revisão 2");
        for (p, q) in a.centro_3d().iter().zip(b.centro_3d()) {
            assert!(
                (p - q).abs() < 0.05,
                "centros iguais depois de devolver o B07: {p} e {q}"
            );
        }
        assert_eq!(
            candidatos(&[a], &[b], Criterio::Posicao),
            vec![vec![0]],
            "casa por posição"
        );
    }

    #[test]
    fn caixa_de_zero_denominador_nao_imprime_nan_no_peso() {
        assert_eq!(frac(0, 0), "sem dados");
        assert_eq!(frac(1, 4), "1 de 4 (25,0%)");
    }

    /// Definição X: em A, m1 no 0 e m2 em 1000 mm; em B, só m1, em 900 mm (correções-2, item 1).
    /// Com "definição + mais perto", o bloco de B quer o de A de 1000 mm, e o de A de 0 mm quer o
    /// de B: o de 0 mm não é par mútuo; o de 1000 mm é.
    fn exemplo_do_par_mutuo() -> (Vec<BlocoMedido>, Vec<BlocoMedido>, Gabarito, Gabarito) {
        let a = vec![
            bloco_3d(1, &[], "", "X", "", "", "", [0.0, 0.0, 350.0]),
            bloco_3d(2, &[], "", "X", "", "", "", [1000.0, 0.0, 350.0]),
        ];
        let b = vec![bloco_3d(11, &[], "", "X", "", "", "", [900.0, 0.0, 350.0])];
        let ga = ler(r#"{"projetos":[{"arquivo":"a.skp","moveis":[
            {"id":"m1","blocos":[1]},{"id":"m2","blocos":[2]}
        ]}]}"#)
        .expect("a");
        let gb = ler(
            r#"{"projetos":[{"arquivo":"b.skp","revisao_de":"a.skp","moveis":[
            {"id":"m1","blocos":[11]}
        ]}]}"#,
        )
        .expect("b");
        (a, b, ga, gb)
    }

    #[test]
    fn par_mutuo_candidato_sem_reciprocidade_nao_casa_e_o_outro_casa_por_engano() {
        let (a, b, ga, gb) = exemplo_do_par_mutuo();
        let (ra, rb) = (refs(&a), refs(&b));
        let ca = candidatos(&ra, &rb, Criterio::DefinicaoMaisPerto);
        let cb = candidatos(&rb, &ra, Criterio::DefinicaoMaisPerto);
        assert_eq!(ca, vec![vec![0], vec![0]], "os dois de A querem o de B");
        assert_eq!(cb, vec![vec![1]], "o de B quer o de 1000 mm");
        let mapa_a: BTreeMap<usize, &BlocoMedido> = a.iter().map(|x| (x.indice, x)).collect();
        let mapa_b: BTreeMap<usize, &BlocoMedido> = b.iter().map(|x| (x.indice, x)).collect();
        let cls_a = classes(&ga.projetos[0].moveis, &mapa_a);
        let cls_b = classes(&gb.projetos[0].moveis, &mapa_b);
        let g = contra_o_gabarito(
            &ga.projetos[0],
            &gb.projetos[0],
            &ra,
            &rb,
            &ca,
            &cb,
            &cls_a,
            &cls_b,
        );
        assert_eq!(
            g.nao_casou, 1,
            "m1 (0 mm): candidato único sem reciprocidade"
        );
        assert_eq!((g.certo, g.errado), (0, 0), "m1 não casa certo nem errado");
        assert_eq!(
            g.casado_por_engano, 1,
            "m2 (1000 mm): par mútuo com o bloco de B"
        );
    }

    #[test]
    fn soma_das_colunas_bate_o_total_dos_dois_lados_em_todas_as_chaves() {
        let (a, b) = revisoes();
        let (x, y, _, _) = exemplo_do_par_mutuo();
        for (lado_a, lado_b) in [(&a, &b), (&x, &y)] {
            let (ra, rb) = (refs(lado_a), refs(lado_b));
            for (c, nome) in CRITERIOS {
                let r = resumo_de(&ra, &rb, c);
                assert_eq!(r.soma_a(), r.total_a, "{nome}: a soma do lado A");
                assert_eq!(r.soma_b(), r.total_b, "{nome}: a soma do lado B");
            }
        }
        let (ra, rb) = (refs(&x), refs(&y));
        let r = resumo_de(&ra, &rb, Criterio::DefinicaoMaisPerto);
        assert_eq!(
            (r.casam, r.nao_mutuo_a, r.nao_mutuo_b),
            (1, 1, 0),
            "um par mútuo; o bloco de 0 mm é não mútuo do lado A"
        );
    }

    #[test]
    fn cota_de_1205_contra_1200_acerta_5_mm_e_1205_02_nao() {
        let mv = ler(r#"{"projetos":[{"arquivo":"x.skp","moveis":[
            {"id":"m","largura":1200.0,"profundidade":600.0,"altura":700.0,"blocos":[]}
        ]}]}"#)
        .expect("gabarito")
        .projetos[0]
            .moveis[0]
            .clone();
        for (largura, acerta) in [(1205.0, true), (1205.02, false)] {
            let skp = skp_de_caixas(
                &[("Caixa", [largura, 600.0, 700.0], Colocacao::na_origem())],
                false,
            );
            let medido = medida::medir_projeto(&skp, "projeto-1.skp").expect("medir");
            let caixa = medido
                .blocos
                .iter()
                .find(|b| b.profundidade == 1)
                .expect("a caixa");
            let e = erros(
                &mv,
                (caixa.minimo.lado_u, caixa.minimo.lado_v),
                caixa.altura(),
            );
            assert_eq!(dentro_de(e, 5.0), acerta, "{largura} contra 1200: {e:?}");
            let mut faixas = Faixas::default();
            faixas.somar(e.largura.expect("largura cotada"));
            if acerta {
                assert_eq!((faixas.de_1_a_5, faixas.maior_5), (1, 0), "{e:?}");
            } else {
                assert_eq!((faixas.de_5_a_20, faixas.maior_5), (1, 1), "{e:?}");
            }
        }
    }

    #[test]
    fn faixas_arredondam_a_centesimo_antes_de_comparar() {
        let mut f = Faixas::default();
        f.somar(5.000_000_4);
        assert_eq!((f.de_1_a_5, f.de_5_a_20, f.maior_5), (1, 0, 0));
    }

    #[test]
    fn contagens_de_mais_de_mil_nao_saem_exatas() {
        // 1001 caixas: 1001 blocos, 12012 triângulos. Nenhum número exato deles sai no relatório.
        let nomes: Vec<String> = (0..1001).map(|i| format!("Caixa {i}")).collect();
        let caixas: Vec<(&str, [f64; 3], Colocacao)> = nomes
            .iter()
            .enumerate()
            .map(|(i, nome)| {
                (
                    nome.as_str(),
                    [600.0, 300.0, 700.0],
                    Colocacao {
                        origem_mm: [i as f64 * 1000.0, 0.0, 0.0],
                        ..Colocacao::na_origem()
                    },
                )
            })
            .collect();
        let bytes = skp_de_caixas(&caixas, false);
        let a = medida::medir_projeto(&bytes, "projeto-1.skp").expect("medir a");
        let b = medida::medir_projeto(&bytes, "projeto-2.skp").expect("medir a revisão");
        assert_eq!(a.blocos.len(), 1001, "o teste supõe 1001 blocos");
        let g = ler(r#"{"projetos":[
            {"arquivo":"a.skp","moveis":[]},
            {"arquivo":"a-rev.skp","revisao_de":"a.skp","moveis":[]}
        ]}"#)
        .expect("gabarito");
        let r = gerar(&g, &[Ok(a), Ok(b)]);
        assert!(r.contains("1,0 mil"), "{r}");
        assert!(r.contains("Triângulos soltos nas raízes: 0,0%"), "{r}");
        for exato in ["1001", "12012", "| 1001 |"] {
            assert!(!r.contains(exato), "{exato} não deve sair exato: {r}");
        }
    }

    #[test]
    fn revisao_corrompida_fica_a_parte_do_total_de_moveis_sem_medir() {
        // A original abre; a revisão é lixo (não é um .skp). O relatório segue e separa as contas.
        let pasta = pasta_temporaria("revisao-corrompida");
        std::fs::write(
            pasta.join("a.skp"),
            skp_de_caixas(
                &[("Caixa", [1200.0, 600.0, 700.0], Colocacao::na_origem())],
                false,
            ),
        )
        .expect("gravar a original");
        std::fs::write(pasta.join("a-rev.skp"), b"lixo que nao e modelo").expect("gravar");
        let g = ler(
            r#"{"projetos":[
            {"arquivo":"a.skp","moveis":[{"id":"m1","largura":1200.0,"profundidade":600.0,"altura":700.0,"blocos":[]}]},
            {"arquivo":"a-rev.skp","revisao_de":"a.skp","moveis":[
                {"id":"m1","blocos":[]},{"id":"m2","blocos":[]},{"id":"m3","blocos":[]}
            ]}
        ]}"#,
        )
        .expect("gabarito");
        let preparado = preparar_e_gerar(&pasta, &g).expect("o relatório sai mesmo assim");
        let _ = std::fs::remove_dir_all(&pasta);
        assert_eq!(preparado.abriram, 1);
        let r = preparado.relatorio;
        assert!(
            r.contains("Móveis sem medir: 0 (fora das contagens acima)."),
            "{r}"
        );
        assert!(
            r.contains("Móveis sem medir nas revisões: 3 (fora do total)."),
            "{r}"
        );
    }

    #[test]
    fn anonimato_com_etiqueta_e_material_marcados_nao_vaza() {
        let pasta = pasta_temporaria("anonimato-marcas");
        let bytes = skp_com_marcas("SEGREDO");
        std::fs::write(pasta.join("SEGREDO-arquivo.skp"), &bytes).expect("gravar o .skp");
        let medido = medida::medir_projeto(&bytes, "projeto-1.skp").expect("medir");
        let indice = medido.blocos[0].indice;
        let texto = format!(
            r#"{{"projetos":[{{"arquivo":"SEGREDO-arquivo.skp","moveis":[
                {{"id":"SEGREDO-m1","largura":1234.5,"profundidade":600.0,"altura":700.0,"blocos":[{indice}]}}
            ]}}]}}"#
        );
        let gabarito = ler(&texto).expect("gabarito de teste");
        let preparado = preparar_e_gerar(&pasta, &gabarito).expect("relatório");
        let _ = std::fs::remove_dir_all(&pasta);
        assert_eq!(preparado.abriram, 1);
        for proibido in ["SEGREDO", "1234", "1235"] {
            assert!(
                !preparado.relatorio.contains(proibido),
                "{proibido}: {}",
                preparado.relatorio
            );
        }
    }

    #[test]
    fn movel_apontando_para_o_bloco_de_baixo_do_embrulho_vai_ao_de_cima() {
        let topo: BTreeMap<usize, usize> = [(2, 1), (3, 1)].into_iter().collect();
        let g = ler(r#"{"projetos":[{"arquivo":"x.skp","moveis":[
            {"id":"baixo","blocos":[3]},{"id":"dois","blocos":[2,3]},{"id":"outro","blocos":[5]}
        ]}]}"#)
        .expect("gabarito");
        let (novos, levados) = levar_ao_topo(&g.projetos[0].moveis, &topo);
        assert_eq!(levados, 2, "o de baixo e o que tinha os dois, sem repetir");
        assert_eq!(novos[0].blocos, vec![1]);
        assert_eq!(novos[1].blocos, vec![1]);
        assert_eq!(novos[2].blocos, vec![5], "o que não está no embrulho fica");
    }

    #[test]
    fn fora_da_comparacao_conta_movel_de_varios_blocos_so_numa_revisao() {
        let a = vec![
            bloco(1, &[], "G1", "D1", "N1", "E", "I1", [0.0, 0.0]),
            bloco(2, &[], "G2", "D2", "N2", "E", "I2", [100.0, 0.0]),
        ];
        let ga = ler(r#"{"projetos":[{"arquivo":"a.skp","moveis":[{"id":"x","blocos":[1,2]}]}]}"#)
            .expect("a");
        let gb = ler(r#"{"projetos":[{"arquivo":"b.skp","revisao_de":"a.skp","moveis":[]}]}"#)
            .expect("b");
        let (ra, rb) = (refs(&a), Vec::<&BlocoMedido>::new());
        let mapa_a: BTreeMap<usize, &BlocoMedido> = a.iter().map(|x| (x.indice, x)).collect();
        let cls_a = classes(&ga.projetos[0].moveis, &mapa_a);
        assert_eq!(cls_a, vec![Classe::Varios]);
        let ca = candidatos(&ra, &rb, Criterio::Guid);
        let cb = candidatos(&rb, &ra, Criterio::Guid);
        let g = contra_o_gabarito(
            &ga.projetos[0],
            &gb.projetos[0],
            &ra,
            &rb,
            &ca,
            &cb,
            &cls_a,
            &[],
        );
        assert_eq!(
            g.fora_da_comparacao, 1,
            "móvel de vários blocos só numa revisão"
        );
        assert_eq!(
            (
                g.sumido_ou_novo_reconhecido,
                g.sumido_ou_novo_ambiguo,
                g.casado_por_engano
            ),
            (0, 0, 0)
        );
    }
}
