//! Porta segura de alteração do modelo livre.
//!
//! O núcleo SketchCraft opera direto no `Model`: se uma operação falha no meio, o modelo fica pela metade. Aqui a
//! alteração acontece num rascunho (clone). Só se a operação terminar, o rascunho passar nas checagens de
//! `verificar` e nenhum erro, pânico ou prazo tiver acontecido, o rascunho toma o lugar do original. Qualquer outro
//! caso deixa o original idêntico, inclusive o contador de ids (`next_id`).
//!
//! Limite conhecido: no alvo wasm não há desfazer por pânico (o pânico aborta), então `operar` não o pega ali.

use std::any::Any;
use std::collections::{BTreeMap, BTreeSet};
use std::fmt;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::time::Duration;

use glam::{DMat4, DVec3};
use sketchcraft::deadline;
use sketchcraft::geom;
use sketchcraft::model::{Id, Model, pairs};

/// Maior coordenada, em metros, que um ponto do que o usuário vê pode ter (em cada eixo). Acima de cerca de 2147 m a
/// medida não cabe no nosso `Medida` (i32 em micrômetros).
pub const LIMITE_COORDENADA_M: f64 = 1000.0;

/// Vértices, arestas e faces (com as definições) que o modelo pode ter. Um modelo acima dele (aberto de arquivo)
/// só pode diminuir: a operação que aumenta o número de entidades é recusada.
pub const LIMITE_ENTIDADES: usize = 200_000;

/// Profundidade máxima de componentes dentro de componentes ao conferir o que o usuário vê.
const PROFUNDIDADE_MAXIMA: usize = 32;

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
    /// Uma coordenada do que o usuário vê ficaria fora de ±`LIMITE_COORDENADA_M`.
    ForaDoLimite { metros: f64 },
    /// A operação criaria uma face sem área (pontos alinhados, sem normal).
    FaceDegenerada { face: Id },
    /// Um sólido fechado do grupo ficaria aberto (alguma aresta sem duas faces), como numa escala que achata. Esta
    /// variante não estava na lista da etapa 1A: o núcleo, numa escala achatada, apaga as faces colapsadas em vez de
    /// deixar faces degeneradas, e a checagem de face sem área não enxergava o caso.
    SolidoAberto { grupo: Id },
    /// O modelo passaria a ter mais entidades que `LIMITE_ENTIDADES`.
    GrandeDemais { entidades: usize, limite: usize },
    /// Referência quebrada ou estrutura que o núcleo não aceita; o detalhe diz qual.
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
            ErroLivre::SolidoAberto { grupo } => write!(
                f,
                "a operação deixaria o sólido do grupo {grupo} aberto ou achatado; o modelo continua como estava"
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

/// Modelo livre: o `Model` do núcleo, guardado sem acesso direto de escrita. Ler é `modelo`; alterar é só por `operar`.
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

    /// Modelo que já existe (de um arquivo, por exemplo), depois de passar pelas checagens. Um modelo acima do limite
    /// de entidades é aceito: só as alterações que aumentam o número são recusadas.
    pub fn de_model(modelo: Model) -> Result<Self, ErroLivre> {
        verificar(&modelo, &modelo)?;
        Ok(ModeloLivre { modelo })
    }

    /// O modelo, para leitura.
    pub fn modelo(&self) -> &Model {
        &self.modelo
    }

    /// Única porta de alteração. `f` roda num rascunho; com `prazo`, o prazo vale para o núcleo (o do modelo e o
    /// da thread). Se `f` falhar, entrar em pânico, passar do prazo ou o resultado não passar em `verificar`, o
    /// modelo fica como estava e o erro diz o motivo.
    pub fn operar<T>(
        &mut self,
        prazo: Option<Duration>,
        f: impl FnOnce(&mut Model) -> anyhow::Result<T>,
    ) -> Result<T, ErroLivre> {
        let mut rascunho = self.modelo.clone();
        let feito = catch_unwind(AssertUnwindSafe(|| executar(&mut rascunho, prazo, f)));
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
        // o prazo é da operação, não do modelo: nada dele pode sobrar no que fica
        rascunho.deadline = None;
        verificar(&self.modelo, &rascunho)?;
        self.modelo = rascunho;
        Ok(valor)
    }
}

/// Roda `f` no rascunho. Com prazo, põe o prazo na thread e no modelo (os dois mecanismos do núcleo) e diz se o
/// relógio já tinha passado quando `f` terminou: é isso que separa o prazo estourado de um erro comum, e não o texto
/// da mensagem.
fn executar<T>(
    m: &mut Model,
    prazo: Option<Duration>,
    f: impl FnOnce(&mut Model) -> anyhow::Result<T>,
) -> Result<T, ErroLivre> {
    let Some(limite) = prazo else {
        return f(m).map_err(|e| ErroLivre::Operacao(format!("{e:#}")));
    };
    let (resultado, passou) = deadline::scope(limite, || {
        m.with_deadline(Some(limite), |m| {
            let r = f(m);
            let passou = m.over_deadline();
            (r, passou)
        })
    });
    match resultado {
        Ok(v) => Ok(v),
        Err(_) if passou => Err(ErroLivre::PrazoEstourado),
        Err(e) => Err(ErroLivre::Operacao(format!("{e:#}"))),
    }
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

/// Checagens de um modelo depois de uma alteração. `antes` é o modelo de antes (para o que a operação criou ou
/// aumentou); para um modelo que se confere sozinho, passe o mesmo modelo nos dois lugares.
pub fn verificar(antes: &Model, depois: &Model) -> Result<(), ErroLivre> {
    numeros_finitos(depois)?;
    integridade(depois, depois)?;
    coordenadas_no_mundo(depois, depois, DMat4::IDENTITY, 0)?;
    depois
        .check_sane_with(false)
        .map_err(|e| ErroLivre::Inconsistente(format!("{e:#}")))?;
    faces_sem_area_novas(antes, depois)?;
    solidos_continuam_fechados(antes, depois)?;
    tamanho(antes, depois)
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

fn numeros_finitos(m: &Model) -> Result<(), ErroLivre> {
    if m.vertices.values().any(|v| !v.p.is_finite()) {
        return Err(ErroLivre::NumeroInvalido);
    }
    if m.instances
        .values()
        .any(|i| !i.transform.to_cols_array().iter().all(|x| x.is_finite()))
    {
        return Err(ErroLivre::NumeroInvalido);
    }
    for d in m.definitions.values() {
        numeros_finitos(&d.model)?;
    }
    Ok(())
}

fn integridade(m: &Model, raiz: &Model) -> Result<(), ErroLivre> {
    let grupo_existe = |g: &Option<Id>| g.is_none_or(|g| m.groups.contains_key(&g));
    for (id, v) in &m.vertices {
        if !grupo_existe(&v.group) {
            return Err(ErroLivre::Inconsistente(format!(
                "o ponto {id} pertence a um grupo que não existe"
            )));
        }
    }
    for (id, e) in &m.edges {
        for v in [e.a, e.b] {
            if !m.vertices.contains_key(&v) {
                return Err(ErroLivre::Inconsistente(format!(
                    "a aresta {id} cita o ponto {v}, que não existe"
                )));
            }
        }
        if e.a == e.b {
            return Err(ErroLivre::Inconsistente(format!(
                "a aresta {id} liga um ponto a ele mesmo"
            )));
        }
        if !grupo_existe(&e.group) {
            return Err(ErroLivre::Inconsistente(format!(
                "a aresta {id} pertence a um grupo que não existe"
            )));
        }
    }
    for (id, f) in &m.faces {
        for laco in f.loops() {
            if laco.len() < 3 {
                return Err(ErroLivre::Inconsistente(format!(
                    "a face {id} tem menos de 3 cantos"
                )));
            }
            if let Some(&v) = laco.iter().find(|&&v| !m.vertices.contains_key(&v)) {
                return Err(ErroLivre::Inconsistente(format!(
                    "a face {id} cita o ponto {v}, que não existe"
                )));
            }
        }
        if !grupo_existe(&f.group) {
            return Err(ErroLivre::Inconsistente(format!(
                "a face {id} pertence a um grupo que não existe"
            )));
        }
    }
    for (id, i) in &m.instances {
        if !m.definitions.contains_key(&i.def) && !raiz.definitions.contains_key(&i.def) {
            return Err(ErroLivre::Inconsistente(format!(
                "a peça {id} usa a definição {}, que não existe",
                i.def
            )));
        }
        if let Some(p) = i.parent.filter(|p| !m.groups.contains_key(p)) {
            return Err(ErroLivre::Inconsistente(format!(
                "a peça {id} está dentro de um grupo que não existe ({p})"
            )));
        }
    }
    for (id, g) in &m.groups {
        if let Some(p) = g.parent.filter(|p| !m.groups.contains_key(p)) {
            return Err(ErroLivre::Inconsistente(format!(
                "o grupo {id} está dentro de um grupo que não existe ({p})"
            )));
        }
    }
    for d in m.definitions.values() {
        integridade(&d.model, raiz)?;
    }
    Ok(())
}

/// Confere o que o usuário vê: os vértices do modelo e a geometria das colocações, já transformada pela matriz de
/// cada colocação. Definição que não é colocada em lugar nenhum não é conferida (o usuário não a vê).
fn coordenadas_no_mundo(
    raiz: &Model,
    m: &Model,
    t: DMat4,
    profundidade: usize,
) -> Result<(), ErroLivre> {
    if profundidade > PROFUNDIDADE_MAXIMA {
        return Err(ErroLivre::Inconsistente(
            "componentes colocados dentro de si mesmos".to_string(),
        ));
    }
    for v in m.vertices.values() {
        let p = t.transform_point3(v.p);
        if !p.is_finite() {
            return Err(ErroLivre::NumeroInvalido);
        }
        let maior = p.abs().max_element();
        if maior > LIMITE_COORDENADA_M {
            return Err(ErroLivre::ForaDoLimite { metros: maior });
        }
    }
    for i in m.instances.values() {
        let def = m
            .definitions
            .get(&i.def)
            .or_else(|| raiz.definitions.get(&i.def));
        if let Some(def) = def {
            coordenadas_no_mundo(raiz, &def.model, t * i.transform, profundidade + 1)?;
        }
    }
    Ok(())
}

/// Faces com área nula: o caminho de definições até a face, e o id dela.
fn faces_sem_area(m: &Model, caminho: &mut Vec<Id>, saida: &mut BTreeSet<(Vec<Id>, Id)>) {
    for (id, f) in &m.faces {
        let pontos: Vec<DVec3> = f
            .outer
            .iter()
            .filter_map(|v| m.vertices.get(v))
            .map(|v| v.p)
            .collect();
        if geom::newell(&pontos) == DVec3::ZERO {
            saida.insert((caminho.clone(), *id));
        }
    }
    for (did, d) in &m.definitions {
        caminho.push(*did);
        faces_sem_area(&d.model, caminho, saida);
        caminho.pop();
    }
}

/// A operação não pode CRIAR face sem área (escala que achata, por exemplo). Face que já estava assim, antes da
/// operação, não é culpa dela.
fn faces_sem_area_novas(antes: &Model, depois: &Model) -> Result<(), ErroLivre> {
    let mut ja_havia = BTreeSet::new();
    faces_sem_area(antes, &mut Vec::new(), &mut ja_havia);
    let mut agora = BTreeSet::new();
    faces_sem_area(depois, &mut Vec::new(), &mut agora);
    match agora.difference(&ja_havia).next() {
        Some((_, face)) => Err(ErroLivre::FaceDegenerada { face: *face }),
        None => Ok(()),
    }
}

/// Para cada grupo (e cada componente) com faces: se ele fecha, isto é, toda aresta é usada por exatamente duas faces.
/// A chave é o caminho de definições até o grupo e o id dele.
fn fechamento(m: &Model, caminho: &mut Vec<Id>, saida: &mut BTreeMap<(Vec<Id>, Id), bool>) {
    let mut arestas: BTreeMap<Id, BTreeMap<(Id, Id), usize>> = BTreeMap::new();
    for f in m.faces.values() {
        let Some(g) = f.group else { continue };
        let conta = arestas.entry(g).or_default();
        for laco in f.loops() {
            for (a, b) in pairs(laco) {
                *conta.entry((a.min(b), a.max(b))).or_insert(0) += 1;
            }
        }
    }
    for (g, conta) in arestas {
        saida.insert((caminho.clone(), g), conta.values().all(|&n| n == 2));
    }
    for (did, d) in &m.definitions {
        caminho.push(*did);
        fechamento(&d.model, caminho, saida);
        caminho.pop();
    }
}

/// Um grupo que era sólido fechado não pode ficar aberto. Uma escala que achata o sólido faz o núcleo apagar as
/// faces colapsadas (sem deixar face degenerada), e o que sobra é uma casca aberta: isso é recusado aqui. Grupo
/// que não existe mais, ou que perdeu todas as faces, não conta.
fn solidos_continuam_fechados(antes: &Model, depois: &Model) -> Result<(), ErroLivre> {
    let mut era = BTreeMap::new();
    fechamento(antes, &mut Vec::new(), &mut era);
    let mut agora = BTreeMap::new();
    fechamento(depois, &mut Vec::new(), &mut agora);
    for (chave, fechava) in &era {
        if *fechava && agora.get(chave) == Some(&false) {
            return Err(ErroLivre::SolidoAberto { grupo: chave.1 });
        }
    }
    Ok(())
}

/// Só a operação que AUMENTA o número de entidades acima do limite é recusada; uma que diminui (ou mantém) é aceita.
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
