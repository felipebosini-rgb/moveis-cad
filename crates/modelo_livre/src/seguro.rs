//! Porta segura de alteração do modelo livre.
//!
//! O núcleo SketchCraft opera direto no `Model`: se uma operação falha no meio, o modelo fica pela metade. Aqui a
//! alteração acontece num rascunho (clone). Só se a operação terminar, o rascunho passar nas checagens de
//! `verificar` e nenhum erro, pânico ou prazo tiver acontecido, o rascunho toma o lugar do original. Qualquer outro
//! caso deixa o original idêntico, inclusive o contador de ids (`next_id`).
//!
//! Duas portas, com a mesma regra:
//! - `operar`: a alteração livre (Borracha, Grupo, Pintar, apagar). Pode abrir um sólido de propósito.
//! - `operar_mantendo_solido`: Puxar, Mover, Girar e Escala. `f` roda dentro de `Model::keep_closed`, e uma casca
//!   fechada que fica do avesso também é recusada (`SolidoAvesso`).
//!
//! Para confirmar uma ação (soltar o mouse, apertar um botão). Não chame a cada quadro de um arraste: cada chamada
//! confere o modelo inteiro (com um modelo de cerca de 200 mil entidades, cerca de 0,2 s em release). A tela mostra a
//! prévia fora da porta e chama `operar` só ao soltar.
//!
//! Prazo: no alvo nativo, o prazo vale pelos dois mecanismos do núcleo (o do modelo e o da thread). No alvo wasm32
//! ele é IGNORADO: o corte do núcleo é por pânico (unwind), e no wasm o pânico aborta o programa inteiro. Por isso
//! lá nenhum prazo é aplicado, e quem precisar de limite no iPad terá de resolver isso antes da tela do iPad.
//!
//! Limite conhecido: no alvo wasm não há desfazer por pânico (o pânico aborta), então `operar` não o pega ali.
//! Limite conhecido: se `f` chamar `deadline::adopt`, o prazo fica na thread depois da porta (não há como desfazer
//! isso aqui).

use std::any::Any;
use std::collections::{BTreeSet, HashMap, HashSet};
use std::fmt;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::Arc;
use std::time::Duration;

use anyhow::anyhow;
use glam::{DMat4, DVec3};
use sketchcraft::deadline;
use sketchcraft::fix::FixScope;
use sketchcraft::geom;
use sketchcraft::model::{Definition, Face, Id, Instance, MIN_SIZE, Model};
use sketchcraft::nesting::{MAX_NEST, NestProblem};

/// Maior coordenada, em metros, que um ponto do que o usuário vê pode ter (em cada eixo). Acima de cerca de 2147 m a
/// medida não cabe no nosso `Medida` (i32 em micrômetros).
pub const LIMITE_COORDENADA_M: f64 = 1000.0;

/// Vértices, arestas e faces (com as definições) que o modelo pode ter. Um modelo acima dele (aberto de arquivo)
/// só pode diminuir: a operação que aumenta o número de entidades é recusada.
pub const LIMITE_ENTIDADES: usize = 200_000;

/// Arestas, faces e colocações que o modelo pode ocupar depois que as colocações são expandidas (cópias contadas).
/// Acima dele, a operação que aumenta é recusada; o modelo que já estava acima só pode diminuir.
pub const LIMITE_EXPANDIDO: usize = 2_000_000;

/// Menor largura de uma face (área dividida pela maior distância entre cantos), em metros: o `MIN_SIZE` do núcleo,
/// 10 µm. Abaixo disso as duas camadas de uma chapa caem no mesmo micrômetro e o volume deixa de ser calculado.
pub const LARGURA_MINIMA_M: f64 = MIN_SIZE;

/// Prazo mais longo que a porta aceita (um dia). Um `Duration::MAX` vindo de fora estouraria o relógio.
#[cfg(not(target_arch = "wasm32"))]
const PRAZO_MAXIMO: Duration = Duration::from_secs(86_400);

/// Tolerância para a última linha de uma colocação (0, 0, 0, 1) e para o eixo que a colocação deixa sem escala.
const TOLERANCIA_MATRIZ: f64 = 1e-9;

/// Até quanto uma matriz pode fugir de rígida (colunas de comprimento 1, dois a dois perpendiculares) para a
/// largura das faces ser a da peça de origem.
const TOLERANCIA_RIGIDA: f64 = 1e-9;

/// Até este número de cantos, a maior distância entre cantos é medida par a par; acima, pela caixa envolvente.
const CANTOS_PARA_DIAMETRO_EXATO: usize = 64;

/// Motivo pelo qual uma alteração do modelo livre foi recusada. O texto principal é em português; `Operacao` e
/// `Interno` guardam a mensagem original do núcleo (em inglês) como detalhe.
#[derive(Debug, Clone, PartialEq)]
pub enum ErroLivre {
    /// O núcleo recusou a operação; o detalhe é a mensagem dele.
    Operacao(String),
    /// A operação passou do prazo e foi cortada.
    PrazoEstourado,
    /// Pânico dentro da operação; o detalhe é a mensagem do pânico.
    Interno(String),
    /// Um vértice ou uma colocação ficaria com número que não é finito.
    NumeroInvalido,
    /// Uma coordenada do que o usuário vê ficaria fora de ±`LIMITE_COORDENADA_M` (e a operação piora o que já havia).
    ForaDoLimite { metros: f64 },
    /// A operação criaria uma face sem área (pontos alinhados, sem normal).
    FaceDegenerada { face: Id },
    /// A operação criaria uma face (ou deixaria mais estreita uma que já existia) abaixo de `LARGURA_MINIMA_M`.
    FaceEstreita { face: Id, metros: f64 },
    /// Uma colocação nova ou alterada tem matriz que não é afim, é singular ou deixa um eixo sem escala.
    ColocacaoInvalida { peca: Id },
    /// Um sólido fechado ficaria aberto (Puxar, Mover, Girar, Escala). `None`: o sólido solto, fora de grupo.
    SolidoAberto { grupo: Option<Id> },
    /// Uma casca fechada passaria a ficar do avesso (uma face apontando para dentro), como num Puxar além da face
    /// oposta. O que já estava do avesso antes não conta.
    SolidoAvesso { face: Id },
    /// Um componente ficaria dentro de si mesmo, direta ou indiretamente, mesmo que não esteja colocado.
    PecaDentroDeSi { nome: String },
    /// Os componentes ficariam aninhados mais de `limite` níveis (o limite do núcleo).
    AninhamentoDemais { limite: usize },
    /// Os componentes se expandiriam em `copias` arestas, faces e colocações, acima de `limite`.
    ExpansaoGrande { copias: usize, limite: usize },
    /// O modelo passaria a ter mais entidades que `LIMITE_ENTIDADES`.
    GrandeDemais { entidades: usize, limite: usize },
    /// Referência quebrada, contador de ids baixo, canto repetido ou estrutura que o núcleo não aceita; o detalhe diz qual.
    Inconsistente(String),
}

impl fmt::Display for ErroLivre {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ErroLivre::Operacao(detalhe) => write!(
                f,
                "a operação foi recusada pelo núcleo; o modelo continua como estava (detalhe: {detalhe})"
            ),
            ErroLivre::PrazoEstourado => write!(
                f,
                "a operação passou do prazo e foi cancelada; o modelo continua como estava"
            ),
            ErroLivre::Interno(detalhe) => write!(
                f,
                "falha interna durante a operação; o modelo continua como estava (detalhe: {detalhe})"
            ),
            ErroLivre::NumeroInvalido => write!(
                f,
                "a operação deixaria um número que não é finito (NaN ou infinito); o modelo continua como estava"
            ),
            ErroLivre::ForaDoLimite { metros } => write!(
                f,
                "a operação deixaria uma coordenada em {metros} m, fora do limite de ±{LIMITE_COORDENADA_M} m; o modelo continua como estava"
            ),
            ErroLivre::FaceDegenerada { face } => write!(
                f,
                "a operação criaria a face {face} sem área (os pontos ficariam alinhados); o modelo continua como estava"
            ),
            ErroLivre::FaceEstreita { face, metros } => write!(
                f,
                "a operação deixaria a face {face} com {:.3} µm de largura, abaixo do mínimo de {:.0} µm; o modelo continua como estava",
                metros * 1e6,
                LARGURA_MINIMA_M * 1e6
            ),
            ErroLivre::ColocacaoInvalida { peca } => write!(
                f,
                "a peça {peca} ficaria com uma colocação que não é afim, é singular ou tem um eixo sem escala; o modelo continua como estava"
            ),
            ErroLivre::SolidoAberto { grupo: Some(g) } => write!(
                f,
                "a operação deixaria o sólido do grupo {g} aberto; o modelo continua como estava"
            ),
            ErroLivre::SolidoAberto { grupo: None } => write!(
                f,
                "a operação deixaria um sólido solto aberto; o modelo continua como estava"
            ),
            ErroLivre::SolidoAvesso { face } => write!(
                f,
                "a operação deixaria um sólido do avesso (a face {face} aponta para dentro); o modelo continua como estava"
            ),
            ErroLivre::PecaDentroDeSi { nome } => write!(
                f,
                "o componente \"{nome}\" ficaria dentro de si mesmo (um componente não pode conter a si mesmo, direta ou indiretamente); o modelo continua como estava"
            ),
            ErroLivre::AninhamentoDemais { limite } => write!(
                f,
                "os componentes ficariam aninhados mais de {limite} níveis; o modelo continua como estava"
            ),
            ErroLivre::ExpansaoGrande { copias, limite } => write!(
                f,
                "os componentes se expandiriam em cerca de {copias} arestas, faces e cópias, acima do limite de {limite}; o modelo continua como estava"
            ),
            ErroLivre::GrandeDemais { entidades, limite } => write!(
                f,
                "o modelo passaria a ter {entidades} vértices, arestas e faces, acima do limite de {limite}; o modelo continua como estava"
            ),
            ErroLivre::Inconsistente(motivo) => write!(
                f,
                "o modelo ficaria inconsistente ({motivo}); o modelo continua como estava"
            ),
        }
    }
}

impl std::error::Error for ErroLivre {}

/// O que `de_model` consertou ao abrir um modelo. Nada disto muda o modelo de quem já está são: um modelo sem problema
/// gera lista vazia. Cada item tem uma frase em português (`Display`).
#[derive(Debug, Clone, PartialEq)]
pub enum Reparo {
    /// O contador de ids estava abaixo do maior id em uso: foi subido, para a próxima peça não tomar um id ocupado.
    Ids,
    /// Um prazo estava gravado no arquivo: foi tirado (o prazo vale só para uma operação).
    PrazoSobrando,
    /// O grupo em edição não existe: volta para nenhum.
    GrupoAtivo { id: Id },
    /// Uma ligação com grupo ou pai que não existe foi desfeita: a entidade ficou solta.
    Ligacao { id: Id, onde: String },
    /// Aresta retirada (`motivo`: referência quebrada, ou liga um ponto a ele mesmo).
    Aresta {
        id: Id,
        motivo: &'static str,
        onde: String,
    },
    /// Face retirada (`motivo`: menos de três cantos, referência quebrada, canto repetido, sem área, furo sem área).
    Face {
        id: Id,
        motivo: &'static str,
        onde: String,
    },
    /// Colocação de um componente que não existe: retirada.
    Peca { id: Id, onde: String },
    /// Há geometria fora de ±`LIMITE_COORDENADA_M`. Não foi movida nada: é só um aviso (a tela pode não mostrá-la).
    CoordenadaAcima { metros: f64 },
}

impl fmt::Display for Reparo {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Reparo::Ids => write!(
                f,
                "o contador de ids estava abaixo de um id em uso; foi ajustado para a próxima peça não sobrescrever nada"
            ),
            Reparo::PrazoSobrando => write!(f, "um prazo gravado no arquivo foi retirado"),
            Reparo::GrupoAtivo { id } => {
                write!(f, "o grupo em edição {id} não existe; voltou para nenhum")
            }
            Reparo::Ligacao { id, onde } => write!(
                f,
                "a entidade {id} apontava para um grupo ou pai que não existe; ficou solta{onde}"
            ),
            Reparo::Aresta { id, motivo, onde } => {
                write!(f, "a aresta {id} foi retirada ({motivo}){onde}")
            }
            Reparo::Face { id, motivo, onde } => {
                write!(f, "a face {id} foi retirada ({motivo}){onde}")
            }
            Reparo::Peca { id, onde } => write!(
                f,
                "a peça {id} usava um componente que não existe; foi retirada{onde}"
            ),
            Reparo::CoordenadaAcima { metros } => write!(
                f,
                "há geometria a {metros} m, fora de ±{LIMITE_COORDENADA_M} m; nada foi movido, mas ela pode não aparecer na tela"
            ),
        }
    }
}

/// Modelo livre: o `Model` do núcleo, guardado sem acesso direto de escrita. Ler é `modelo`; alterar é só por `operar`
/// (ou `operar_mantendo_solido`).
#[derive(Debug, Clone)]
pub struct ModeloLivre {
    modelo: Model,
}

impl ModeloLivre {
    /// Modelo vazio.
    pub fn novo() -> Self {
        ModeloLivre {
            modelo: Model::default(),
        }
    }

    /// Modelo que já existe (de um arquivo, por exemplo). Repara o que dá para reparar e relata cada reparo; recusa só o
    /// que não dá para reparar (número não finito, componente dentro de si, aninhamento ou expansão acima do teto,
    /// ou um contador de ids que não se consegue ajustar). Um modelo são volta idêntico e sem reparo nenhum.
    pub fn de_model(mut modelo: Model) -> Result<(Self, Vec<Reparo>), ErroLivre> {
        numeros_finitos(None, &modelo)?;
        checar_componentes(&modelo)?;
        checar_expansao(None, &modelo)?;
        let mut reparos = Vec::new();
        if limpar_prazos(&mut modelo) {
            reparos.push(Reparo::PrazoSobrando);
        }
        if modelo.repair_ids() {
            reparos.push(Reparo::Ids);
        }
        let raiz_defs: BTreeSet<Id> = modelo.definitions.keys().copied().collect();
        reparar_nivel(&mut modelo, &raiz_defs, "", &mut reparos);
        verificar(&modelo, &modelo)?;
        let medidas = medir(&modelo);
        if medidas.maior > LIMITE_COORDENADA_M {
            reparos.push(Reparo::CoordenadaAcima {
                metros: medidas.maior,
            });
        }
        Ok((ModeloLivre { modelo }, reparos))
    }

    /// O modelo, para leitura.
    pub fn modelo(&self) -> &Model {
        &self.modelo
    }

    /// Única porta de alteração (Borracha, Grupo, Pintar, apagar e o que não mantém o sólido fechado). `f` roda num
    /// rascunho; com `prazo`, o prazo vale para o núcleo (o do modelo e o da thread). Se `f` falhar, entrar em pânico,
    /// passar do prazo ou o resultado não passar em `verificar`, o modelo fica como estava e o erro diz o motivo.
    ///
    /// Para confirmar uma ação, não para cada quadro de um arraste (ver a documentação do módulo).
    pub fn operar<T>(
        &mut self,
        prazo: Option<Duration>,
        f: impl FnOnce(&mut Model) -> anyhow::Result<T>,
    ) -> Result<T, ErroLivre> {
        self.porta(prazo, false, f)
    }

    /// Porta para Puxar, Mover, Girar e Escala: a mesma de `operar`, com `f` dentro de `Model::keep_closed`. Um sólido
    /// fechado que ficaria aberto é recusado (`SolidoAberto`), e uma casca fechada que ficaria do avesso também
    /// (`SolidoAvesso`). Espelho continua aceito.
    pub fn operar_mantendo_solido<T>(
        &mut self,
        prazo: Option<Duration>,
        f: impl FnOnce(&mut Model) -> anyhow::Result<T>,
    ) -> Result<T, ErroLivre> {
        self.porta(prazo, true, f)
    }

    fn porta<T>(
        &mut self,
        prazo: Option<Duration>,
        manter_solido: bool,
        f: impl FnOnce(&mut Model) -> anyhow::Result<T>,
    ) -> Result<T, ErroLivre> {
        let mut rascunho = self.modelo.clone();
        let feito = catch_unwind(AssertUnwindSafe(|| {
            executar(&mut rascunho, prazo, manter_solido, f)
        }));
        let valor = match feito {
            Err(pano) => {
                return Err(if deadline::is_exceeded(&*pano) {
                    ErroLivre::PrazoEstourado
                } else {
                    ErroLivre::Interno(mensagem_do_panico(&*pano))
                });
            }
            Ok(resultado) => resultado?,
        };
        // o prazo é da operação, não do modelo: nada dele pode sobrar no que fica, em nenhum nível
        limpar_prazos(&mut rascunho);
        verificar(&self.modelo, &rascunho)?;
        self.modelo = rascunho;
        Ok(valor)
    }
}

/// Roda a alteração com o prazo, quando há. No alvo wasm32 o prazo é ignorado (ver a documentação do módulo).
#[cfg(not(target_arch = "wasm32"))]
fn executar<T>(
    m: &mut Model,
    prazo: Option<Duration>,
    manter_solido: bool,
    f: impl FnOnce(&mut Model) -> anyhow::Result<T>,
) -> Result<T, ErroLivre> {
    let Some(limite) = prazo.map(|d| d.min(PRAZO_MAXIMO)) else {
        // sem prazo próprio: pode haver um prazo da thread (de quem chamou), e o estouro conta como prazo
        let r = rodar(m, manter_solido, f);
        return match r {
            Err(_) if m.over_deadline() => Err(ErroLivre::PrazoEstourado),
            outro => outro,
        };
    };
    // com prazo, o relógio já passou quando `f` terminou? É isso que separa o prazo de um erro comum
    let (resultado, passou) = deadline::scope(limite, || {
        m.with_deadline(Some(limite), |m| {
            let r = rodar(m, manter_solido, f);
            let passou = m.over_deadline();
            (r, passou)
        })
    });
    match resultado {
        Ok(v) => Ok(v),
        Err(_) if passou => Err(ErroLivre::PrazoEstourado),
        Err(e) => Err(e),
    }
}

/// Wasm32: o prazo não é aplicado (o corte é por pânico, e no wasm o pânico aborta). Ver a documentação do módulo.
#[cfg(target_arch = "wasm32")]
fn executar<T>(
    m: &mut Model,
    prazo: Option<Duration>,
    manter_solido: bool,
    f: impl FnOnce(&mut Model) -> anyhow::Result<T>,
) -> Result<T, ErroLivre> {
    let _ = prazo;
    rodar(m, manter_solido, f)
}

/// Roda `f`. Com `manter_solido`, `f` vai dentro de `keep_closed`, e a casca que fica do avesso é recusada.
fn rodar<T>(
    m: &mut Model,
    manter_solido: bool,
    f: impl FnOnce(&mut Model) -> anyhow::Result<T>,
) -> Result<T, ErroLivre> {
    if !manter_solido {
        return f(m).map_err(|e| ErroLivre::Operacao(format!("{e:#}")));
    }
    let abertos_antes = m.open_edges_by_group();
    let (avessas_antes, _) = cascas_avessas(m);
    let mut valor: Option<T> = None;
    let mut erro: Option<anyhow::Error> = None;
    let r = m.keep_closed(|m| match f(m) {
        Ok(v) => {
            valor = Some(v);
            Ok(())
        }
        Err(e) => {
            erro = Some(e);
            Err(anyhow!("a operação foi recusada"))
        }
    });
    if let Some(e) = erro {
        return Err(ErroLivre::Operacao(format!("{e:#}")));
    }
    if r.is_err() {
        // o núcleo recusou por causa do sólido (a mensagem dele é em inglês, e não é usada): o grupo é o que estava
        // fechado e ficou com aresta aberta
        let abertos_depois = m.open_edges_by_group();
        let grupo = abertos_depois
            .iter()
            .filter(|(g, n)| **n > 0 && abertos_antes.get(*g).copied().unwrap_or(0) == 0)
            .map(|(g, _)| *g)
            .min()
            .flatten();
        return Err(ErroLivre::SolidoAberto { grupo });
    }
    let valor =
        valor.ok_or_else(|| ErroLivre::Interno("a operação não devolveu valor".to_string()))?;
    let (avessas_depois, face) = cascas_avessas(m);
    if avessas_depois > avessas_antes {
        return Err(ErroLivre::SolidoAvesso {
            face: face.unwrap_or(0),
        });
    }
    Ok(valor)
}

/// Quantas cascas fechadas (do modelo e de cada componente) estão do avesso, e uma face de uma delas.
fn cascas_avessas(m: &Model) -> (usize, Option<Id>) {
    let mut total = 0usize;
    let mut primeira = None;
    for s in m.solid_check(&FixScope::all()).inward_shells {
        total += 1;
        primeira.get_or_insert(s.id);
    }
    for d in m.definitions.values() {
        let (n, f) = cascas_avessas(&d.model);
        total += n;
        if primeira.is_none() {
            primeira = f;
        }
    }
    (total, primeira)
}

fn mensagem_do_panico(pano: &(dyn Any + Send)) -> String {
    if let Some(s) = pano.downcast_ref::<&str>() {
        s.to_string()
    } else if let Some(s) = pano.downcast_ref::<String>() {
        s.clone()
    } else {
        "pânico sem mensagem".to_string()
    }
}

/// Tira os prazos gravados no modelo e em cada componente (que pode ter guardado um clone do modelo com prazo).
/// Devolve se algum tinha.
fn limpar_prazos(m: &mut Model) -> bool {
    let mut limpou = m.deadline.take().is_some();
    for d in m.definitions.values_mut() {
        if tem_prazo(&d.model) {
            limpou |= limpar_prazos(Arc::make_mut(&mut d.model));
        }
    }
    limpou
}

fn tem_prazo(m: &Model) -> bool {
    m.deadline.is_some() || m.definitions.values().any(|d| tem_prazo(&d.model))
}

/// Checagens de um modelo depois de uma alteração. `antes` é o modelo de antes: as checagens que proíbem piorar
/// (faces estreitas ou sem área, coordenada fora do limite, expansão e tamanho) só recusam o que a operação cria ou
/// aumenta. Para um modelo que se confere sozinho, passe o mesmo modelo nos dois lugares.
pub fn verificar(antes: &Model, depois: &Model) -> Result<(), ErroLivre> {
    let mesmo = std::ptr::eq(antes, depois);
    let anterior = if mesmo { None } else { Some(antes) };
    numeros_finitos(anterior, depois)?;
    integridade(anterior, depois)?;
    colocacoes(anterior, depois)?;
    checar_componentes(depois)?;
    checar_expansao(anterior, depois)?;
    let md = medir(depois);
    let ma = if mesmo {
        md.clone()
    } else if checar_componentes(antes).is_ok() {
        medir(antes)
    } else {
        Medidas::vazia()
    };
    // a coordenada vem antes do `check_sane` do núcleo, que recusa acima de 1e9 com uma mensagem genérica
    if md.maior > LIMITE_COORDENADA_M && md.maior > ma.maior {
        return Err(ErroLivre::ForaDoLimite { metros: md.maior });
    }
    depois
        .check_sane_with(false)
        .map_err(|e| ErroLivre::Inconsistente(format!("{e:#}")))?;
    let piorou = md.ruins > ma.ruins || (md.menor < LARGURA_MINIMA_M && md.menor < ma.menor);
    if let Some((w, id)) = md.pior.filter(|_| piorou) {
        return Err(if w == 0.0 {
            ErroLivre::FaceDegenerada { face: id }
        } else {
            ErroLivre::FaceEstreita {
                face: id,
                metros: w,
            }
        });
    }
    tamanho(if mesmo { depois } else { antes }, depois)
}

/// Quantas entidades o modelo tem: vértices, arestas e faces, com as definições. Colocações não entram.
pub fn contar_entidades(m: &Model) -> usize {
    m.vertices.len()
        + m.edges.len()
        + m.faces.len()
        + m.definitions
            .values()
            .map(|d| contar_entidades(&d.model))
            .sum::<usize>()
}

/// Definição que está igual (o mesmo `Arc`) em `antes`: não é reconferida, porque o que ela tem não mudou.
fn ja_conferida(antes: Option<&Model>, id: Id, d: &Definition) -> bool {
    antes
        .and_then(|a| a.definitions.get(&id))
        .is_some_and(|ad| Arc::ptr_eq(&ad.model, &d.model))
}

fn numeros_finitos(antes: Option<&Model>, m: &Model) -> Result<(), ErroLivre> {
    if m.vertices.values().any(|v| !v.p.is_finite()) {
        return Err(ErroLivre::NumeroInvalido);
    }
    if m.instances
        .values()
        .any(|i| !i.transform.to_cols_array().iter().all(|x| x.is_finite()))
    {
        return Err(ErroLivre::NumeroInvalido);
    }
    for (id, d) in &m.definitions {
        if !ja_conferida(antes, *id, d) {
            numeros_finitos(
                antes.and_then(|a| a.definitions.get(id)).map(|d| &*d.model),
                &d.model,
            )?;
        }
    }
    Ok(())
}

/// Integridade: as referências do núcleo (`broken_refs`, em todos os níveis), e o que ele não confere: face com
/// menos de três cantos, canto repetido, furo sem área, aresta que liga um ponto a ele mesmo, id usado duas vezes e
/// contador de ids abaixo do maior id em uso.
fn integridade(antes: Option<&Model>, m: &Model) -> Result<(), ErroLivre> {
    if let Some(p) = m.broken_refs(true).into_iter().next() {
        return Err(ErroLivre::Inconsistente(format!(
            "referência quebrada ({p})"
        )));
    }
    integridade_nivel(antes, m)
}

fn integridade_nivel(antes: Option<&Model>, m: &Model) -> Result<(), ErroLivre> {
    let mut usados = HashSet::new();
    let ids = m
        .vertices
        .keys()
        .chain(m.edges.keys())
        .chain(m.faces.keys())
        .chain(m.groups.keys())
        .chain(m.instances.keys())
        .chain(m.definitions.keys());
    for id in ids {
        if !usados.insert(*id) {
            return Err(ErroLivre::Inconsistente(format!(
                "o id {id} é usado por mais de uma entidade"
            )));
        }
    }
    let maior = m.max_own_id();
    if m.next_id < maior {
        return Err(ErroLivre::Inconsistente(format!(
            "o contador de ids ({}) está abaixo do maior id em uso ({maior}), e a próxima peça tomaria um id ocupado",
            m.next_id
        )));
    }
    for (id, e) in &m.edges {
        if e.a == e.b {
            return Err(ErroLivre::Inconsistente(format!(
                "a aresta {id} liga um ponto a ele mesmo"
            )));
        }
    }
    for (id, f) in &m.faces {
        if f.outer.len() < 3 || f.holes.iter().any(|h| h.len() < 3) {
            return Err(ErroLivre::Inconsistente(format!(
                "a face {id} tem menos de 3 cantos"
            )));
        }
        for laco in std::iter::once(&f.outer).chain(f.holes.iter()) {
            let mut s = laco.clone();
            s.sort_unstable();
            if s.windows(2).any(|w| w[0] == w[1]) {
                return Err(ErroLivre::Inconsistente(format!(
                    "a face {id} repete um canto"
                )));
            }
        }
        for h in &f.holes {
            if geom::area(&pontos(m, h, DMat4::IDENTITY)) == 0.0 {
                return Err(ErroLivre::Inconsistente(format!(
                    "a face {id} tem um furo sem área"
                )));
            }
        }
    }
    for (id, d) in &m.definitions {
        if !ja_conferida(antes, *id, d) {
            integridade_nivel(
                antes.and_then(|a| a.definitions.get(id)).map(|d| &*d.model),
                &d.model,
            )?;
        }
    }
    Ok(())
}

/// Colocações novas ou alteradas: a matriz tem de ser afim, não singular e sem eixo desprezível.
fn colocacoes(antes: Option<&Model>, m: &Model) -> Result<(), ErroLivre> {
    for (id, i) in &m.instances {
        let igual = antes
            .and_then(|a| a.instances.get(id))
            .is_some_and(|ai| ai.transform == i.transform);
        if !igual && !matriz_ok(&i.transform) {
            return Err(ErroLivre::ColocacaoInvalida { peca: *id });
        }
    }
    for (id, d) in &m.definitions {
        if !ja_conferida(antes, *id, d) {
            colocacoes(
                antes.and_then(|a| a.definitions.get(id)).map(|d| &*d.model),
                &d.model,
            )?;
        }
    }
    Ok(())
}

/// Matriz de colocação aceitável: última linha (0, 0, 0, 1), três eixos com escala (nenhum desprezível em relação ao
/// maior) e determinante que não é zero em relação ao cubo da maior escala.
fn matriz_ok(t: &DMat4) -> bool {
    let (a, b, c, w) = (t.x_axis, t.y_axis, t.z_axis, t.w_axis);
    if a.w.abs() > TOLERANCIA_MATRIZ
        || b.w.abs() > TOLERANCIA_MATRIZ
        || c.w.abs() > TOLERANCIA_MATRIZ
        || (w.w - 1.0).abs() > TOLERANCIA_MATRIZ
    {
        return false;
    }
    let cols = [a.truncate(), b.truncate(), c.truncate()];
    let maior = cols.iter().map(|x| x.length()).fold(0.0f64, f64::max);
    if !(maior > 0.0 && maior.is_finite()) {
        return false;
    }
    if cols.iter().any(|x| x.length() <= TOLERANCIA_MATRIZ * maior) {
        return false;
    }
    let det = cols[0].dot(cols[1].cross(cols[2]));
    det.abs() > 1e-12 * maior * maior * maior
}

/// Pilha da varredura de componentes: (modelo, seus filhos, quantos filhos já foram vistos).
type Pilha<'a> = Vec<(&'a Model, Vec<(&'a Model, &'a str)>, usize)>;

/// Ciclo de componentes (mesmo os que não estão colocados) e aninhamento acima de `MAX_NEST`. Percorre a partir da
/// raiz e de cada definição, com pilha própria: não há recursão funda.
fn checar_componentes(raiz: &Model) -> Result<(), ErroLivre> {
    // todos os modelos de definição (a da raiz e as de dentro de cada componente)
    let mut inicios: Vec<&Model> = vec![raiz];
    let mut k = 0;
    while k < inicios.len() {
        let m = inicios[k];
        k += 1;
        inicios.extend(m.definitions.values().map(|d| &*d.model));
    }
    let mut estado: HashMap<*const Model, u8> = HashMap::new(); // 1: no caminho; 2: pronto
    let mut altura: HashMap<*const Model, usize> = HashMap::new();
    for inicio in inicios {
        if estado.contains_key(&(inicio as *const Model)) {
            continue;
        }
        estado.insert(inicio as *const Model, 1);
        let mut pilha: Pilha = vec![(inicio, filhos(raiz, inicio), 0)];
        while let Some(topo) = pilha.len().checked_sub(1) {
            let prox = pilha[topo].2;
            if prox < pilha[topo].1.len() {
                let (filho, nome) = pilha[topo].1[prox];
                pilha[topo].2 += 1;
                match estado.get(&(filho as *const Model)) {
                    Some(1) => {
                        return Err(ErroLivre::PecaDentroDeSi {
                            nome: nome.to_string(),
                        });
                    }
                    Some(_) => continue,
                    None => {}
                }
                estado.insert(filho as *const Model, 1);
                let lista = filhos(raiz, filho);
                pilha.push((filho, lista, 0));
            } else {
                let (m, lista, _) = pilha.pop().unwrap_or((raiz, Vec::new(), 0));
                let h = lista
                    .iter()
                    .map(|(c, _)| altura.get(&(*c as *const Model)).copied().unwrap_or(0) + 1)
                    .max()
                    .unwrap_or(0);
                if h > MAX_NEST {
                    return Err(ErroLivre::AninhamentoDemais { limite: MAX_NEST });
                }
                altura.insert(m as *const Model, h);
                estado.insert(m as *const Model, 2);
            }
        }
    }
    Ok(())
}

/// Os componentes que as colocações de `m` usam, na ordem em que o núcleo os resolve (a tabela da raiz primeiro).
fn filhos<'a>(raiz: &'a Model, m: &'a Model) -> Vec<(&'a Model, &'a str)> {
    m.instances
        .values()
        .filter_map(|i| resolve(raiz, m, i.def))
        .map(|d| (&*d.model, d.name.as_str()))
        .collect()
}

/// A definição de uma colocação: a tabela da raiz primeiro e depois a do próprio modelo (a mesma ordem do núcleo).
fn resolve<'a>(raiz: &'a Model, m: &'a Model, def: Id) -> Option<&'a Definition> {
    raiz.definitions
        .get(&def)
        .or_else(|| m.definitions.get(&def))
}

/// Expansão das colocações (cópias contadas), com o teto `LIMITE_EXPANDIDO`. Antes de qualquer caixa envolvente, que
/// só é calculada se isto passar.
fn checar_expansao(antes: Option<&Model>, m: &Model) -> Result<(), ErroLivre> {
    let n = match m.expanded_count() {
        Ok(n) => n,
        Err(NestProblem::Loop(nome)) => return Err(ErroLivre::PecaDentroDeSi { nome }),
        Err(NestProblem::TooDeep) => return Err(ErroLivre::AninhamentoDemais { limite: MAX_NEST }),
    };
    if n <= LIMITE_EXPANDIDO {
        return Ok(());
    }
    let anterior = antes.and_then(|a| a.expanded_count().ok()).unwrap_or(0);
    if n > anterior {
        return Err(ErroLivre::ExpansaoGrande {
            copias: n,
            limite: LIMITE_EXPANDIDO,
        });
    }
    Ok(())
}

/// O tamanho: só o que AUMENTA acima do limite é recusado (o modelo de um arquivo grande pode diminuir).
fn tamanho(antes: &Model, depois: &Model) -> Result<(), ErroLivre> {
    let n = contar_entidades(depois);
    if n > LIMITE_ENTIDADES && n > contar_entidades(antes) {
        return Err(ErroLivre::GrandeDemais {
            entidades: n,
            limite: LIMITE_ENTIDADES,
        });
    }
    Ok(())
}

/// Medidas do que o usuário vê, somadas por cópia: faces abaixo da largura mínima, a menor largura, a maior
/// coordenada (em valor absoluto, entre os pontos conferidos: só os que passam da caixa envolvente).
#[derive(Clone, Debug)]
struct Medidas {
    /// faces com largura abaixo de `LARGURA_MINIMA_M` (sem área inclusive), contadas por cópia
    ruins: usize,
    /// menor largura entre todas as faces (infinito sem faces)
    menor: f64,
    /// a face de menor largura, com a largura dela
    pior: Option<(f64, Id)>,
    /// maior coordenada em valor absoluto entre os pontos conferidos
    maior: f64,
}

impl Medidas {
    fn vazia() -> Self {
        Medidas {
            ruins: 0,
            menor: f64::INFINITY,
            pior: None,
            maior: 0.0,
        }
    }

    fn registra(&mut self, id: Id, largura: f64) {
        if largura < LARGURA_MINIMA_M {
            self.ruins += 1;
        }
        self.menor = self.menor.min(largura);
        if self.pior.is_none_or(|(w, _)| largura < w) {
            self.pior = Some((largura, id));
        }
    }

    fn soma(&mut self, outra: &Medidas) {
        self.ruins += outra.ruins;
        self.menor = self.menor.min(outra.menor);
        if let Some((w, id)) = outra
            .pior
            .filter(|&(w, _)| self.pior.is_none_or(|(x, _)| w < x))
        {
            self.pior = Some((w, id));
        }
        self.maior = self.maior.max(outra.maior);
    }
}

/// Memórias da medição: por modelo (faces na escala da peça, caixa envolvente em metros, cópias de cada colocação).
#[derive(Default)]
struct Memo {
    faces: HashMap<*const Model, Medidas>,
    caixas: HashMap<*const Model, Option<[DVec3; 2]>>,
    copias: HashMap<*const Instance, Vec<DMat4>>,
}

/// Mede o modelo inteiro, cópia por cópia. Só entra em uma peça (e na caixa dela) o que está fora do que o usuário
/// pode ver quando a caixa envolvente passa de `LIMITE_COORDENADA_M`. Pré-condição: `checar_componentes` passou.
fn medir(raiz: &Model) -> Medidas {
    let mut memo = Memo::default();
    let mut acc = Medidas::vazia();
    acumula_faces(raiz, DMat4::IDENTITY, &mut memo, &mut acc);
    for v in raiz.vertices.values() {
        acc.maior = acc.maior.max(v.p.abs().max_element());
    }
    for i in raiz.instances.values() {
        let Some(def) = resolve(raiz, raiz, i.def) else {
            continue;
        };
        for c in copias(raiz, i, def, &mut memo) {
            percorre(raiz, &def.model, c, false, &mut memo, &mut acc);
        }
    }
    acc
}

/// Uma cópia de `m` colocada por `t`. `dentro`: a caixa de `m` (com tudo o que tem dentro) já está no limite; assim
/// ela e o que tem dentro não precisam de conferência de coordenada.
fn percorre(raiz: &Model, m: &Model, t: DMat4, dentro: bool, memo: &mut Memo, acc: &mut Medidas) {
    let dentro = dentro || caixa_dentro(raiz, m, t, memo);
    if !dentro {
        for v in m.vertices.values() {
            acc.maior = acc.maior.max(t.transform_point3(v.p).abs().max_element());
        }
    }
    acumula_faces(m, t, memo, acc);
    for i in m.instances.values() {
        let Some(def) = resolve(raiz, m, i.def) else {
            continue;
        };
        for c in copias(raiz, i, def, memo) {
            percorre(raiz, &def.model, t * c, dentro, memo, acc);
        }
    }
}

/// As faces de `m` colocadas por `t`. Com uma matriz rígida a largura é a da peça de origem (guardada uma vez);
/// com escala, cada cópia é medida.
fn acumula_faces(m: &Model, t: DMat4, memo: &mut Memo, acc: &mut Medidas) {
    if e_rigida(t) {
        let chave = m as *const Model;
        let local = memo.faces.entry(chave).or_insert_with(|| {
            let mut local = Medidas::vazia();
            for (id, f) in &m.faces {
                local.registra(*id, largura(&pontos(m, &f.outer, DMat4::IDENTITY)));
            }
            local
        });
        acc.soma(local);
    } else {
        for (id, f) in &m.faces {
            acc.registra(*id, largura(&pontos(m, &f.outer, t)));
        }
    }
}

/// Largura de uma face: área dividida pela maior distância entre cantos. Zero para uma face sem normal.
fn largura(pts: &[DVec3]) -> f64 {
    if pts.len() < 3 || geom::newell(pts) == DVec3::ZERO {
        return 0.0;
    }
    let area = geom::area(pts);
    let diametro = if pts.len() <= CANTOS_PARA_DIAMETRO_EXATO {
        let mut d = 0.0f64;
        for (i, a) in pts.iter().enumerate() {
            for b in &pts[i + 1..] {
                d = d.max(a.distance(*b));
            }
        }
        d
    } else {
        let (lo, hi) = pts
            .iter()
            .fold((pts[0], pts[0]), |(lo, hi), p| (lo.min(*p), hi.max(*p)));
        (hi - lo).length()
    };
    if diametro > 0.0 { area / diametro } else { 0.0 }
}

/// Os cantos de um laço, já colocados por `t`.
fn pontos(m: &Model, laco: &[Id], t: DMat4) -> Vec<DVec3> {
    laco.iter()
        .filter_map(|v| m.vertices.get(v))
        .map(|v| t.transform_point3(v.p))
        .collect()
}

/// Uma matriz é rígida quando as colunas têm comprimento 1 e são perpendiculares (girar e espelhar; sem escala).
fn e_rigida(t: DMat4) -> bool {
    let cols = [
        t.x_axis.truncate(),
        t.y_axis.truncate(),
        t.z_axis.truncate(),
    ];
    cols.iter()
        .all(|c| (c.length() - 1.0).abs() <= TOLERANCIA_RIGIDA)
        && cols[0].dot(cols[1]).abs() <= TOLERANCIA_RIGIDA
        && cols[0].dot(cols[2]).abs() <= TOLERANCIA_RIGIDA
        && cols[1].dot(cols[2]).abs() <= TOLERANCIA_RIGIDA
}

/// As cópias de uma colocação (uma só, ou as das cópias dinâmicas), guardadas por colocação.
fn copias(raiz: &Model, i: &Instance, def: &Definition, memo: &mut Memo) -> Vec<DMat4> {
    let chave = i as *const Instance;
    if let Some(v) = memo.copias.get(&chave) {
        return v.clone();
    }
    let v = Model::placement_transforms(raiz, i, def);
    memo.copias.insert(chave, v.clone());
    v
}

/// A caixa envolvente de `m` (em metros, no sistema dele), com tudo o que está colocado dentro. `None`: sem pontos.
fn caixa_local(raiz: &Model, m: &Model, memo: &mut Memo) -> Option<[DVec3; 2]> {
    let chave = m as *const Model;
    if let Some(c) = memo.caixas.get(&chave) {
        return *c;
    }
    let mut caixa: Option<[DVec3; 2]> = None;
    for v in m.vertices.values() {
        junta(&mut caixa, v.p);
    }
    for i in m.instances.values() {
        let Some(def) = resolve(raiz, m, i.def) else {
            continue;
        };
        for c in copias(raiz, i, def, memo) {
            if let Some([lo, hi]) = caixa_local(raiz, &def.model, memo) {
                for k in 0..8 {
                    junta(&mut caixa, c.transform_point3(canto(lo, hi, k)));
                }
            }
        }
    }
    memo.caixas.insert(chave, caixa);
    caixa
}

/// A caixa de `m` colocada por `t` está toda dentro de ±`LIMITE_COORDENADA_M`? (Os 8 cantos, pois a transformação é afim.)
fn caixa_dentro(raiz: &Model, m: &Model, t: DMat4, memo: &mut Memo) -> bool {
    match caixa_local(raiz, m, memo) {
        None => true,
        Some([lo, hi]) => (0..8).all(|k| {
            t.transform_point3(canto(lo, hi, k)).abs().max_element() <= LIMITE_COORDENADA_M
        }),
    }
}

fn junta(caixa: &mut Option<[DVec3; 2]>, p: DVec3) {
    *caixa = Some(match *caixa {
        None => [p, p],
        Some([lo, hi]) => [lo.min(p), hi.max(p)],
    });
}

fn canto(lo: DVec3, hi: DVec3, k: usize) -> DVec3 {
    DVec3::new(
        if k & 1 == 0 { lo.x } else { hi.x },
        if k & 2 == 0 { lo.y } else { hi.y },
        if k & 4 == 0 { lo.z } else { hi.z },
    )
}

/// Conserta o que dá para consertar num modelo que se abre e relata cada conserto. Não mexe em nada que já é são.
fn reparar_nivel(m: &mut Model, raiz_defs: &BTreeSet<Id>, onde: &str, out: &mut Vec<Reparo>) {
    if let Some(g) = m.active_group.filter(|g| !m.groups.contains_key(g)) {
        m.active_group = None;
        out.push(Reparo::GrupoAtivo { id: g });
    }
    let grupos: BTreeSet<Id> = m.groups.keys().copied().collect();
    for (id, g) in m.groups.iter_mut() {
        if g.parent.is_some_and(|p| !grupos.contains(&p)) {
            g.parent = None;
            out.push(Reparo::Ligacao {
                id: *id,
                onde: onde.to_string(),
            });
        }
    }
    for (id, v) in m.vertices.iter_mut() {
        if v.group.is_some_and(|g| !grupos.contains(&g)) {
            v.group = None;
            out.push(Reparo::Ligacao {
                id: *id,
                onde: onde.to_string(),
            });
        }
    }
    let pontos_ok: BTreeSet<Id> = m.vertices.keys().copied().collect();
    let tirar: Vec<(Id, &'static str)> = m
        .edges
        .iter()
        .filter_map(|(id, e)| {
            if e.a == e.b {
                Some((*id, "liga um ponto a ele mesmo"))
            } else if !pontos_ok.contains(&e.a) || !pontos_ok.contains(&e.b) {
                Some((*id, "referência quebrada"))
            } else {
                None
            }
        })
        .collect();
    for (id, motivo) in tirar {
        m.edges.remove(&id);
        out.push(Reparo::Aresta {
            id,
            motivo,
            onde: onde.to_string(),
        });
    }
    for (id, e) in m.edges.iter_mut() {
        if e.group.is_some_and(|g| !grupos.contains(&g)) {
            e.group = None;
            out.push(Reparo::Ligacao {
                id: *id,
                onde: onde.to_string(),
            });
        }
    }
    let tirar: Vec<(Id, &'static str)> = m
        .faces
        .iter()
        .filter_map(|(id, f)| motivo_face(m, f).map(|mo| (*id, mo)))
        .collect();
    for (id, motivo) in tirar {
        m.faces.remove(&id);
        out.push(Reparo::Face {
            id,
            motivo,
            onde: onde.to_string(),
        });
    }
    for (id, f) in m.faces.iter_mut() {
        if f.group.is_some_and(|g| !grupos.contains(&g)) {
            f.group = None;
            out.push(Reparo::Ligacao {
                id: *id,
                onde: onde.to_string(),
            });
        }
    }
    let tirar: Vec<Id> = m
        .instances
        .iter()
        .filter(|(_, i)| !raiz_defs.contains(&i.def) && !m.definitions.contains_key(&i.def))
        .map(|(id, _)| *id)
        .collect();
    for id in tirar {
        m.instances.remove(&id);
        out.push(Reparo::Peca {
            id,
            onde: onde.to_string(),
        });
    }
    for (id, i) in m.instances.iter_mut() {
        if i.parent.is_some_and(|g| !grupos.contains(&g)) {
            i.parent = None;
            out.push(Reparo::Ligacao {
                id: *id,
                onde: onde.to_string(),
            });
        }
    }
    for d in m.definitions.values_mut() {
        let mut copia = (*d.model).clone();
        let mut sub = Vec::new();
        reparar_nivel(
            &mut copia,
            raiz_defs,
            &format!(" (no componente \"{}\")", d.name),
            &mut sub,
        );
        if !sub.is_empty() {
            d.model = Arc::new(copia);
            out.append(&mut sub);
        }
    }
}

/// Por que uma face deve sair ao abrir o modelo (ou `None`, se ela pode ficar).
fn motivo_face(m: &Model, f: &Face) -> Option<&'static str> {
    let laços: Vec<&[Id]> = std::iter::once(f.outer.as_slice())
        .chain(f.holes.iter().map(Vec::as_slice))
        .collect();
    if laços.iter().any(|l| l.len() < 3) {
        return Some("menos de três cantos");
    }
    if laços
        .iter()
        .any(|l| l.iter().any(|v| !m.vertices.contains_key(v)))
    {
        return Some("referência quebrada");
    }
    if laços.iter().any(|l| {
        let mut s = l.to_vec();
        s.sort_unstable();
        s.windows(2).any(|w| w[0] == w[1])
    }) {
        return Some("canto repetido");
    }
    if geom::newell(&pontos(m, &f.outer, DMat4::IDENTITY)) == DVec3::ZERO {
        return Some("sem área");
    }
    if f.holes
        .iter()
        .any(|h| geom::area(&pontos(m, h, DMat4::IDENTITY)) == 0.0)
    {
        return Some("furo sem área");
    }
    None
}
