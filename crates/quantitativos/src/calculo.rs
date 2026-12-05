//! Cálculo dos quadros de quantitativos, em `f64`, direto do [`Projeto`].
//!
//! Nenhuma quantidade é gravada: tudo sai de contornos, paredes, aberturas, pisos e forros a
//! cada chamada de [`calcular`]. As contas são feitas em milímetros e as linhas guardam o
//! resultado em metros (m, m², m³), prontas para o arredondamento da saída
//! ([`arredondar_unidades`]). Mesma entrada, mesma saída: todas as ordenações são totais e
//! nunca dependem da ordem de um `HashMap`.
//!
//! Especificação: `docs/especificacoes/2026-12-04-quantitativos.md`.

use std::cmp::Ordering;
use std::collections::{BTreeMap, BTreeSet};
use std::fmt;

use modelo::{
    Abertura, Ambiente, Comodo, Fase, Forro, Id, Nivel, Parede, Piso, Projeto, TOLERANCIA_POLIGONO,
    TipoAbertura,
};

use crate::associacao::{EixoDeParede, largura_recebida, trecho_da_abertura};
use crate::perfil::{AlturaParedeAcabamento, PerfilQuantitativos, TipoRevestimento};

const MM_POR_M: f64 = 1_000.0;
const MM2_POR_M2: f64 = 1_000_000.0;

/// Peitoril até o qual a abertura chega ao chão (porta, vão): desconta rodapé. Em mm.
const PEITORIL_ATE_O_CHAO_MM: f64 = 1.0;

/// Arredonda `v` a `casas` casas decimais e devolve o valor em unidades de 10^-casas:
/// `(v * 10^casas).round() as i64` (metade para longe do zero). Totais e subtotais somam
/// estes inteiros, para que a soma conferida na planilha bata com o total escrito. Valor
/// não numérico vira 0 e valor enorme satura, sem pânico.
pub fn arredondar_unidades(v: f64, casas: u8) -> i64 {
    (v * 10f64.powi(i32::from(casas))).round() as i64
}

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

/// Aviso de cálculo (`QT001`..`QT006`). Nunca bloqueia a exportação.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct AvisoQuantitativo {
    /// `QT001`..`QT006`.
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
    pub fase: Fase,
    pub quantidade: usize,
    pub area_unitaria_m2: f64,
    pub area_total_m2: f64,
    /// Nomes distintos, ordenados, dos cômodos que recebem essas aberturas.
    pub comodos: Vec<String>,
    /// Nomes distintos, ordenados, dos ambientes das paredes.
    pub ambientes: Vec<String>,
}

/// Quadro 6: linhas fixas, todas presentes mesmo com zero.
#[derive(Clone, Debug, PartialEq)]
pub struct LinhaReforma {
    pub servico: String,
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

/// Medidas do código de esquadria, em décimos de milímetro.
type MedidasDeCodigo = (u8, i64, i64, i64);

fn medidas_de_codigo(a: &Abertura) -> MedidasDeCodigo {
    let decimos = |v: f64| (v * 10.0).round() as i64;
    (
        ordem_do_tipo(a.tipo),
        decimos(a.largura),
        decimos(a.altura),
        decimos(a.peitoril),
    )
}

fn tipo_da_ordem(ordem: u8) -> TipoAbertura {
    match ordem {
        0 => TipoAbertura::Porta,
        1 => TipoAbertura::Janela,
        _ => TipoAbertura::Vao,
    }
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
        rotulos.insert(*id, format!("Parede {n}"));
    }
    let rotulo_da_parede = |id: Id<Parede>| rotulos.get(&id).cloned().unwrap_or_default();
    let nome_do_ambiente =
        |id: Id<Ambiente>| nome_ou_vazio(projeto.obter(id).map(|a| a.nome.as_str()));

    // ---- Aberturas: trecho, cômodos que recebem e código ----------------------------------
    let mut codigos_por_medidas: BTreeMap<MedidasDeCodigo, String> = BTreeMap::new();
    {
        let medidas: BTreeSet<MedidasDeCodigo> = projeto
            .aberturas()
            .iter()
            .map(|(_, a)| medidas_de_codigo(a))
            .collect();
        let mut numero_por_tipo: BTreeMap<u8, usize> = BTreeMap::new();
        for m in medidas {
            let n = numero_por_tipo.entry(m.0).or_insert(0);
            *n += 1;
            codigos_por_medidas.insert(m, format!("{}{}", textos.prefixo(tipo_da_ordem(m.0)), n));
        }
    }
    let mut aberturas: Vec<InfoAbertura<'_>> = Vec::new();
    for (_, a) in projeto.aberturas().iter() {
        let Some(parede) = projeto.obter(a.parede) else {
            continue;
        };
        let eixo = EixoDeParede::de(parede);
        let recebe = comodos
            .iter()
            .enumerate()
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
            codigo: codigos_por_medidas
                .get(&medidas_de_codigo(a))
                .cloned()
                .unwrap_or_default(),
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
        if i.recebe.is_empty() {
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

    // ---- Pisos e forros por cômodo ---------------------------------------------------------
    let mut pisos_do_comodo: BTreeMap<Id<Comodo>, Vec<Id<Piso>>> = BTreeMap::new();
    for (id, p) in projeto.pisos().iter() {
        pisos_do_comodo.entry(p.comodo).or_default().push(id);
    }
    let mut forros_do_comodo: BTreeMap<Id<Comodo>, Vec<Id<Forro>>> = BTreeMap::new();
    for (id, f) in projeto.forros().iter() {
        forros_do_comodo.entry(f.comodo).or_default().push(id);
    }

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

        let area_piso: f64 = pisos_finais
            .iter()
            .map(|(id, _)| projeto.area_efetiva_piso(*id).unwrap_or(0.0))
            .sum();
        let area_forro: f64 = forros_finais
            .iter()
            .map(|(id, _)| projeto.area_efetiva_forro(*id).unwrap_or(0.0))
            .sum();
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

        let mut rodape_descontado = 0.0;
        let mut vaos = 0.0;
        for (k, w) in &por_comodo[ci] {
            let a = aberturas[*k].abertura;
            if a.fase == Fase::Demolir {
                continue;
            }
            if a.peitoril <= PEITORIL_ATE_O_CHAO_MM {
                rodape_descontado += w;
            }
            let area = w * parte_vertical(a.peitoril, a.altura, altura) / MM2_POR_M2;
            vaos += regras.desconto_vaos_acabamento.descontar(area);
        }
        let bruta = perimetro * altura / MM2_POR_M2;

        linhas_acabamentos.push(LinhaAcabamento {
            nivel_posicao: posicao(c.nivel),
            nivel,
            comodo: c.nome.clone(),
            piso: unir_distintos(pisos_finais.iter().map(|(_, p)| p.acabamento.clone())),
            area_piso_m2: area_piso / MM2_POR_M2,
            rodape_m: (perimetro - rodape_descontado).max(0.0) / MM_POR_M,
            altura_parede_m: altura / MM_POR_M,
            parede_bruta_m2: bruta,
            vaos_descontados_m2: vaos,
            parede_liquida_m2: (bruta - vaos).max(0.0),
            forro: unir_distintos(forros_finais.iter().map(|(_, f)| f.acabamento.clone())),
            area_forro_m2: area_forro / MM2_POR_M2,
            altura_forro_m: altura_forro_minima.map(|h| h / MM_POR_M),
        });

        // QT001: sem piso no estado final.
        if pisos_finais.is_empty() {
            avisos.push(AvisoQuantitativo {
                codigo: "QT001",
                texto: format!("Cômodo {} sem piso no estado final.", c.nome),
            });
        }
        // QT002: mais de um piso (ou forro) cobrindo o cômodo inteiro na mesma fase.
        for fase in [Fase::Existente, Fase::Demolir, Fase::Construir] {
            let inteiros_piso = pisos
                .iter()
                .filter(|(_, p)| p.fase == fase && p.contorno.is_none())
                .count();
            let inteiros_forro = forros
                .iter()
                .filter(|(_, f)| f.fase == fase && f.contorno.is_none())
                .count();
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
    }

    // ---- Quadro 3: resumo de acabamentos ---------------------------------------------------
    #[derive(Default)]
    struct Soma {
        area_mm2: f64,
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
        soma.area_mm2 += projeto.area_efetiva_piso(id).unwrap_or(0.0);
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
        soma.area_mm2 += projeto.area_efetiva_forro(id).unwrap_or(0.0);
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
                area_m2: soma.area_mm2 / MM2_POR_M2,
                quantidade_comodos: soma.comodos.len(),
                comodos: nomes,
            }
        })
        .collect();

    // ---- Quadro 4: paredes -----------------------------------------------------------------
    let mut linhas_paredes = Vec::with_capacity(paredes.len());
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
        let mut descontados = 0.0;
        let mut todos = 0.0;
        for i in &contam {
            let area = area_do_vao_na_parede(comprimento, altura, i.abertura) / MM2_POR_M2;
            descontados += regras.desconto_vaos_alvenaria.descontar(area);
            todos += area;
        }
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
    }
    let mut grupos: BTreeMap<(MedidasDeCodigo, u8), (Fase, Grupo)> = BTreeMap::new();
    for i in &aberturas {
        let (_, grupo) = grupos
            .entry((
                medidas_de_codigo(i.abertura),
                ordem_da_fase(i.abertura.fase),
            ))
            .or_insert_with(|| (i.abertura.fase, Grupo::default()));
        grupo.quantidade += 1;
        for (c, _) in &i.recebe {
            grupo.comodos.insert(comodos[*c].1.nome.clone());
        }
        grupo.ambientes.insert(nome_do_ambiente(i.parede.ambiente));
    }
    let linhas_esquadrias: Vec<LinhaEsquadria> = grupos
        .into_iter()
        .map(|((medidas, _), (fase, grupo))| {
            let largura = medidas.1 as f64 / 10.0;
            let altura = medidas.2 as f64 / 10.0;
            let unitaria = largura * altura / MM2_POR_M2;
            LinhaEsquadria {
                codigo: codigos_por_medidas
                    .get(&medidas)
                    .cloned()
                    .unwrap_or_default(),
                tipo: tipo_da_ordem(medidas.0),
                largura_m: largura / MM_POR_M,
                altura_m: altura / MM_POR_M,
                peitoril_m: medidas.3 as f64 / 10.0 / MM_POR_M,
                fase,
                quantidade: grupo.quantidade,
                area_unitaria_m2: unitaria,
                area_total_m2: unitaria * grupo.quantidade as f64,
                comodos: grupo.comodos.into_iter().collect(),
                ambientes: grupo.ambientes.into_iter().collect(),
            }
        })
        .collect();

    // ---- Quadro 6: reforma -----------------------------------------------------------------
    let mut linhas_reforma: Vec<LinhaReforma> = Vec::new();
    let mut linha = |servico: String, unidade: Unidade, quantidade: f64| {
        linhas_reforma.push(LinhaReforma {
            servico,
            unidade,
            quantidade,
        });
    };
    for (servico, fase) in [
        ("Demolição de alvenaria", Fase::Demolir),
        ("Construção de alvenaria", Fase::Construir),
    ] {
        let da_fase = linhas_paredes.iter().filter(|l| l.fase == fase);
        let (mut m2, mut m3, mut m) = (0.0, 0.0, 0.0);
        for l in da_fase {
            m2 += l.area_liquida_m2;
            m3 += l.volume_m3;
            m += l.comprimento_m;
        }
        linha(servico.to_owned(), Unidade::M2, m2);
        linha(servico.to_owned(), Unidade::M3, m3);
        linha(servico.to_owned(), Unidade::M, m);
    }
    for (servico, fase) in [
        ("Abertura de vão em parede existente", Fase::Construir),
        ("Fechamento de vão em parede existente", Fase::Demolir),
    ] {
        let (mut m2, mut un) = (0.0, 0.0);
        for i in &aberturas {
            if i.abertura.fase == fase && i.parede.fase == Fase::Existente {
                m2 += area_do_vao_na_parede(i.comprimento_parede, i.parede.altura, i.abertura)
                    / MM2_POR_M2;
                un += 1.0;
            }
        }
        linha(servico.to_owned(), Unidade::M2, m2);
        linha(servico.to_owned(), Unidade::Un, un);
    }
    for (servico, fase) in [
        ("Retirada de esquadrias", Fase::Demolir),
        ("Instalação de esquadrias", Fase::Construir),
    ] {
        for tipo in [TipoAbertura::Porta, TipoAbertura::Janela, TipoAbertura::Vao] {
            let n = aberturas
                .iter()
                .filter(|i| i.abertura.fase == fase && i.abertura.tipo == tipo)
                .count();
            linha(
                format!("{} ({})", servico, textos.tipo_abertura(tipo)),
                Unidade::Un,
                n as f64,
            );
        }
    }
    for (servico, tipo, fase) in [
        ("Remoção de piso", TipoRevestimento::Piso, Fase::Demolir),
        ("Piso novo", TipoRevestimento::Piso, Fase::Construir),
        ("Remoção de forro", TipoRevestimento::Forro, Fase::Demolir),
        ("Forro novo", TipoRevestimento::Forro, Fase::Construir),
    ] {
        let area: f64 = match tipo {
            TipoRevestimento::Piso => projeto
                .pisos()
                .iter()
                .filter(|(_, p)| p.fase == fase)
                .map(|(id, _)| projeto.area_efetiva_piso(id).unwrap_or(0.0))
                .sum(),
            TipoRevestimento::Forro => projeto
                .forros()
                .iter()
                .filter(|(_, f)| f.fase == fase)
                .map(|(id, _)| projeto.area_efetiva_forro(id).unwrap_or(0.0))
                .sum(),
        };
        linha(servico.to_owned(), Unidade::M2, area / MM2_POR_M2);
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
