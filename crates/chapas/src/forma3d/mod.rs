//! Desenho 3D das ferragens (partes 1 e 2).
//!
//! O desenho sai dos **furos e rasgos que a ferragem já tem nas chapas**, mais as medidas da regra
//! e da forma do item (`FormaFerragem`, só do desenho). Assim a peça 3D sempre bate com a furação,
//! vale para qualquer marca, e nada da fabricação é tocado: é só visual.
//!
//! Cada ferragem vira uma lista de triângulos no sistema do **móvel** (mm), com a chapa que a
//! "carrega" (a porta, a lateral da gaveta, a frente) para a vista mover e ocultar o desenho
//! junto com ela. Se o desenho não pode sair (medida absurda, furo faltando, peça que sairia da
//! caixa de tolerância), a ferragem recebe a **caixa metálica de reserva**: uma caixa que
//! envolve as bocas dos furos, com um aviso em português. Nada aqui dá pânico com dado do
//! usuário.
//!
//! Minifix, cavilha, parafuso e suporte ficam **dentro das chapas**: no detalhe completo, as de
//! um mesmo móvel saem num objeto só, `desenhos` com o nome [`NOME_DAS_FERRAGENS_INTERNAS`] (a
//! referência é a primeira ferragem do grupo, e `quantidade` diz quantas são). A lista
//! `individuais` tem um desenho por ferragem, sem agrupar, para conferir a geometria de cada uma.
//!
//! O detalhe [`Detalhe::Simplificado`] (a maquete) tem cilindros de 6 lados, sem as ferragens
//! internas e sem o calço e a base pequenos.

mod canto;
mod cavilha;
mod corredica;
mod dobradica;
mod juncao;
mod ligacao;
mod parafuso;
mod peca;
mod pistao;
pub mod primitivas;
mod puxador;
mod suporte;
mod trilho;

use std::collections::HashMap;

use modelo::{Chapa, FerragemAplicada, Id, Medida, Movel, Projeto, RegraFuracao};

use peca::{Furo, Peca, Rasgo};
use primitivas::{SEGMENTOS, SEGMENTOS_SIMPLIFICADOS, Triangulo, Vetor, caixa_entre};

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

/// Nome do objeto que junta as ferragens internas de um móvel (no detalhe completo).
pub const NOME_DAS_FERRAGENS_INTERNAS: &str = "Ferragens internas";

/// O detalhe do desenho: o completo (a vista normal) e o simplificado (a maquete).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Detalhe {
    Completo,
    Simplificado,
}

impl Detalhe {
    /// Segmentos dos cilindros (12 no completo, 6 no simplificado).
    pub const fn segmentos(self) -> usize {
        match self {
            Detalhe::Completo => SEGMENTOS,
            Detalhe::Simplificado => SEGMENTOS_SIMPLIFICADOS,
        }
    }

    /// Se as ferragens internas (minifix, cavilha, parafuso e suporte) entram no desenho.
    pub const fn mostra_internas(self) -> bool {
        matches!(self, Detalhe::Completo)
    }

    /// Se o calço e a base pequenos (da dobradiça, da ligação e do pistão) entram no desenho.
    pub const fn mostra_pecas_pequenas(self) -> bool {
        matches!(self, Detalhe::Completo)
    }
}

/// Triângulos no sistema do MÓVEL (mm), de uma ferragem aplicada.
#[derive(Clone, Debug, PartialEq)]
pub struct DesenhoFerragem {
    /// A ferragem do desenho. No objeto "Ferragens internas" é a primeira do grupo.
    pub ferragem: Id<FerragemAplicada>,
    pub movel: Id<modelo::Movel>,
    /// A chapa que "carrega" o desenho (a porta na dobradiça e no puxador, a lateral da gaveta
    /// na corrediça, o tampo no trilho, a frente no pistão): a vista move/oculta o desenho junto
    /// com ela. `None` para as ferragens que ficam paradas no móvel.
    pub chapa: Option<Id<Chapa>>,
    /// Nome do item do catálogo, ou [`NOME_DAS_FERRAGENS_INTERNAS`] no objeto do grupo.
    pub nome: String,
    pub triangulos: Vec<Triangulo>,
    /// `true` = desenho de verdade; `false` = caixa metálica de reserva (medida absurda ou
    /// desenho que não cabe). No grupo, `true` só se todas as ferragens do grupo saíram.
    pub desenhado: bool,
    /// Quantas ferragens o objeto representa: 1, ou o número de ferragens internas do grupo.
    pub quantidade: usize,
}

/// Um aviso emitido ao desenhar uma ferragem no 3D, ligado ao móvel a que pertence.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AvisoFerragem3d {
    pub movel: Id<Movel>,
    pub texto: String,
}

/// O resultado de [`desenhar_ferragens`]: os objetos da cena, um desenho por ferragem para
/// conferência, e os avisos em português.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct DesenhosDasFerragens {
    /// Os objetos da cena, na ordem de `projeto.ferragens()`. As ferragens internas de um móvel
    /// (no detalhe completo) saem juntas num objeto só, na posição da primeira.
    pub desenhos: Vec<DesenhoFerragem>,
    /// Um desenho por ferragem, sem agrupar, na ordem de `projeto.ferragens()`.
    pub individuais: Vec<DesenhoFerragem>,
    pub avisos: Vec<String>,
    /// Os mesmos avisos de [`Self::avisos`], cada um com o id do móvel dono da ferragem, para
    /// filtrar por móvel na interface sem depender do nome.
    pub avisos_por_movel: Vec<AvisoFerragem3d>,
}

fn registrar_aviso(saida: &mut DesenhosDasFerragens, movel: Id<Movel>, texto: String) {
    saida.avisos.push(texto.clone());
    saida
        .avisos_por_movel
        .push(AvisoFerragem3d { movel, texto });
}

/// O que um construtor de desenho devolve quando dá certo.
pub(crate) struct Desenho {
    pub triangulos: Vec<Triangulo>,
    /// Peça que sai para fora de uma face da chapa da frente (o puxador) ou da lateral (o pino do
    /// suporte): a normal e a folga extra além dos 5 mm da caixa de tolerância.
    pub folga_para_fora: Option<(Vetor, f64)>,
    /// Avisos do próprio desenho (por exemplo, a frente da corrediça que não bate com a regra).
    pub avisos: Vec<String>,
}

impl Desenho {
    /// Um desenho só de triângulos, sem folga extra nem aviso.
    pub(crate) fn de(triangulos: Vec<Triangulo>) -> Self {
        Desenho {
            triangulos,
            folga_para_fora: None,
            avisos: Vec::new(),
        }
    }
}

/// Desenha todas as ferragens do projeto que têm desenho: dobradiça de caneco, corrediça
/// telescópica, puxador, minifix, cavilha, parafuso, suporte de prateleira, pistão, trilho,
/// dobradiça de ligação e ferragem de canto. Ordem estável: a de `projeto.ferragens()`.
pub fn desenhar_ferragens(projeto: &Projeto, detalhe: Detalhe) -> DesenhosDasFerragens {
    let mut saida = DesenhosDasFerragens::default();
    // As caixas das chapas de cada móvel, montadas uma vez por móvel (o puxador e a ferragem de
    // canto usam as outras).
    let mut caixas_por_movel: HashMap<Id<Movel>, CaixasDoMovel> = HashMap::new();
    // Os vãos livres de cada móvel (o motor os calcula uma vez por móvel), para o canto.
    let mut vaos_por_movel: HashMap<Id<Movel>, Vec<VaoDoMovel>> = HashMap::new();
    // O índice, em `saida.desenhos`, do objeto "Ferragens internas" de cada móvel.
    let mut grupos: HashMap<Id<Movel>, usize> = HashMap::new();
    for (id, ferragem) in projeto.ferragens().iter() {
        let Some(item) = projeto.obter(ferragem.item) else {
            continue;
        };
        if !tem_desenho(&item.regra) {
            continue;
        }
        let interna = e_interna(&item.regra);
        if interna && !detalhe.mostra_internas() {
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
        let mut furos: Vec<(usize, Furo)> = Vec::new();
        let mut rasgos: Vec<(usize, Rasgo)> = Vec::new();
        for (i, p) in pecas.iter().enumerate() {
            let (f, r) = p.furos_e_rasgos(id);
            furos.extend(f.into_iter().map(|x| (i, x)));
            rasgos.extend(r.into_iter().map(|x| (i, x)));
        }
        if furos.is_empty() && rasgos.is_empty() {
            registrar_aviso(
                &mut saida,
                ferragem.movel,
                format!(
                    "A ferragem {nome:?} do móvel {movel:?} não tem furos nas chapas: sem desenho 3D."
                ),
            );
            continue;
        }
        // A caixa de tolerância: a união das chapas da ferragem. No canto, é o vão real do trecho
        // onde o cesto fica (o motor dá o vão), e não a caixa do móvel (ver `caixa_do_canto`).
        let caixa = match &item.regra {
            RegraFuracao::FerragemDeCanto(r) => {
                let vaos = vaos_por_movel
                    .entry(ferragem.movel)
                    .or_insert_with(|| vaos_do_movel(projeto, ferragem.movel));
                caixa_do_canto(projeto, ferragem.movel, vaos, r, &pecas, id)
                    .or_else(|| caixa_das_pecas(&pecas))
            }
            _ => caixa_das_pecas(&pecas),
        };
        let (indice_portadora, resultado) = match &item.regra {
            RegraFuracao::DobradicaCaneco(r) => (
                Some(1),
                dobradica::desenhar(r, &item.forma, &pecas, id, detalhe),
            ),
            RegraFuracao::CorredicaTelescopica(r) => {
                // A frente da gaveta é a da lateral dela (a segunda chapa): o trecho dela decide.
                let frente = pecas
                    .get(1)
                    .and_then(|gaveta| direcao_para_fora(projeto, ferragem.movel, gaveta.chapa));
                (
                    Some(1),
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
                    Some(0),
                    puxador::desenhar(
                        &item.forma,
                        &pecas,
                        para_fora,
                        caixa_das_outras,
                        id,
                        detalhe,
                    ),
                )
            }
            RegraFuracao::Minifix(r) => (None, juncao::desenhar(r, &pecas, id, detalhe)),
            RegraFuracao::Cavilha(r) => (None, cavilha::desenhar(r, &pecas, id, detalhe)),
            RegraFuracao::ParafusoMontagem(r) => (None, parafuso::desenhar(r, &pecas, id, detalhe)),
            RegraFuracao::SuportePrateleira(r) => (None, suporte::desenhar(r, &pecas, id, detalhe)),
            RegraFuracao::Pistao(r) => (
                Some(1),
                pistao::desenhar(r, &item.forma, &pecas, id, detalhe),
            ),
            RegraFuracao::Trilho(r) => (Some(0), trilho::desenhar(r, &item.forma, &pecas, id)),
            RegraFuracao::DobradicaDeLigacao(r) => {
                (Some(1), ligacao::desenhar(r, &pecas, id, detalhe))
            }
            RegraFuracao::FerragemDeCanto(r) => {
                (None, canto::desenhar(r, &pecas, caixa, id, detalhe))
            }
            _ => continue,
        };
        let portadora = indice_portadora.and_then(|i| pecas.get(i)).map(|p| p.id);

        let desenho = match resultado.and_then(|d| verificar(d, caixa)) {
            Ok(d) => {
                for a in &d.avisos {
                    registrar_aviso(
                        &mut saida,
                        ferragem.movel,
                        format!("A ferragem {nome:?} do móvel {movel:?}: {a}"),
                    );
                }
                DesenhoFerragem {
                    ferragem: id,
                    movel: ferragem.movel,
                    chapa: portadora,
                    nome: nome.clone(),
                    triangulos: d.triangulos,
                    desenhado: true,
                    quantidade: 1,
                }
            }
            Err(motivo) => {
                registrar_aviso(
                    &mut saida,
                    ferragem.movel,
                    format!(
                        "A ferragem {nome:?} do móvel {movel:?} aparece no 3D como caixa metálica de \
                         reserva: {motivo}."
                    ),
                );
                DesenhoFerragem {
                    ferragem: id,
                    movel: ferragem.movel,
                    chapa: portadora,
                    nome: nome.clone(),
                    triangulos: caixa_de_reserva(&pecas, &furos, &rasgos),
                    desenhado: false,
                    quantidade: 1,
                }
            }
        };
        saida.individuais.push(desenho.clone());
        if interna {
            agrupar(&mut saida, &mut grupos, desenho);
        } else {
            saida.desenhos.push(desenho);
        }
    }
    saida
}

/// Põe um desenho de ferragem interna no objeto do grupo do móvel (o primeiro cria o objeto).
fn agrupar(
    saida: &mut DesenhosDasFerragens,
    grupos: &mut HashMap<Id<Movel>, usize>,
    d: DesenhoFerragem,
) {
    if let Some(&i) = grupos.get(&d.movel) {
        let grupo = &mut saida.desenhos[i];
        grupo.triangulos.extend(d.triangulos);
        grupo.desenhado &= d.desenhado;
        grupo.quantidade += 1;
    } else {
        grupos.insert(d.movel, saida.desenhos.len());
        saida.desenhos.push(DesenhoFerragem {
            nome: NOME_DAS_FERRAGENS_INTERNAS.to_owned(),
            ..d
        });
    }
}

/// Se a regra tem desenho (todas, menos o tubo e o suporte do cabideiro, que a vista já desenha,
/// e o kit de roldanas, que não tem furo).
fn tem_desenho(regra: &RegraFuracao) -> bool {
    matches!(
        regra,
        RegraFuracao::DobradicaCaneco(_)
            | RegraFuracao::CorredicaTelescopica(_)
            | RegraFuracao::Puxador(_)
            | RegraFuracao::Minifix(_)
            | RegraFuracao::Cavilha(_)
            | RegraFuracao::ParafusoMontagem(_)
            | RegraFuracao::SuportePrateleira(_)
            | RegraFuracao::Pistao(_)
            | RegraFuracao::Trilho(_)
            | RegraFuracao::DobradicaDeLigacao(_)
            | RegraFuracao::FerragemDeCanto(_)
    )
}

/// As ferragens que ficam dentro das chapas (e entram no objeto "Ferragens internas").
fn e_interna(regra: &RegraFuracao) -> bool {
    matches!(
        regra,
        RegraFuracao::Minifix(_)
            | RegraFuracao::Cavilha(_)
            | RegraFuracao::ParafusoMontagem(_)
            | RegraFuracao::SuportePrateleira(_)
    )
}

/// As caixas (no sistema do móvel) das chapas de um móvel: calculadas uma vez por móvel.
fn caixas_das_chapas_do_movel(projeto: &Projeto, movel: Id<Movel>) -> CaixasDoMovel {
    projeto
        .chapas_do_movel(movel)
        .map(|(c, ch)| (c, Peca::nova(c, ch).caixa_movel()))
        .collect()
}

/// Um vão livre de um móvel: o trecho a que pertence e a caixa dele, no sistema do móvel (mm).
struct VaoDoMovel {
    trecho: usize,
    caixa: (Vetor, Vetor),
}

/// Os vãos livres do móvel, como o motor os calcula (`geometria_dos_vaos`), no sistema do móvel.
/// Vazio se o móvel não tem receita ou o motor não gera o vão.
fn vaos_do_movel(projeto: &Projeto, movel: Id<Movel>) -> Vec<VaoDoMovel> {
    let Some(receita) = projeto.obter(movel).and_then(|m| m.receita.as_ref()) else {
        return Vec::new();
    };
    let Ok(geometrias) = crate::geometria_dos_vaos(receita, projeto) else {
        return Vec::new();
    };
    geometrias
        .iter()
        .filter(|g| g.livre)
        .map(|g| {
            let t = receita.transformacao_do_trecho(g.trecho);
            let (x, y, z) = (
                (g.x.0.mm(), g.x.1.mm()),
                (g.y.0.mm(), g.y.1.mm()),
                (g.z.0.mm(), g.z.1.mm()),
            );
            // A caixa do vão no sistema do móvel: as oito quinas levadas pela receita do trecho.
            let quinas: Vec<Vetor> = (0..8)
                .map(|i| {
                    t.aplicar([
                        if i & 1 == 1 { x.1 } else { x.0 },
                        if i & 2 == 2 { y.1 } else { y.0 },
                        if i & 4 == 4 { z.1 } else { z.0 },
                    ])
                })
                .collect();
            VaoDoMovel {
                trecho: g.trecho,
                caixa: caixa_de_pontos(&quinas),
            }
        })
        .collect()
}

/// A caixa (mínimo, máximo) de uma lista de pontos.
fn caixa_de_pontos(pontos: &[Vetor]) -> (Vetor, Vetor) {
    let mut min = [f64::INFINITY; 3];
    let mut max = [f64::NEG_INFINITY; 3];
    for p in pontos {
        for k in 0..3 {
            min[k] = min[k].min(p[k]);
            max[k] = max[k].max(p[k]);
        }
    }
    (min, max)
}

/// O trecho de uma chapa (0 = "A"; sem chave, o primeiro).
fn trecho_da_chapa(chapa: &modelo::Chapa) -> usize {
    chapa.chave().map(|k| usize::from(k.trecho)).unwrap_or(0)
}

/// Se o papel é de frente (porta, frente de gaveta ou fixa, porta de correr): a frente fica por
/// fora do vão, e o cesto não pode entrar nela.
fn e_frente(papel: &modelo::Papel) -> bool {
    matches!(
        papel,
        modelo::Papel::Porta
            | modelo::Papel::FrenteGaveta
            | modelo::Papel::FrenteFixa
            | modelo::Papel::PortaCorrer
    )
}

/// A caixa do vão real onde a ferragem de canto fica: o vão livre do trecho da primeira chapa que
/// contém o ponto de referência (um milímetro para dentro do vão, a partir do primeiro furo). Se o
/// motor não dá esse vão, a lateral da abertura usa as chapas do trecho, sem as frentes (a base e o
/// tampo, sem vão, usam a união das chapas: `None`).
fn caixa_do_canto(
    projeto: &Projeto,
    movel: Id<Movel>,
    vaos: &[VaoDoMovel],
    regra: &modelo::RegraFerragemDeCanto,
    pecas: &[Peca],
    id: Id<FerragemAplicada>,
) -> Option<(Vetor, Vetor)> {
    let primeira = pecas.first()?;
    let trecho = trecho_da_chapa(primeira.chapa);
    if let Some(ponto) = canto::ponto_no_vao(primeira, id) {
        let achado = vaos.iter().find(|v| {
            v.trecho == trecho
                && (0..3).all(|k| {
                    ponto[k] >= v.caixa.0[k] - TOLERANCIA_MM
                        && ponto[k] <= v.caixa.1[k] + TOLERANCIA_MM
                })
        });
        if let Some(v) = achado {
            return Some(v.caixa);
        }
    }
    match regra.fixacao {
        modelo::FixacaoDeCanto::LateralDaAbertura => {
            let caixas: Vec<(Vetor, Vetor)> = projeto
                .chapas_do_movel(movel)
                .filter(|(_, c)| trecho_da_chapa(c) == trecho && !e_frente(&c.papel))
                .map(|(c, ch)| Peca::nova(c, ch).caixa_movel())
                .collect();
            uniao_das_caixas(caixas.into_iter())
        }
        modelo::FixacaoDeCanto::BaseETampo => None,
    }
}

/// A direção "para fora" da frente, no sistema do móvel: a da frente do **trecho** da própria
/// chapa, isto é, `(0, −1, 0)` no trecho (a frente do móvel reto é a de menor Y) levado ao móvel
/// pela receita. `None` se o móvel não tem receita ou a chapa não tem chave (móvel livre).
fn direcao_para_fora(projeto: &Projeto, movel: Id<Movel>, frente: &modelo::Chapa) -> Option<Vetor> {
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

/// Confere o desenho: teto de triângulos, coordenadas finitas e a caixa de tolerância `caixa` (a
/// união das caixas das chapas, crescida de 5 mm; o puxador cresce também para fora da face).
fn verificar(desenho: Desenho, caixa: Option<(Vetor, Vetor)>) -> Result<Desenho, String> {
    if desenho.triangulos.len() > TRIANGULOS_MAXIMOS {
        return Err(format!(
            "o desenho teria {} triângulos (o limite é {TRIANGULOS_MAXIMOS})",
            desenho.triangulos.len()
        ));
    }
    let Some((min, max)) = caixa else {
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

/// A caixa metálica de reserva: alinhada aos eixos do móvel, envolve as bocas dos furos e dos
/// rasgos da ferragem. Cada furo cresce do seu raio, e no mínimo 2 mm para cada lado; cada rasgo
/// cresce da metade da largura, pelas duas pontas.
fn caixa_de_reserva(
    pecas: &[Peca],
    furos: &[(usize, Furo)],
    rasgos: &[(usize, Rasgo)],
) -> Vec<Triangulo> {
    let mut pontos: Vec<(Vetor, f64)> = Vec::new();
    for (i, f) in furos {
        let Some(peca) = pecas.get(*i) else {
            continue;
        };
        pontos.push((peca.boca_movel(f), (f.diametro / 2.0).max(2.0)));
    }
    for (i, r) in rasgos {
        let Some(peca) = pecas.get(*i) else {
            continue;
        };
        let meia = (r.largura / 2.0).max(2.0);
        for (x, y) in [r.de, r.ate] {
            pontos.push((peca.ponto_movel(r.face, x, y, 0.0), meia));
        }
    }
    let mut caixa: Option<(Vetor, Vetor)> = None;
    for (boca, meia) in pontos {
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
