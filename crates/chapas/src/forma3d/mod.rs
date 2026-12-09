//! Desenho 3D das ferragens (parte 1: dobradiça de caneco, corrediça telescópica e puxador).
//!
//! O desenho sai dos **furos que a ferragem já tem nas chapas**, mais as medidas da regra e da
//! forma do item (`FormaFerragem`, só do desenho). Assim a peça 3D sempre bate com a furação,
//! vale para qualquer marca, e nada da fabricação é tocado: é só visual.
//!
//! Cada ferragem vira uma lista de triângulos no sistema do **móvel** (mm), com a chapa que a
//! "carrega" (a porta, a lateral da gaveta, a frente) para a vista mover e ocultar o desenho
//! junto com ela. Se o desenho não pode sair (medida absurda, furo faltando, peça que sairia da
//! caixa de tolerância), a ferragem recebe a **caixa metálica de reserva**: uma caixa que
//! envolve as bocas dos furos, com um aviso em português. Nada aqui dá pânico com dado do
//! usuário.
//!
//! Ferragens de outras regras (cabideiro, pistão, trilho...) não entram aqui; o tubo e o suporte
//! do cabideiro já são desenhados pela vista.

mod corredica;
mod dobradica;
mod peca;
pub mod primitivas;
mod puxador;

use std::collections::HashMap;

use modelo::{Chapa, FerragemAplicada, Id, Medida, Movel, Projeto, RegraFuracao};

use peca::{Furo, Peca};
use primitivas::{Triangulo, Vetor, caixa_entre};

/// A caixa (no sistema do móvel) de cada chapa de um móvel, calculada uma vez por móvel.
type CaixasDoMovel = Vec<(Id<Chapa>, (Vetor, Vetor))>;

/// Teto de triângulos por ferragem (o desenho passa disso só se algo der muito errado).
pub const TRIANGULOS_MAXIMOS: usize = 300;

/// Medida usada no desenho acima disto é recusada (mm).
pub const MEDIDA_MAXIMA_MM: f64 = 3000.0;

/// Folga em mm que a caixa de tolerância ganha em volta das chapas da ferragem.
const FOLGA_DA_CAIXA_MM: f64 = 5.0;

/// Tolerância numérica para comparar posições (mm): pontos exatamente na borda da caixa não
/// são recusados por erro de arredondamento.
const TOLERANCIA_MM: f64 = 0.01;

/// Triângulos no sistema do MÓVEL (mm), de uma ferragem aplicada.
#[derive(Clone, Debug, PartialEq)]
pub struct DesenhoFerragem {
    pub ferragem: Id<FerragemAplicada>,
    pub movel: Id<modelo::Movel>,
    /// A chapa que "carrega" o desenho (a porta na dobradiça e no puxador, a lateral da gaveta
    /// na corrediça): a vista move/oculta o desenho junto com ela.
    pub chapa: Option<Id<Chapa>>,
    /// Nome do item do catálogo.
    pub nome: String,
    pub triangulos: Vec<Triangulo>,
    /// `true` = desenho de verdade; `false` = caixa metálica de reserva (medida absurda ou
    /// desenho que não cabe).
    pub desenhado: bool,
}

/// O resultado de [`desenhar_ferragens`]: um desenho por ferragem que tem furos, na ordem de
/// `projeto.ferragens()`, e os avisos em português.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct DesenhosDasFerragens {
    pub desenhos: Vec<DesenhoFerragem>,
    pub avisos: Vec<String>,
}

/// O que um construtor de desenho devolve quando dá certo.
pub(crate) struct Desenho {
    pub triangulos: Vec<Triangulo>,
    /// Peça que sai para fora de uma face da chapa da frente (o puxador): a normal e a folga
    /// extra além dos 5 mm da caixa de tolerância.
    pub folga_para_fora: Option<(Vetor, f64)>,
    /// Avisos do próprio desenho (por exemplo, a frente da corrediça que não bate com a regra).
    pub avisos: Vec<String>,
}

/// Desenha todas as ferragens do projeto que têm desenho nesta parte: dobradiça de caneco,
/// corrediça telescópica e puxador. Ordem estável: a de `projeto.ferragens()`.
pub fn desenhar_ferragens(projeto: &Projeto) -> DesenhosDasFerragens {
    let mut saida = DesenhosDasFerragens::default();
    // As caixas das chapas de cada móvel, montadas uma vez por móvel (o puxador usa as outras).
    let mut caixas_por_movel: HashMap<Id<Movel>, CaixasDoMovel> = HashMap::new();
    for (id, ferragem) in projeto.ferragens().iter() {
        let Some(item) = projeto.obter(ferragem.item) else {
            continue;
        };
        if !tem_desenho(&item.regra) {
            continue;
        }
        let pecas: Vec<Peca> = ferragem
            .chapas
            .iter()
            .filter_map(|c| projeto.obter(*c).map(|ch| Peca::nova(*c, ch)))
            .collect();
        let nome = item.nome.clone();
        let movel = projeto
            .obter(ferragem.movel)
            .map(|m| m.nome.clone())
            .unwrap_or_default();
        let furos: Vec<(usize, Furo)> = pecas
            .iter()
            .enumerate()
            .flat_map(|(i, p)| p.furos(id).into_iter().map(move |f| (i, f)))
            .collect();
        if furos.is_empty() {
            saida.avisos.push(format!(
                "A ferragem {nome:?} do móvel {movel:?} não tem furos nas chapas: sem desenho 3D."
            ));
            continue;
        }
        let (indice_portadora, resultado) = match &item.regra {
            RegraFuracao::DobradicaCaneco(r) => {
                (1, dobradica::desenhar(r, &item.forma, &pecas, id))
            }
            RegraFuracao::CorredicaTelescopica(r) => {
                // A frente da gaveta é a da lateral dela (a segunda chapa): o trecho dela decide.
                let frente = pecas
                    .get(1)
                    .and_then(|gaveta| direcao_para_fora(projeto, ferragem.movel, gaveta.chapa));
                (
                    1,
                    corredica::desenhar(r, &item.forma, ferragem, &pecas, frente, id),
                )
            }
            RegraFuracao::Puxador(_) => {
                let caixas = caixas_por_movel
                    .entry(ferragem.movel)
                    .or_insert_with(|| caixas_das_chapas_do_movel(projeto, ferragem.movel));
                let para_fora = pecas
                    .first()
                    .and_then(|frente| direcao_para_fora(projeto, ferragem.movel, frente.chapa));
                let caixa_das_outras = uniao_das_caixas(
                    caixas
                        .iter()
                        .filter(|(c, _)| !ferragem.chapas.contains(c))
                        .map(|(_, caixa)| *caixa),
                );
                (
                    0,
                    puxador::desenhar(&item.forma, &pecas, para_fora, caixa_das_outras, id),
                )
            }
            _ => continue,
        };
        let portadora = pecas.get(indice_portadora).map(|p| p.id);

        let desenho = match resultado.and_then(|d| verificar(d, &pecas)) {
            Ok(d) => {
                saida.avisos.extend(
                    d.avisos
                        .iter()
                        .map(|a| format!("A ferragem {nome:?} do móvel {movel:?}: {a}")),
                );
                DesenhoFerragem {
                    ferragem: id,
                    movel: ferragem.movel,
                    chapa: portadora,
                    nome: nome.clone(),
                    triangulos: d.triangulos,
                    desenhado: true,
                }
            }
            Err(motivo) => {
                saida.avisos.push(format!(
                    "A ferragem {nome:?} do móvel {movel:?} aparece no 3D como caixa metálica de \
                     reserva: {motivo}."
                ));
                DesenhoFerragem {
                    ferragem: id,
                    movel: ferragem.movel,
                    chapa: portadora,
                    nome: nome.clone(),
                    triangulos: caixa_de_reserva(&pecas, &furos),
                    desenhado: false,
                }
            }
        };
        saida.desenhos.push(desenho);
    }
    saida
}

/// Se a regra tem desenho nesta parte (as outras ficam para a parte 2).
fn tem_desenho(regra: &RegraFuracao) -> bool {
    matches!(
        regra,
        RegraFuracao::DobradicaCaneco(_)
            | RegraFuracao::CorredicaTelescopica(_)
            | RegraFuracao::Puxador(_)
    )
}

/// As caixas (no sistema do móvel) das chapas de um móvel: calculadas uma vez por móvel.
fn caixas_das_chapas_do_movel(projeto: &Projeto, movel: Id<Movel>) -> CaixasDoMovel {
    projeto
        .chapas_do_movel(movel)
        .map(|(c, ch)| (c, Peca::nova(c, ch).caixa_movel()))
        .collect()
}

/// A direção "para fora" da frente, no sistema do móvel: a da frente do **trecho** da própria
/// chapa, isto é, `(0, −1, 0)` no trecho (a frente do móvel reto é a de menor Y) levado ao móvel
/// pela receita. `None` se o móvel não tem receita ou a chapa não tem chave (móvel livre).
fn direcao_para_fora(projeto: &Projeto, movel: Id<Movel>, frente: &Chapa) -> Option<Vetor> {
    let receita = projeto.obter(movel)?.receita.as_ref()?;
    let trecho = usize::from(frente.chave()?.trecho);
    Some(
        receita
            .transformacao_do_trecho(trecho)
            .aplicar_vetor([0.0, -1.0, 0.0]),
    )
}

/// A união de caixas; `None` se não há nenhuma.
fn uniao_das_caixas(caixas: impl Iterator<Item = (Vetor, Vetor)>) -> Option<(Vetor, Vetor)> {
    caixas.reduce(|(a, b), (c, d)| {
        (
            [a[0].min(c[0]), a[1].min(c[1]), a[2].min(c[2])],
            [b[0].max(d[0]), b[1].max(d[1]), b[2].max(d[2])],
        )
    })
}

/// Confere o desenho: teto de triângulos, coordenadas finitas e caixa de tolerância (a união
/// das caixas das chapas, crescida de 5 mm; o puxador cresce também para fora da face).
fn verificar(desenho: Desenho, pecas: &[Peca]) -> Result<Desenho, String> {
    if desenho.triangulos.len() > TRIANGULOS_MAXIMOS {
        return Err(format!(
            "o desenho teria {} triângulos (o limite é {TRIANGULOS_MAXIMOS})",
            desenho.triangulos.len()
        ));
    }
    let Some((min, max)) = caixa_das_pecas(pecas) else {
        return Err("a chapa da ferragem não tem caixa".to_owned());
    };
    let mut lo = [
        min[0] - FOLGA_DA_CAIXA_MM,
        min[1] - FOLGA_DA_CAIXA_MM,
        min[2] - FOLGA_DA_CAIXA_MM,
    ];
    let mut hi = [
        max[0] + FOLGA_DA_CAIXA_MM,
        max[1] + FOLGA_DA_CAIXA_MM,
        max[2] + FOLGA_DA_CAIXA_MM,
    ];
    if let Some((normal, extra)) = desenho.folga_para_fora {
        for k in 0..3 {
            lo[k] -= extra * (-normal[k]).max(0.0);
            hi[k] += extra * normal[k].max(0.0);
        }
    }
    for p in desenho.triangulos.iter().flatten() {
        if !p.iter().all(|c| c.is_finite()) {
            return Err("o desenho tem coordenada que não é número".to_owned());
        }
        let dentro = (0..3).all(|k| p[k] >= lo[k] - TOLERANCIA_MM && p[k] <= hi[k] + TOLERANCIA_MM);
        if !dentro {
            return Err("o desenho sairia da caixa de tolerância da ferragem".to_owned());
        }
    }
    Ok(desenho)
}

/// União das caixas (no sistema do móvel) das chapas da ferragem.
pub(crate) fn caixa_das_pecas(pecas: &[Peca]) -> Option<(Vetor, Vetor)> {
    let mut caixa: Option<(Vetor, Vetor)> = None;
    for p in pecas {
        let (min, max) = p.caixa_movel();
        caixa = Some(match caixa {
            None => (min, max),
            Some((a, b)) => (
                [a[0].min(min[0]), a[1].min(min[1]), a[2].min(min[2])],
                [b[0].max(max[0]), b[1].max(max[1]), b[2].max(max[2])],
            ),
        });
    }
    caixa
}

/// A caixa metálica de reserva: alinhada aos eixos do móvel, envolve as bocas dos furos da
/// ferragem. Cada furo cresce do seu raio, e no mínimo 2 mm para cada lado.
fn caixa_de_reserva(pecas: &[Peca], furos: &[(usize, Furo)]) -> Vec<Triangulo> {
    let mut caixa: Option<(Vetor, Vetor)> = None;
    for (i, f) in furos {
        let Some(peca) = pecas.get(*i) else {
            continue;
        };
        let boca = peca.boca_movel(f);
        let meia = (f.diametro / 2.0).max(2.0);
        let meia = if meia.is_finite() { meia } else { 2.0 };
        let (min, max) = (
            [boca[0] - meia, boca[1] - meia, boca[2] - meia],
            [boca[0] + meia, boca[1] + meia, boca[2] + meia],
        );
        caixa = Some(match caixa {
            None => (min, max),
            Some((a, b)) => (
                [a[0].min(min[0]), a[1].min(min[1]), a[2].min(min[2])],
                [b[0].max(max[0]), b[1].max(max[1]), b[2].max(max[2])],
            ),
        });
    }
    match caixa {
        Some((min, max)) => caixa_entre(min, max),
        None => Vec::new(),
    }
}

/// Uma medida do desenho: finita, maior que zero e até [`MEDIDA_MAXIMA_MM`]. O erro diz qual.
pub(crate) fn medida_util(campo: &str, valor: f64) -> Result<f64, String> {
    if valor.is_finite() && valor > 0.0 && valor <= MEDIDA_MAXIMA_MM {
        Ok(valor)
    } else {
        Err(format!(
            "{campo} de {valor} mm está fora do que o desenho aceita (de mais que zero a \
             {MEDIDA_MAXIMA_MM} mm)"
        ))
    }
}

/// A medida da forma (mm) se o item a tem, ou o padrão do desenho.
pub(crate) fn ou_padrao(valor: Option<Medida>, padrao: f64) -> f64 {
    valor.map(|m| m.mm()).unwrap_or(padrao)
}
