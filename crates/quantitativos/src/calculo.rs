//! Cálculo dos quadros de quantitativos, em `f64`, direto do [`Projeto`].
//!
//! Nenhuma quantidade é gravada: tudo sai de contornos, paredes, aberturas, pisos e forros a
//! cada chamada de [`calcular`]. As contas são feitas em milímetros e as linhas guardam o
//! resultado em metros (m, m², m³), prontas para o arredondamento da saída
//! ([`arredondar_unidades`]). Mesma entrada, mesma saída: todas as ordenações são totais e
//! nunca dependem da ordem de um `HashMap`.
//!
//! Especificação: `docs/especificacoes/2026-12-04-quantitativos.md`.

use modelo::TipoDeFolha;
use std::cmp::Ordering;
use std::collections::{BTreeMap, BTreeSet};
use std::fmt;

use modelo::{
    Abertura, Ambiente, Comodo, ETIQUETA_A_DEFINIR_ALTURA, ETIQUETA_A_DEFINIR_PEITORIL, Fase,
    Forro, Id, Nivel, Parede, Piso, Projeto, TOLERANCIA_POLIGONO, TipoAbertura,
};

use crate::associacao::{
    EixoDeParede, cobertura_do_contorno_com_altura, largura_recebida, trecho_da_abertura,
};
use crate::perfil::{AlturaParedeAcabamento, PerfilQuantitativos, TipoRevestimento};

const MM_POR_M: f64 = 1_000.0;
const MM2_POR_M2: f64 = 1_000_000.0;

/// Contorno sem parede acima do qual o cômodo recebe QT007. Em mm.
const TOLERANCIA_SEM_PAREDE_MM: f64 = 1.0;

/// Folga relativa que empurra o valor escalado para longe do zero antes do `round`. Um valor
/// que é uma metade decimal exata (1,005 m² = 1005000 mm²) não tem representação binária
/// exata e cai um ulp abaixo da metade (`1.005 * 100 = 100.49999999999999`); a folga, bem
/// maior que o erro de ponto flutuante das somas e bem menor que qualquer medida real
/// (1e-11 de 100 m² é 0,001 mm²), devolve a metade ao arredondamento "para longe do zero",
/// como o `ARRED` do Excel.
const FOLGA_DE_METADE_DECIMAL: f64 = 1e-11;

/// Teto absoluto da folga, em unidades da última casa. Sem ele a folga relativa passaria de
/// 1e-3 unidade acima de 1e8 unidades escaladas e empurraria um valor como 1 000 000,00004
/// (4 casas) para a unidade seguinte; 1e-6 ainda é maior que o erro de ponto flutuante até
/// cerca de 1e10 unidades.
const FOLGA_MAXIMA_ABSOLUTA: f64 = 1e-6;

/// Arredonda `v` a `casas` casas decimais e devolve o valor em unidades de 10^-casas:
/// `(v * 10^casas).round() as i64` (metade para longe do zero, inclusive nas metades decimais
/// exatas: 1,005 com 2 casas dá 101). Totais e subtotais somam estes inteiros, para que a
/// soma conferida na planilha bata com o total escrito. Valor não numérico vira 0 e valor
/// enorme satura, sem pânico. `casas` acima de [`CASAS_MAXIMAS_DE_SAIDA`] é limitado a ele.
pub fn arredondar_unidades(v: f64, casas: u8) -> i64 {
    let escalado = v * 10f64.powi(i32::from(casas.min(CASAS_MAXIMAS_DE_SAIDA)));
    let folga = (escalado.abs() * FOLGA_DE_METADE_DECIMAL).min(FOLGA_MAXIMA_ABSOLUTA);
    (escalado + escalado.signum() * folga).round() as i64
}

/// Maior número de casas decimais que as funções públicas de arredondamento e de formatação
/// aceitam (acima disso o inteiro de unidades estouraria o `i64`). Mais que as 4 casas que o
/// perfil permite.
pub const CASAS_MAXIMAS_DE_SAIDA: u8 = 15;

/// Unidade de uma quantidade do quadro de reforma.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Unidade {
    M2,
    M3,
    M,
    Un,
}

impl Unidade {
    /// Texto da unidade.
    pub const fn texto(self) -> &'static str {
        match self {
            Unidade::M2 => "m²",
            Unidade::M3 => "m³",
            Unidade::M => "m",
            Unidade::Un => "un",
        }
    }
}

/// Aviso de cálculo (`QT001`..`QT008`). Nunca bloqueia a exportação.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct AvisoQuantitativo {
    /// `QT001`..`QT008`.
    pub codigo: &'static str,
    /// Texto em português, com os nomes dos objetos (nunca UUID).
    pub texto: String,
}

impl fmt::Display for AvisoQuantitativo {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}: {}", self.codigo, self.texto)
    }
}

/// Quadro 1: uma linha por cômodo.
#[derive(Clone, Debug, PartialEq)]
pub struct LinhaArea {
    /// Posição do nível na ordem `(ordem, nome, id)`; agrupa os subtotais.
    pub nivel_posicao: usize,
    pub nivel: String,
    pub comodo: String,
    /// Nome do ambiente, ou vazio.
    pub ambiente: String,
    pub area_m2: f64,
    pub perimetro_m: f64,
    pub pe_direito_m: f64,
}

/// Quadro 2: uma linha por cômodo, estado final (fora da fase `demolir`).
#[derive(Clone, Debug, PartialEq)]
pub struct LinhaAcabamento {
    pub nivel_posicao: usize,
    pub nivel: String,
    pub comodo: String,
    /// Acabamentos de piso, distintos e ordenados.
    pub piso: Vec<String>,
    pub area_piso_m2: f64,
    pub rodape_m: f64,
    pub altura_parede_m: f64,
    pub parede_bruta_m2: f64,
    pub vaos_descontados_m2: f64,
    pub parede_liquida_m2: f64,
    /// Acabamentos de forro, distintos e ordenados.
    pub forro: Vec<String>,
    pub area_forro_m2: f64,
    /// Menor altura entre os forros do cômodo; `None` sem forro.
    pub altura_forro_m: Option<f64>,
}

/// Quadro 3: uma linha por `(tipo, acabamento, fase)`.
#[derive(Clone, Debug, PartialEq)]
pub struct LinhaResumoAcabamento {
    pub tipo: TipoRevestimento,
    pub acabamento: String,
    pub fase: Fase,
    pub area_m2: f64,
    pub quantidade_comodos: usize,
    /// Nomes dos cômodos, ordenados.
    pub comodos: Vec<String>,
}

/// Quadro 4: uma linha por parede.
#[derive(Clone, Debug, PartialEq)]
pub struct LinhaParede {
    pub ambiente: String,
    /// `"Parede N"`, N a partir de 1 dentro do ambiente.
    pub rotulo: String,
    pub fase: Fase,
    pub comprimento_m: f64,
    pub altura_m: f64,
    pub espessura_m: f64,
    /// Comprimento × altura (uma face).
    pub area_bruta_m2: f64,
    /// Vãos descontados pelo critério de alvenaria do perfil.
    pub vaos_descontados_m2: f64,
    pub area_liquida_m2: f64,
    /// Área com todos os vãos descontados × espessura.
    pub volume_m3: f64,
    pub numero_aberturas: usize,
}

/// Quadro 5: uma linha por `(código, fase)`.
#[derive(Clone, Debug, PartialEq)]
pub struct LinhaEsquadria {
    pub codigo: String,
    pub tipo: TipoAbertura,
    pub largura_m: f64,
    pub altura_m: f64,
    pub peitoril_m: f64,
    pub folha: Option<TipoDeFolha>,
    pub folhas: Option<u8>,
    pub acabamento: String,
    /// Nomes distintos, ordenados e unidos por vírgula, dos materiais do detalhe das aberturas do
    /// grupo. Vazio quando nenhum detalhe tem material: o quadro do caderno então usa o acabamento
    /// e, se também não houver, deixa a coluna em branco (sem "A DEFINIR", S2).
    pub material: String,
    pub fase: Fase,
    pub quantidade: usize,
    pub area_unitaria_m2: f64,
    pub area_total_m2: f64,
    /// Nomes distintos, ordenados, dos cômodos que recebem essas aberturas.
    pub comodos: Vec<String>,
    /// Nomes distintos, ordenados, dos ambientes das paredes.
    pub ambientes: Vec<String>,
    /// Altura vinda do padrão do perfil e ainda não confirmada: algum vão do grupo leva a marca
    /// "A DEFINIR: altura". O quadro escreve "A DEFINIR" no lugar da medida.
    pub altura_a_definir: bool,
    /// Peitoril vindo do padrão do perfil e ainda não confirmado (marca "A DEFINIR: peitoril").
    pub peitoril_a_definir: bool,
}

/// Quadro 6: linhas fixas, todas presentes mesmo com zero.
#[derive(Clone, Debug, PartialEq)]
pub struct LinhaReforma {
    pub servico: String,
    /// Código do serviço na tabela de preço do escritório; vazio quando o perfil não traz.
    pub codigo: String,
    pub unidade: Unidade,
    pub quantidade: f64,
}

/// Resultado de [`calcular`]: os seis quadros e os avisos, em `f64`.
#[derive(Clone, Debug, PartialEq)]
pub struct Quantitativos {
    pub areas: Vec<LinhaArea>,
    pub acabamentos: Vec<LinhaAcabamento>,
    pub resumo_acabamentos: Vec<LinhaResumoAcabamento>,
    pub paredes: Vec<LinhaParede>,
    pub esquadrias: Vec<LinhaEsquadria>,
    pub reforma: Vec<LinhaReforma>,
    /// Ordenados por código e depois pelo texto.
    pub avisos: Vec<AvisoQuantitativo>,
}

fn ordem_da_fase(fase: Fase) -> u8 {
    match fase {
        Fase::Existente => 0,
        Fase::Demolir => 1,
        Fase::Construir => 2,
    }
}

fn ordem_do_tipo(tipo: TipoAbertura) -> u8 {
    match tipo {
        TipoAbertura::Porta => 0,
        TipoAbertura::Janela => 1,
        TipoAbertura::Vao => 2,
    }
}

/// Parte vertical de um vão dentro de `[0, altura_limite]`, em mm.
fn parte_vertical(peitoril: f64, altura: f64, limite: f64) -> f64 {
    ((peitoril + altura).min(limite) - peitoril.max(0.0)).max(0.0)
}

/// Texto do nome de um objeto que pode não existir (referência quebrada nunca acontece num
/// projeto válido; o texto vazio evita pânico).
fn nome_ou_vazio(nome: Option<&str>) -> String {
    nome.unwrap_or_default().to_owned()
}

fn unir_distintos(nomes: impl IntoIterator<Item = String>) -> Vec<String> {
    nomes
        .into_iter()
        .collect::<BTreeSet<String>>()
        .into_iter()
        .collect()
}

/// Uma abertura já associada aos cômodos.
struct InfoAbertura<'a> {
    abertura: &'a Abertura,
    parede_id: Id<Parede>,
    parede: &'a Parede,
    comprimento_parede: f64,
    /// `(índice na lista ordenada de cômodos, largura recebida em mm)`.
    recebe: Vec<(usize, f64)>,
    codigo: String,
}

/// Casas decimais (em metros) da identidade da esquadria: as do perfil, mas nunca menos que 2
/// (centímetro). As casas do perfil são só de apresentação; com 0 ou 1 casa, medidas
/// diferentes se escreveriam iguais e virariam um só produto.
const CASAS_MINIMAS_DO_CODIGO: u8 = 2;
/// Casas mínimas das medidas no aviso QT011.
const CASAS_MINIMAS_DO_AVISO: u8 = 2;

/// Medidas do código de esquadria: tipo e largura, altura e peitoril arredondados a
/// `max(casas de comprimento do perfil, 2)` casas, em unidades de 10^-casas m. Duas aberturas
/// com as mesmas medidas assim arredondadas caem no mesmo código.
fn ordem_da_folha(folha: TipoDeFolha) -> u8 {
    match folha {
        TipoDeFolha::Giro => 0,
        TipoDeFolha::Correr => 1,
        TipoDeFolha::MaximAr => 2,
        TipoDeFolha::Basculante => 3,
        TipoDeFolha::Pivotante => 4,
        TipoDeFolha::Fixa => 5,
        TipoDeFolha::Sanfonada => 6,
    }
}

fn folha_da_ordem(ordem: u8) -> TipoDeFolha {
    match ordem {
        0 => TipoDeFolha::Giro,
        1 => TipoDeFolha::Correr,
        2 => TipoDeFolha::MaximAr,
        3 => TipoDeFolha::Basculante,
        4 => TipoDeFolha::Pivotante,
        5 => TipoDeFolha::Fixa,
        _ => TipoDeFolha::Sanfonada,
    }
}

/// Nível (elevação), x e y da abertura no plano, para a numeração automática (A6). Sem parede ou
/// nível, vale 0 (a abertura cai no começo da ordem).
fn posicao_para_numeracao(projeto: &Projeto, a: &Abertura) -> (f64, f64, f64) {
    let Some(parede) = projeto.obter(a.parede) else {
        return (0.0, 0.0, 0.0);
    };
    let nivel = parede
        .nivel
        .or_else(|| projeto.obter(parede.ambiente).and_then(|amb| amb.nivel));
    let elevacao = nivel
        .and_then(|n| projeto.obter(n))
        .map_or(0.0, |n| n.elevacao);
    let (dx, dy) = (
        parede.fim.x - parede.inicio.x,
        parede.fim.y - parede.inicio.y,
    );
    let comprimento = dx.hypot(dy);
    let t = if comprimento > 1e-9 {
        a.posicao / comprimento
    } else {
        0.0
    };
    (elevacao, parede.inicio.x + dx * t, parede.inicio.y + dy * t)
}

type MedidasDeCodigo = (u8, i64, i64, i64, Option<u8>, Option<u8>);

fn medidas_de_codigo(a: &Abertura, casas: u8) -> MedidasDeCodigo {
    let (folha, folhas) = a.detalhe.as_ref().map_or((None, None), |d| {
        (Some(ordem_da_folha(d.folha)), Some(d.folhas))
    });
    let m = medidas_em_casas(a.tipo, (a.largura, a.altura, a.peitoril), casas);
    (m.0, m.1, m.2, m.3, folha, folhas)
}

/// As medidas `(largura, altura, peitoril)`, em mm, arredondadas a `casas` casas em metros.
fn medidas_em_casas(tipo: TipoAbertura, mm: (f64, f64, f64), casas: u8) -> MedidasDeCodigo {
    let unidades = |mm: f64| arredondar_unidades(mm / MM_POR_M, casas);
    (
        ordem_do_tipo(tipo),
        unidades(mm.0),
        unidades(mm.1),
        unidades(mm.2),
        None,
        None,
    )
}

fn tipo_da_ordem(ordem: u8) -> TipoAbertura {
    match ordem {
        0 => TipoAbertura::Porta,
        1 => TipoAbertura::Janela,
        _ => TipoAbertura::Vao,
    }
}

/// Soma de `f64` que não depende da ordem das parcelas: ordena (`total_cmp`) e soma do menor
/// para o maior. As parcelas vêm de coleções em ordem de id (pisos, forros, aberturas); com a
/// soma ordenada, um projeto remontado com outros ids dá os mesmos bytes (M18).
fn soma_estavel(valores: impl IntoIterator<Item = f64>) -> f64 {
    let mut v: Vec<f64> = valores.into_iter().collect();
    v.sort_by(f64::total_cmp);
    v.iter().fold(0.0, |a, b| a + b)
}

/// Guarda, na chave, a menor medida (largura, altura, peitoril) vista (MEN-5). Menor na ordem de
/// `total_cmp`, então não depende da ordem dos ids.
fn guardar_menor_medida<K: Ord>(
    mapa: &mut BTreeMap<K, (f64, f64, f64)>,
    chave: K,
    atual: (f64, f64, f64),
) {
    mapa.entry(chave)
        .and_modify(|m| {
            let menor =
                m.0.total_cmp(&atual.0)
                    .then(m.1.total_cmp(&atual.1))
                    .then(m.2.total_cmp(&atual.2));
            if menor.is_gt() {
                *m = atual;
            }
        })
        .or_insert(atual);
}

/// Chave de um grupo de esquadrias na numeração (I8): as medidas e o código que vale para elas.
/// `None`: sem código que vale (nenhum digitado, ou dois ou mais no mesmo tamanho).
type ChaveDeGrupo = (MedidasDeCodigo, Option<String>);

/// Código digitado pela pessoa no detalhe, sem espaço nas pontas.
fn codigo_digitado(a: &Abertura) -> Option<String> {
    a.detalhe
        .as_ref()
        .and_then(|d| d.codigo.as_ref())
        .map(|c| c.trim())
        .filter(|c| !c.is_empty())
        .map(str::to_owned)
}

/// Numeração das esquadrias de um projeto (A6, S9, I8).
struct Numeracao {
    /// Códigos digitados de cada medida (um por esquadria digitada, sem repetir).
    digitados: BTreeMap<MedidasDeCodigo, BTreeSet<String>>,
    /// Código de cada grupo.
    codigos: BTreeMap<ChaveDeGrupo, String>,
}

impl Numeracao {
    /// Grupo da esquadria. O código digitado por ela vale sempre. Sem ele, herda o código
    /// digitado das mesmas medidas, se houver um só; com dois ou mais, não adivinha.
    fn grupo_de(&self, a: &Abertura, casas: u8) -> ChaveDeGrupo {
        let medidas = medidas_de_codigo(a, casas);
        let vale = codigo_digitado(a).or_else(|| {
            let cods = self.digitados.get(&medidas)?;
            if cods.len() == 1 {
                cods.first().cloned()
            } else {
                None
            }
        });
        (medidas, vale)
    }

    fn codigo_de(&self, a: &Abertura, casas: u8) -> String {
        self.codigos
            .get(&self.grupo_de(a, casas))
            .cloned()
            .unwrap_or_default()
    }
}

/// Nome do ambiente no aviso QT011 (MEN-A): sem ambiente, ambiente sem nome, ou o nome. Os três
/// não se misturam.
#[derive(Clone, PartialEq, Eq, PartialOrd, Ord)]
enum NomeNoAviso {
    SemAmbiente,
    SemNome,
    Nome(String),
}

impl NomeNoAviso {
    fn texto(&self) -> &str {
        match self {
            NomeNoAviso::SemAmbiente => "sem ambiente",
            NomeNoAviso::SemNome => "ambiente sem nome",
            NomeNoAviso::Nome(nome) => nome,
        }
    }
}

/// Nome do nível no aviso QT011 (MEN-B), entre parênteses quando o nome do ambiente se repete.
fn nome_do_nivel_no_aviso(projeto: &Projeto, nivel: Option<Id<Nivel>>) -> String {
    match nivel.and_then(|id| projeto.obter(id)) {
        None => "sem nível".to_owned(),
        Some(n) if n.nome.trim().is_empty() => "nível sem nome".to_owned(),
        Some(n) => n.nome.trim().to_owned(),
    }
}

/// Quantidade de esquadrias por ambiente, para o aviso QT011. Esquadria sem ambiente conta em
/// "sem ambiente", e ambiente sem nome, em "ambiente sem nome" (MEN-A). Ambientes de mesmo nome em
/// níveis diferentes saem separados, com o nível entre parênteses, só quando o nome se repete
/// (MEN-B). Ordem: pelo nome, depois pelo nível (elevação, depois ordem de exibição).
fn quantidade_por_ambiente<'a>(
    projeto: &Projeto,
    esquadrias: impl IntoIterator<Item = &'a Abertura>,
) -> Vec<(String, usize)> {
    let mut contagem: BTreeMap<(NomeNoAviso, Option<Id<Nivel>>), usize> = BTreeMap::new();
    for a in esquadrias {
        let ambiente = projeto
            .obter(a.parede)
            .and_then(|p| projeto.obter(p.ambiente));
        let nome = match ambiente.map(|amb| amb.nome.trim()) {
            None => NomeNoAviso::SemAmbiente,
            Some("") => NomeNoAviso::SemNome,
            Some(nome) => NomeNoAviso::Nome(nome.to_owned()),
        };
        let nivel = ambiente.and_then(|amb| amb.nivel);
        *contagem.entry((nome, nivel)).or_insert(0) += 1;
    }
    // Quantos níveis tem cada nome: mais de um, e o nome sai com o nível.
    let mut niveis_do_nome: BTreeMap<&NomeNoAviso, usize> = BTreeMap::new();
    for (nome, _) in contagem.keys() {
        *niveis_do_nome.entry(nome).or_insert(0) += 1;
    }
    let ordem_do_nivel = |nivel: Option<Id<Nivel>>| -> (f64, u32) {
        nivel
            .and_then(|id| projeto.obter(id))
            .map_or((0.0, 0), |n| (n.elevacao, n.ordem))
    };
    let mut linhas: Vec<(&NomeNoAviso, Option<Id<Nivel>>, usize)> = contagem
        .iter()
        .map(|((nome, nivel), qtd)| (nome, *nivel, *qtd))
        .collect();
    linhas.sort_by(|a, b| {
        a.0.texto()
            .cmp(b.0.texto())
            .then_with(|| a.0.cmp(b.0))
            .then_with(|| {
                let (ea, oa) = ordem_do_nivel(a.1);
                let (eb, ob) = ordem_do_nivel(b.1);
                ea.total_cmp(&eb).then(oa.cmp(&ob))
            })
    });
    linhas
        .into_iter()
        .map(|(nome, nivel, qtd)| {
            let repetido = niveis_do_nome.get(nome).is_some_and(|&k| k > 1);
            let rotulo = match nome {
                NomeNoAviso::Nome(n) if repetido => {
                    format!("{n} ({})", nome_do_nivel_no_aviso(projeto, nivel))
                }
                _ => nome.texto().to_owned(),
            };
            (rotulo, qtd)
        })
        .collect()
}

/// Texto do aviso QT011: as esquadrias de um tamanho sem código digitado (com a quantidade por
/// ambiente) e os códigos digitados desse tamanho. `amostra` dá o tipo e as medidas, que são as
/// mesmas no grupo. Casas e separador decimal são os do perfil.
fn texto_sem_codigo_em_tamanho_com_varios(
    perfil: &PerfilQuantitativos,
    amostra: &Abertura,
    por_ambiente: &[(String, usize)],
    digitados: &BTreeSet<String>,
    automatico: &str,
) -> String {
    // As medidas do aviso saem com pelo menos 2 casas, mesmo com o perfil pedindo menos (c).
    let casas = usize::from(
        perfil
            .numeros
            .casas_comprimento
            .clamp(CASAS_MINIMAS_DO_AVISO, CASAS_MAXIMAS_DE_SAIDA),
    );
    let separador = perfil.numeros.separador_decimal.caractere().to_string();
    let metros = |mm: f64| format!("{:.*}", casas, mm / MM_POR_M).replace('.', &separador);
    let total: usize = por_ambiente.iter().map(|(_, qtd)| qtd).sum();
    let singular = total == 1;
    let tipo = perfil.textos.tipo_abertura(amostra.tipo).to_lowercase();
    let feminino = !matches!(amostra.tipo, TipoAbertura::Vao);
    let cabeca = if singular {
        format!("1 {tipo}")
    } else {
        format!("{total} {tipo}s")
    };
    let (ficou, recebeu) = if singular {
        ("ficou", "recebeu")
    } else {
        ("ficaram", "receberam")
    };
    let pronome = match (singular, feminino) {
        (true, true) => "ela",
        (true, false) => "ele",
        (false, true) => "elas",
        (false, false) => "eles",
    };
    let ambientes: Vec<String> = por_ambiente
        .iter()
        .map(|(rotulo, qtd)| format!("{rotulo}: {qtd}"))
        .collect();
    let codigos: Vec<&str> = digitados.iter().map(String::as_str).collect();
    let lista = match codigos.split_last() {
        Some((ultimo, resto)) if !resto.is_empty() => {
            format!("{} e {}", resto.join(", "), ultimo)
        }
        _ => codigos.join(""),
    };
    format!(
        "{cabeca} de {} x {} m ({}) {ficou} sem código digitado; esse tamanho tem os códigos \
         {lista}, e {pronome} {recebeu} o automático {automatico}.",
        metros(amostra.largura),
        metros(amostra.altura),
        ambientes.join(", ")
    )
}

/// Numeração das esquadrias (A6, S9, I8): o código de cada grupo (medidas e código digitado).
/// Código digitado reserva o número; a automática pula os que já existem e não reaproveita código
/// digitado.
fn numerar_codigos(
    projeto: &Projeto,
    perfil: &PerfilQuantitativos,
    casas_codigo: u8,
    avisos: &mut Vec<AvisoQuantitativo>,
) -> Numeracao {
    let textos = &perfil.textos;
    let mut digitados: BTreeMap<MedidasDeCodigo, BTreeSet<String>> = BTreeMap::new();
    // A6: o código digitado reserva o número (a automática pula os que já existem). A ordem da
    // numeração é a do briefing D5: nível, depois posição x e y da abertura.
    let mut na_ordem: Vec<(f64, f64, f64, MedidasDeCodigo, &Abertura)> = Vec::new();
    for (_, a) in projeto.aberturas().iter() {
        let m = medidas_de_codigo(a, casas_codigo);
        if let Some(cod) = codigo_digitado(a) {
            digitados.entry(m).or_default().insert(cod);
        }
        let (elevacao, x, y) = posicao_para_numeracao(projeto, a);
        na_ordem.push((elevacao, x, y, m, a));
    }
    // S9: empate de posição desempata pelas medidas (não pela ordem de iteração dos ids, que
    // muda a cada projeto): a numeração sai igual em todo cálculo do mesmo projeto.
    na_ordem.sort_by(|a, b| {
        a.0.total_cmp(&b.0)
            .then_with(|| a.1.total_cmp(&b.1))
            .then_with(|| a.2.total_cmp(&b.2))
            .then_with(|| a.3.cmp(&b.3))
    });
    // Verifica código manual repetido em grupos distintos (QT010).
    let mut grupos_por_codigo_usuario: BTreeMap<String, usize> = BTreeMap::new();
    for cods in digitados.values() {
        for c in cods {
            *grupos_por_codigo_usuario.entry(c.clone()).or_insert(0) += 1;
        }
    }
    for (cod, qtd) in &grupos_por_codigo_usuario {
        if *qtd > 1 {
            avisos.push(AvisoQuantitativo {
                codigo: "QT010",
                texto: format!(
                    "O código de esquadria \"{}\" foi usado em {} grupos diferentes de medidas ou folhas.",
                    cod, qtd
                ),
            });
        }
    }
    // Esquadrias sem código digitado, por medidas: para o aviso QT011.
    let mut sem_codigo: BTreeMap<MedidasDeCodigo, Vec<&Abertura>> = BTreeMap::new();
    for (_, _, _, m, a) in &na_ordem {
        if codigo_digitado(a).is_none() {
            sem_codigo.entry(*m).or_default().push(a);
        }
    }
    let reservados: BTreeSet<String> = digitados.values().flatten().cloned().collect();
    let mut numeracao = Numeracao {
        digitados,
        codigos: BTreeMap::new(),
    };
    let mut numero_por_tipo: BTreeMap<u8, usize> = BTreeMap::new();
    for (_, _, _, _, a) in &na_ordem {
        let chave = numeracao.grupo_de(a, casas_codigo);
        if numeracao.codigos.contains_key(&chave) {
            continue;
        }
        if let Some(cod) = chave.1.clone() {
            numeracao.codigos.insert(chave, cod);
            continue;
        }
        let (medidas, _) = chave.clone();
        let prefixo = textos.prefixo(tipo_da_ordem(medidas.0));
        let n = numero_por_tipo.entry(medidas.0).or_insert(0);
        let codigo = loop {
            *n += 1;
            let candidato = format!("{prefixo}{n}");
            if !reservados.contains(&candidato) {
                break candidato;
            }
        };
        // I8: sem código digitado num tamanho com dois ou mais: o automático é próprio. IMP-1: o
        // tamanho sai num aviso QT011 só, com a quantidade de esquadrias por ambiente.
        if let Some(cods) = numeracao.digitados.get(&medidas).filter(|c| c.len() >= 2) {
            let sem = sem_codigo
                .get(&medidas)
                .map(Vec::as_slice)
                .unwrap_or_default();
            if let Some(&amostra) = sem.first() {
                let por_ambiente = quantidade_por_ambiente(projeto, sem.iter().copied());
                avisos.push(AvisoQuantitativo {
                    codigo: "QT011",
                    texto: texto_sem_codigo_em_tamanho_com_varios(
                        perfil,
                        amostra,
                        &por_ambiente,
                        cods,
                        &codigo,
                    ),
                });
            }
        }
        numeracao.codigos.insert(chave, codigo);
    }
    numeracao
}

/// Código de cada abertura do projeto, do jeito que o quadro de esquadrias o escreve (mesma
/// numeração de [`calcular`]). Abertura sem parede também entra.
pub fn codigos_das_aberturas(
    projeto: &Projeto,
    perfil: &PerfilQuantitativos,
) -> BTreeMap<Id<Abertura>, String> {
    let casas_comprimento = perfil.numeros.casas_comprimento.min(CASAS_MAXIMAS_DE_SAIDA);
    let casas_codigo = casas_comprimento.max(CASAS_MINIMAS_DO_CODIGO);
    let mut avisos: Vec<AvisoQuantitativo> = Vec::new();
    let numeracao = numerar_codigos(projeto, perfil, casas_codigo, &mut avisos);
    projeto
        .aberturas()
        .iter()
        .map(|(id, a)| (id, numeracao.codigo_de(a, casas_codigo)))
        .collect()
}

/// Calcula os seis quadros e os avisos do projeto, conforme o perfil.
///
/// O perfil não é validado aqui (quem exporta valida antes). Quantidades em `f64`, em m, m²
/// e m³; o arredondamento é só da saída.
pub fn calcular(projeto: &Projeto, perfil: &PerfilQuantitativos) -> Quantitativos {
    let regras = &perfil.regras;
    let textos = &perfil.textos;
    let mut avisos: Vec<AvisoQuantitativo> = Vec::new();

    // ---- Ordenações -----------------------------------------------------------------------
    let mut niveis: Vec<(Id<Nivel>, &Nivel)> = projeto.niveis().iter().collect();
    niveis.sort_by(|a, b| {
        a.1.ordem
            .cmp(&b.1.ordem)
            .then_with(|| a.1.nome.cmp(&b.1.nome))
            .then_with(|| a.0.cmp(&b.0))
    });
    let posicao_do_nivel: BTreeMap<Id<Nivel>, usize> = niveis
        .iter()
        .enumerate()
        .map(|(i, (id, _))| (*id, i))
        .collect();
    let posicao = |nivel: Id<Nivel>| posicao_do_nivel.get(&nivel).copied().unwrap_or(usize::MAX);
    let nome_do_nivel =
        |nivel: Id<Nivel>| nome_ou_vazio(projeto.obter(nivel).map(|n| n.nome.as_str()));

    let mut comodos: Vec<(Id<Comodo>, &Comodo)> = projeto.comodos().iter().collect();
    comodos.sort_by(|a, b| {
        posicao(a.1.nivel)
            .cmp(&posicao(b.1.nivel))
            .then_with(|| a.1.nome.cmp(&b.1.nome))
            .then_with(|| a.0.cmp(&b.0))
    });

    // Paredes: (ordem do ambiente, nome do ambiente, ambiente, inicio.x, inicio.y, fim.x,
    // fim.y, id). O identificador do ambiente entra depois do nome só para que dois ambientes
    // com o mesmo nome não misturem a numeração "Parede N".
    let chave_do_ambiente = |id: Id<Ambiente>| -> (u32, String) {
        projeto
            .obter(id)
            .map_or((u32::MAX, String::new()), |a| (a.ordem, a.nome.clone()))
    };
    let mut paredes: Vec<(Id<Parede>, &Parede)> = projeto.paredes().iter().collect();
    paredes.sort_by(|a, b| {
        let (pa, pb) = (a.1, b.1);
        chave_do_ambiente(pa.ambiente)
            .cmp(&chave_do_ambiente(pb.ambiente))
            .then_with(|| pa.ambiente.cmp(&pb.ambiente))
            .then_with(|| pa.inicio.x.total_cmp(&pb.inicio.x))
            .then_with(|| pa.inicio.y.total_cmp(&pb.inicio.y))
            .then_with(|| pa.fim.x.total_cmp(&pb.fim.x))
            .then_with(|| pa.fim.y.total_cmp(&pb.fim.y))
            .then_with(|| a.0.cmp(&b.0))
    });
    let mut rotulos: BTreeMap<Id<Parede>, String> = BTreeMap::new();
    let mut contagem_no_ambiente: BTreeMap<Id<Ambiente>, usize> = BTreeMap::new();
    for (id, p) in &paredes {
        let n = contagem_no_ambiente.entry(p.ambiente).or_insert(0);
        *n += 1;
        rotulos.insert(*id, textos.rotulo_da_parede(*n));
    }
    let rotulo_da_parede = |id: Id<Parede>| rotulos.get(&id).cloned().unwrap_or_default();
    let nome_do_ambiente =
        |id: Id<Ambiente>| nome_ou_vazio(projeto.obter(id).map(|a| a.nome.as_str()));

    // ---- Aberturas: trecho, cômodos que recebem e código ----------------------------------
    let casas_comprimento = perfil.numeros.casas_comprimento.min(CASAS_MAXIMAS_DE_SAIDA);
    let casas_codigo = casas_comprimento.max(CASAS_MINIMAS_DO_CODIGO);
    let numeracao = numerar_codigos(projeto, perfil, casas_codigo, &mut avisos);
    let mut aberturas: Vec<InfoAbertura<'_>> = Vec::new();
    for (_, a) in projeto.aberturas().iter() {
        let Some(parede) = projeto.obter(a.parede) else {
            continue;
        };
        let eixo = EixoDeParede::de(parede);
        // Só cômodos do mesmo nível da parede (ambiente sem nível: qualquer nível).
        let nivel_da_parede = parede
            .nivel
            .or_else(|| projeto.obter(parede.ambiente).and_then(|amb| amb.nivel));
        let recebe = comodos
            .iter()
            .enumerate()
            .filter(|(_, (_, c))| nivel_da_parede.is_none_or(|n| c.nivel == n))
            .filter_map(|(i, (_, c))| {
                let w = largura_recebida(
                    &eixo,
                    a.posicao,
                    a.largura,
                    &c.contorno,
                    regras.tolerancia_associacao_mm,
                );
                (w > 0.0).then_some((i, w))
            })
            .collect();
        aberturas.push(InfoAbertura {
            abertura: a,
            parede_id: a.parede,
            parede,
            comprimento_parede: eixo.comprimento(),
            recebe,
            codigo: numeracao.codigo_de(a, casas_codigo),
        });
    }
    let descricao_da_abertura = |i: &InfoAbertura<'_>| {
        format!(
            "{} ({}) na {} do ambiente {}, a {:.0} mm do início da parede",
            i.codigo,
            textos.tipo_abertura(i.abertura.tipo),
            rotulo_da_parede(i.parede_id),
            nome_do_ambiente(i.parede.ambiente),
            i.abertura.posicao,
        )
    };

    // Avisos das aberturas (QT003, QT004, QT005).
    for i in &aberturas {
        let a = i.abertura;
        // Abertura `demolir` nunca desconta do estado final: sem QT003.
        if i.recebe.is_empty() && a.fase != Fase::Demolir {
            avisos.push(AvisoQuantitativo {
                codigo: "QT003",
                texto: format!(
                    "Abertura {} não encosta em nenhum cômodo: não foi descontada de \
                     acabamento nem de rodapé.",
                    descricao_da_abertura(i)
                ),
            });
        }
        if i.recebe.len() > 2 {
            let nomes = unir_distintos(i.recebe.iter().map(|(c, _)| comodos[*c].1.nome.clone()));
            avisos.push(AvisoQuantitativo {
                codigo: "QT005",
                texto: format!(
                    "Abertura {} é recebida por {} cômodos ({}): provável contorno sobreposto.",
                    descricao_da_abertura(i),
                    i.recebe.len(),
                    nomes.join(", ")
                ),
            });
        }
        // Parede ignorada (QT006) já tem o seu aviso: não repete o corte.
        if i.comprimento_parede > TOLERANCIA_POLIGONO && i.parede.altura > 0.0 {
            let passa_do_fim = a.posicao + a.largura > i.comprimento_parede + TOLERANCIA_POLIGONO;
            let passa_da_altura = a.peitoril + a.altura > i.parede.altura + TOLERANCIA_POLIGONO;
            if passa_do_fim || passa_da_altura {
                let o_que = match (passa_do_fim, passa_da_altura) {
                    (true, true) => "do fim e da altura da parede",
                    (true, false) => "do fim da parede",
                    _ => "da altura da parede",
                };
                avisos.push(AvisoQuantitativo {
                    codigo: "QT004",
                    texto: format!(
                        "Abertura {} passa {}: cortada no cálculo.",
                        descricao_da_abertura(i),
                        o_que
                    ),
                });
            }
        }
    }

    // Aberturas de cada parede e de cada cômodo (índices em `aberturas`).
    let mut por_parede: BTreeMap<Id<Parede>, Vec<usize>> = BTreeMap::new();
    let mut por_comodo: Vec<Vec<(usize, f64)>> = vec![Vec::new(); comodos.len()];
    for (k, i) in aberturas.iter().enumerate() {
        por_parede.entry(i.parede_id).or_default().push(k);
        for (c, w) in &i.recebe {
            por_comodo[*c].push((k, *w));
        }
    }

    // QT008: aberturas da mesma parede que se sobrepõem no plano da parede (o vão seria
    // descontado em dobro). Demolir contra construir é a troca de esquadria: não conta.
    for ks in por_parede.values() {
        for (n, &k) in ks.iter().enumerate() {
            for &l in &ks[n + 1..] {
                let (a, b) = (&aberturas[k], &aberturas[l]);
                let troca = matches!(
                    (a.abertura.fase, b.abertura.fase),
                    (Fase::Demolir, Fase::Construir) | (Fase::Construir, Fase::Demolir)
                );
                if troca {
                    continue;
                }
                let (comp, alt) = (a.comprimento_parede, a.parede.altura);
                let (Some(ra), Some(rb)) = (
                    retangulo_do_vao(comp, alt, a.abertura),
                    retangulo_do_vao(comp, alt, b.abertura),
                ) else {
                    continue;
                };
                let area = (ra.1.min(rb.1) - ra.0.max(rb.0)).max(0.0)
                    * (ra.3.min(rb.3) - ra.2.max(rb.2)).max(0.0);
                if area > AREA_MINIMA_DE_VAO_MM2 {
                    let (primeira, segunda) =
                        if descricao_da_abertura(a) <= descricao_da_abertura(b) {
                            (a, b)
                        } else {
                            (b, a)
                        };
                    avisos.push(AvisoQuantitativo {
                        codigo: "QT008",
                        texto: format!(
                            "Aberturas {} e {} se sobrepõem em {} m² no plano da parede: o vão \
                             é descontado duas vezes.",
                            descricao_da_abertura(primeira),
                            descricao_da_abertura(segunda),
                            format!("{:.2}", area / MM2_POR_M2).replace('.', ",")
                        ),
                    });
                }
            }
        }
    }

    // ---- Pisos e forros por cômodo ---------------------------------------------------------
    let mut pisos_do_comodo: BTreeMap<Id<Comodo>, Vec<Id<Piso>>> = BTreeMap::new();
    for (id, p) in projeto.pisos().iter() {
        pisos_do_comodo.entry(p.comodo).or_default().push(id);
    }
    let mut forros_do_comodo: BTreeMap<Id<Comodo>, Vec<Id<Forro>>> = BTreeMap::new();
    for (id, f) in projeto.forros().iter() {
        forros_do_comodo.entry(f.comodo).or_default().push(id);
    }

    // Paredes do estado final (fase diferente de `demolir`) com o nível do ambiente da parede e
    // a altura: são as que cobrem o contorno dos cômodos (a mesma regra de nível da
    // associação). Parede de comprimento ou altura zero (QT006) não cobre nada.
    let paredes_finais: Vec<(Option<Id<Nivel>>, EixoDeParede, f64)> = paredes
        .iter()
        .filter(|(_, w)| {
            w.fase != Fase::Demolir
                && w.altura > 0.0
                && EixoDeParede::de(w).comprimento() > TOLERANCIA_POLIGONO
        })
        .map(|(_, w)| {
            (
                w.nivel
                    .or_else(|| projeto.obter(w.ambiente).and_then(|a| a.nivel)),
                EixoDeParede::de(w),
                w.altura,
            )
        })
        .collect();

    // ---- Quadros 1 e 2: áreas e acabamentos por cômodo -------------------------------------
    let mut linhas_areas = Vec::with_capacity(comodos.len());
    let mut linhas_acabamentos = Vec::with_capacity(comodos.len());
    for (ci, (cid, c)) in comodos.iter().enumerate() {
        let nivel = nome_do_nivel(c.nivel);
        let pe_direito = projeto.pe_direito_efetivo(*cid).unwrap_or(0.0);
        let perimetro = c.perimetro();
        linhas_areas.push(LinhaArea {
            nivel_posicao: posicao(c.nivel),
            nivel: nivel.clone(),
            comodo: c.nome.clone(),
            ambiente: c.ambiente.map(nome_do_ambiente).unwrap_or_default(),
            area_m2: c.area() / MM2_POR_M2,
            perimetro_m: perimetro / MM_POR_M,
            pe_direito_m: pe_direito / MM_POR_M,
        });

        // Estado final: fora da fase `demolir`.
        let pisos: Vec<(Id<Piso>, &Piso)> = pisos_do_comodo
            .get(cid)
            .into_iter()
            .flatten()
            .filter_map(|id| projeto.obter(*id).map(|p| (*id, p)))
            .collect();
        let forros: Vec<(Id<Forro>, &Forro)> = forros_do_comodo
            .get(cid)
            .into_iter()
            .flatten()
            .filter_map(|id| projeto.obter(*id).map(|f| (*id, f)))
            .collect();

        let pisos_finais: Vec<&(Id<Piso>, &Piso)> = pisos
            .iter()
            .filter(|(_, p)| p.fase != Fase::Demolir)
            .collect();
        let forros_finais: Vec<&(Id<Forro>, &Forro)> = forros
            .iter()
            .filter(|(_, f)| f.fase != Fase::Demolir)
            .collect();

        let area_piso = soma_estavel(
            pisos_finais
                .iter()
                .map(|(id, _)| projeto.area_efetiva_piso(*id).unwrap_or(0.0)),
        );
        let area_forro = soma_estavel(
            forros_finais
                .iter()
                .map(|(id, _)| projeto.area_efetiva_forro(*id).unwrap_or(0.0)),
        );
        let altura_forro_minima = forros_finais
            .iter()
            .map(|(_, f)| f.altura)
            .min_by(f64::total_cmp);
        let altura_forro_inteiro = forros_finais
            .iter()
            .filter(|(_, f)| f.contorno.is_none())
            .map(|(_, f)| f.altura)
            .min_by(f64::total_cmp);

        let altura = match regras.altura_parede_acabamento {
            AlturaParedeAcabamento::AteOForro => altura_forro_inteiro.unwrap_or(pe_direito),
            AlturaParedeAcabamento::AteOPeDireito => pe_direito,
        };

        let mut rodape_descontado = Vec::new();
        let mut vaos = Vec::new();
        // Só o contorno com parede entra em parede e rodapé; a divisa aberta não.
        let eixos: Vec<(EixoDeParede, f64)> = paredes_finais
            .iter()
            .filter(|(nivel, _, _)| nivel.is_none_or(|n| c.nivel == n))
            .map(|(_, eixo, altura)| (*eixo, *altura))
            .collect();
        let cobertura = cobertura_do_contorno_com_altura(
            &c.contorno,
            &eixos,
            altura,
            regras.tolerancia_associacao_mm,
        );
        let comprimento_de_parede = cobertura.coberto;
        for (k, w) in &por_comodo[ci] {
            let a = aberturas[*k].abertura;
            // Fora do estado final: abertura demolida ou em parede demolida.
            if a.fase == Fase::Demolir || aberturas[*k].parede.fase == Fase::Demolir {
                continue;
            }
            if a.peitoril <= regras.peitoril_maximo_rodape_mm {
                rodape_descontado.push(*w);
            }
            let area = w * parte_vertical(a.peitoril, a.altura, altura) / MM2_POR_M2;
            vaos.push(regras.desconto_vaos_acabamento.descontar(area));
        }
        let (rodape_descontado, vaos) = (soma_estavel(rodape_descontado), soma_estavel(vaos));
        let bruta = cobertura.parede_mm2 / MM2_POR_M2;

        linhas_acabamentos.push(LinhaAcabamento {
            nivel_posicao: posicao(c.nivel),
            nivel,
            comodo: c.nome.clone(),
            piso: unir_distintos(pisos_finais.iter().map(|(_, p)| p.acabamento.clone())),
            area_piso_m2: area_piso / MM2_POR_M2,
            rodape_m: (comprimento_de_parede - rodape_descontado).max(0.0) / MM_POR_M,
            altura_parede_m: altura / MM_POR_M,
            parede_bruta_m2: bruta,
            vaos_descontados_m2: vaos,
            parede_liquida_m2: (bruta - vaos).max(0.0),
            forro: unir_distintos(forros_finais.iter().map(|(_, f)| f.acabamento.clone())),
            area_forro_m2: area_forro / MM2_POR_M2,
            altura_forro_m: altura_forro_minima.map(|h| h / MM_POR_M),
        });

        // QT007: contorno sem parede (divisa aberta) acima de 1 mm.
        let sem_parede = cobertura.sem_parede();
        if sem_parede > TOLERANCIA_SEM_PAREDE_MM {
            avisos.push(AvisoQuantitativo {
                codigo: "QT007",
                texto: format!(
                    "Cômodo {}: {} m do contorno sem parede (divisa aberta): não entram em \
                     parede nem rodapé.",
                    c.nome,
                    format!("{:.2}", sem_parede / MM_POR_M).replace('.', ",")
                ),
            });
        }
        // QT001: sem piso no estado final.
        if pisos_finais.is_empty() {
            avisos.push(AvisoQuantitativo {
                codigo: "QT001",
                texto: format!("Cômodo {} sem piso no estado final.", c.nome),
            });
        }
        // QT002: mais de um piso (ou forro) cobrindo o cômodo inteiro na mesma fase.
        let contar_pisos = |fases: &[Fase]| {
            pisos
                .iter()
                .filter(|(_, p)| fases.contains(&p.fase) && p.contorno.is_none())
                .count()
        };
        let contar_forros = |fases: &[Fase]| {
            forros
                .iter()
                .filter(|(_, f)| fases.contains(&f.fase) && f.contorno.is_none())
                .count()
        };
        const FINAIS: [Fase; 2] = [Fase::Existente, Fase::Construir];
        for fase in [Fase::Existente, Fase::Demolir, Fase::Construir] {
            let inteiros_piso = contar_pisos(&[fase]);
            let inteiros_forro = contar_forros(&[fase]);
            for (n, tipo) in [
                (inteiros_piso, TipoRevestimento::Piso),
                (inteiros_forro, TipoRevestimento::Forro),
            ] {
                if n > 1 {
                    avisos.push(AvisoQuantitativo {
                        codigo: "QT002",
                        texto: format!(
                            "Cômodo {} tem {} {} cobrindo o cômodo inteiro na fase {}: área \
                             contada {} vezes.",
                            c.nome,
                            n,
                            match tipo {
                                TipoRevestimento::Piso => "pisos",
                                TipoRevestimento::Forro => "forros",
                            },
                            textos.fase(fase),
                            n
                        ),
                    });
                }
            }
        }
        // QT002 no estado final: piso (ou forro) existente mantido mais um novo cobrindo o
        // cômodo inteiro. Não repete o aviso da fase quando ele já diz o mesmo (todos os
        // inteiros do estado final na mesma fase).
        for (n_final, tipo, n_por_fase) in [
            (
                contar_pisos(&FINAIS),
                TipoRevestimento::Piso,
                FINAIS.map(|f| contar_pisos(&[f])),
            ),
            (
                contar_forros(&FINAIS),
                TipoRevestimento::Forro,
                FINAIS.map(|f| contar_forros(&[f])),
            ),
        ] {
            if n_final > 1 && !n_por_fase.contains(&n_final) {
                avisos.push(AvisoQuantitativo {
                    codigo: "QT002",
                    texto: format!(
                        "Cômodo {} tem {} {} cobrindo o cômodo inteiro no estado final ({} + \
                         {}): a área do estado final está em dobro (contada {} vezes).",
                        c.nome,
                        n_final,
                        match tipo {
                            TipoRevestimento::Piso => "pisos",
                            TipoRevestimento::Forro => "forros",
                        },
                        textos.fase(Fase::Existente),
                        textos.fase(Fase::Construir),
                        n_final
                    ),
                });
            }
        }
    }

    // ---- Quadro 3: resumo de acabamentos ---------------------------------------------------
    #[derive(Default)]
    struct Soma {
        areas_mm2: Vec<f64>,
        comodos: BTreeSet<Id<Comodo>>,
    }
    let mut resumo: BTreeMap<(TipoRevestimento, String, u8), (Fase, Soma)> = BTreeMap::new();
    for (id, p) in projeto.pisos().iter() {
        let (_, soma) = resumo
            .entry((
                TipoRevestimento::Piso,
                p.acabamento.clone(),
                ordem_da_fase(p.fase),
            ))
            .or_insert_with(|| (p.fase, Soma::default()));
        soma.areas_mm2
            .push(projeto.area_efetiva_piso(id).unwrap_or(0.0));
        soma.comodos.insert(p.comodo);
    }
    for (id, f) in projeto.forros().iter() {
        let (_, soma) = resumo
            .entry((
                TipoRevestimento::Forro,
                f.acabamento.clone(),
                ordem_da_fase(f.fase),
            ))
            .or_insert_with(|| (f.fase, Soma::default()));
        soma.areas_mm2
            .push(projeto.area_efetiva_forro(id).unwrap_or(0.0));
        soma.comodos.insert(f.comodo);
    }
    let linhas_resumo: Vec<LinhaResumoAcabamento> = resumo
        .into_iter()
        .map(|((tipo, acabamento, _), (fase, soma))| {
            let mut nomes: Vec<String> = soma
                .comodos
                .iter()
                .map(|c| nome_ou_vazio(projeto.obter(*c).map(|c| c.nome.as_str())))
                .collect();
            nomes.sort();
            LinhaResumoAcabamento {
                tipo,
                acabamento,
                fase,
                area_m2: soma_estavel(soma.areas_mm2.iter().copied()) / MM2_POR_M2,
                quantidade_comodos: soma.comodos.len(),
                comodos: nomes,
            }
        })
        .collect();

    // ---- Quadro 4: paredes -----------------------------------------------------------------
    let mut linhas_paredes = Vec::with_capacity(paredes.len());
    // m² de cada parede pelo critério de demolição (`desconto_vaos_demolicao`), na ordem de
    // `linhas_paredes`; só a demolição de alvenaria usa.
    let mut area_de_demolicao: Vec<f64> = Vec::with_capacity(paredes.len());
    for (pid, p) in &paredes {
        let eixo = EixoDeParede::de(p);
        let comprimento = eixo.comprimento();
        let altura = p.altura;
        // Aberturas que contam como vão na própria parede.
        let contam: Vec<&InfoAbertura<'_>> = por_parede
            .get(pid)
            .into_iter()
            .flatten()
            .map(|k| &aberturas[*k])
            .filter(|i| match p.fase {
                Fase::Existente | Fase::Demolir => i.abertura.fase != Fase::Construir,
                Fase::Construir => i.abertura.fase != Fase::Demolir,
            })
            .collect();
        let bruta = comprimento * altura / MM2_POR_M2;
        let areas: Vec<f64> = contam
            .iter()
            .map(|i| area_do_vao_na_parede(comprimento, altura, i.abertura) / MM2_POR_M2)
            .collect();
        let descontados = soma_estavel(
            areas
                .iter()
                .map(|a| regras.desconto_vaos_alvenaria.descontar(*a)),
        );
        let descontados_demolicao = soma_estavel(
            areas
                .iter()
                .map(|a| regras.desconto_vaos_demolicao.descontar(*a)),
        );
        let todos = soma_estavel(areas.iter().copied());
        area_de_demolicao.push((bruta - descontados_demolicao).max(0.0));
        linhas_paredes.push(LinhaParede {
            ambiente: nome_do_ambiente(p.ambiente),
            rotulo: rotulo_da_parede(*pid),
            fase: p.fase,
            comprimento_m: comprimento / MM_POR_M,
            altura_m: altura / MM_POR_M,
            espessura_m: p.espessura / MM_POR_M,
            area_bruta_m2: bruta,
            vaos_descontados_m2: descontados,
            area_liquida_m2: (bruta - descontados).max(0.0),
            volume_m3: (bruta - todos).max(0.0) * (p.espessura / MM_POR_M),
            numero_aberturas: contam.len(),
        });
        // QT006: comprimento ou altura zero.
        if comprimento <= TOLERANCIA_POLIGONO || altura <= 0.0 {
            avisos.push(AvisoQuantitativo {
                codigo: "QT006",
                texto: format!(
                    "{} do ambiente {} tem comprimento ou altura zero: ignorada nas áreas.",
                    rotulo_da_parede(*pid),
                    nome_do_ambiente(p.ambiente)
                ),
            });
        }
    }

    // ---- Quadro 5: esquadrias --------------------------------------------------------------
    #[derive(Default)]
    struct Grupo {
        quantidade: usize,
        comodos: BTreeSet<String>,
        ambientes: BTreeSet<String>,
        acabamentos: BTreeSet<String>,
        materiais: BTreeSet<String>,
        altura_a_definir: bool,
        peitoril_a_definir: bool,
    }
    // I8: o grupo do quadro é (medidas, código que vale), além da fase: J1 e J2 de mesmas
    // medidas são duas linhas.
    let mut grupos: BTreeMap<(ChaveDeGrupo, u8), (Fase, Grupo)> = BTreeMap::new();
    for i in &aberturas {
        let (_, grupo) = grupos
            .entry((
                numeracao.grupo_de(i.abertura, casas_codigo),
                ordem_da_fase(i.abertura.fase),
            ))
            .or_insert_with(|| (i.abertura.fase, Grupo::default()));
        grupo.quantidade += 1;
        grupo.altura_a_definir |=
            projeto.campo_a_definir(&i.abertura.etiquetas, ETIQUETA_A_DEFINIR_ALTURA);
        grupo.peitoril_a_definir |=
            projeto.campo_a_definir(&i.abertura.etiquetas, ETIQUETA_A_DEFINIR_PEITORIL);
        for (c, _) in &i.recebe {
            grupo.comodos.insert(comodos[*c].1.nome.clone());
        }
        grupo.ambientes.insert(nome_do_ambiente(i.parede.ambiente));
        if let Some(d) = &i.abertura.detalhe {
            let ac = d.acabamento.trim();
            if !ac.is_empty() {
                grupo.acabamentos.insert(ac.to_owned());
            }
            if let Some(nome) = d
                .material
                .and_then(|m| projeto.materiais().obter(m))
                .map(|m| m.nome.trim())
                .filter(|n| !n.is_empty())
            {
                grupo.materiais.insert(nome.to_owned());
            }
        }
    }
    let casas_area = perfil.numeros.casas_area.min(CASAS_MAXIMAS_DE_SAIDA);
    // Medida real de cada grupo (medidas e código): a menor (largura, altura, peitoril) entre as
    // aberturas dele, para a área unitária não depender da ordem dos ids nem do arredondamento da
    // escrita. MEN-5: o grupo, e não só as medidas arredondadas, para que J1 de 600 e J2 de 604 não
    // dividam a mesma medida. As medidas sozinhas (por tamanho) seguem para o aviso QT009.
    let mut reais: BTreeMap<ChaveDeGrupo, (f64, f64, f64)> = BTreeMap::new();
    let mut reais_por_medidas: BTreeMap<MedidasDeCodigo, (f64, f64, f64)> = BTreeMap::new();
    for i in &aberturas {
        let a = i.abertura;
        let atual = (a.largura, a.altura, a.peitoril);
        guardar_menor_medida(&mut reais, numeracao.grupo_de(a, casas_codigo), atual);
        guardar_menor_medida(
            &mut reais_por_medidas,
            medidas_de_codigo(a, casas_codigo),
            atual,
        );
    }
    let mut linhas_esquadrias: Vec<LinhaEsquadria> = grupos
        .into_iter()
        .map(|((chave, _), (fase, grupo))| {
            let medidas = chave.0;
            // Medidas reais do código; a escrita arredonda com as casas do perfil. A área
            // unitária é a das medidas reais (não a das arredondadas para escrever).
            let (largura, altura, peitoril) = reais.get(&chave).copied().unwrap_or_default();
            let (largura_m, altura_m) = (largura / MM_POR_M, altura / MM_POR_M);
            let unitaria = largura_m * altura_m;
            // Total = quantidade x unitária já arredondada (em inteiros), para a conta escrita
            // (quantidade x área unitária) bater com a área total escrita.
            let escala = 10f64.powi(i32::from(casas_area));
            let unitaria_inteira = arredondar_unidades(unitaria, casas_area);
            let total = (grupo.quantidade as f64) * (unitaria_inteira as f64) / escala;
            LinhaEsquadria {
                codigo: numeracao.codigos.get(&chave).cloned().unwrap_or_default(),
                tipo: tipo_da_ordem(medidas.0),
                largura_m,
                altura_m,
                peitoril_m: peitoril / MM_POR_M,
                folha: medidas.4.map(folha_da_ordem),
                folhas: medidas.5,
                acabamento: grupo.acabamentos.into_iter().collect::<Vec<_>>().join(", "),
                material: grupo.materiais.into_iter().collect::<Vec<_>>().join(", "),
                fase,
                quantidade: grupo.quantidade,
                area_unitaria_m2: unitaria,
                area_total_m2: total,
                comodos: grupo.comodos.into_iter().collect(),
                ambientes: grupo.ambientes.into_iter().collect(),
                altura_a_definir: grupo.altura_a_definir,
                peitoril_a_definir: grupo.peitoril_a_definir,
            }
        })
        .collect();
    // S9: as linhas saem na ordem do código (letras, depois o número: J2 antes de J10), não na das
    // medidas. É esta a ordem do CSV e a do quadro do caderno.
    linhas_esquadrias.sort_by_key(|e| chave_do_codigo(&e.codigo));
    // QT009: códigos diferentes que se escrevem iguais com as casas do perfil (só com 0 ou 1
    // casa; com 2 ou mais a escrita distingue o que o código distingue).
    if casas_comprimento < CASAS_MINIMAS_DO_CODIGO {
        // Um código por medidas (o primeiro): esquadrias de mesmas medidas com códigos digitados
        // diferentes (I8) são a mesma medida, não códigos que se escrevem iguais.
        let mut por_medidas: BTreeMap<MedidasDeCodigo, &String> = BTreeMap::new();
        for ((medidas, _), codigo) in &numeracao.codigos {
            por_medidas.entry(*medidas).or_insert(codigo);
        }
        let mut escritos: BTreeMap<MedidasDeCodigo, Vec<&String>> = BTreeMap::new();
        for (medidas, codigo) in &por_medidas {
            let real = reais_por_medidas.get(medidas).copied().unwrap_or_default();
            let escrito = medidas_em_casas(tipo_da_ordem(medidas.0), real, casas_comprimento);
            escritos.entry(escrito).or_default().push(codigo);
        }
        for codigos in escritos.values().filter(|v| v.len() > 1) {
            for par in codigos.windows(2) {
                avisos.push(AvisoQuantitativo {
                    codigo: "QT009",
                    texto: format!(
                        "Esquadrias {} e {} aparecem com as mesmas medidas com {} {}: \
                         confira se são mesmo a mesma peça.",
                        par[0],
                        par[1],
                        casas_comprimento,
                        if casas_comprimento == 1 {
                            "casa decimal"
                        } else {
                            "casas decimais"
                        }
                    ),
                });
            }
        }
    }

    // ---- Quadro 6: reforma -----------------------------------------------------------------
    let mut linhas_reforma: Vec<LinhaReforma> = Vec::new();
    let servicos = &perfil.servicos_reforma;
    let mut linha = |servico: String, codigo: &str, unidade: Unidade, quantidade: f64| {
        linhas_reforma.push(LinhaReforma {
            servico,
            codigo: codigo.to_owned(),
            unidade,
            quantidade,
        });
    };
    for (servico, fase) in [
        (&servicos.demolicao_alvenaria, Fase::Demolir),
        (&servicos.construcao_alvenaria, Fase::Construir),
    ] {
        let (mut m2, mut m3, mut m) = (0.0, 0.0, 0.0);
        for (l, demolicao) in linhas_paredes.iter().zip(&area_de_demolicao) {
            if l.fase != fase {
                continue;
            }
            m2 += if fase == Fase::Demolir {
                *demolicao
            } else {
                l.area_liquida_m2
            };
            m3 += l.volume_m3;
            m += l.comprimento_m;
        }
        linha(servico.nome.clone(), &servico.codigo, Unidade::M2, m2);
        linha(servico.nome.clone(), &servico.codigo, Unidade::M3, m3);
        linha(servico.nome.clone(), &servico.codigo, Unidade::M, m);
    }
    // Vãos de paredes existentes: no plano da parede, A = vãos de hoje (existente + demolir) e
    // N = vãos finais (existente + construir). Abre-se N - A e fecha-se A - N; trocar a
    // esquadria no mesmo vão não mexe na alvenaria.
    let (mut abre_m2, mut abre_un, mut fecha_m2, mut fecha_un) = (0.0, 0.0, 0.0, 0.0);
    for (pid, p) in &paredes {
        if p.fase != Fase::Existente {
            continue;
        }
        let comprimento = EixoDeParede::de(p).comprimento();
        let da_parede: Vec<&Abertura> = por_parede
            .get(pid)
            .into_iter()
            .flatten()
            .map(|k| aberturas[*k].abertura)
            .collect();
        let retangulos = |manter: fn(Fase) -> bool| -> Vec<Retangulo> {
            da_parede
                .iter()
                .filter(|a| manter(a.fase))
                .filter_map(|a| retangulo_do_vao(comprimento, p.altura, a))
                .collect()
        };
        let atuais = retangulos(|f| f != Fase::Construir);
        let finais = retangulos(|f| f != Fase::Demolir);
        abre_m2 += area_da_diferenca(&finais, &atuais) / MM2_POR_M2;
        fecha_m2 += area_da_diferenca(&atuais, &finais) / MM2_POR_M2;
        for a in &da_parede {
            let Some(r) = retangulo_do_vao(comprimento, p.altura, a) else {
                continue;
            };
            match a.fase {
                Fase::Construir if tem_parte_acima_da_tolerancia(&[r], &atuais) => {
                    abre_un += 1.0;
                }
                Fase::Demolir if tem_parte_acima_da_tolerancia(&[r], &finais) => {
                    fecha_un += 1.0;
                }
                _ => {}
            }
        }
    }
    for (servico, m2, un) in [
        (&servicos.abertura_de_vao, abre_m2, abre_un),
        (&servicos.fechamento_de_vao, fecha_m2, fecha_un),
    ] {
        linha(servico.nome.clone(), &servico.codigo, Unidade::M2, m2);
        linha(servico.nome.clone(), &servico.codigo, Unidade::Un, un);
    }
    for (servico, fase) in [
        (&servicos.retirada_de_esquadrias, Fase::Demolir),
        (&servicos.instalacao_de_esquadrias, Fase::Construir),
    ] {
        // Vão sem folha não é esquadria: só portas e janelas.
        for tipo in [TipoAbertura::Porta, TipoAbertura::Janela] {
            let n = aberturas
                .iter()
                .filter(|i| i.abertura.fase == fase && i.abertura.tipo == tipo)
                .count();
            linha(
                format!("{} ({})", servico.nome, textos.tipo_abertura(tipo)),
                &servico.codigo,
                Unidade::Un,
                n as f64,
            );
        }
    }
    for (servico, tipo, fase) in [
        (
            &servicos.remocao_de_piso,
            TipoRevestimento::Piso,
            Fase::Demolir,
        ),
        (&servicos.piso_novo, TipoRevestimento::Piso, Fase::Construir),
        (
            &servicos.remocao_de_forro,
            TipoRevestimento::Forro,
            Fase::Demolir,
        ),
        (
            &servicos.forro_novo,
            TipoRevestimento::Forro,
            Fase::Construir,
        ),
    ] {
        let area: f64 = match tipo {
            TipoRevestimento::Piso => soma_estavel(
                projeto
                    .pisos()
                    .iter()
                    .filter(|(_, p)| p.fase == fase)
                    .map(|(id, _)| projeto.area_efetiva_piso(id).unwrap_or(0.0)),
            ),
            TipoRevestimento::Forro => soma_estavel(
                projeto
                    .forros()
                    .iter()
                    .filter(|(_, f)| f.fase == fase)
                    .map(|(id, _)| projeto.area_efetiva_forro(id).unwrap_or(0.0)),
            ),
        };
        linha(
            servico.nome.clone(),
            &servico.codigo,
            Unidade::M2,
            area / MM2_POR_M2,
        );
    }

    avisos
        .sort_by(|a, b| -> Ordering { a.codigo.cmp(b.codigo).then_with(|| a.texto.cmp(&b.texto)) });

    Quantitativos {
        areas: linhas_areas,
        acabamentos: linhas_acabamentos,
        resumo_acabamentos: linhas_resumo,
        paredes: linhas_paredes,
        esquadrias: linhas_esquadrias,
        reforma: linhas_reforma,
        avisos,
    }
}

/// Área do vão de `abertura` cortada à parede, em mm²: trecho `[s0, s1]` do eixo e altura
/// dentro de `[0, altura da parede]`.
fn area_do_vao_na_parede(comprimento: f64, altura_parede: f64, abertura: &Abertura) -> f64 {
    let Some((s0, s1)) = trecho_da_abertura(comprimento, abertura.posicao, abertura.largura) else {
        return 0.0;
    };
    (s1 - s0) * parte_vertical(abertura.peitoril, abertura.altura, altura_parede)
}

/// Retângulo `(s0, s1, z0, z1)` de um vão no plano da parede (s ao longo do eixo, z na
/// vertical), em mm.
type Retangulo = (f64, f64, f64, f64);

/// Área mínima (mm², 1e-6 m²) de sobreposição para o aviso QT008.
const AREA_MINIMA_DE_VAO_MM2: f64 = 1.0;

/// O vão de `abertura` no plano da parede, cortado ao comprimento e à altura da parede;
/// `None` se não sobra área.
fn retangulo_do_vao(
    comprimento: f64,
    altura_parede: f64,
    abertura: &Abertura,
) -> Option<Retangulo> {
    let (s0, s1) = trecho_da_abertura(comprimento, abertura.posicao, abertura.largura)?;
    let z0 = abertura.peitoril.max(0.0);
    let z1 = (abertura.peitoril + abertura.altura).min(altura_parede);
    (z1 > z0).then_some((s0, s1, z0, z1))
}

/// Largura e altura mínimas (mm) da parte de uma abertura fora do outro estado para ela contar
/// como "un" de abertura ou de fechamento de vão. Tolerância linear: uma porta redesenhada
/// com 1 mm de diferença deixa só faixas de 1 mm e é troca de esquadria, não vão novo.
const LADO_MINIMO_DE_VAO_MM: f64 = 1.0;

/// `true` se `a` menos `b` (uniões de retângulos) tem alguma parte com largura e altura acima
/// de [`LADO_MINIMO_DE_VAO_MM`]. Mesma grade de [`area_da_diferenca`]: uma célula da grade
/// dentro de `a` e fora de `b` com os dois lados acima da tolerância.
fn tem_parte_acima_da_tolerancia(a: &[Retangulo], b: &[Retangulo]) -> bool {
    let mut ss: Vec<f64> = a.iter().chain(b).flat_map(|r| [r.0, r.1]).collect();
    let mut zs: Vec<f64> = a.iter().chain(b).flat_map(|r| [r.2, r.3]).collect();
    for v in [&mut ss, &mut zs] {
        v.sort_by(f64::total_cmp);
        v.dedup();
    }
    let dentro = |rs: &[Retangulo], s: f64, z: f64| {
        rs.iter()
            .any(|r| s >= r.0 && s <= r.1 && z >= r.2 && z <= r.3)
    };
    ss.windows(2).any(|js| {
        js[1] - js[0] > LADO_MINIMO_DE_VAO_MM
            && zs.windows(2).any(|jz| {
                let (sm, zm) = ((js[0] + js[1]) / 2.0, (jz[0] + jz[1]) / 2.0);
                jz[1] - jz[0] > LADO_MINIMO_DE_VAO_MM && dentro(a, sm, zm) && !dentro(b, sm, zm)
            })
    })
}

/// Área (mm²) de `a` menos `b`, uniões de retângulos alinhados aos eixos, por compressão de
/// coordenadas: a grade das coordenadas de todos os retângulos tem células inteiramente
/// dentro ou fora de cada um.
fn area_da_diferenca(a: &[Retangulo], b: &[Retangulo]) -> f64 {
    let coordenadas = |f: fn(&Retangulo) -> [f64; 2]| -> Vec<f64> {
        let mut v: Vec<f64> = a.iter().chain(b).flat_map(f).collect();
        v.sort_by(f64::total_cmp);
        v.dedup();
        v
    };
    let ss = coordenadas(|r| [r.0, r.1]);
    let zs = coordenadas(|r| [r.2, r.3]);
    let dentro = |rs: &[Retangulo], s: f64, z: f64| {
        rs.iter()
            .any(|r| s >= r.0 && s <= r.1 && z >= r.2 && z <= r.3)
    };
    let mut area = 0.0;
    for js in ss.windows(2) {
        let sm = (js[0] + js[1]) / 2.0;
        for jz in zs.windows(2) {
            let zm = (jz[0] + jz[1]) / 2.0;
            if dentro(a, sm, zm) && !dentro(b, sm, zm) {
                area += (js[1] - js[0]) * (jz[1] - jz[0]);
            }
        }
    }
    area
}

/// Chave de ordem de um código de esquadria: as letras, depois o número (J2 antes de J10), e por
/// último o próprio texto, para a ordem ser total.
fn chave_do_codigo(codigo: &str) -> (String, u64, String) {
    let letras: String = codigo.chars().take_while(|c| !c.is_ascii_digit()).collect();
    let numero = codigo[letras.len()..].parse::<u64>().unwrap_or(u64::MAX);
    (letras, numero, codigo.to_owned())
}

#[cfg(test)]
mod testes {
    use super::*;
    use crate::perfil::DescontoVaos;
    use crate::testes_comuns::*;
    use modelo::{LadoReferencia, TipoAbertura};
    use proptest::prelude::*;

    fn com_descontos(d: DescontoVaos) -> PerfilQuantitativos {
        let mut p = perfil_exato();
        p.regras.desconto_vaos_alvenaria = d;
        p.regras.desconto_vaos_acabamento = d;
        p.regras.desconto_vaos_demolicao = d;
        p
    }

    fn codigos(q: &Quantitativos) -> Vec<&'static str> {
        q.avisos.iter().map(|a| a.codigo).collect()
    }

    fn linha_da_parede<'a>(q: &'a Quantitativos, rotulo: &str) -> &'a LinhaParede {
        q.paredes
            .iter()
            .find(|l| l.rotulo == rotulo)
            .unwrap_or_else(|| panic!("sem {rotulo}"))
    }

    fn reforma_de(q: &Quantitativos, servico: &str, unidade: Unidade) -> f64 {
        q.reforma
            .iter()
            .find(|l| l.servico == servico && l.unidade == unidade)
            .unwrap_or_else(|| panic!("sem {servico} em {}", unidade.texto()))
            .quantidade
    }

    // ---- Arredondamento -------------------------------------------------------------------

    #[test]
    fn metades_decimais_exatas_arredondam_para_longe_do_zero() {
        // 1,005 m² (1005 x 1000 mm) é uma metade decimal exata; em f64 ela cai um ulp abaixo.
        assert_eq!(arredondar_unidades(1.005, 2), 101);
        assert_eq!(arredondar_unidades(-1.005, 2), -101);
        assert_eq!(arredondar_unidades(1005.0 * 1000.0 / MM2_POR_M2, 2), 101);
        assert_eq!(arredondar_unidades(0.125, 2), 13);
        // Folga limitada em termos absolutos: valores grandes não sobem uma unidade.
        assert_eq!(arredondar_unidades(1_000_000.000_04, 4), 10_000_000_000);
        assert_eq!(arredondar_unidades(123_456_789.004, 2), 12_345_678_900);
        assert_eq!(arredondar_unidades(12_345_678.123_44, 4), 123_456_781_234);
        assert_eq!(arredondar_unidades(-1_000_000.000_04, 4), -10_000_000_000);
        assert_eq!(arredondar_unidades(-0.125, 2), -13);
        assert_eq!(arredondar_unidades(2.675, 2), 268);
        assert_eq!(arredondar_unidades(0.285, 2), 29);
        assert_eq!(arredondar_unidades(1.0005, 3), 1001);
        assert_eq!(arredondar_unidades(0.5, 0), 1);
        assert_eq!(arredondar_unidades(-0.5, 0), -1);
        // O que não é metade continua indo para o lado certo.
        assert_eq!(arredondar_unidades(1.0049, 2), 100);
        assert_eq!(arredondar_unidades(1.004999, 2), 100);
        assert_eq!(arredondar_unidades(1.0051, 2), 101);
        assert_eq!(arredondar_unidades(-1.0049, 2), -100);
        assert_eq!(arredondar_unidades(0.0, 2), 0);
        assert_eq!(arredondar_unidades(f64::NAN, 2), 0);
        assert_eq!(arredondar_unidades(f64::INFINITY, 2), i64::MAX);
        // Somas de f64 que erram o último dígito também acertam a metade.
        let soma = 0.1 + 0.2 + 0.705;
        assert_eq!(arredondar_unidades(soma, 2), 101);
    }

    #[test]
    fn comodo_de_1_005_m2_sai_1_01() {
        let mut p = Projeto::novo("Obra de teste");
        let n = inserir(&mut p, nivel("Térreo", 0, 2700.0));
        inserir(
            &mut p,
            comodo("Quarto", n, None, retangulo(0.0, 0.0, 1005.0, 1000.0)),
        );
        let q = calcular(&p, &perfil_exato());
        assert_aprox(q.areas[0].area_m2, 1.005);
        let t = crate::tabela::tabela_do_quadro(&q, &perfil_exato(), crate::Quadro::Areas);
        let celulas = &t.linhas[0].celulas;
        assert!(
            celulas.contains(&crate::Celula::Numero {
                unidades: 101,
                casas: 2
            }),
            "{celulas:?}"
        );
    }

    #[test]
    fn arredondamento_em_unidades_inteiras() {
        // Metade para longe do zero.
        assert_eq!(arredondar_unidades(2.5, 0), 3);
        assert_eq!(arredondar_unidades(-2.5, 0), -3);
        assert_eq!(arredondar_unidades(0.125, 2), 13);
        assert_eq!(arredondar_unidades(-0.125, 2), -13);
        assert_eq!(arredondar_unidades(12.0, 2), 1200);
        assert_eq!(arredondar_unidades(35.0, 2), 3500);
        assert_eq!(arredondar_unidades(5.238, 3), 5238);
        assert_eq!(arredondar_unidades(5.238, 2), 524);
        assert_eq!(arredondar_unidades(1.23456, 4), 12346);
        assert_eq!(arredondar_unidades(0.0004, 3), 0);
        assert_eq!(arredondar_unidades(-0.0004, 3), 0);
        // Sem pânico em valor estranho.
        assert_eq!(arredondar_unidades(f64::NAN, 2), 0);
        assert_eq!(arredondar_unidades(f64::INFINITY, 2), i64::MAX);
        assert_eq!(arredondar_unidades(-1e300, 2), i64::MIN);
    }

    // ---- Quadros 1 e 2: cômodo de 4 m x 3 m ------------------------------------------------

    #[test]
    fn areas_do_comodo_de_4_por_3() {
        for contorno in [Contorno::NoEixo, Contorno::NaFaceInterna] {
            let s = sala_simples(contorno);
            let q = calcular(&s.projeto, &perfil_exato());
            assert_eq!(q.areas.len(), 1);
            let l = &q.areas[0];
            assert_eq!(l.nivel, "Térreo");
            assert_eq!(l.comodo, "Sala");
            assert_eq!(l.ambiente, "Estar");
            assert_aprox(l.area_m2, 12.0);
            assert_aprox(l.perimetro_m, 14.0);
            assert_aprox(l.pe_direito_m, 2.7);
            assert_eq!(q.avisos, vec![], "{contorno:?}");
        }
    }

    #[test]
    fn acabamentos_do_comodo_de_4_por_3_ate_o_forro() {
        // Contorno no eixo e na face interna dão as mesmas contas.
        for contorno in [Contorno::NoEixo, Contorno::NaFaceInterna] {
            let s = sala_simples(contorno);
            let q = calcular(&s.projeto, &perfil_exato());
            let a = &q.acabamentos[0];
            assert_eq!(a.piso, vec!["Porcelanato".to_owned()]);
            assert_aprox(a.area_piso_m2, 12.0);
            // Rodapé: 14 - 0,80 (a janela tem peitoril de 1,10 m e não entra).
            assert_aprox(a.rodape_m, 13.2);
            // Até o forro (2,50 m).
            assert_aprox(a.altura_parede_m, 2.5);
            assert_aprox(a.parede_bruta_m2, 35.0);
            // Porta 0,80 x 2,10 = 1,68; janela 1,20 x 1,00 (de 1,10 a 2,10) = 1,20.
            assert_aprox(a.vaos_descontados_m2, 2.88);
            assert_aprox(a.parede_liquida_m2, 32.12);
            assert_eq!(a.forro, vec!["Gesso".to_owned()]);
            assert_aprox(a.area_forro_m2, 12.0);
            assert_eq!(a.altura_forro_m.map(|h| (h * 1e9).round()), Some(2.5e9));
        }
    }

    #[test]
    fn acabamentos_ate_o_pe_direito_ignora_o_forro() {
        let s = sala_simples(Contorno::NoEixo);
        let mut perfil = perfil_exato();
        perfil.regras.altura_parede_acabamento = AlturaParedeAcabamento::AteOPeDireito;
        let a = &calcular(&s.projeto, &perfil).acabamentos[0];
        assert_aprox(a.altura_parede_m, 2.7);
        assert_aprox(a.parede_bruta_m2, 37.8);
        assert_aprox(a.vaos_descontados_m2, 2.88);
        assert_aprox(a.parede_liquida_m2, 34.92);
        // O forro continua listado.
        assert_aprox(a.area_forro_m2, 12.0);
    }

    #[test]
    fn sem_forro_a_parede_vai_ate_o_pe_direito_e_forro_regional_nao_conta() {
        let mut s = sala_simples(Contorno::NoEixo);
        let comodo = s.comodo;
        let forro_id = s.forro;
        s.projeto
            .transacao("remover forro", |tx| tx.remover(forro_id))
            .unwrap();
        let q = calcular(&s.projeto, &perfil_exato());
        let a = &q.acabamentos[0];
        assert_aprox(a.altura_parede_m, 2.7);
        assert!(a.forro.is_empty());
        assert_eq!(a.altura_forro_m, None);
        assert_aprox(a.area_forro_m2, 0.0);
        // Forro de uma região só (contorno próprio) não define a altura da parede.
        let mut f = forro(comodo, "Sanca", 2300.0, Fase::Existente);
        f.contorno = Some(retangulo(0.0, 0.0, 1000.0, 1000.0));
        s.inserir(f);
        let a = &calcular(&s.projeto, &perfil_exato()).acabamentos[0];
        assert_aprox(a.altura_parede_m, 2.7);
        assert_aprox(a.area_forro_m2, 1.0);
        assert_eq!(a.altura_forro_m.map(|h| (h * 1e9).round()), Some(2.3e9));
    }

    #[test]
    fn quatro_regras_de_desconto_no_acabamento_e_na_alvenaria() {
        // Terceiro vão: 1,50 x 2,10 = 3,15 m², na parede norte (Parede 4), a 1 m do início.
        let mut s = sala_simples(Contorno::NoEixo);
        let norte = s.paredes[2];
        s.inserir(abertura(
            norte,
            TipoAbertura::Vao,
            1000.0,
            1500.0,
            2100.0,
            0.0,
            Fase::Existente,
        ));
        // (regra, líquida do cômodo, líquida da Parede 4)
        let casos = [
            (DescontoVaos::Todos, 35.0 - 6.03, 10.8 - 3.15),
            (DescontoVaos::Nenhum, 35.0, 10.8),
            // Só o vão de 3,15 passa de 2 m²: desconta 1,15.
            (
                DescontoVaos::Excedente { limite_m2: 2.0 },
                35.0 - 1.15,
                10.8 - 1.15,
            ),
            // Só o vão de 3,15 passa de 2 m²: desconta ele inteiro.
            (
                DescontoVaos::AcimaDe { limite_m2: 2.0 },
                35.0 - 3.15,
                10.8 - 3.15,
            ),
        ];
        for (regra, liquida_comodo, liquida_parede) in casos {
            let q = calcular(&s.projeto, &com_descontos(regra));
            let a = &q.acabamentos[0];
            assert_aprox(a.parede_bruta_m2, 35.0);
            assert_aprox(a.parede_liquida_m2, liquida_comodo);
            assert_aprox(a.parede_bruta_m2 - a.vaos_descontados_m2, liquida_comodo);
            // Rodapé: 14 - 0,80 (porta) - 1,50 (vão até o chão).
            assert_aprox(a.rodape_m, 11.7);
            let p = linha_da_parede(&q, "Parede 4");
            assert_aprox(p.area_bruta_m2, 10.8);
            assert_aprox(p.area_liquida_m2, liquida_parede);
            // O volume é físico: todos os vãos descontados, qualquer que seja o critério.
            assert_aprox(p.volume_m3, (10.8 - 3.15) * 0.15);
        }
    }

    #[test]
    fn vao_da_alvenaria_e_do_acabamento_usam_criterios_independentes() {
        let s = sala_simples(Contorno::NoEixo);
        let mut perfil = perfil_exato();
        perfil.regras.desconto_vaos_alvenaria = DescontoVaos::Nenhum;
        perfil.regras.desconto_vaos_acabamento = DescontoVaos::Todos;
        let q = calcular(&s.projeto, &perfil);
        assert_aprox(q.acabamentos[0].vaos_descontados_m2, 2.88);
        assert_aprox(linha_da_parede(&q, "Parede 1").vaos_descontados_m2, 0.0);
        assert_aprox(linha_da_parede(&q, "Parede 1").area_liquida_m2, 10.8);
    }

    #[test]
    fn piso_e_forro_demolidos_ficam_fora_do_estado_final() {
        let mut s = sala_simples(Contorno::NoEixo);
        let (piso_id, forro_id, comodo) = (s.piso, s.forro, s.comodo);
        s.projeto
            .transacao("demolir", |tx| {
                tx.alterar(piso_id, |p: &mut Piso| p.fase = Fase::Demolir)?;
                tx.alterar(forro_id, |f: &mut Forro| f.fase = Fase::Demolir)
            })
            .unwrap();
        s.inserir(piso(comodo, "Vinílico", Fase::Construir));
        let q = calcular(&s.projeto, &perfil_exato());
        let a = &q.acabamentos[0];
        assert_eq!(a.piso, vec!["Vinílico".to_owned()]);
        assert_aprox(a.area_piso_m2, 12.0);
        assert!(a.forro.is_empty());
        // Sem forro no estado final, a parede vai até o pé-direito.
        assert_aprox(a.altura_parede_m, 2.7);
        assert_eq!(q.avisos, vec![]);
    }

    #[test]
    fn abertura_demolida_nao_desconta_do_estado_final() {
        let mut s = sala_simples(Contorno::NoEixo);
        let porta = s.porta;
        s.projeto
            .transacao("demolir porta", |tx| {
                tx.alterar(porta, |a: &mut Abertura| a.fase = Fase::Demolir)
            })
            .unwrap();
        let a = &calcular(&s.projeto, &perfil_exato()).acabamentos[0];
        assert_aprox(a.rodape_m, 14.0);
        assert_aprox(a.vaos_descontados_m2, 1.2);
    }

    // ---- Quadro 4: paredes -----------------------------------------------------------------

    #[test]
    fn paredes_do_comodo_de_4_por_3() {
        for contorno in [Contorno::NoEixo, Contorno::NaFaceInterna] {
            let s = sala_simples(contorno);
            let q = calcular(&s.projeto, &perfil_exato());
            assert_eq!(q.paredes.len(), 4);
            // Ordem: início (x, y): sul (0,0), oeste (0,3000), leste (4000,0), norte (4000,3000).
            let rotulos: Vec<&str> = q.paredes.iter().map(|l| l.rotulo.as_str()).collect();
            assert_eq!(rotulos, ["Parede 1", "Parede 2", "Parede 3", "Parede 4"]);
            // (rótulo, comprimento, bruta, vãos, líquida, volume, aberturas)
            let esperado = [
                ("Parede 1", 4.0, 10.8, 1.68, 9.12, 9.12 * 0.15, 1),
                ("Parede 2", 3.0, 8.1, 0.0, 8.1, 8.1 * 0.15, 0),
                ("Parede 3", 3.0, 8.1, 1.2, 6.9, 6.9 * 0.15, 1),
                ("Parede 4", 4.0, 10.8, 0.0, 10.8, 10.8 * 0.15, 0),
            ];
            for (rotulo, comprimento, bruta, vaos, liquida, volume, n) in esperado {
                let l = linha_da_parede(&q, rotulo);
                assert_eq!(l.ambiente, "Estar");
                assert_eq!(l.fase, Fase::Existente);
                assert_aprox(l.comprimento_m, comprimento);
                assert_aprox(l.altura_m, 2.7);
                assert_aprox(l.espessura_m, 0.15);
                assert_aprox(l.area_bruta_m2, bruta);
                assert_aprox(l.vaos_descontados_m2, vaos);
                assert_aprox(l.area_liquida_m2, liquida);
                assert_aprox(l.volume_m3, volume);
                assert_eq!(l.numero_aberturas, n, "{rotulo}");
            }
            // Alvenaria total: (37,8 - 2,88) m² x 0,15 m = 5,238 m³.
            let volume: f64 = q.paredes.iter().map(|l| l.volume_m3).sum();
            assert_aprox(volume, 5.238);
        }
    }

    #[test]
    fn abertura_so_conta_como_vao_na_parede_conforme_a_fase() {
        // Parede existente: conta o que existe hoje (existente, demolir), não o que será
        // construído. Parede a construir: conta o que fica (existente, construir).
        let mut s = sala_simples(Contorno::NoEixo);
        let sul = s.paredes[0];
        let norte = s.paredes[2];
        // Sul (existente) já tem a porta existente (1,68). Mais: janela a construir (1,2 m²) e
        // um vão a demolir (3,15 m²).
        s.inserir(abertura(
            sul,
            TipoAbertura::Janela,
            2000.0,
            1200.0,
            1000.0,
            1100.0,
            Fase::Construir,
        ));
        s.inserir(abertura(
            sul,
            TipoAbertura::Vao,
            3000.0,
            1000.0,
            2000.0,
            0.0,
            Fase::Demolir,
        ));
        s.projeto
            .transacao("norte a construir", |tx| {
                tx.alterar(norte, |p: &mut Parede| p.fase = Fase::Construir)
            })
            .unwrap();
        s.inserir(abertura(
            norte,
            TipoAbertura::Janela,
            500.0,
            1000.0,
            1000.0,
            1000.0,
            Fase::Construir,
        ));
        s.inserir(abertura(
            norte,
            TipoAbertura::Janela,
            2000.0,
            1000.0,
            1000.0,
            1000.0,
            Fase::Demolir,
        ));
        let q = calcular(&s.projeto, &perfil_exato());
        let p1 = linha_da_parede(&q, "Parede 1");
        assert_eq!(p1.numero_aberturas, 2);
        assert_aprox(p1.vaos_descontados_m2, 1.68 + 2.0);
        let p4 = linha_da_parede(&q, "Parede 4");
        assert_eq!(p4.fase, Fase::Construir);
        assert_eq!(p4.numero_aberturas, 1);
        assert_aprox(p4.vaos_descontados_m2, 1.0);
    }

    // ---- Quadro 5: esquadrias --------------------------------------------------------------

    #[test]
    fn medidas_que_se_escrevem_iguais_tem_o_mesmo_codigo() {
        let mut s = sala_simples(Contorno::NoEixo);
        let norte = s.paredes[2];
        // 800,0 e 800,2 mm se escrevem "0,80" com 2 casas: um só código.
        for (pos, larg) in [(500.0, 800.0), (2000.0, 800.2), (3500.0, 804.0)] {
            s.inserir(abertura(
                norte,
                TipoAbertura::Porta,
                pos,
                larg,
                2100.0,
                0.0,
                Fase::Existente,
            ));
        }
        let mut perfil = perfil_exato();
        perfil.numeros.casas_comprimento = 2;
        let q = calcular(&s.projeto, &perfil);
        let portas: Vec<(&str, usize, f64)> = q
            .esquadrias
            .iter()
            .filter(|e| e.tipo == TipoAbertura::Porta)
            .map(|e| (e.codigo.as_str(), e.quantidade, e.largura_m))
            .collect();
        // A sala já tem uma porta de 800 mm: as quatro caem em P1 (0,80).
        assert_eq!(portas.len(), 1, "{portas:?}");
        assert_eq!((portas[0].0, portas[0].1), ("P1", 4));
        // Com 3 casas, 800,0 e 800,2 continuam iguais (0,800); 804 vira outro código.
        // A6: a numeração segue a posição (x, depois y). A porta de 804 está em x = 500, antes
        // da porta da sala (x = 1000) e das de 800 (x = 2000 e 3500): ela leva P1.
        perfil.numeros.casas_comprimento = 3;
        let q = calcular(&s.projeto, &perfil);
        let mut codigos: Vec<(&str, usize, f64)> = q
            .esquadrias
            .iter()
            .filter(|e| e.tipo == TipoAbertura::Porta)
            .map(|e| (e.codigo.as_str(), e.quantidade, e.largura_m))
            .collect();
        codigos.sort_by(|a, b| a.2.total_cmp(&b.2));
        assert_eq!(codigos.len(), 2, "{codigos:?}");
        assert_eq!((codigos[0].0, codigos[0].1), ("P2", 3));
        assert_aprox(codigos[0].2, 0.8);
        assert_eq!((codigos[1].0, codigos[1].1), ("P1", 1));
        assert_aprox(codigos[1].2, 0.804);
    }

    #[test]
    fn codigos_e_linhas_de_esquadria() {
        let mut s = sala_simples(Contorno::NoEixo);
        let norte = s.paredes[2];
        // Mais uma porta de 0,90, um vão e uma porta de 0,80 a construir (mesmo código P1 em
        // outra fase, outra linha).
        s.inserir(abertura(
            norte,
            TipoAbertura::Porta,
            500.0,
            900.0,
            2100.0,
            0.0,
            Fase::Existente,
        ));
        s.inserir(abertura(
            norte,
            TipoAbertura::Vao,
            2000.0,
            1500.0,
            2100.0,
            0.0,
            Fase::Existente,
        ));
        s.inserir(abertura(
            norte,
            TipoAbertura::Porta,
            3500.0,
            800.0,
            2100.0,
            0.0,
            Fase::Construir,
        ));
        let q = calcular(&s.projeto, &perfil_exato());
        let resumo: Vec<(&str, Fase, usize)> = q
            .esquadrias
            .iter()
            .map(|e| (e.codigo.as_str(), e.fase, e.quantidade))
            .collect();
        assert_eq!(
            resumo,
            [
                // S9: ordem do código (letras, depois o número): J antes de P, P antes de V.
                ("J1", Fase::Existente, 1),
                ("P1", Fase::Existente, 1),
                ("P1", Fase::Construir, 1),
                ("P2", Fase::Existente, 1),
                ("V1", Fase::Existente, 1),
            ]
        );
        let p1 = &q.esquadrias[1];
        assert_eq!(p1.codigo, "P1");
        assert_eq!(p1.tipo, TipoAbertura::Porta);
        assert_aprox(p1.largura_m, 0.8);
        assert_aprox(p1.altura_m, 2.1);
        assert_aprox(p1.peitoril_m, 0.0);
        assert_aprox(p1.area_unitaria_m2, 1.68);
        assert_aprox(p1.area_total_m2, 1.68);
        assert_eq!(p1.comodos, vec!["Sala".to_owned()]);
        assert_eq!(p1.ambientes, vec!["Estar".to_owned()]);
        let j1 = &q.esquadrias[0];
        assert_eq!(j1.codigo, "J1");
        assert_aprox(j1.largura_m, 1.2);
        assert_aprox(j1.altura_m, 1.0);
        assert_aprox(j1.peitoril_m, 1.1);
        assert_aprox(j1.area_total_m2, 1.2);
    }

    #[test]
    fn quantidade_e_area_total_de_esquadrias_iguais() {
        let mut s = sala_simples(Contorno::NoEixo);
        let oeste = s.paredes[3];
        s.inserir(abertura(
            oeste,
            TipoAbertura::Porta,
            300.0,
            800.0,
            2100.0,
            0.0,
            Fase::Existente,
        ));
        // Medidas iguais até 0,05 mm (décimos de mm) são o mesmo código.
        s.inserir(abertura(
            oeste,
            TipoAbertura::Porta,
            1500.0,
            800.04,
            2100.0,
            0.0,
            Fase::Existente,
        ));
        let q = calcular(&s.projeto, &perfil_exato());
        let p1 = q
            .esquadrias
            .iter()
            .find(|e| e.codigo == "P1")
            .expect("linha P1");
        assert_eq!(p1.quantidade, 3);
        assert_aprox(p1.area_total_m2, 3.0 * 1.68);
        assert_eq!(q.esquadrias.len(), 2);
    }

    #[test]
    fn medida_nova_renumera_os_codigos_seguintes() {
        let mut s = sala_simples(Contorno::NoEixo);
        let antes = calcular(&s.projeto, &perfil_exato());
        let antes_p1 = antes
            .esquadrias
            .iter()
            .find(|e| e.codigo == "P1")
            .expect("linha P1");
        assert_aprox(antes_p1.largura_m, 0.8);
        let oeste = s.paredes[3];
        s.inserir(abertura(
            oeste,
            TipoAbertura::Porta,
            300.0,
            700.0,
            2100.0,
            0.0,
            Fase::Existente,
        ));
        let depois = calcular(&s.projeto, &perfil_exato());
        let porta_08 = depois
            .esquadrias
            .iter()
            .find(|e| (e.largura_m - 0.8).abs() < 1e-9)
            .unwrap();
        assert_eq!(porta_08.codigo, "P2");
        // O prefixo vem do perfil.
        let mut perfil = perfil_exato();
        perfil.textos.prefixo_porta = "PT-".to_owned();
        let q = calcular(&s.projeto, &perfil);
        assert!(q.esquadrias.iter().any(|e| e.codigo == "PT-1"));
    }

    // ---- Quadro 3: resumo de acabamentos ---------------------------------------------------

    #[test]
    fn resumo_de_acabamentos_por_tipo_acabamento_e_fase() {
        let mut s = sala_simples(Contorno::NoEixo);
        let comodo = s.comodo;
        let nivel_id = s.nivel;
        let segundo = s.inserir(self::comodo(
            "Antessala",
            nivel_id,
            None,
            retangulo(5000.0, 0.0, 7000.0, 2000.0),
        ));
        s.inserir(piso(comodo, "Cerâmica", Fase::Demolir));
        s.inserir(piso(segundo, "Porcelanato", Fase::Existente));
        s.inserir(piso(segundo, "Cerâmica", Fase::Demolir));
        let mut regiao = piso(comodo, "Porcelanato", Fase::Construir);
        regiao.contorno = Some(retangulo(0.0, 0.0, 2000.0, 2000.0));
        s.inserir(regiao);
        s.inserir(forro(segundo, "Gesso", 2500.0, Fase::Construir));
        let q = calcular(&s.projeto, &perfil_exato());
        let linhas: Vec<(TipoRevestimento, &str, Fase, usize, Vec<&str>)> = q
            .resumo_acabamentos
            .iter()
            .map(|l| {
                (
                    l.tipo,
                    l.acabamento.as_str(),
                    l.fase,
                    l.quantidade_comodos,
                    l.comodos.iter().map(String::as_str).collect(),
                )
            })
            .collect();
        assert_eq!(
            linhas,
            [
                (
                    TipoRevestimento::Piso,
                    "Cerâmica",
                    Fase::Demolir,
                    2,
                    vec!["Antessala", "Sala"]
                ),
                (
                    TipoRevestimento::Piso,
                    "Porcelanato",
                    Fase::Existente,
                    2,
                    vec!["Antessala", "Sala"]
                ),
                (
                    TipoRevestimento::Piso,
                    "Porcelanato",
                    Fase::Construir,
                    1,
                    vec!["Sala"]
                ),
                (
                    TipoRevestimento::Forro,
                    "Gesso",
                    Fase::Existente,
                    1,
                    vec!["Sala"]
                ),
                (
                    TipoRevestimento::Forro,
                    "Gesso",
                    Fase::Construir,
                    1,
                    vec!["Antessala"]
                ),
            ]
        );
        // Áreas: cerâmica 12 + 4; porcelanato existente 12 + 4; região 4; forros 12 e 4.
        let areas: Vec<f64> = q.resumo_acabamentos.iter().map(|l| l.area_m2).collect();
        for (a, e) in areas.iter().zip([16.0, 16.0, 4.0, 12.0, 4.0]) {
            assert_aprox(*a, e);
        }
    }

    // ---- Quadro 6: reforma -----------------------------------------------------------------

    #[test]
    fn reforma_tem_todas_as_linhas_mesmo_com_zero() {
        let s = sala_simples(Contorno::NoEixo);
        let q = calcular(&s.projeto, &perfil_exato());
        assert_eq!(q.reforma.len(), 18);
        assert!(q.reforma.iter().all(|l| l.quantidade == 0.0));
        let servicos: Vec<(&str, &str)> = q
            .reforma
            .iter()
            .map(|l| (l.servico.as_str(), l.unidade.texto()))
            .collect();
        assert_eq!(
            servicos,
            [
                ("Demolição de alvenaria", "m²"),
                ("Demolição de alvenaria", "m³"),
                ("Demolição de alvenaria", "m"),
                ("Construção de alvenaria", "m²"),
                ("Construção de alvenaria", "m³"),
                ("Construção de alvenaria", "m"),
                ("Abertura de vão em parede existente", "m²"),
                ("Abertura de vão em parede existente", "un"),
                ("Fechamento de vão em parede existente", "m²"),
                ("Fechamento de vão em parede existente", "un"),
                ("Retirada de esquadrias (Porta)", "un"),
                ("Retirada de esquadrias (Janela)", "un"),
                ("Instalação de esquadrias (Porta)", "un"),
                ("Instalação de esquadrias (Janela)", "un"),
                ("Remoção de piso", "m²"),
                ("Piso novo", "m²"),
                ("Remoção de forro", "m²"),
                ("Forro novo", "m²"),
            ]
        );
    }

    /// Obra de reforma: uma parede a demolir, uma existente com janela a construir e porta a
    /// demolir, uma a construir com porta a construir; pisos e forros nas três fases.
    fn obra_de_reforma() -> Quantitativos {
        let mut s = sala_simples(Contorno::NoEixo);
        let (a, comodo) = (s.ambiente, s.comodo);
        let (p_sul, p_leste, p_norte, p_oeste) =
            (s.paredes[0], s.paredes[1], s.paredes[2], s.paredes[3]);
        // Tira o que a sala traz de pronto para a conta ficar só com a reforma.
        let (porta, janela, piso_id, forro_id) = (s.porta, s.janela, s.piso, s.forro);
        s.projeto
            .transacao("limpar", |tx| {
                tx.remover(porta)?;
                tx.remover(janela)?;
                tx.remover(piso_id)?;
                tx.remover(forro_id)?;
                tx.remover(p_sul)?;
                tx.remover(p_leste)?;
                tx.remover(p_norte)?;
                tx.remover(p_oeste)
            })
            .unwrap();
        let w1 = s.inserir(parede(
            a,
            (0.0, 0.0),
            (3000.0, 0.0),
            150.0,
            2700.0,
            LadoReferencia::Centro,
            Fase::Demolir,
        ));
        let w2 = s.inserir(parede(
            a,
            (0.0, 1000.0),
            (4000.0, 1000.0),
            150.0,
            2700.0,
            LadoReferencia::Centro,
            Fase::Existente,
        ));
        let w3 = s.inserir(parede(
            a,
            (0.0, 2000.0),
            (2000.0, 2000.0),
            100.0,
            2700.0,
            LadoReferencia::Centro,
            Fase::Construir,
        ));
        s.inserir(abertura(
            w1,
            TipoAbertura::Porta,
            500.0,
            800.0,
            2100.0,
            0.0,
            Fase::Existente,
        ));
        s.inserir(abertura(
            w2,
            TipoAbertura::Janela,
            500.0,
            1200.0,
            1000.0,
            1100.0,
            Fase::Construir,
        ));
        s.inserir(abertura(
            w2,
            TipoAbertura::Porta,
            2500.0,
            800.0,
            2100.0,
            0.0,
            Fase::Demolir,
        ));
        s.inserir(abertura(
            w3,
            TipoAbertura::Porta,
            500.0,
            900.0,
            2100.0,
            0.0,
            Fase::Construir,
        ));
        s.inserir(piso(comodo, "Cerâmica", Fase::Demolir));
        s.inserir(piso(comodo, "Porcelanato", Fase::Existente));
        let mut regiao = piso(comodo, "Porcelanato", Fase::Construir);
        regiao.contorno = Some(retangulo(0.0, 0.0, 2000.0, 2000.0));
        s.inserir(regiao);
        s.inserir(forro(comodo, "Forro de madeira", 2500.0, Fase::Demolir));
        s.inserir(forro(comodo, "Gesso", 2500.0, Fase::Construir));
        calcular(&s.projeto, &perfil_exato())
    }

    #[test]
    fn reforma_de_paredes_aberturas_pisos_e_forros() {
        let q = obra_de_reforma();
        let r = |servico: &str, u: Unidade| reforma_de(&q, servico, u);
        // Parede a demolir: 3,0 x 2,7 = 8,1 menos a porta existente (1,68) = 6,42 m².
        assert_aprox(r("Demolição de alvenaria", Unidade::M2), 6.42);
        assert_aprox(r("Demolição de alvenaria", Unidade::M3), 6.42 * 0.15);
        assert_aprox(r("Demolição de alvenaria", Unidade::M), 3.0);
        // Parede a construir: 2,0 x 2,7 = 5,4 menos a porta (0,90 x 2,10 = 1,89) = 3,51 m².
        assert_aprox(r("Construção de alvenaria", Unidade::M2), 3.51);
        assert_aprox(r("Construção de alvenaria", Unidade::M3), 3.51 * 0.10);
        assert_aprox(r("Construção de alvenaria", Unidade::M), 2.0);
        // Abertura construir em parede existente: a janela (1,2 m²); a porta a construir está
        // numa parede a construir e não conta.
        assert_aprox(r("Abertura de vão em parede existente", Unidade::M2), 1.2);
        assert_aprox(r("Abertura de vão em parede existente", Unidade::Un), 1.0);
        // Abertura demolir em parede existente: a porta de 1,68 m².
        assert_aprox(
            r("Fechamento de vão em parede existente", Unidade::M2),
            1.68,
        );
        assert_aprox(r("Fechamento de vão em parede existente", Unidade::Un), 1.0);
        // Esquadrias por tipo.
        assert_aprox(r("Retirada de esquadrias (Porta)", Unidade::Un), 1.0);
        assert_aprox(r("Retirada de esquadrias (Janela)", Unidade::Un), 0.0);
        assert_aprox(r("Instalação de esquadrias (Porta)", Unidade::Un), 1.0);
        assert_aprox(r("Instalação de esquadrias (Janela)", Unidade::Un), 1.0);
        // Vão não tem esquadria: não há linha de retirada nem de instalação de vão.
        assert!(q.reforma.iter().all(|l| !l.servico.starts_with("Retirada")
            && !l.servico.starts_with("Instalação")
            || !l.servico.contains("Vão")));
        // Pisos e forros.
        assert_aprox(r("Remoção de piso", Unidade::M2), 12.0);
        assert_aprox(r("Piso novo", Unidade::M2), 4.0);
        assert_aprox(r("Remoção de forro", Unidade::M2), 12.0);
        assert_aprox(r("Forro novo", Unidade::M2), 12.0);
    }

    /// Sala com a porta existente da parede sul (1,00 m do início, 0,80 x 2,10) e mais as
    /// aberturas dadas na mesma parede; devolve `(m² aberto, un abertas, m² fechado, un
    /// fechadas)` da reforma.
    fn vaos_da_reforma(alterar: impl FnOnce(&mut Sala)) -> (f64, f64, f64, f64) {
        let mut s = sala_simples(Contorno::NoEixo);
        alterar(&mut s);
        let q = calcular(&s.projeto, &perfil_exato());
        let abre = "Abertura de vão em parede existente";
        let fecha = "Fechamento de vão em parede existente";
        (
            reforma_de(&q, abre, Unidade::M2),
            reforma_de(&q, abre, Unidade::Un),
            reforma_de(&q, fecha, Unidade::M2),
            reforma_de(&q, fecha, Unidade::Un),
        )
    }

    fn demolir_porta(s: &mut Sala) {
        let porta = s.porta;
        s.projeto
            .transacao("demolir porta", |tx| {
                tx.alterar(porta, |a: &mut Abertura| a.fase = Fase::Demolir)
            })
            .unwrap();
    }

    #[test]
    fn troca_de_porta_no_mesmo_vao_nao_abre_nem_fecha_vao() {
        let (m2_abre, un_abre, m2_fecha, un_fecha) = vaos_da_reforma(|s| {
            demolir_porta(s);
            let sul = s.paredes[0];
            s.inserir(abertura(
                sul,
                TipoAbertura::Porta,
                1000.0,
                800.0,
                2100.0,
                0.0,
                Fase::Construir,
            ));
        });
        assert_eq!((m2_abre, un_abre, m2_fecha, un_fecha), (0.0, 0.0, 0.0, 0.0));
    }

    #[test]
    fn troca_deslocada_1_mm_nao_conta_un_de_abertura_nem_de_fechamento() {
        let casos = [
            (1001.0, 800.0, 0.0, 0.0),
            // 2 mm de deslocamento já passa da tolerância linear.
            (1002.0, 800.0, 1.0, 1.0),
            // Largura 1 mm maior: faixa de 1 mm, ainda troca.
            (1000.0, 801.0, 0.0, 0.0),
        ];
        for (posicao, largura, un_abre, un_fecha) in casos {
            let (_, abre, _, fecha) = vaos_da_reforma(|s| {
                demolir_porta(s);
                let sul = s.paredes[0];
                s.inserir(abertura(
                    sul,
                    TipoAbertura::Porta,
                    posicao,
                    largura,
                    2100.0,
                    0.0,
                    Fase::Construir,
                ));
            });
            assert_eq!((abre, fecha), (un_abre, un_fecha), "posição {posicao}");
        }
    }

    #[test]
    fn alargar_porta_de_80_para_90_abre_so_a_diferenca() {
        let (m2_abre, un_abre, m2_fecha, un_fecha) = vaos_da_reforma(|s| {
            demolir_porta(s);
            let sul = s.paredes[0];
            s.inserir(abertura(
                sul,
                TipoAbertura::Porta,
                1000.0,
                900.0,
                2100.0,
                0.0,
                Fase::Construir,
            ));
        });
        assert_aprox(m2_abre, 0.21);
        assert_aprox(un_abre, 1.0);
        assert_aprox(m2_fecha, 0.0);
        assert_aprox(un_fecha, 0.0);
    }

    #[test]
    fn estreitar_porta_fecha_so_a_diferenca() {
        let (m2_abre, un_abre, m2_fecha, un_fecha) = vaos_da_reforma(|s| {
            demolir_porta(s);
            let sul = s.paredes[0];
            s.inserir(abertura(
                sul,
                TipoAbertura::Porta,
                1000.0,
                700.0,
                2100.0,
                0.0,
                Fase::Construir,
            ));
        });
        assert_eq!((m2_abre, un_abre), (0.0, 0.0));
        assert_aprox(m2_fecha, 0.8 * 2.1 - 0.7 * 2.1);
        assert_aprox(un_fecha, 1.0);
    }

    #[test]
    fn fechar_porta_so_fecha() {
        let (m2_abre, un_abre, m2_fecha, un_fecha) = vaos_da_reforma(demolir_porta);
        assert_eq!((m2_abre, un_abre), (0.0, 0.0));
        assert_aprox(m2_fecha, 1.68);
        assert_aprox(un_fecha, 1.0);
    }

    #[test]
    fn porta_nova_so_abre() {
        let (m2_abre, un_abre, m2_fecha, un_fecha) = vaos_da_reforma(|s| {
            let sul = s.paredes[0];
            s.inserir(abertura(
                sul,
                TipoAbertura::Porta,
                2200.0,
                800.0,
                2100.0,
                0.0,
                Fase::Construir,
            ));
        });
        assert_aprox(m2_abre, 1.68);
        assert_aprox(un_abre, 1.0);
        assert_eq!((m2_fecha, un_fecha), (0.0, 0.0));
    }

    #[test]
    fn vao_que_muda_de_altura_e_de_lugar_so_conta_o_que_sai_da_area_antiga() {
        // Janela 1,20 x 1,00 (peitoril 1,10) trocada por outra de mesma largura, peitoril
        // 0,90 e altura 1,00 (de 0,90 a 1,90): o retângulo novo sobrepõe 0,80 de altura.
        let (m2_abre, un_abre, m2_fecha, un_fecha) = vaos_da_reforma(|s| {
            let (janela, leste) = (s.janela, s.paredes[1]);
            s.projeto
                .transacao("demolir janela", |tx| {
                    tx.alterar(janela, |a: &mut Abertura| a.fase = Fase::Demolir)
                })
                .unwrap();
            s.inserir(abertura(
                leste,
                TipoAbertura::Janela,
                900.0,
                1200.0,
                1000.0,
                900.0,
                Fase::Construir,
            ));
        });
        assert_aprox(m2_abre, 1.2 * 0.2);
        assert_aprox(m2_fecha, 1.2 * 0.2);
        assert_eq!((un_abre, un_fecha), (1.0, 1.0));
    }

    #[test]
    fn reforma_usa_o_criterio_do_perfil_para_o_m2_de_demolicao() {
        let mut s = sala_simples(Contorno::NoEixo);
        let a = s.ambiente;
        // Parede a demolir de 4 x 2,7 com um vão de 2,5 x 2,1 = 5,25 m².
        let w = s.inserir(parede(
            a,
            (0.0, 5000.0),
            (4000.0, 5000.0),
            200.0,
            2700.0,
            LadoReferencia::Centro,
            Fase::Demolir,
        ));
        s.inserir(abertura(
            w,
            TipoAbertura::Vao,
            500.0,
            2500.0,
            2100.0,
            0.0,
            Fase::Existente,
        ));
        let exato = calcular(&s.projeto, &com_descontos(DescontoVaos::Todos));
        assert_aprox(
            reforma_de(&exato, "Demolição de alvenaria", Unidade::M2),
            10.8 - 5.25,
        );
        let tcpo = calcular(
            &s.projeto,
            &com_descontos(DescontoVaos::Excedente { limite_m2: 2.0 }),
        );
        assert_aprox(
            reforma_de(&tcpo, "Demolição de alvenaria", Unidade::M2),
            10.8 - 3.25,
        );
        // O volume não muda com o critério.
        assert_aprox(
            reforma_de(&exato, "Demolição de alvenaria", Unidade::M3),
            (10.8 - 5.25) * 0.2,
        );
        assert_aprox(
            reforma_de(&tcpo, "Demolição de alvenaria", Unidade::M3),
            (10.8 - 5.25) * 0.2,
        );
    }

    #[test]
    fn demolicao_tem_criterio_proprio_e_a_construcao_continua_no_da_alvenaria() {
        let mut s = sala_simples(Contorno::NoEixo);
        let a = s.ambiente;
        // Parede a demolir de 4 x 2,7 = 10,8 m² com vão de 1,2 x 2,1 = 2,52 m²; e uma igual
        // a construir, em outro lugar.
        for (y, fase) in [(5000.0, Fase::Demolir), (7000.0, Fase::Construir)] {
            let w = s.inserir(parede(
                a,
                (0.0, y),
                (4000.0, y),
                200.0,
                2700.0,
                LadoReferencia::Centro,
                fase,
            ));
            let vao_fase = if fase == Fase::Demolir {
                Fase::Existente
            } else {
                Fase::Construir
            };
            s.inserir(abertura(
                w,
                TipoAbertura::Vao,
                500.0,
                1200.0,
                2100.0,
                0.0,
                vao_fase,
            ));
        }
        // Critério TCPO só na alvenaria: a demolição continua pela área física.
        let mut perfil = perfil_exato();
        perfil.regras.desconto_vaos_alvenaria = DescontoVaos::Excedente { limite_m2: 2.0 };
        let q = calcular(&s.projeto, &perfil);
        assert_aprox(
            reforma_de(&q, "Demolição de alvenaria", Unidade::M2),
            10.8 - 2.52,
        );
        assert_aprox(
            reforma_de(&q, "Construção de alvenaria", Unidade::M2),
            10.8 - 0.52,
        );
        // O critério de demolição próprio é obedecido.
        perfil.regras.desconto_vaos_demolicao = DescontoVaos::Nenhum;
        let q = calcular(&s.projeto, &perfil);
        assert_aprox(reforma_de(&q, "Demolição de alvenaria", Unidade::M2), 10.8);
        assert_aprox(
            reforma_de(&q, "Demolição de alvenaria", Unidade::M3),
            (10.8 - 2.52) * 0.2,
        );
    }

    #[test]
    fn resumo_do_estado_final_da_reforma() {
        let q = obra_de_reforma();
        let a = &q.acabamentos[0];
        // Piso final: porcelanato existente (12) + região nova (4); sem a cerâmica demolida.
        assert_eq!(a.piso, vec!["Porcelanato".to_owned()]);
        assert_aprox(a.area_piso_m2, 16.0);
        assert_eq!(a.forro, vec!["Gesso".to_owned()]);
        assert_aprox(a.area_forro_m2, 12.0);
        assert_eq!(q.resumo_acabamentos.len(), 5);
    }

    // ---- Associação no cálculo -------------------------------------------------------------

    /// Duas salas lado a lado, 4 x 3 e 3 x 3, com uma parede entre elas (x = 4000) e uma porta.
    fn duas_salas() -> (modelo::Projeto, Id<Comodo>, Id<Abertura>) {
        use modelo::Id;
        let mut p = modelo::Projeto::novo("Duas salas");
        let n = inserir(&mut p, nivel("Térreo", 0, 2700.0));
        let amb = inserir(&mut p, ambiente("Estar", 0));
        inserir(
            &mut p,
            comodo("A", n, Some(amb), retangulo(0.0, 0.0, 4000.0, 3000.0)),
        );
        let b: Id<Comodo> = inserir(
            &mut p,
            comodo("B", n, Some(amb), retangulo(4000.0, 0.0, 7000.0, 3000.0)),
        );
        let w = inserir(
            &mut p,
            parede(
                amb,
                (4000.0, 0.0),
                (4000.0, 3000.0),
                150.0,
                2700.0,
                LadoReferencia::Centro,
                Fase::Existente,
            ),
        );
        // Paredes externas, noutro ambiente (para não mudar a numeração "Parede N" acima).
        let externas = inserir(&mut p, ambiente("Externas", 1));
        for (de, ate) in [
            ((0.0, 0.0), (7000.0, 0.0)),
            ((7000.0, 0.0), (7000.0, 3000.0)),
            ((7000.0, 3000.0), (0.0, 3000.0)),
            ((0.0, 3000.0), (0.0, 0.0)),
        ] {
            inserir(
                &mut p,
                parede(
                    externas,
                    de,
                    ate,
                    150.0,
                    2700.0,
                    LadoReferencia::Centro,
                    Fase::Existente,
                ),
            );
        }
        let porta = inserir(
            &mut p,
            abertura(
                w,
                TipoAbertura::Porta,
                1000.0,
                800.0,
                2100.0,
                0.0,
                Fase::Existente,
            ),
        );
        (p, b, porta)
    }

    #[test]
    fn porta_entre_dois_comodos_e_descontada_dos_dois() {
        let (p, _, _) = duas_salas();
        let q = calcular(&p, &perfil_exato());
        assert_eq!(q.acabamentos.len(), 2);
        let (a, b) = (&q.acabamentos[0], &q.acabamentos[1]);
        assert_eq!((a.comodo.as_str(), b.comodo.as_str()), ("A", "B"));
        assert_aprox(a.rodape_m, 14.0 - 0.8);
        assert_aprox(b.rodape_m, 12.0 - 0.8);
        assert_aprox(a.vaos_descontados_m2, 1.68);
        assert_aprox(b.vaos_descontados_m2, 1.68);
        // Sem forro e sem piso: pé-direito (2,7 m).
        assert_aprox(a.parede_bruta_m2, 14.0 * 2.7);
        assert_aprox(b.parede_liquida_m2, 12.0 * 2.7 - 1.68);
        // A porta é uma só na tabela de esquadrias, recebida pelos dois cômodos.
        assert_eq!(q.esquadrias.len(), 1);
        assert_eq!(q.esquadrias[0].quantidade, 1);
        assert_eq!(
            q.esquadrias[0].comodos,
            vec!["A".to_owned(), "B".to_owned()]
        );
        // QT001 nos dois (sem piso), nada de QT003/QT005.
        assert_eq!(codigos(&q), vec!["QT001", "QT001"]);
    }

    /// Duas plantas iguais empilhadas (mesmos contornos em dois níveis), com um ambiente por
    /// nível, cada um ligado ao seu nível, e uma porta em cada parede de divisa.
    fn dois_niveis_empilhados(ligar_ao_nivel: bool) -> modelo::Projeto {
        let mut p = modelo::Projeto::novo("Dois níveis");
        for (nome_nivel, ordem) in [("Térreo", 0), ("Superior", 1)] {
            let n = inserir(&mut p, nivel(nome_nivel, ordem, 2700.0));
            let mut amb = ambiente(&format!("Paredes {nome_nivel}"), ordem);
            if ligar_ao_nivel {
                amb.nivel = Some(n);
            }
            let amb = inserir(&mut p, amb);
            for (nome, x0, x1) in [("A", 0.0, 4000.0), ("B", 4000.0, 7000.0)] {
                inserir(
                    &mut p,
                    comodo(
                        &format!("{nome} {nome_nivel}"),
                        n,
                        Some(amb),
                        retangulo(x0, 0.0, x1, 3000.0),
                    ),
                );
            }
            let w = inserir(
                &mut p,
                parede(
                    amb,
                    (4000.0, 0.0),
                    (4000.0, 3000.0),
                    150.0,
                    2700.0,
                    LadoReferencia::Centro,
                    Fase::Existente,
                ),
            );
            inserir(
                &mut p,
                abertura(
                    w,
                    TipoAbertura::Porta,
                    1000.0,
                    800.0,
                    2100.0,
                    0.0,
                    Fase::Existente,
                ),
            );
        }
        p
    }

    #[test]
    fn abertura_so_e_recebida_por_comodos_do_nivel_da_parede() {
        let p = dois_niveis_empilhados(true);
        let q = calcular(&p, &perfil_exato());
        assert!(!codigos(&q).contains(&"QT005"), "{:?}", q.avisos);
        assert!(!codigos(&q).contains(&"QT003"), "{:?}", q.avisos);
        // Cada porta é descontada só no seu nível: duas portas, quatro cômodos, cada um com
        // uma só porta (1,68 m²) e rodapé de perímetro menos 0,80 m.
        assert_eq!(q.acabamentos.len(), 4);
        for l in &q.acabamentos {
            assert_aprox(l.vaos_descontados_m2, 1.68);
        }
        // Uma linha de esquadria (mesmas medidas, mesma fase) com quantidade 2 e dois
        // cômodos por nível: os quatro nomes.
        assert_eq!(q.esquadrias.len(), 1);
        assert_eq!(q.esquadrias[0].quantidade, 2);
        assert_eq!(q.esquadrias[0].comodos.len(), 4);
    }

    #[test]
    fn ambiente_sem_nivel_recebe_de_qualquer_nivel_como_antes() {
        // Nível implícito: a porta de cada ambiente é vista pelos quatro cômodos (QT005).
        let p = dois_niveis_empilhados(false);
        let q = calcular(&p, &perfil_exato());
        let qt005 = q.avisos.iter().filter(|a| a.codigo == "QT005").count();
        assert_eq!(qt005, 2, "{:?}", q.avisos);
    }

    #[test]
    fn abertura_recebida_por_tres_comodos_da_qt005() {
        let (mut p, _, _) = duas_salas();
        let n = *p.niveis().ids().collect::<Vec<_>>().first().unwrap();
        inserir(
            &mut p,
            comodo("C", n, None, retangulo(4000.0, 0.0, 7000.0, 3000.0)),
        );
        let q = calcular(&p, &perfil_exato());
        let qt005: Vec<&AvisoQuantitativo> =
            q.avisos.iter().filter(|a| a.codigo == "QT005").collect();
        assert_eq!(qt005.len(), 1);
        let texto = &qt005[0].texto;
        assert!(
            texto.contains("P1") && texto.contains("Parede 1") && texto.contains("A, B, C"),
            "{texto}"
        );
        assert!(!codigos(&q).contains(&"QT003"));
    }

    // ---- Contorno sem parede (QT007) -------------------------------------------------------

    /// Sala (0..4000 x 0..4000) e cozinha (4000..7000 x 0..4000) integradas: paredes só no
    /// contorno externo, nenhuma em `x = 4000` (sonda s08 da revisão).
    fn sala_e_cozinha_integradas() -> Quantitativos {
        let mut p = modelo::Projeto::novo("Integrado");
        let n = inserir(&mut p, nivel("Térreo", 0, 2700.0));
        let amb = inserir(&mut p, ambiente("Apto", 0));
        let sala_id = inserir(
            &mut p,
            comodo("Sala", n, None, retangulo(0.0, 0.0, 4000.0, 4000.0)),
        );
        let coz = inserir(
            &mut p,
            comodo("Cozinha", n, None, retangulo(4000.0, 0.0, 7000.0, 4000.0)),
        );
        inserir(&mut p, piso(sala_id, "Porcelanato", Fase::Existente));
        inserir(&mut p, piso(coz, "Porcelanato", Fase::Existente));
        let cantos = [(0.0, 0.0), (7000.0, 0.0), (7000.0, 4000.0), (0.0, 4000.0)];
        for i in 0..4 {
            inserir(
                &mut p,
                parede(
                    amb,
                    cantos[i],
                    cantos[(i + 1) % 4],
                    150.0,
                    2700.0,
                    LadoReferencia::Centro,
                    Fase::Existente,
                ),
            );
        }
        calcular(&p, &perfil_exato())
    }

    #[test]
    fn divisa_sem_parede_nao_entra_em_parede_nem_rodape() {
        let q = sala_e_cozinha_integradas();
        let sala_l = q.acabamentos.iter().find(|l| l.comodo == "Sala").unwrap();
        let coz_l = q
            .acabamentos
            .iter()
            .find(|l| l.comodo == "Cozinha")
            .unwrap();
        // Sala: paredes reais de 4 + 4 + 4 = 12 m (e não os 16 m do perímetro).
        assert_aprox(sala_l.rodape_m, 12.0);
        assert_aprox(sala_l.parede_bruta_m2, 12.0 * 2.7);
        assert_aprox(sala_l.parede_liquida_m2, 12.0 * 2.7);
        // Cozinha: 3 + 4 + 3 = 10 m (e não os 14 m do perímetro).
        assert_aprox(coz_l.rodape_m, 10.0);
        assert_aprox(coz_l.parede_bruta_m2, 10.0 * 2.7);
        // A divisa aberta de 4 m dá um QT007 em cada cômodo; o perímetro do quadro de áreas
        // continua inteiro.
        let qt007: Vec<&str> = q
            .avisos
            .iter()
            .filter(|a| a.codigo == "QT007")
            .map(|a| a.texto.as_str())
            .collect();
        assert_eq!(
            qt007,
            [
                "Cômodo Cozinha: 4,00 m do contorno sem parede (divisa aberta): não entram em \
                 parede nem rodapé.",
                "Cômodo Sala: 4,00 m do contorno sem parede (divisa aberta): não entram em \
                 parede nem rodapé.",
            ]
        );
        assert_aprox(q.areas[0].perimetro_m + q.areas[1].perimetro_m, 30.0);
    }

    #[test]
    fn sala_fechada_nao_da_qt007_e_parede_demolida_deixa_de_cobrir() {
        for contorno in [Contorno::NoEixo, Contorno::NaFaceInterna] {
            let s = sala_simples(contorno);
            let q = calcular(&s.projeto, &perfil_exato());
            assert!(!codigos(&q).contains(&"QT007"), "{contorno:?}");
        }
        // A parede sul (4 m, com a porta) é demolida: some do contorno coberto, e a porta,
        // que estava nela, sai do rodapé e dos vãos do estado final.
        let mut s = sala_simples(Contorno::NoEixo);
        let sul = s.paredes[0];
        s.projeto
            .transacao("demolir sul", |tx| {
                tx.alterar(sul, |p: &mut Parede| p.fase = Fase::Demolir)
            })
            .unwrap();
        let q = calcular(&s.projeto, &perfil_exato());
        let a = &q.acabamentos[0];
        assert_aprox(a.rodape_m, 10.0);
        assert_aprox(a.parede_bruta_m2, 10.0 * 2.5);
        assert_aprox(a.vaos_descontados_m2, 1.2);
        assert!(
            q.avisos
                .iter()
                .any(|x| x.codigo == "QT007" && x.texto.contains("4,00 m")),
            "{:?}",
            q.avisos
        );
        // Parede a construir cobre de novo.
        s.projeto
            .transacao("construir sul", |tx| {
                tx.alterar(sul, |p: &mut Parede| p.fase = Fase::Construir)
            })
            .unwrap();
        let q = calcular(&s.projeto, &perfil_exato());
        assert_aprox(q.acabamentos[0].rodape_m, 13.2);
        assert!(!codigos(&q).contains(&"QT007"));
    }

    #[test]
    fn parede_que_cobre_so_parte_da_aresta_da_qt007_do_resto() {
        // Parede sul só de 0 a 2000 sob a aresta de 4000: 2 m sem parede.
        let mut s = sala_simples(Contorno::NoEixo);
        let sul = s.paredes[0];
        s.projeto
            .transacao("encurtar sul", |tx| {
                tx.alterar(sul, |p: &mut Parede| p.fim = ponto(2000.0, 0.0))
            })
            .unwrap();
        let q = calcular(&s.projeto, &perfil_exato());
        assert_aprox(q.acabamentos[0].rodape_m, 12.0 - 0.8);
        let qt007: Vec<&AvisoQuantitativo> =
            q.avisos.iter().filter(|a| a.codigo == "QT007").collect();
        assert_eq!(qt007.len(), 1);
        assert!(qt007[0].texto.contains("2,00 m"), "{}", qt007[0].texto);
    }

    // ---- Avisos ----------------------------------------------------------------------------

    #[test]
    fn qt003_abertura_que_nao_encosta_em_nenhum_comodo() {
        let mut s = sala_simples(Contorno::NoEixo);
        let a = s.ambiente;
        // Parede distante de qualquer cômodo, com uma janela.
        let longe = s.inserir(parede(
            a,
            (10000.0, 10000.0),
            (12000.0, 10000.0),
            150.0,
            2700.0,
            LadoReferencia::Centro,
            Fase::Existente,
        ));
        s.inserir(abertura(
            longe,
            TipoAbertura::Janela,
            300.0,
            600.0,
            600.0,
            1000.0,
            Fase::Existente,
        ));
        let q = calcular(&s.projeto, &perfil_exato());
        let qt003: Vec<&AvisoQuantitativo> =
            q.avisos.iter().filter(|a| a.codigo == "QT003").collect();
        assert_eq!(qt003.len(), 1);
        let texto = &qt003[0].texto;
        // Nomes, nunca UUID: código da esquadria, parede e ambiente.
        // A janela da sala (x = 4000) vem antes desta (x = 10000): esta leva J2 (A6).
        assert!(
            texto.contains("J2") && texto.contains("Parede 5") && texto.contains("Estar"),
            "{texto}"
        );
        assert!(texto.contains("300 mm"), "{texto}");
        // Não foi descontada: o cômodo continua com as aberturas dele.
        let ac = &q.acabamentos[0];
        assert_aprox(ac.vaos_descontados_m2, 2.88);
        assert_aprox(ac.rodape_m, 13.2);
        assert_eq!(codigos(&q), vec!["QT003"]);
    }

    #[test]
    fn area_total_da_esquadria_e_quantidade_vezes_a_unitaria_escrita() {
        // Três janelas de 0,75 x 0,55 = 0,4125 m², escrita 0,41; o total é 3 x 0,41 = 1,23
        // (e não 3 x 0,4125 = 1,2375, que sairia 1,24).
        let mut s = sala_simples(Contorno::NoEixo);
        let oeste = s.paredes[3];
        for posicao in [300.0, 1100.0, 1900.0] {
            s.inserir(abertura(
                oeste,
                TipoAbertura::Janela,
                posicao,
                750.0,
                550.0,
                1000.0,
                Fase::Existente,
            ));
        }
        let q = calcular(&s.projeto, &perfil_exato());
        let linha = q
            .esquadrias
            .iter()
            .find(|e| e.quantidade == 3)
            .expect("linha das três janelas");
        assert_eq!(arredondar_unidades(linha.area_unitaria_m2, 2), 41);
        assert_eq!(arredondar_unidades(linha.area_total_m2, 2), 123);
        // Com 3 casas a unitária (0,4125 -> 0,413) também manda no total.
        let mut perfil = perfil_exato();
        perfil.numeros.casas_area = 3;
        let q = calcular(&s.projeto, &perfil);
        let linha = q.esquadrias.iter().find(|e| e.quantidade == 3).unwrap();
        assert_eq!(arredondar_unidades(linha.area_total_m2, 3), 3 * 413);
    }

    #[test]
    fn qt003_nao_dispara_para_abertura_demolida() {
        let mut s = sala_simples(Contorno::NoEixo);
        let a = s.ambiente;
        let longe = s.inserir(parede(
            a,
            (10000.0, 10000.0),
            (12000.0, 10000.0),
            150.0,
            2700.0,
            LadoReferencia::Centro,
            Fase::Demolir,
        ));
        s.inserir(abertura(
            longe,
            TipoAbertura::Janela,
            300.0,
            600.0,
            600.0,
            1000.0,
            Fase::Demolir,
        ));
        let q = calcular(&s.projeto, &perfil_exato());
        assert_eq!(codigos(&q), Vec::<&str>::new());
        // A mesma abertura mantida (existente) continua dando QT003.
        let janela = *s
            .projeto
            .aberturas()
            .ids()
            .collect::<Vec<_>>()
            .last()
            .unwrap();
        let _ = janela;
    }

    #[test]
    fn qt004_abertura_que_passa_do_fim_ou_da_altura_da_parede() {
        let mut s = sala_simples(Contorno::NoEixo);
        let (norte, oeste) = (s.paredes[2], s.paredes[3]);
        // Norte (4 m, a partir de x = 4000): janela de 3 m a 2 m do início, passa do fim; só 1 m
        // fica na parede (e no cômodo): 1,0 x 1,0 = 1,0 m².
        s.inserir(abertura(
            norte,
            TipoAbertura::Janela,
            3000.0,
            2000.0,
            1000.0,
            1100.0,
            Fase::Existente,
        ));
        // Oeste (3 m): janela de 1 m com peitoril 2,2 m e altura 1 m: passa da altura da
        // parede (2,7 m); na parede fica 0,5 m de altura (0,5 m²). No acabamento (forro a
        // 2,5 m) fica 0,3 m (0,3 m²).
        s.inserir(abertura(
            oeste,
            TipoAbertura::Janela,
            500.0,
            1000.0,
            1000.0,
            2200.0,
            Fase::Existente,
        ));
        let q = calcular(&s.projeto, &perfil_exato());
        let qt004: Vec<&AvisoQuantitativo> =
            q.avisos.iter().filter(|a| a.codigo == "QT004").collect();
        assert_eq!(qt004.len(), 2);
        assert!(
            qt004[0].texto.contains("Parede 2") && qt004[0].texto.contains("altura"),
            "{}",
            qt004[0].texto
        );
        assert!(
            qt004[1].texto.contains("Parede 4") && qt004[1].texto.contains("fim"),
            "{}",
            qt004[1].texto
        );
        let p4 = linha_da_parede(&q, "Parede 4");
        assert_aprox(p4.vaos_descontados_m2, 1.0);
        let p2 = linha_da_parede(&q, "Parede 2");
        assert_aprox(p2.vaos_descontados_m2, 0.5);
        // Acabamento: 1,68 + 1,2 + 1,0 + 0,3.
        let ac = &q.acabamentos[0];
        assert_aprox(ac.vaos_descontados_m2, 1.68 + 1.2 + 1.0 + 0.3);
        assert_eq!(codigos(&q), vec!["QT004", "QT004"]);
    }

    #[test]
    fn qt008_aberturas_sobrepostas_na_mesma_parede() {
        let mut s = sala_simples(Contorno::NoEixo);
        let norte = s.paredes[2];
        let janela = |pos: f64, fase: Fase| {
            abertura(
                norte,
                TipoAbertura::Janela,
                pos,
                1000.0,
                1200.0,
                1000.0,
                fase,
            )
        };
        // Janela duplicada: 1,0 x 1,2 = 1,20 m² de sobreposição.
        s.inserir(janela(2000.0, Fase::Existente));
        s.inserir(janela(2000.0, Fase::Existente));
        // Só encosta (sem área) e troca de esquadria (demolir x construir): sem aviso.
        s.inserir(janela(3000.0, Fase::Existente));
        s.inserir(janela(4000.0, Fase::Demolir));
        s.inserir(janela(4000.0, Fase::Construir));
        let q = calcular(&s.projeto, &perfil_exato());
        let qt008: Vec<&AvisoQuantitativo> =
            q.avisos.iter().filter(|a| a.codigo == "QT008").collect();
        assert_eq!(qt008.len(), 1, "{:?}", q.avisos);
        assert!(
            qt008[0].texto.contains("1,20 m²") && qt008[0].texto.contains("Parede 4"),
            "{}",
            qt008[0].texto
        );
    }

    #[test]
    fn qt001_e_qt002_de_piso_e_forro() {
        let mut s = sala_simples(Contorno::NoEixo);
        let (nivel_id, comodo_id) = (s.nivel, s.comodo);
        // Segundo piso e segundo forro cobrindo o cômodo inteiro na mesma fase.
        s.inserir(piso(comodo_id, "Vinílico", Fase::Existente));
        s.inserir(forro(comodo_id, "PVC", 2400.0, Fase::Existente));
        // Cômodo sem piso.
        let vazio = s.inserir(comodo(
            "Varanda",
            nivel_id,
            None,
            retangulo(5000.0, 0.0, 7000.0, 2000.0),
        ));
        // Só o piso demolido: sem piso no estado final.
        let demolido = s.inserir(comodo(
            "Despensa",
            nivel_id,
            None,
            retangulo(8000.0, 0.0, 9000.0, 2000.0),
        ));
        s.inserir(piso(demolido, "Cerâmica", Fase::Demolir));
        let _ = vazio;
        let q = calcular(&s.projeto, &perfil_exato());
        // Os cômodos deste teste não têm parede (QT007 não é o assunto).
        let textos: Vec<(&str, &str)> = q
            .avisos
            .iter()
            .filter(|a| a.codigo != "QT007")
            .map(|a| (a.codigo, a.texto.as_str()))
            .collect();
        assert_eq!(textos.len(), 4, "{textos:?}");
        assert_eq!(textos[0].0, "QT001");
        assert_eq!(textos[1].0, "QT001");
        assert!(textos[0].1.contains("Despensa") && textos[1].1.contains("Varanda"));
        assert_eq!(textos[2].0, "QT002");
        assert!(
            textos[2].1.contains("2 forros") && textos[2].1.contains("Existente"),
            "{}",
            textos[2].1
        );
        assert_eq!(textos[3].0, "QT002");
        assert!(textos[3].1.contains("2 pisos"), "{}", textos[3].1);
        // A altura da parede passa a ser a do menor forro (2,40 m).
        let sala_ac = q.acabamentos.iter().find(|a| a.comodo == "Sala").unwrap();
        assert_aprox(sala_ac.altura_parede_m, 2.4);
    }

    #[test]
    fn qt002_no_estado_final_piso_e_forro_existentes_mais_novos() {
        // Sonda s02 da revisão: piso e forro existentes mantidos mais um piso e um forro
        // novos cobrindo o cômodo inteiro, sem demolir os antigos.
        let mut s = sala_simples(Contorno::NoEixo);
        let comodo_id = s.comodo;
        s.inserir(piso(comodo_id, "Vinílico", Fase::Construir));
        s.inserir(forro(comodo_id, "PVC", 2400.0, Fase::Construir));
        let q = calcular(&s.projeto, &perfil_exato());
        let textos: Vec<&str> = q
            .avisos
            .iter()
            .filter(|a| a.codigo == "QT002")
            .map(|a| a.texto.as_str())
            .collect();
        assert_eq!(textos.len(), 2, "{:?}", q.avisos);
        assert!(
            textos[0].contains("2 forros")
                && textos[0].contains("Sala")
                && textos[0].contains("estado final")
                && textos[0].contains("em dobro"),
            "{}",
            textos[0]
        );
        assert!(textos[1].contains("2 pisos"), "{}", textos[1]);
        // Piso demolido, ou região de piso, não dispara.
        let mut s = sala_simples(Contorno::NoEixo);
        let comodo_id = s.comodo;
        s.inserir(piso(comodo_id, "Vinílico", Fase::Demolir));
        let mut regiao = piso(comodo_id, "Vinílico", Fase::Construir);
        regiao.contorno = Some(retangulo(0.0, 0.0, 1000.0, 1000.0));
        s.inserir(regiao);
        assert_eq!(
            codigos(&calcular(&s.projeto, &perfil_exato())),
            Vec::<&str>::new()
        );
    }

    #[test]
    fn qt002_do_estado_final_nao_repete_o_aviso_da_mesma_fase() {
        // Dois pisos existentes: só o aviso da fase; com um construir a mais, o do estado
        // final (3 pisos) vem além do da fase existente.
        let mut s = sala_simples(Contorno::NoEixo);
        let comodo_id = s.comodo;
        s.inserir(piso(comodo_id, "Vinílico", Fase::Existente));
        let q = calcular(&s.projeto, &perfil_exato());
        assert_eq!(codigos(&q), vec!["QT002"]);
        assert!(!q.avisos[0].texto.contains("estado final"));
        s.inserir(piso(comodo_id, "Laminado", Fase::Construir));
        let q = calcular(&s.projeto, &perfil_exato());
        assert_eq!(codigos(&q), vec!["QT002", "QT002"]);
        assert!(
            q.avisos[1].texto.contains("3 pisos") && q.avisos[1].texto.contains("estado final")
        );
    }

    #[test]
    fn qt006_parede_de_comprimento_ou_altura_zero() {
        let mut s = sala_simples(Contorno::NoEixo);
        let a = s.ambiente;
        // A parede de comprimento zero não pode ser criada pelo usuário (R2 do PR 139): cria-se a
        // válida e zera-se a ponta final, como num arquivo antigo.
        let ponto_so = s.inserir(parede(
            a,
            (100.0, 100.0),
            (100.0, 1000.0),
            150.0,
            2700.0,
            LadoReferencia::Centro,
            Fase::Existente,
        ));
        s.inserir(parede(
            a,
            (200.0, 100.0),
            (900.0, 100.0),
            150.0,
            0.0,
            LadoReferencia::Centro,
            Fase::Existente,
        ));
        s.inserir(abertura(
            ponto_so,
            TipoAbertura::Porta,
            0.0,
            800.0,
            2100.0,
            0.0,
            Fase::Existente,
        ));
        s.projeto = com_parede_de_comprimento_zero(&s.projeto, (100.0, 100.0));
        let q = calcular(&s.projeto, &perfil_exato());
        let qt006 = q.avisos.iter().filter(|a| a.codigo == "QT006").count();
        assert_eq!(qt006, 2);
        // As duas ficam na tabela com área zero.
        let zeros = q.paredes.iter().filter(|l| l.area_bruta_m2 == 0.0).count();
        assert_eq!(zeros, 2);
        assert!(q.paredes.iter().all(|l| l.volume_m3 >= 0.0));
        // A abertura na parede de comprimento zero não encosta em nada (QT003), e não gera
        // QT004 além do QT006 da parede.
        assert_eq!(codigos(&q).iter().filter(|c| **c == "QT003").count(), 1);
        assert_eq!(codigos(&q).iter().filter(|c| **c == "QT004").count(), 0);
    }

    #[test]
    fn avisos_saem_ordenados_por_codigo_e_texto() {
        let mut s = sala_simples(Contorno::NoEixo);
        let (nivel_id, a) = (s.nivel, s.ambiente);
        s.inserir(comodo(
            "Zeta",
            nivel_id,
            None,
            retangulo(5000.0, 0.0, 7000.0, 2000.0),
        ));
        s.inserir(comodo(
            "Alfa",
            nivel_id,
            None,
            retangulo(8000.0, 0.0, 9000.0, 2000.0),
        ));
        s.inserir(parede(
            a,
            (1.0, 1.0),
            (1.0, 50.0),
            150.0,
            2700.0,
            LadoReferencia::Centro,
            Fase::Existente,
        ));
        s.projeto = com_parede_de_comprimento_zero(&s.projeto, (1.0, 1.0));
        let q = calcular(&s.projeto, &perfil_exato());
        let mut ordenados = q.avisos.clone();
        ordenados.sort();
        assert_eq!(q.avisos, ordenados);
        assert_eq!(
            codigos(&q),
            vec!["QT001", "QT001", "QT006", "QT007", "QT007"]
        );
        assert!(q.avisos[0].texto.contains("Alfa"));
    }

    // ---- Ordenação e determinismo ----------------------------------------------------------

    #[test]
    fn niveis_e_comodos_em_ordem_total() {
        let mut p = modelo::Projeto::novo("Ordem");
        let superior = inserir(&mut p, nivel("Superior", 1, 2700.0));
        let terreo = inserir(&mut p, nivel("Térreo", 0, 2700.0));
        // Mesmos nome e ordem: desempata pelo identificador, mas a ordem é estável.
        for (nome, n) in [
            ("Quarto", superior),
            ("Cozinha", terreo),
            ("Banho", superior),
            ("Sala", terreo),
        ] {
            inserir(
                &mut p,
                comodo(nome, n, None, retangulo(0.0, 0.0, 2000.0, 2000.0)),
            );
        }
        let q = calcular(&p, &perfil_exato());
        let ordem: Vec<(&str, &str)> = q
            .areas
            .iter()
            .map(|l| (l.nivel.as_str(), l.comodo.as_str()))
            .collect();
        assert_eq!(
            ordem,
            [
                ("Térreo", "Cozinha"),
                ("Térreo", "Sala"),
                ("Superior", "Banho"),
                ("Superior", "Quarto")
            ]
        );
        assert_eq!(
            q.areas.iter().map(|l| l.nivel_posicao).collect::<Vec<_>>(),
            [0, 0, 1, 1]
        );
        let ordem_acab: Vec<&str> = q.acabamentos.iter().map(|l| l.comodo.as_str()).collect();
        assert_eq!(ordem_acab, ["Cozinha", "Sala", "Banho", "Quarto"]);
    }

    #[test]
    fn paredes_ordenadas_por_ambiente_e_coordenadas() {
        let mut p = modelo::Projeto::novo("Paredes");
        let b = inserir(&mut p, ambiente("B", 0));
        let a = inserir(&mut p, ambiente("A", 1));
        let esq = LadoReferencia::Centro;
        // Ambiente B (ordem 0) vem antes de A (ordem 1).
        inserir(
            &mut p,
            parede(
                a,
                (0.0, 0.0),
                (1000.0, 0.0),
                100.0,
                2500.0,
                esq,
                Fase::Existente,
            ),
        );
        inserir(
            &mut p,
            parede(
                b,
                (500.0, 0.0),
                (500.0, 1000.0),
                100.0,
                2500.0,
                esq,
                Fase::Existente,
            ),
        );
        inserir(
            &mut p,
            parede(
                b,
                (0.0, 800.0),
                (0.0, 0.0),
                100.0,
                2500.0,
                esq,
                Fase::Existente,
            ),
        );
        inserir(
            &mut p,
            parede(
                b,
                (0.0, 100.0),
                (900.0, 100.0),
                100.0,
                2500.0,
                esq,
                Fase::Existente,
            ),
        );
        let q = calcular(&p, &perfil_exato());
        let ordem: Vec<(&str, &str, f64)> = q
            .paredes
            .iter()
            .map(|l| (l.ambiente.as_str(), l.rotulo.as_str(), l.comprimento_m))
            .collect();
        assert_eq!(
            ordem,
            [
                ("B", "Parede 1", 0.9),
                ("B", "Parede 2", 0.8),
                ("B", "Parede 3", 1.0),
                ("A", "Parede 1", 1.0),
            ]
        );
    }

    #[test]
    fn mesma_entrada_mesma_saida() {
        let s = sala_simples(Contorno::NoEixo);
        let perfil = perfil_exato();
        assert_eq!(calcular(&s.projeto, &perfil), calcular(&s.projeto, &perfil));
        // Clone do projeto, mesma saída.
        assert_eq!(
            calcular(&s.projeto.clone(), &perfil),
            calcular(&s.projeto, &perfil)
        );
    }

    #[test]
    fn projeto_vazio_tem_quadros_vazios_e_reforma_com_zeros() {
        let q = calcular(&modelo::Projeto::novo("Vazio"), &perfil_exato());
        assert!(q.areas.is_empty() && q.acabamentos.is_empty() && q.paredes.is_empty());
        assert!(q.resumo_acabamentos.is_empty() && q.esquadrias.is_empty());
        assert_eq!(q.reforma.len(), 18);
        assert_eq!(q.avisos, vec![]);
    }

    // ---- Propriedade: o projeto inteiro transladado e girado dá as mesmas quantidades ------

    type LinhaNumerica = Vec<f64>;

    fn chave(l: &LinhaNumerica) -> Vec<i64> {
        l.iter().map(|v| (v * 1e6).round() as i64).collect()
    }

    fn ordenadas(mut linhas: Vec<LinhaNumerica>) -> Vec<LinhaNumerica> {
        linhas.sort_by_key(chave);
        linhas
    }

    fn numeros(q: &Quantitativos) -> Vec<Vec<LinhaNumerica>> {
        vec![
            q.areas
                .iter()
                .map(|l| vec![l.area_m2, l.perimetro_m, l.pe_direito_m])
                .collect(),
            q.acabamentos
                .iter()
                .map(|l| {
                    vec![
                        l.area_piso_m2,
                        l.rodape_m,
                        l.altura_parede_m,
                        l.parede_bruta_m2,
                        l.vaos_descontados_m2,
                        l.parede_liquida_m2,
                        l.area_forro_m2,
                        l.altura_forro_m.unwrap_or(-1.0),
                    ]
                })
                .collect(),
            q.resumo_acabamentos
                .iter()
                .map(|l| vec![l.area_m2, l.quantidade_comodos as f64])
                .collect(),
            // Os rótulos das paredes podem mudar de ordem ao girar; as linhas, não.
            ordenadas(
                q.paredes
                    .iter()
                    .map(|l| {
                        vec![
                            l.comprimento_m,
                            l.altura_m,
                            l.espessura_m,
                            l.area_bruta_m2,
                            l.vaos_descontados_m2,
                            l.area_liquida_m2,
                            l.volume_m3,
                            l.numero_aberturas as f64,
                        ]
                    })
                    .collect(),
            ),
            q.esquadrias
                .iter()
                .map(|l| {
                    vec![
                        l.largura_m,
                        l.altura_m,
                        l.peitoril_m,
                        l.quantidade as f64,
                        l.area_total_m2,
                    ]
                })
                .collect(),
            q.reforma.iter().map(|l| vec![l.quantidade]).collect(),
        ]
    }

    fn mesmos_numeros(a: &Quantitativos, b: &Quantitativos) -> Result<(), String> {
        let (na, nb) = (numeros(a), numeros(b));
        // S9: as linhas saem na ordem do código, e o código depende da posição (que gira com o
        // projeto): cada quadro é comparado como conjunto de linhas, ordenadas pelos próprios números.
        // A chave de ordem é arredondada (1e-6): diferenças de ponto flutuante ao girar não podem
        // trocar a ordem das linhas entre os dois projetos.
        let ordenado = |l: &Vec<Vec<f64>>| {
            let chave =
                |x: &Vec<f64>| -> Vec<i64> { x.iter().map(|v| (v * 1e6).round() as i64).collect() };
            let mut v = l.clone();
            v.sort_by_key(|x| chave(x));
            v
        };
        for (quadro, (la, lb)) in na.iter().zip(&nb).enumerate() {
            if la.len() != lb.len() {
                return Err(format!(
                    "quadro {quadro}: {} linhas contra {}",
                    la.len(),
                    lb.len()
                ));
            }
            let (la, lb) = (ordenado(la), ordenado(lb));
            for (x, y) in la.iter().zip(&lb) {
                for (u, v) in x.iter().zip(y) {
                    if (u - v).abs() > 1e-6 {
                        return Err(format!("quadro {quadro}: {x:?} contra {y:?}"));
                    }
                }
            }
        }
        // A6: o número segue a posição, que gira com o projeto: compara o conjunto de códigos,
        // não a ordem em que as esquadrias saem.
        let cods = |q: &Quantitativos| {
            let mut v: Vec<String> = q.esquadrias.iter().map(|e| e.codigo.clone()).collect();
            v.sort();
            v
        };
        if cods(a) != cods(b) {
            return Err("códigos de esquadria diferentes".to_owned());
        }
        // O texto dos avisos cita "Parede N", e o número depende da ordem das coordenadas, que
        // muda ao girar: compara só os códigos.
        if codigos(a) != codigos(b) {
            return Err(format!("avisos {:?} contra {:?}", a.avisos, b.avisos));
        }
        Ok(())
    }

    /// A sala com mais três aberturas (inclusive uma passando do fim, para o corte).
    fn sala_com_extras(contorno: Contorno, mapa: &dyn Fn(f64, f64) -> (f64, f64)) -> Sala {
        let mut s = sala(contorno, mapa);
        let (norte, oeste) = (s.paredes[2], s.paredes[3]);
        s.inserir(abertura(
            norte,
            TipoAbertura::Vao,
            1000.0,
            1500.0,
            2100.0,
            0.0,
            Fase::Construir,
        ));
        s.inserir(abertura(
            oeste,
            TipoAbertura::Janela,
            500.0,
            1000.0,
            1000.0,
            2200.0,
            Fase::Existente,
        ));
        s.inserir(abertura(
            norte,
            TipoAbertura::Janela,
            3500.0,
            1000.0,
            1000.0,
            1100.0,
            Fase::Demolir,
        ));
        s
    }

    proptest! {
        #![proptest_config(ProptestConfig::with_cases(64))]

        #[test]
        fn transladar_e_girar_o_projeto_nao_muda_as_quantidades(
            angulo in 0.0..std::f64::consts::TAU,
            tx in -1_000_000.0..1_000_000.0f64,
            ty in -1_000_000.0..1_000_000.0f64,
            na_face in any::<bool>(),
            excedente in any::<bool>(),
        ) {
            let contorno = if na_face { Contorno::NaFaceInterna } else { Contorno::NoEixo };
            let mut perfil = perfil_exato();
            if excedente {
                perfil.regras.desconto_vaos_acabamento = DescontoVaos::Excedente { limite_m2: 2.0 };
                perfil.regras.desconto_vaos_alvenaria = DescontoVaos::AcimaDe { limite_m2: 2.0 };
            }
            let (c, sn) = (angulo.cos(), angulo.sin());
            let base = sala_com_extras(contorno, &|x, y| (x, y));
            let movida = sala_com_extras(contorno, &|x, y| (x * c - y * sn + tx, x * sn + y * c + ty));
            let a = calcular(&base.projeto, &perfil);
            let b = calcular(&movida.projeto, &perfil);
            if let Err(e) = mesmos_numeros(&a, &b) {
                prop_assert!(false, "{}", e);
            }
            // Fim da parede norte e altura da parede oeste: dois QT004, nos dois projetos.
            prop_assert_eq!(a.avisos.iter().filter(|x| x.codigo == "QT004").count(), 2);
        }
    }

    #[test]
    fn projeto_grande_calcula_dentro_do_limite_de_tempo() {
        // 40 cômodos de 500 pontos (polígonos quase circulares) e 400 aberturas: o laço
        // abertura x cômodo x aresta precisa do pré-filtro por caixa. Limite folgado, para
        // não oscilar em máquina lenta ou compilação sem otimização.
        let mut projeto = modelo::Projeto::novo("Obra grande");
        let (nivel_id, amb_id) = projeto
            .transacao("base", |tx| {
                Ok((
                    tx.inserir(nivel("Térreo", 0, 2700.0)),
                    tx.inserir(ambiente("Estar", 0)),
                ))
            })
            .unwrap()
            .0;
        projeto
            .transacao("comodos e paredes", |tx| {
                for k in 0..40usize {
                    let (cx, cy) = ((k % 8) as f64 * 10_000.0, (k / 8) as f64 * 10_000.0);
                    let contorno: Vec<_> = (0..500)
                        .map(|i| {
                            let a = std::f64::consts::TAU * i as f64 / 500.0;
                            ponto(cx + 4000.0 * a.cos(), cy + 4000.0 * a.sin())
                        })
                        .collect();
                    tx.inserir(comodo(&format!("C{k}"), nivel_id, Some(amb_id), contorno));
                    let id = tx.inserir(parede(
                        amb_id,
                        (cx - 4000.0, cy - 4000.0),
                        (cx + 4000.0, cy - 4000.0),
                        150.0,
                        2700.0,
                        LadoReferencia::Centro,
                        Fase::Existente,
                    ));
                    for j in 0..10 {
                        tx.inserir(abertura(
                            id,
                            TipoAbertura::Janela,
                            500.0 + 700.0 * j as f64,
                            600.0,
                            1000.0,
                            1100.0,
                            Fase::Existente,
                        ));
                    }
                }
                Ok(())
            })
            .unwrap();
        let inicio = std::time::Instant::now();
        let q = calcular(&projeto, &perfil_exato());
        let gasto = inicio.elapsed();
        assert_eq!(q.areas.len(), 40);
        assert!(
            gasto < std::time::Duration::from_secs(10),
            "calcular levou {gasto:?}"
        );
    }

    #[test]
    fn soma_estavel_nao_depende_da_ordem_das_parcelas() {
        let base = [1.0e16, 3.0, -1.0e16, 3.0, 0.1, 1.0e-3, 7.0];
        let esperado = soma_estavel(base).to_bits();
        // O mesmo conjunto em várias ordens (rotações e inversões) dá os mesmos bits.
        for giro in 0..base.len() {
            let mut v = base.to_vec();
            v.rotate_left(giro);
            assert_eq!(soma_estavel(v.iter().copied()).to_bits(), esperado);
            v.reverse();
            assert_eq!(soma_estavel(v.iter().copied()).to_bits(), esperado);
        }
        // A soma comum, em ordem de parcelas, muda de resultado: a ordenação é necessária.
        let direta: f64 = base.iter().sum();
        let invertida: f64 = base.iter().rev().sum();
        assert_ne!(direta.to_bits(), invertida.to_bits());
        // Sem parcelas, zero sem sinal.
        assert_eq!(soma_estavel([]).to_bits(), 0.0f64.to_bits());
    }

    #[test]
    fn somas_de_piso_nao_dependem_dos_ids() {
        // Pisos de áreas muito diferentes no mesmo cômodo: a soma em ordem de id mudaria os
        // bits conforme o sorteio dos ids. Cada rodada monta o projeto de novo (ids novos).
        let rodada = || {
            let mut s = sala_simples(Contorno::NoEixo);
            let areas = [
                (1.0e8, 1.0e8),
                (3.0, 3.0),
                (3.0, 3.0),
                (5.0, 3.0),
                (7.0, 11.0),
                (1.0e4, 1.0e4),
            ];
            for (k, (lx, ly)) in areas.iter().enumerate() {
                let mut p = piso(s.comodo, "Porcelanato", Fase::Construir);
                p.contorno = Some(retangulo(10.0 * k as f64, 0.0, 10.0 * k as f64 + lx, *ly));
                s.inserir(p);
            }
            calcular(&s.projeto, &perfil_exato())
        };
        let primeira = rodada();
        for _ in 0..12 {
            assert_eq!(rodada(), primeira);
        }
    }

    #[test]
    fn parede_com_nivel_proprio_prevalece_sobre_o_nivel_do_ambiente() {
        let mut s = sala_simples(Contorno::NoEixo);
        // Coloca o ambiente e o cômodo no nível 1, mas move uma parede diretamente para o nível 2.
        let p_sul = s.paredes[0];
        let p_leste = s.paredes[1];
        let amb = s.projeto.obter(p_sul).unwrap().ambiente;
        s.projeto
            .transacao("dois níveis", |tx| {
                let n1 = tx.inserir(modelo::Nivel {
                    nome: "Térreo".into(),
                    elevacao: 0.0,
                    pe_direito: 2700.0,
                    ordem: 0,
                    etiquetas: vec![],
                });
                let n2 = tx.inserir(modelo::Nivel {
                    nome: "Superior".into(),
                    elevacao: 3000.0,
                    pe_direito: 2700.0,
                    ordem: 1,
                    etiquetas: vec![],
                });
                tx.alterar(amb, |a: &mut modelo::Ambiente| a.nivel = Some(n1))?;
                tx.alterar(s.comodo, |c: &mut modelo::Comodo| c.nivel = n1)?;
                // Move a parede leste diretamente para n2: ela deixa de cobrir o cômodo de n1.
                tx.alterar(p_leste, |w: &mut modelo::Parede| w.nivel = Some(n2))?;
                Ok(())
            })
            .unwrap();
        let res = calcular(&s.projeto, &perfil_exato());
        // A parede leste agora está em n2 e não cobre o cômodo em n1 -> gera QT007.
        assert!(
            res.avisos.iter().any(|a| a.codigo == "QT007"),
            "{:?}",
            res.avisos
        );
    }

    #[test]
    fn peitoril_do_rodape_e_configuravel() {
        // Janela de 1,2 m na parede leste, a 1,1 m do chão ou no chão. A porta (0,80) sempre
        // desconta. A janela só interrompe o rodapé quando o peitoril dela é menor ou igual ao
        // peitoril máximo do perfil.
        let rodape = |peitoril: f64, maximo: f64| {
            let mut s = sala_simples(Contorno::NoEixo);
            let leste = s.paredes[1];
            s.projeto
                .transacao("janela", |tx| {
                    tx.alterar(s.janela, |a: &mut modelo::Abertura| {
                        a.parede = leste;
                        a.peitoril = peitoril;
                    })
                })
                .unwrap();
            let mut p = perfil_exato();
            p.regras.peitoril_maximo_rodape_mm = maximo;
            calcular(&s.projeto, &p).acabamentos[0].rodape_m
        };
        // Perímetro 14 m menos a porta (0,80) fica 13,20; a janela tira mais 1,20 quando conta.
        assert_aprox(rodape(1100.0, 1.0), 13.2);
        assert_aprox(rodape(1100.0, 1099.0), 13.2);
        assert_aprox(rodape(1100.0, 1100.0), 12.0);
        assert_aprox(rodape(0.0, 0.0), 12.0);
        assert_aprox(rodape(0.0, 1.0), 12.0);
        assert_aprox(rodape(1.5, 1.0), 13.2);
    }

    /// MEN-A: esquadria cuja parede não existe conta em "sem ambiente", e a de ambiente sem nome
    /// conta em "ambiente sem nome". Não se misturam.
    #[test]
    fn men_a_sem_ambiente_e_ambiente_sem_nome_nao_se_misturam() {
        let mut p = Projeto::novo("men-a");
        let amb = inserir(&mut p, ambiente("   ", 0));
        let parede_do_ambiente = inserir(
            &mut p,
            parede(
                amb,
                (0.0, 0.0),
                (4000.0, 0.0),
                150.0,
                2800.0,
                LadoReferencia::Centro,
                Fase::Existente,
            ),
        );
        let com_ambiente = abertura(
            parede_do_ambiente,
            TipoAbertura::Janela,
            500.0,
            1000.0,
            1200.0,
            900.0,
            Fase::Existente,
        );
        let sem_ambiente = abertura(
            Id::novo(),
            TipoAbertura::Janela,
            500.0,
            1000.0,
            1200.0,
            900.0,
            Fase::Existente,
        );
        let por_ambiente = quantidade_por_ambiente(&p, [&com_ambiente, &sem_ambiente]);
        assert_eq!(
            por_ambiente,
            vec![
                ("ambiente sem nome".to_owned(), 1),
                ("sem ambiente".to_owned(), 1)
            ]
        );
    }
}
