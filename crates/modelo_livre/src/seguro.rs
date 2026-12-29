//! Porta segura de alteração do modelo livre.
//!
//! O núcleo SketchCraft opera direto no `Model`: se uma operação falha no meio, o modelo fica pela metade. Aqui a
//! alteração acontece num rascunho (clone). Só se a operação terminar, a limpeza e as checagens de `verificar` passarem
//! e nenhum erro, pânico ou prazo tiver acontecido, o rascunho toma o lugar do original. Qualquer outro caso deixa o
//! original idêntico, inclusive o contador de ids (`next_id`).
//!
//! Duas portas, com a mesma regra:
//! - `operar`: a alteração livre (Borracha, Grupo, Pintar, apagar). Pode abrir um sólido de propósito.
//! - `operar_mantendo_solido`: Puxar, Mover, Girar e Escala. `f` roda dentro de `Model::keep_closed`, seguido da
//!   limpeza (para que a checagem de sólido veja o resultado limpo), e uma casca fechada que fica do avesso também é
//!   recusada (`SolidoAvesso`).
//!
//! Limpeza (antes de `verificar`, na porta e na abertura; na porta, também antes da checagem de sólido): canto repetido
//! em seguida e espora (`a, b, a` vira `a`) saem da face; furo sem área sai; face com menos de três cantos sai; aresta
//! que falta entre dois pontos de uma face é criada. Isso não muda a área nem a forma de nenhuma face que fica (o que
//! sai tem área zero), mas muda quais arestas cada face usa: uma parede que usava a borda de um furo sem área fica com
//! aresta aberta. Por isso a porta de sólido confere de novo depois da limpeza (`SolidoAberto`), e a abertura só avisa
//! (o `Reparo::Limpeza` ou o da face retirada).
//!
//! Para confirmar uma ação (soltar o mouse, apertar um botão). Não chame a cada quadro de um arraste: cada chamada
//! confere o modelo (a parte que a operação mexeu, na porta de `operar_mantendo_solido`; o modelo inteiro na
//! abertura). A tela mostra a prévia fora da porta e chama `operar` só ao soltar. Os tempos medidos estão em
//! `tests/tempo.rs`.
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
use sketchcraft::model::{Definition, Edge, Face, Id, Instance, MIN_SIZE, Model};
use sketchcraft::nesting::{MAX_NEST, NestProblem};

/// Maior coordenada, em metros, que um ponto do que o usuário vê pode ter (em cada eixo). Acima de cerca de 2147 m a
/// medida não cabe no nosso `Medida` (i32 em micrômetros).
pub const LIMITE_COORDENADA_M: f64 = 1000.0;

/// Vértices, arestas e faces (com as definições) que o modelo pode ter. Um modelo acima dele (aberto de arquivo)
/// só pode diminuir: a operação que aumenta o número de entidades é recusada.
pub const LIMITE_ENTIDADES: usize = 200_000;

/// Arestas, faces e colocações que o modelo pode ocupar depois que as colocações são expandidas (cópias contadas).
/// Acima dele a abertura é recusada, e toda operação que deixe o modelo acima também.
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

/// Tolerância relativa para largura, coordenada e "não piorar": 1e-6 do valor comparado. Abaixo disso é arredondamento
/// da conta (a mesma peça, movida, não pode ficar "pior" por um erro de 1e-18).
const TOLERANCIA_RELATIVA: f64 = 1e-6;

/// Até este número de cantos, a maior distância entre cantos é medida par a par; acima, pela caixa envolvente.
const CANTOS_PARA_DIAMETRO_EXATO: usize = 64;

/// Motivos da limpeza, como aparecem nos relatos da abertura.
const MOTIVO_CANTO: &str = "canto repetido ou espora";
const MOTIVO_FURO: &str = "furo sem área";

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
    /// A geometria guardada no projeto não se lê como modelo do núcleo (formato desconhecido, seção que não confere);
    /// o detalhe diz qual. Vem de `geometria::de_geometria`.
    Geometria(String),
}

impl ErroLivre {
    /// O motivo em português. `abrir`: o erro veio de abrir um arquivo, então a frase fala do que o arquivo tem (e não
    /// do que a operação deixaria).
    fn motivo(&self, abrir: bool) -> String {
        match self {
            ErroLivre::Operacao(detalhe) => {
                format!("o núcleo recusou a operação (detalhe: {detalhe})")
            }
            ErroLivre::PrazoEstourado => "a operação passou do prazo e foi cancelada".to_string(),
            ErroLivre::Interno(detalhe) => {
                format!("falha interna durante a operação (detalhe: {detalhe})")
            }
            ErroLivre::NumeroInvalido if abrir => {
                "há um número que não é finito (NaN ou infinito)".to_string()
            }
            ErroLivre::NumeroInvalido => {
                "a operação deixaria um número que não é finito (NaN ou infinito)".to_string()
            }
            ErroLivre::ForaDoLimite { metros } => format!(
                "uma coordenada ficaria em {metros} m, fora do limite de ±{LIMITE_COORDENADA_M} m"
            ),
            ErroLivre::FaceDegenerada { face } => {
                format!("a face {face} ficaria sem área (os pontos ficariam alinhados)")
            }
            ErroLivre::FaceEstreita { face, metros } => format!(
                "a face {face} ficaria com {:.3} µm de largura, abaixo do mínimo de {:.0} µm",
                metros * 1e6,
                LARGURA_MINIMA_M * 1e6
            ),
            ErroLivre::ColocacaoInvalida { peca } => format!(
                "a peça {peca} {} uma colocação que não é afim, é singular ou tem um eixo sem escala",
                if abrir { "tem" } else { "ficaria com" }
            ),
            ErroLivre::SolidoAberto { grupo: Some(g) } => {
                format!("a operação deixaria o sólido do grupo {g} aberto")
            }
            ErroLivre::SolidoAberto { grupo: None } => {
                "a operação deixaria um sólido solto aberto".to_string()
            }
            ErroLivre::SolidoAvesso { face } => format!(
                "a operação deixaria um sólido do avesso (a face {face} aponta para dentro)"
            ),
            ErroLivre::PecaDentroDeSi { nome } => format!(
                "o componente \"{nome}\" {} dentro de si mesmo (um componente não pode conter a si mesmo, direta ou indiretamente)",
                if abrir { "está" } else { "ficaria" }
            ),
            ErroLivre::AninhamentoDemais { limite } => format!(
                "os componentes {} aninhados mais de {limite} níveis",
                if abrir { "estão" } else { "ficariam" }
            ),
            ErroLivre::ExpansaoGrande { copias, limite } => format!(
                "os componentes {} em cerca de {copias} arestas, faces e cópias, acima do limite de {limite}",
                if abrir {
                    "se expandem"
                } else {
                    "se expandiriam"
                }
            ),
            ErroLivre::GrandeDemais { entidades, limite } => format!(
                "o modelo passaria a ter {entidades} vértices, arestas e faces, acima do limite de {limite}"
            ),
            ErroLivre::Inconsistente(motivo) => format!(
                "o modelo {} inconsistente ({motivo})",
                if abrir { "está" } else { "ficaria" }
            ),
            ErroLivre::Geometria(detalhe) => {
                format!("a geometria guardada não se lê como modelo livre ({detalhe})")
            }
        }
    }
}

impl fmt::Display for ErroLivre {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}; o modelo continua como estava", self.motivo(false))
    }
}

impl std::error::Error for ErroLivre {}

/// Um arquivo que não abre (`ModeloLivre::de_model`): o motivo, com a frase da abertura (não existe modelo anterior,
/// então não se diz que "o modelo continua como estava").
#[derive(Debug, Clone, PartialEq)]
pub struct ErroAbertura(pub ErroLivre);

impl fmt::Display for ErroAbertura {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}; o arquivo não foi aberto", self.0.motivo(true))
    }
}

impl std::error::Error for ErroAbertura {}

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
    /// Um grupo que estava dentro de si mesmo (direta ou indiretamente): o pai dele foi tirado, e ele ficou no nível de cima.
    CicloDeGrupos { id: Id, onde: String },
    /// Aresta retirada (`motivo`: referência quebrada, ou liga um ponto a ele mesmo).
    Aresta {
        id: Id,
        motivo: &'static str,
        onde: String,
    },
    /// Aresta criada: a face `face` tinha dois pontos seguidos sem aresta entre eles.
    ArestaCriada { id: Id, face: Id, onde: String },
    /// Face retirada (`motivo`: menos de três cantos, referência quebrada, canto repetido, sem área).
    Face {
        id: Id,
        motivo: &'static str,
        onde: String,
    },
    /// Cantos repetidos em seguida, espora ou furo sem área tirados de uma face (a face continua).
    Limpeza {
        id: Id,
        motivo: String,
        onde: String,
    },
    /// Colocação de um componente que não existe: retirada.
    Peca { id: Id, onde: String },
    /// Colocação com matriz que não é afim, é singular ou tem eixo sem escala: a peça foi retirada.
    Colocacao { id: Id, onde: String },
    /// Material que a face usava não existe: a face ficou sem material.
    Material { id: Id, nome: String, onde: String },
    /// Subdivisão ou classe que aponta para grupo ou peça que não existe: tirada.
    Sobra {
        o_que: &'static str,
        id: Id,
        onde: String,
    },
    /// Há geometria fora de ±`LIMITE_COORDENADA_M`. Não foi movida nada: é só um aviso (a tela pode não mostrá-la).
    CoordenadaAcima { metros: f64 },
    /// Faces abaixo de `LARGURA_MINIMA_M` que já estavam no arquivo. O arquivo abre; operações que deixem alguma face
    /// mais estreita são recusadas. `metros` é a da mais estreita (a face `id`); `quantas`, quantas são.
    FaceEstreitaAntiga { id: Id, metros: f64, quantas: usize },
    /// Linha-guia ou ponto-guia retirado (`motivo`: ponto ou direção que não valem, id repetido, ou demais guias).
    Guia {
        id: Id,
        motivo: &'static str,
        onde: String,
    },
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
            Reparo::CicloDeGrupos { id, onde } => write!(
                f,
                "o grupo {id} estava dentro de si mesmo; ficou no nível de cima{onde}"
            ),
            Reparo::Aresta { id, motivo, onde } => {
                write!(f, "a aresta {id} foi retirada ({motivo}){onde}")
            }
            Reparo::ArestaCriada { id, face, onde } => write!(
                f,
                "a face {face} tinha dois pontos seguidos sem aresta; a aresta {id} foi criada{onde}"
            ),
            Reparo::Face { id, motivo, onde } => {
                write!(f, "a face {id} foi retirada ({motivo}){onde}")
            }
            Reparo::Limpeza { id, motivo, onde } => {
                write!(f, "a face {id} foi limpa ({motivo}){onde}")
            }
            Reparo::Peca { id, onde } => write!(
                f,
                "a peça {id} usava um componente que não existe; foi retirada{onde}"
            ),
            Reparo::Colocacao { id, onde } => write!(
                f,
                "a colocação da peça {id} não é afim, é singular ou tem um eixo sem escala; a peça foi retirada{onde}"
            ),
            Reparo::Material { id, nome, onde } => write!(
                f,
                "a face {id} usava o material \"{nome}\", que não existe; ficou sem material{onde}"
            ),
            Reparo::Sobra { o_que, id, onde } => write!(
                f,
                "{o_que} {id} aponta para algo que não existe; foi tirada{onde}"
            ),
            Reparo::CoordenadaAcima { metros } => write!(
                f,
                "há geometria a {metros} m, fora de ±{LIMITE_COORDENADA_M} m; nada foi movido, mas ela pode não aparecer na tela"
            ),
            Reparo::FaceEstreitaAntiga {
                id,
                metros,
                quantas,
            } => write!(
                f,
                "{quantas} face(s) com menos de {:.0} µm de largura (a mais estreita, a face {id}, tem {:.3} µm); o arquivo abre, mas operações que deixem uma face mais estreita são recusadas",
                LARGURA_MINIMA_M * 1e6,
                metros * 1e6
            ),
            Reparo::Guia { id, motivo, onde } => {
                write!(f, "linha-guia {id} retirada: {motivo}{onde}")
            }
        }
    }
}

/// Modelo livre: o `Model` do núcleo, guardado sem acesso direto de escrita. Ler é `modelo`; alterar é só por `operar`
/// (ou `operar_mantendo_solido`).
#[derive(Debug, Clone)]
pub struct ModeloLivre {
    modelo: Model,
}

/// Qual caminho de `rodar` a porta usa. `Completo` é a referência do teste diferencial (existe só em teste).
#[derive(Clone, Copy)]
enum Caminho {
    Curto,
    #[cfg(test)]
    Completo,
}

impl ModeloLivre {
    /// Modelo vazio.
    pub fn novo() -> Self {
        ModeloLivre {
            modelo: Model::default(),
        }
    }

    /// Modelo que já existe (de um arquivo, por exemplo). Repara o que dá para reparar e relata cada reparo: colocação
    /// com matriz ruim (a peça sai), face com aresta que falta (a aresta é criada), material que não existe (a face fica
    /// sem material), grupo dentro de si, canto repetido, espora e furo sem área, e as sobras de subdivisão e classe.
    /// Recusa só o que não dá para reparar: número não finito, componente dentro de si, aninhamento ou expansão acima do
    /// teto, e o que a verificação ainda acusar depois dos reparos (id repetido, coordenada acima de 1e9, por exemplo).
    /// Um modelo são volta idêntico e sem reparo nenhum.
    pub fn de_model(modelo: Model) -> Result<(Self, Vec<Reparo>), ErroAbertura> {
        abrir(modelo).map_err(ErroAbertura)
    }

    /// O modelo, para leitura.
    pub fn modelo(&self) -> &Model {
        &self.modelo
    }

    /// Modelo sem aresta, face nem instância (os ocultos contam). Grupo que sobrou não conta: é o que fica depois
    /// de apagar tudo, e a tela usa para saber se o objeto pode sair da cena.
    pub fn vazio(&self) -> bool {
        self.modelo.edges.is_empty()
            && self.modelo.faces.is_empty()
            && self.modelo.instances.is_empty()
    }

    /// Única porta de alteração (Borracha, Grupo, Pintar, apagar e o que não mantém o sólido fechado). `f` roda num
    /// rascunho; com `prazo`, o prazo vale para o núcleo (o do modelo e o da thread). Se `f` falhar, entrar em pânico,
    /// passar do prazo ou o resultado não passar em `verificar`, o modelo fica como estava e o erro diz o motivo.
    ///
    /// Ao fim, tira os grupos do usuário que esta operação deixou vazios (`grupos::limpar_grupos_vazios`): um grupo
    /// recém-criado, ainda vazio, não some no meio de uma cópia.
    ///
    /// Para confirmar uma ação, não para cada quadro de um arraste (ver a documentação do módulo).
    ///
    /// O Puxar passa por aqui, e não por `operar_mantendo_solido`: a conferência própria dele (em `puxar.rs`, passo 6 do
    /// briefing) substitui o `keep_closed`, que conta a folha como parte do sólido e recusaria operação legítima (empurrar
    /// a parede interna de um anel).
    pub fn operar<T>(
        &mut self,
        prazo: Option<Duration>,
        f: impl FnOnce(&mut Model) -> anyhow::Result<T>,
    ) -> Result<T, ErroLivre> {
        self.porta(prazo, false, Caminho::Curto, f)
    }

    /// Porta para Mover, Girar e Escala (o Puxar não usa esta: ver `operar`): a mesma de `operar`, com `f` dentro de
    /// `Model::keep_closed`. Um sólido
    /// fechado que ficaria aberto é recusado (`SolidoAberto`), e uma casca fechada que ficaria do avesso também
    /// (`SolidoAvesso`). Espelho continua aceito.
    pub fn operar_mantendo_solido<T>(
        &mut self,
        prazo: Option<Duration>,
        f: impl FnOnce(&mut Model) -> anyhow::Result<T>,
    ) -> Result<T, ErroLivre> {
        self.porta(prazo, true, Caminho::Curto, f)
    }

    /// Caminho completo de `operar_mantendo_solido` (o de antes da otimização): referência do teste diferencial.
    #[cfg(test)]
    fn operar_mantendo_solido_completo<T>(
        &mut self,
        prazo: Option<Duration>,
        f: impl FnOnce(&mut Model) -> anyhow::Result<T>,
    ) -> Result<T, ErroLivre> {
        self.porta(prazo, true, Caminho::Completo, f)
    }

    fn porta<T>(
        &mut self,
        prazo: Option<Duration>,
        manter_solido: bool,
        caminho: Caminho,
        f: impl FnOnce(&mut Model) -> anyhow::Result<T>,
    ) -> Result<T, ErroLivre> {
        let mut rascunho = self.modelo.clone();
        let antes = &self.modelo;
        let feito = catch_unwind(AssertUnwindSafe(|| -> Result<T, ErroLivre> {
            let valor = executar(&mut rascunho, antes, prazo, manter_solido, caminho, f)?;
            // a limpeza vem antes de `verificar` (dentro do pânico, como a operação). Com `manter_solido` ela já rodou
            // dentro de `keep_closed`, antes da checagem de sólido (ver `rodar_curto`), então não roda de novo aqui.
            if !manter_solido {
                limpar_modelo(&mut rascunho);
            }
            // os grupos que a operação deixou vazios saem depois da limpeza, nos dois caminhos
            crate::grupos::limpar_grupos_vazios(antes, &mut rascunho);
            // o material do projeto que nenhuma face cita sai; o desfazer a devolve (o passo guarda a geometria)
            crate::pintar::tirar_sem_uso(&mut rascunho);
            Ok(valor)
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

/// Abertura: as checagens que recusam, o reparo, e a verificação final. Ver `ModeloLivre::de_model`.
fn abrir(mut modelo: Model) -> Result<(ModeloLivre, Vec<Reparo>), ErroLivre> {
    numeros_finitos(None, &modelo)?;
    checar_componentes(&modelo)?;
    checar_expansao(&modelo)?;
    let mut reparos = Vec::new();
    if limpar_prazos(&mut modelo) {
        reparos.push(Reparo::PrazoSobrando);
    }
    if modelo.repair_ids() {
        reparos.push(Reparo::Ids);
    }
    let raiz = Raiz {
        defs: modelo.definitions.keys().copied().collect(),
        materiais: modelo.materials.keys().cloned().collect(),
    };
    reparar_nivel(&mut modelo, &raiz, "", &mut reparos);
    verificar(&modelo, &modelo)?;
    let medidas = medir(&modelo);
    if medidas.maior > LIMITE_COORDENADA_M {
        reparos.push(Reparo::CoordenadaAcima {
            metros: medidas.maior,
        });
    }
    if let Some((metros, id)) = medidas.pior.filter(|_| medidas.ruins > 0) {
        reparos.push(Reparo::FaceEstreitaAntiga {
            id,
            metros,
            quantas: medidas.ruins,
        });
    }
    Ok((ModeloLivre { modelo }, reparos))
}

/// Roda a alteração com o prazo, quando há. No alvo wasm32 o prazo é ignorado (ver a documentação do módulo).
#[cfg(not(target_arch = "wasm32"))]
fn executar<T>(
    m: &mut Model,
    antes: &Model,
    prazo: Option<Duration>,
    manter_solido: bool,
    caminho: Caminho,
    f: impl FnOnce(&mut Model) -> anyhow::Result<T>,
) -> Result<T, ErroLivre> {
    let Some(limite) = prazo.map(|d| d.min(PRAZO_MAXIMO)) else {
        // sem prazo próprio: pode haver um prazo da thread (de quem chamou), e o estouro conta como prazo
        let r = rodar(m, antes, manter_solido, caminho, f);
        return match r {
            Err(_) if m.over_deadline() => Err(ErroLivre::PrazoEstourado),
            outro => outro,
        };
    };
    // com prazo, o relógio já passou quando `f` terminou? É isso que separa o prazo de um erro comum
    let (resultado, passou) = deadline::scope(limite, || {
        m.with_deadline(Some(limite), |m| {
            let r = rodar(m, antes, manter_solido, caminho, f);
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
    antes: &Model,
    prazo: Option<Duration>,
    manter_solido: bool,
    caminho: Caminho,
    f: impl FnOnce(&mut Model) -> anyhow::Result<T>,
) -> Result<T, ErroLivre> {
    let _ = prazo;
    rodar(m, antes, manter_solido, caminho, f)
}

/// Roda `f`. Com `manter_solido`, a casca fechada que fica do avesso é recusada e um sólido fechado que abre também.
/// `antes` é o modelo como estava (o original da porta; `m` é o rascunho).
fn rodar<T>(
    m: &mut Model,
    antes: &Model,
    manter_solido: bool,
    caminho: Caminho,
    f: impl FnOnce(&mut Model) -> anyhow::Result<T>,
) -> Result<T, ErroLivre> {
    if !manter_solido {
        return f(m).map_err(|e| ErroLivre::Operacao(format!("{e:#}")));
    }
    match caminho {
        Caminho::Curto => rodar_curto(m, antes, f),
        #[cfg(test)]
        Caminho::Completo => rodar_completo(m, f),
    }
}

/// O caminho de produção. O estado de antes só é olhado quando a operação já falhou (para achar o grupo que abriu), e
/// as cascas do avesso só são comparadas no que a operação mexeu (ver `avessas`).
fn rodar_curto<T>(
    m: &mut Model,
    antes: &Model,
    f: impl FnOnce(&mut Model) -> anyhow::Result<T>,
) -> Result<T, ErroLivre> {
    let mut valor: Option<T> = None;
    let mut erro: Option<anyhow::Error> = None;
    let r = m.keep_closed(|m| match f(m) {
        Ok(v) => {
            // a limpeza entra antes da checagem de sólido: a face que sai não pode deixar uma parede com aresta aberta
            limpar_modelo(m);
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
        // o núcleo recusou por causa do sólido (a mensagem dele é em inglês, e não é usada)
        return Err(ErroLivre::SolidoAberto {
            grupo: grupo_que_abriu(antes, m),
        });
    }
    let valor =
        valor.ok_or_else(|| ErroLivre::Interno("a operação não devolveu valor".to_string()))?;
    let (depois, primeira) = avessas(m, Some(antes));
    // só se há casca do avesso depois é que vale olhar o que já havia antes (ela não pode ser mais que antes)
    if depois > 0 && depois > avessas(antes, Some(m)).0 {
        return Err(ErroLivre::SolidoAvesso {
            face: primeira.unwrap_or(0),
        });
    }
    Ok(valor)
}

/// Grupo (ou `None`, o solto) que tem aresta aberta depois e não tinha antes. O menor, pela ordem do núcleo.
fn grupo_que_abriu(antes: &Model, depois: &Model) -> Option<Id> {
    let abertos_antes = antes.open_edges_by_group();
    let abertos_depois = depois.open_edges_by_group();
    abertos_depois
        .iter()
        .filter(|(g, n)| **n > 0 && abertos_antes.get(*g).copied().unwrap_or(0) == 0)
        .map(|(g, _)| *g)
        .min()
        .flatten()
}

/// A referência do teste diferencial: confere o modelo inteiro antes e depois, como era antes da otimização.
#[cfg(test)]
fn rodar_completo<T>(
    m: &mut Model,
    f: impl FnOnce(&mut Model) -> anyhow::Result<T>,
) -> Result<T, ErroLivre> {
    let abertos_antes = m.open_edges_by_group();
    let (avessas_antes, _) = cascas_avessas(m);
    let mut valor: Option<T> = None;
    let mut erro: Option<anyhow::Error> = None;
    let r = m.keep_closed(|m| match f(m) {
        Ok(v) => {
            limpar_modelo(m);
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

/// Quantas cascas fechadas (do modelo e de cada componente) estão do avesso, e uma face de uma delas. Só para o
/// caminho completo.
#[cfg(test)]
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

/// Cascas fechadas do avesso no que a operação mexeu, em `m` (comparado com `outro`, o outro estado). Só o que mudou
/// entra: num grupo que não mudou, as cascas são as mesmas nos dois estados, então não mudam a diferença. Um componente
/// com o mesmo `Arc` não é olhado. Devolve o total e uma face da primeira casca (na ordem do núcleo).
///
/// Chamada para o estado de depois e para o de antes: a comparação é `depois > antes`.
fn avessas(m: &Model, outro: Option<&Model>) -> (usize, Option<Id>) {
    let escopo = outro.map_or_else(FixScope::all, |o| escopo_mudado(m, o));
    let cascas = m.solid_check(&escopo).inward_shells;
    let mut total = cascas.len();
    let mut primeira = cascas.first().map(|s| s.id);
    for (id, d) in &m.definitions {
        let par = outro.and_then(|o| o.definitions.get(id));
        if par.is_some_and(|p| Arc::ptr_eq(&p.model, &d.model)) {
            continue;
        }
        // componente novo (ou sem par) conta inteiro; um que mudou conta o que mudou
        let (n, f) = avessas(&d.model, par.map(|p| &*p.model));
        total += n;
        primeira = primeira.or(f);
    }
    (total, primeira)
}

/// O escopo das checagens de sólido entre `a` e `b`: os grupos cujo conteúdo mudou. Se não dá para dizer (o cadastro de
/// grupos ou as tags de bloqueio mudaram, ou um ponto é usado por faces de grupos diferentes, o que liga grupos entre
/// si), o escopo é o modelo inteiro. É simétrica: `escopo_mudado(a, b)` e `escopo_mudado(b, a)` são iguais.
fn escopo_mudado(a: &Model, b: &Model) -> FixScope {
    if a.groups != b.groups
        || a.locked_tags != b.locked_tags
        || grupos_de_pontos_cruzam(a)
        || grupos_de_pontos_cruzam(b)
    {
        return FixScope::all();
    }
    FixScope {
        groups: Some(grupos_mudados(a, b)),
    }
}

/// Os grupos com alguma face diferente (ou sumida, ou nova) entre `a` e `b`, e os das faces que usam um ponto que mudou
/// ou sumiu (mudar um ponto muda a forma das faces que o usam, mesmo com a face igual). Uma face que trocou de grupo
/// marca os dois grupos: `escopo_mudado` confere nas duas ordens, e a casca do grupo de antes pode estar do avesso sem
/// ter mudado (ver o teste `guarda_grupo_de_antes_da_face_que_troca`).
fn grupos_mudados(a: &Model, b: &Model) -> BTreeSet<Option<Id>> {
    let mut grupos = BTreeSet::new();
    let mut pontos: HashSet<Id> = HashSet::new();
    for (id, v) in &b.vertices {
        if a.vertices.get(id) != Some(v) {
            pontos.insert(*id);
        }
    }
    for id in a.vertices.keys() {
        if !b.vertices.contains_key(id) {
            pontos.insert(*id);
        }
    }
    for (id, f) in &b.faces {
        if a.faces.get(id) != Some(f) {
            grupos.insert(f.group);
            if let Some(af) = a.faces.get(id) {
                grupos.insert(af.group);
            }
        }
    }
    for (id, f) in &a.faces {
        if !b.faces.contains_key(id) {
            grupos.insert(f.group);
        }
    }
    if !pontos.is_empty() {
        for f in a.faces.values().chain(b.faces.values()) {
            if f.loops().any(|l| l.iter().any(|v| pontos.contains(v))) {
                grupos.insert(f.group);
            }
        }
    }
    grupos
}

/// Algum ponto é usado por faces de grupos diferentes? (Então as checagens de sólido não se separam por grupo.)
fn grupos_de_pontos_cruzam(m: &Model) -> bool {
    let mut dono: HashMap<Id, Option<Id>> = HashMap::new();
    for f in m.faces.values() {
        for l in f.loops() {
            for v in l {
                if *dono.entry(*v).or_insert(f.group) != f.group {
                    return true;
                }
            }
        }
    }
    false
}

/// O texto de um pânico, se ele é `&str` ou `String` (usado pela porta e pela conta nova).
pub(crate) fn mensagem_do_panico(pano: &(dyn Any + Send)) -> String {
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
/// (faces estreitas ou sem área, coordenada fora do limite, e tamanho) só recusam o que a operação cria ou aumenta,
/// com tolerância relativa de `TOLERANCIA_RELATIVA`. Para um modelo que se confere sozinho, passe o mesmo modelo nos
/// dois lugares.
pub fn verificar(antes: &Model, depois: &Model) -> Result<(), ErroLivre> {
    let mesmo = std::ptr::eq(antes, depois);
    let anterior = if mesmo { None } else { Some(antes) };
    numeros_finitos(anterior, depois)?;
    integridade(anterior, depois)?;
    colocacoes(anterior, depois)?;
    checar_componentes(depois)?;
    checar_expansao(depois)?;
    let md = medir(depois);
    let ma = if mesmo {
        md.clone()
    } else if checar_componentes(antes).is_ok() {
        medir(antes)
    } else {
        Medidas::vazia()
    };
    // a coordenada vem antes do `check_sane` do núcleo, que recusa acima de 1e9 com uma mensagem genérica
    if md.maior > LIMITE_COORDENADA_M && md.maior > ma.maior * (1.0 + TOLERANCIA_RELATIVA) {
        return Err(ErroLivre::ForaDoLimite { metros: md.maior });
    }
    depois
        .check_sane_with(false)
        .map_err(|e| ErroLivre::Inconsistente(format!("{e:#}")))?;
    let piorou = md.ruins > ma.ruins
        || (abaixo_do_minimo(md.menor) && md.menor < ma.menor * (1.0 - TOLERANCIA_RELATIVA));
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

/// Largura abaixo do mínimo, com a tolerância relativa (a conta de uma face movida não pode cruzar o mínimo por arredondamento).
pub(crate) fn abaixo_do_minimo(largura: f64) -> bool {
    largura < LARGURA_MINIMA_M * (1.0 - TOLERANCIA_RELATIVA)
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
        for laco in f.loops() {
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
    // a última linha da matriz são as quatro componentes `.w` das colunas: todas têm de ser (0, 0, 0, 1)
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
/// só é calculada se isto passar. Um modelo que passa do teto não abre e não pode ser alterado, então não há
/// "modelo que já estava acima" a comparar.
fn checar_expansao(m: &Model) -> Result<(), ErroLivre> {
    let n = match m.expanded_count() {
        Ok(n) => n,
        Err(NestProblem::Loop(nome)) => return Err(ErroLivre::PecaDentroDeSi { nome }),
        Err(NestProblem::TooDeep) => return Err(ErroLivre::AninhamentoDemais { limite: MAX_NEST }),
    };
    if n > LIMITE_EXPANDIDO {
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
        if abaixo_do_minimo(largura) {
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
pub(crate) fn largura(pts: &[DVec3]) -> f64 {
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

// ----- limpeza ----------------------------------------------------------------------------------------------------

/// Os laços de uma face: o contorno e cada furo.
fn lacos(f: &Face) -> impl Iterator<Item = &Vec<Id>> {
    f.loops()
}

/// Os pares de pontos seguidos de um laço (cíclico).
fn pares(laco: &[Id]) -> impl Iterator<Item = (Id, Id)> + '_ {
    (0..laco.len()).map(move |i| (laco[i], laco[(i + 1) % laco.len()]))
}

/// Todos os pontos de uma face existem no modelo? (Se não, a face tem referência quebrada: não é a limpeza que a conserta.)
fn pontos_existem(m: &Model, f: &Face) -> bool {
    lacos(f).all(|l| l.iter().all(|v| m.vertices.contains_key(v)))
}

/// Um laço tem defeito que a limpeza tira: canto repetido em seguida (cíclico) ou espora `a, b, a` (cíclico).
fn laco_sujo(v: &[Id]) -> bool {
    let n = v.len();
    (0..n).any(|i| v[i] == v[(i + 1) % n] || (n >= 3 && v[i] == v[(i + 2) % n]))
}

/// Tira do laço os cantos repetidos em seguida e as espora (`a, b, a` vira `a`), até não sobrar nenhum. Não muda a
/// área: o que sai tem área zero.
fn limpar_laco(laco: &[Id]) -> Vec<Id> {
    let mut v = laco.to_vec();
    loop {
        let n = v.len();
        if let Some(i) = (0..n).find(|&i| v[i] == v[(i + 1) % n]) {
            v.remove((i + 1) % n);
            continue;
        }
        if n >= 3
            && let Some(i) = (0..n).find(|&i| v[i] == v[(i + 2) % n])
        {
            let (b, a2) = ((i + 1) % n, (i + 2) % n);
            let (alto, baixo) = if b > a2 { (b, a2) } else { (a2, b) };
            v.remove(alto);
            v.remove(baixo);
            continue;
        }
        return v;
    }
}

/// A face precisa de limpeza? (Com todos os pontos existentes; sem eles, a referência quebrada é outro caso.)
fn precisa_cantos(m: &Model, f: &Face) -> bool {
    if !pontos_existem(m, f) {
        return false;
    }
    f.outer.len() < 3
        || laco_sujo(&f.outer)
        || f.holes.iter().any(|h| {
            laco_sujo(h) || h.len() < 3 || geom::area(&pontos(m, h, DMat4::IDENTITY)) == 0.0
        })
}

/// Limpeza dos cantos de um nível: canto repetido em seguida e espora saem do contorno e dos furos; furo sem área
/// sai; face com menos de três cantos sai. Só mexe nas faces que têm defeito (o resto fica como está).
fn limpar_cantos(m: &mut Model, onde: &str, rel: &mut Vec<Reparo>) {
    let ids: Vec<Id> = m
        .faces
        .iter()
        .filter(|(_, f)| precisa_cantos(m, f))
        .map(|(id, _)| *id)
        .collect();
    for id in ids {
        let f = m.faces[&id].clone();
        let mut novo = f.clone();
        let mut motivos: Vec<&'static str> = Vec::new();
        if laco_sujo(&f.outer) {
            novo.outer = limpar_laco(&f.outer);
            motivos.push(MOTIVO_CANTO);
        }
        novo.holes = Vec::new();
        for h in &f.holes {
            let limpo = if laco_sujo(h) {
                limpar_laco(h)
            } else {
                h.clone()
            };
            if limpo.len() < 3 || geom::area(&pontos(m, &limpo, DMat4::IDENTITY)) == 0.0 {
                if !motivos.contains(&MOTIVO_FURO) {
                    motivos.push(MOTIVO_FURO);
                }
            } else {
                if laco_sujo(h) && !motivos.contains(&MOTIVO_CANTO) {
                    motivos.push(MOTIVO_CANTO);
                }
                novo.holes.push(limpo);
            }
        }
        if novo.outer.len() < 3 {
            m.faces.remove(&id);
            rel.push(Reparo::Face {
                id,
                motivo: "menos de três cantos",
                onde: onde.to_string(),
            });
            continue;
        }
        if !motivos.is_empty() {
            rel.push(Reparo::Limpeza {
                id,
                motivo: motivos.join(" e "),
                onde: onde.to_string(),
            });
        }
        m.faces.insert(id, novo);
    }
}

/// As arestas que faltam: dois pontos seguidos de uma face sem aresta entre eles. Cria a aresta (com o grupo da face).
/// Não mexe em face com referência quebrada.
fn criar_arestas(m: &mut Model, onde: &str, rel: &mut Vec<Reparo>) {
    let mut existentes: HashSet<(Id, Id)> = m
        .edges
        .values()
        .map(|e| (e.a.min(e.b), e.a.max(e.b)))
        .collect();
    let ids: Vec<Id> = m.faces.keys().copied().collect();
    for fid in ids {
        let (grupo, faltam) = {
            let f = &m.faces[&fid];
            if !pontos_existem(m, f) {
                continue;
            }
            let faltam: Vec<(Id, Id)> = lacos(f)
                .flat_map(|l| pares(l))
                .filter(|&(a, b)| a != b && !existentes.contains(&(a.min(b), a.max(b))))
                .collect();
            (f.group, faltam)
        };
        for (a, b) in faltam {
            if existentes.contains(&(a.min(b), a.max(b))) {
                continue;
            }
            let Some(id) = m.next_id.checked_add(1) else {
                // sem id livre a face fica sem a aresta, e `verificar` a recusa
                return;
            };
            m.next_id = id;
            m.edges.insert(
                id,
                Edge {
                    a,
                    b,
                    group: grupo,
                    soft: false,
                    curve: None,
                    hidden: false,
                    seam: false,
                },
            );
            existentes.insert((a.min(b), a.max(b)));
            rel.push(Reparo::ArestaCriada {
                id,
                face: fid,
                onde: onde.to_string(),
            });
        }
    }
}

/// Algum componente (ou a raiz) tem o que a limpeza tira? Leitura só: um componente limpo não é copiado.
fn precisa_limpar(m: &Model) -> bool {
    let existentes: HashSet<(Id, Id)> = m
        .edges
        .values()
        .map(|e| (e.a.min(e.b), e.a.max(e.b)))
        .collect();
    let defeito_de_face = m.faces.values().any(|f| {
        precisa_cantos(m, f)
            || (pontos_existem(m, f)
                && lacos(f).any(|l| {
                    pares(l).any(|(a, b)| a != b && !existentes.contains(&(a.min(b), a.max(b))))
                }))
    });
    defeito_de_face || m.definitions.values().any(|d| precisa_limpar(&d.model))
}

/// A limpeza da porta: cantos, arestas que faltam, e o mesmo em cada componente que tem defeito. Não relata nada (o
/// que sobra errado vai para `verificar`).
fn limpar_modelo(m: &mut Model) {
    let mut sem_relato = Vec::new();
    limpar_cantos(m, "", &mut sem_relato);
    criar_arestas(m, "", &mut sem_relato);
    for d in m.definitions.values_mut() {
        if precisa_limpar(&d.model) {
            limpar_modelo(Arc::make_mut(&mut d.model));
        }
    }
}

/// Cortes dos grupos que estão dentro de si mesmos (direta ou indiretamente): o pai do grupo onde o ciclo fecha sai,
/// e ele fica no nível de cima. Devolve os grupos cortados.
fn cortar_ciclos_de_grupos(m: &mut Model) -> Vec<Id> {
    // 1: no caminho que está sendo seguido; 2: já visto
    let mut estado: HashMap<Id, u8> = HashMap::new();
    let mut cortados = Vec::new();
    let ids: Vec<Id> = m.groups.keys().copied().collect();
    for g0 in ids {
        if estado.contains_key(&g0) {
            continue;
        }
        let mut caminho = Vec::new();
        let mut atual = Some(g0);
        while let Some(g) = atual {
            if estado.get(&g) == Some(&2) {
                break;
            }
            if estado.get(&g) == Some(&1) {
                if let Some(gr) = m.groups.get_mut(&g) {
                    gr.parent = None;
                }
                cortados.push(g);
                break;
            }
            estado.insert(g, 1);
            caminho.push(g);
            atual = m.groups.get(&g).and_then(|x| x.parent);
        }
        for g in caminho {
            estado.insert(g, 2);
        }
    }
    cortados
}

/// O que os componentes da raiz podem usar: as definições e os materiais da raiz (um componente não tem os seus próprios
/// só para isso, segue a tabela da raiz, como o núcleo).
struct Raiz {
    defs: BTreeSet<Id>,
    materiais: BTreeSet<String>,
}

/// Conserta o que dá para consertar num modelo que se abre e relata cada conserto. Não mexe em nada que já é são.
fn reparar_nivel(m: &mut Model, raiz: &Raiz, onde: &str, out: &mut Vec<Reparo>) {
    crate::guias::reparar_guias(m, onde, out);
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
    for id in cortar_ciclos_de_grupos(m) {
        out.push(Reparo::CicloDeGrupos {
            id,
            onde: onde.to_string(),
        });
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
    // face com ponto que não existe: sai (a limpeza não tem como consertar)
    let quebradas: Vec<Id> = m
        .faces
        .iter()
        .filter(|(_, f)| !pontos_existem(m, f))
        .map(|(id, _)| *id)
        .collect();
    for id in quebradas {
        m.faces.remove(&id);
        out.push(Reparo::Face {
            id,
            motivo: "referência quebrada",
            onde: onde.to_string(),
        });
    }
    limpar_cantos(m, onde, out);
    // o que a limpeza não tira: face sem área e canto repetido que não está em seguida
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
    // depois do grupo das faces: a aresta criada herda o grupo, e ele já existe (ou é None)
    criar_arestas(m, onde, out);
    // colocações: a definição não existe, ou a matriz não é afim, é singular ou tem eixo sem escala
    let tirar: Vec<(Id, bool)> = m
        .instances
        .iter()
        .filter_map(|(id, i)| {
            if !raiz.defs.contains(&i.def) && !m.definitions.contains_key(&i.def) {
                Some((*id, false))
            } else if !matriz_ok(&i.transform) {
                Some((*id, true))
            } else {
                None
            }
        })
        .collect();
    for (id, por_matriz) in tirar {
        m.instances.remove(&id);
        out.push(if por_matriz {
            Reparo::Colocacao {
                id,
                onde: onde.to_string(),
            }
        } else {
            Reparo::Peca {
                id,
                onde: onde.to_string(),
            }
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
    // material que não existe (nem na raiz, para um componente): a face fica sem material
    let sem_material: Vec<(Id, String)> = m
        .faces
        .iter()
        .filter_map(|(id, f)| {
            f.material
                .as_ref()
                .filter(|n| !m.materials.contains_key(*n) && !raiz.materiais.contains(*n))
                .map(|n| (*id, n.clone()))
        })
        .collect();
    for (id, nome) in sem_material {
        if let Some(f) = m.faces.get_mut(&id) {
            f.material = None;
        }
        out.push(Reparo::Material {
            id,
            nome,
            onde: onde.to_string(),
        });
    }
    // subdivisão de grupo que não existe, e classe de entidade que não existe
    let sobra: Vec<Id> = m
        .cages
        .keys()
        .filter(|id| !grupos.contains(id))
        .copied()
        .collect();
    for id in sobra {
        m.cages.remove(&id);
        out.push(Reparo::Sobra {
            o_que: "a subdivisão do grupo",
            id,
            onde: onde.to_string(),
        });
    }
    let sobra: Vec<Id> = m
        .classes
        .keys()
        .filter(|id| !grupos.contains(id) && !m.instances.contains_key(id))
        .copied()
        .collect();
    for id in sobra {
        m.classes.remove(&id);
        out.push(Reparo::Sobra {
            o_que: "a classe de",
            id,
            onde: onde.to_string(),
        });
    }
    for d in m.definitions.values_mut() {
        let mut copia = (*d.model).clone();
        let mut sub = Vec::new();
        reparar_nivel(
            &mut copia,
            raiz,
            &format!(" (no componente \"{}\")", d.name),
            &mut sub,
        );
        if !sub.is_empty() {
            d.model = Arc::new(copia);
            out.append(&mut sub);
        }
    }
}

/// Por que uma face deve sair ao abrir o modelo, depois da limpeza (ou `None`, se ela pode ficar). A limpeza já tirou
/// cantos repetidos em seguida, espora, furos sem área e faces com menos de três cantos.
fn motivo_face(m: &Model, f: &Face) -> Option<&'static str> {
    if f.outer.len() < 3 || f.holes.iter().any(|h| h.len() < 3) {
        return Some("menos de três cantos");
    }
    if !pontos_existem(m, f) {
        return Some("referência quebrada");
    }
    if lacos(f).any(|l| {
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

#[cfg(test)]
mod diferencial {
    //! Teste diferencial: o caminho curto de `operar_mantendo_solido` tem de responder igual ao completo (a referência
    //! antiga, com o modelo inteiro conferido antes e depois) num fuzz de semente fixa. O modelo de partida tem vários
    //! grupos, uma caixa solta e um componente, e os passos mexem em grupo, em face, em etiqueta de bloqueio e em pai de
    //! grupo (uma face passada de grupo divide pontos com o grupo de antes). Os cenários dirigidos no fim pegam, um a
    //! um, os casos que o fuzz não alcança por sorteio: cada guarda de `escopo_mudado` e de `grupos_mudados` tem um.
    use super::*;
    use sketchcraft::csg::{self, Poly};

    fn p(x: f64, y: f64, z: f64) -> DVec3 {
        DVec3::new(x, y, z)
    }

    fn caixa(x: f64, y: f64, z: f64, w: f64, d: f64, h: f64) -> Vec<Poly> {
        let base = [
            p(x, y, z),
            p(x + w, y, z),
            p(x + w, y + d, z),
            p(x, y + d, z),
        ];
        csg::prism(&base, p(0.0, 0.0, h), None)
    }

    /// Etiquetas de bloqueio que os passos usam (um grupo leva uma delas, e a etiqueta pode ser travada).
    const ETIQUETAS: [&str; 2] = ["tampa", "fundo"];

    /// Quantas sequências de semente fixa, e quantos passos cada uma.
    const SEMENTES: u64 = 200;
    const PASSOS: usize = 16;

    /// Gerador de semente fixa (xorshift): a mesma sequência em toda execução.
    struct Semente(u64);

    impl Semente {
        fn proximo(&mut self) -> u64 {
            self.0 ^= self.0 << 13;
            self.0 ^= self.0 >> 7;
            self.0 ^= self.0 << 17;
            self.0
        }

        fn ate(&mut self, n: usize) -> usize {
            (self.proximo() % n as u64) as usize
        }
    }

    /// Um passo do fuzz. Os índices escolhem entre as entidades do modelo na hora (módulo o número delas), então a
    /// mesma sequência escolhe o mesmo nas duas portas. `Linha` só constrói o estado (passa por `operar`); os outros
    /// passam pela porta que estamos comparando.
    #[derive(Clone, Copy, Debug)]
    enum Passo {
        /// Puxa a face de índice `k` da raiz em `d`.
        Puxar(usize, f64),
        /// Puxa a face `j` da definição `k` (um componente), em `d`.
        PuxarComponente(usize, usize, f64),
        /// Move o grupo (ou, para `None`, as faces soltas) de índice `k` em `dx`.
        Mover(usize, f64),
        /// Linha no grupo de índice `k` (ou solto), de `a` a `b`.
        Linha(usize, DVec3, DVec3),
        /// Vira as faces do grupo de índice `k` (ou soltas).
        Virar(usize),
        /// Passa a face `k` para o grupo de índice `j` (ou solto).
        Passar(usize, usize),
        /// Desagrupa o grupo `k`.
        Desagrupar(usize),
        /// Apaga a face `k`.
        Apagar(usize),
        /// Põe a etiqueta `t` no grupo `k`.
        Etiquetar(usize, usize),
        /// Trava (`true`) ou destrava (`false`) a etiqueta `t`.
        Travar(usize, bool),
        /// Põe o grupo `k` dentro do grupo de índice `j` (ou no nível de cima).
        Pai(usize, usize),
    }

    /// Os grupos do modelo, com o solto (`None`) na frente: as opções que os índices escolhem.
    fn opcoes(m: &Model) -> Vec<Option<Id>> {
        let mut v = vec![None];
        v.extend(m.groups.keys().map(|g| Some(*g)));
        v
    }

    fn aplica(m: &mut Model, passo: Passo) -> anyhow::Result<()> {
        let faces: Vec<Id> = m.faces.keys().copied().collect();
        let opts = opcoes(m);
        let grupos: Vec<Id> = m.groups.keys().copied().collect();
        match passo {
            Passo::Puxar(k, d) => {
                if faces.is_empty() {
                    return Ok(());
                }
                m.pushpull(faces[k % faces.len()], d).map(|_| ())
            }
            Passo::PuxarComponente(k, j, d) => {
                let defs: Vec<Id> = m.definitions.keys().copied().collect();
                if defs.is_empty() {
                    return Ok(());
                }
                let def = m
                    .definitions
                    .get_mut(&defs[k % defs.len()])
                    .expect("definição");
                let dm = Arc::make_mut(&mut def.model);
                let fs: Vec<Id> = dm.faces.keys().copied().collect();
                if fs.is_empty() {
                    return Ok(());
                }
                dm.pushpull(fs[j % fs.len()], d).map(|_| ())
            }
            Passo::Mover(k, dx) => {
                let alvo = match opts[k % opts.len()] {
                    Some(g) => vec![g],
                    None => faces
                        .iter()
                        .copied()
                        .filter(|f| m.faces[f].group.is_none())
                        .collect(),
                };
                if alvo.is_empty() {
                    return Ok(());
                }
                m.translate(&alvo, p(dx, 0.0, 0.0)).map(|_| ())
            }
            Passo::Linha(k, a, b) => {
                m.active_group = opts[k % opts.len()];
                let r = m.draw_line(a, b).map(|_| ());
                m.active_group = None;
                r.map(|_| ())
            }
            Passo::Virar(k) => {
                let alvo = opts[k % opts.len()];
                for f in m.faces.values_mut().filter(|f| f.group == alvo) {
                    f.reverse();
                }
                Ok(())
            }
            Passo::Passar(k, j) => {
                if faces.is_empty() {
                    return Ok(());
                }
                let f = faces[k % faces.len()];
                m.faces.get_mut(&f).expect("face").group = opts[j % opts.len()];
                Ok(())
            }
            Passo::Desagrupar(k) => match opts[k % opts.len()] {
                Some(g) => m.ungroup(g),
                None => Ok(()),
            },
            Passo::Apagar(k) => {
                if faces.is_empty() {
                    return Ok(());
                }
                m.delete(&[faces[k % faces.len()]])
            }
            Passo::Etiquetar(k, t) => {
                if grupos.is_empty() {
                    return Ok(());
                }
                let g = grupos[k % grupos.len()];
                m.groups.get_mut(&g).expect("grupo").tag = Some(ETIQUETAS[t % 2].to_string());
                Ok(())
            }
            Passo::Travar(t, on) => {
                let tag = ETIQUETAS[t % 2].to_string();
                if on {
                    m.locked_tags.insert(tag);
                } else {
                    m.locked_tags.remove(&tag);
                }
                Ok(())
            }
            Passo::Pai(k, j) => {
                if grupos.is_empty() {
                    return Ok(());
                }
                m.set_parent(&[grupos[k % grupos.len()]], opts[j % opts.len()])
            }
        }
    }

    /// Um passo sorteado. Os pesos põem sólido (puxar, mover, virar) em boa parte, e o resto mexe em grupo e etiqueta.
    fn sorteia(r: &mut Semente) -> Passo {
        const DISTANCIAS: [f64; 7] = [0.1, -0.1, 0.2, -0.3, -0.5, -0.7, 0.05];
        let d = DISTANCIAS[r.ate(DISTANCIAS.len())];
        let k = r.ate(1000);
        let j = r.ate(1000);
        let ponto = |r: &mut Semente| {
            // pontos numa grade de 0,1 m: as linhas caem nos cantos e nas faces que já existem
            let z = if r.ate(2) == 0 { 0.4 } else { 0.0 };
            p(r.ate(10) as f64 * 0.1, r.ate(10) as f64 * 0.1, z)
        };
        match r.ate(20) {
            0..=2 => Passo::Puxar(k, d),
            3 => Passo::PuxarComponente(k, j, d),
            4..=5 => Passo::Mover(k, d),
            6..=8 => {
                let (a, b) = (ponto(r), ponto(r));
                Passo::Linha(k, a, b)
            }
            9..=10 => Passo::Virar(k),
            11..=12 => Passo::Passar(k, j),
            13 => Passo::Desagrupar(k),
            14 => Passo::Apagar(k),
            15..=16 => Passo::Etiquetar(k, j),
            17 => Passo::Travar(j, r.ate(2) == 0),
            _ => Passo::Pai(k, j),
        }
    }

    /// O modelo de partida: três caixas em grupo (A, B e C), uma caixa que foi desagrupada (solta), e um componente.
    fn partida() -> ModeloLivre {
        let mut livre = ModeloLivre::novo();
        livre
            .operar(None, |m| {
                csg::to_group(m, &caixa(0.0, 0.0, 0.0, 0.4, 0.4, 0.4), "A")?;
                csg::to_group(m, &caixa(0.5, 0.0, 0.0, 0.4, 0.4, 0.4), "B")?;
                csg::to_group(m, &caixa(0.0, 0.5, 0.0, 0.4, 0.4, 0.4), "C")?;
                let solta = csg::to_group(m, &caixa(1.0, 0.0, 0.0, 0.4, 0.4, 0.4), "D")?;
                m.ungroup(solta)?;
                let e = csg::to_group(m, &caixa(0.5, 0.5, 0.0, 0.2, 0.2, 0.2), "E")?;
                m.make_component(&[e], "peça".to_string())?;
                Ok(())
            })
            .expect("o modelo de partida entra");
        livre
    }

    #[test]
    fn caminho_curto_responde_igual_ao_completo_em_fuzz_de_semente_fixa() {
        let (mut aceitos, mut recusados) = (0usize, 0usize);
        let mut motivos: BTreeSet<String> = BTreeSet::new();
        for seq in 0..SEMENTES {
            let mut r =
                Semente(0x9E37_79B9_7F4A_7C15 ^ (seq + 1).wrapping_mul(0xD134_2543_DE82_EF95));
            let mut livre = partida();
            for _ in 0..PASSOS {
                let passo = sorteia(&mut r);
                if let Passo::Linha(..) = passo {
                    let _ = livre.operar(None, |m| aplica(m, passo));
                    continue;
                }
                let mut curto = livre.clone();
                let mut completo = livre.clone();
                let rc = curto.operar_mantendo_solido(None, |m| aplica(m, passo));
                let rf = completo.operar_mantendo_solido_completo(None, |m| aplica(m, passo));
                assert_eq!(rc, rf, "passo {passo:?} na semente {seq}");
                match &rc {
                    Ok(()) => {
                        assert_eq!(
                            serde_json::to_string(curto.modelo()).expect("serializa"),
                            serde_json::to_string(completo.modelo()).expect("serializa"),
                            "modelos diferentes depois do passo {passo:?} na semente {seq}"
                        );
                        aceitos += 1;
                    }
                    Err(e) => {
                        recusados += 1;
                        let nome = format!("{e:?}");
                        motivos
                            .insert(nome.split(['(', ' ', '{']).next().unwrap_or("").to_string());
                    }
                }
                livre = curto;
            }
        }
        assert!(aceitos > 100, "poucos passos aceitos: {aceitos}");
        assert!(
            recusados > 0,
            "nenhum passo recusado: o fuzz não exercita a recusa"
        );
        assert!(
            motivos.contains("SolidoAberto") || motivos.contains("SolidoAvesso"),
            "o fuzz não chegou a recusar por sólido: {motivos:?}"
        );
    }

    /// O id do grupo de nome `nome`.
    fn grupo(livre: &ModeloLivre, nome: &str) -> Id {
        *livre
            .modelo()
            .groups
            .iter()
            .find(|(_, g)| g.name == nome)
            .expect("grupo")
            .0
    }

    /// O id do ponto na posição `q` (dentro de 1 µm).
    fn ponto(m: &Model, q: DVec3) -> Id {
        *m.vertices
            .iter()
            .find(|(_, v)| v.p.distance(q) < 1e-6)
            .expect("ponto")
            .0
    }

    /// Põe uma face crua com estes cantos no grupo `g`, criando as arestas que faltam. Não passa pela geometria do
    /// núcleo: o teste quer um estado exato.
    fn poe_face(m: &mut Model, cantos: &[Id], g: Option<Id>) -> Id {
        m.active_group = g;
        for (a, b) in pares(cantos) {
            if m.find_edge(a, b).is_none() {
                m.edge(a, b);
            }
        }
        m.active_group = None;
        m.next_id += 1;
        let id = m.next_id;
        m.faces.insert(
            id,
            Face {
                outer: cantos.to_vec(),
                group: g,
                ..Default::default()
            },
        );
        id
    }

    /// Vira (inverte) as faces de um grupo.
    fn vira(m: &mut Model, g: Id) {
        for f in m.faces.values_mut().filter(|f| f.group == Some(g)) {
            f.reverse();
        }
    }

    /// A face do grupo `g` com todos os cantos na altura `z`: (id, cantos).
    fn face_do_plano(m: &Model, g: Id, z: f64) -> (Id, Vec<Id>) {
        let (id, f) = m
            .faces
            .iter()
            .find(|(_, f)| {
                f.group == Some(g) && f.outer.iter().all(|v| (m.vertices[v].p.z - z).abs() < 1e-9)
            })
            .expect("face do plano");
        (*id, f.outer.clone())
    }

    /// A única face de três cantos do grupo `g` (`None`: a solta).
    fn triangulo_do_grupo(m: &Model, g: Option<Id>) -> Id {
        *m.faces
            .iter()
            .find(|(_, f)| f.group == g && f.outer.len() == 3)
            .expect("triângulo")
            .0
    }

    /// A face solta que tem uma aresta do grupo `g` (o triângulo que divide com ele uma aresta).
    fn face_que_divide_aresta(m: &Model, g: Id) -> Id {
        let arestas: Vec<(Id, Id)> = m
            .faces
            .values()
            .filter(|f| f.group == Some(g))
            .flat_map(|f| pares(&f.outer).collect::<Vec<_>>())
            .collect();
        *m.faces
            .iter()
            .find(|(_, f)| {
                f.group.is_none()
                    && pares(&f.outer)
                        .any(|(a, b)| arestas.contains(&(a, b)) || arestas.contains(&(b, a)))
            })
            .expect("a face solta que divide aresta com o grupo")
            .0
    }

    /// Roda `f` pelas duas portas (a de produção e a referência completa), exige a mesma resposta e o mesmo modelo, e
    /// devolve a resposta. Se for `Ok`, `livre` passa a ser o resultado.
    fn compara(
        livre: &mut ModeloLivre,
        f: impl Fn(&mut Model) -> anyhow::Result<()>,
    ) -> Result<(), ErroLivre> {
        let mut curto = livre.clone();
        let mut completo = livre.clone();
        let rc = curto.operar_mantendo_solido(None, &f);
        let rf = completo.operar_mantendo_solido_completo(None, &f);
        assert_eq!(rc, rf, "as duas portas respondem diferente");
        if rc.is_ok() {
            assert_eq!(
                serde_json::to_string(curto.modelo()).expect("serializa"),
                serde_json::to_string(completo.modelo()).expect("serializa"),
                "modelos diferentes"
            );
            *livre = curto;
        }
        rc
    }

    // Cada cenário pega uma guarda de `escopo_mudado` (ou de `grupos_mudados`): a porta de produção tem de responder
    // `SolidoAvesso`, como a referência. Sem a guarda, ela responde `Ok` e o cenário cai.

    /// Guarda `locked_tags`: uma casca do avesso num grupo travado fica escondida da checagem. Destravar a etiqueta
    /// deixa a casca visível, e nenhuma face mudou de grupo (só `locked_tags` mudou).
    #[test]
    fn guarda_locked_tags_destravar_mostra_casca_do_avesso() {
        let mut livre = partida();
        let a = grupo(&livre, "A");
        compara(&mut livre, |m| {
            m.groups.get_mut(&a).expect("grupo").tag = Some(ETIQUETAS[0].to_string());
            m.locked_tags.insert(ETIQUETAS[0].to_string());
            Ok(())
        })
        .expect("a etiqueta trava A");
        compara(&mut livre, |m| {
            vira(m, a);
            Ok(())
        })
        .expect("virar um grupo travado é aceito, porque a checagem não o vê");
        let r = compara(&mut livre, |m| {
            m.locked_tags.remove(ETIQUETAS[0]);
            Ok(())
        });
        assert!(matches!(r, Err(ErroLivre::SolidoAvesso { .. })), "{r:?}");
    }

    /// Guarda de pontos cruzados do `antes` (`grupos_de_pontos_cruzam` do modelo de antes): uma face solta divide uma
    /// aresta com A, e A fica não fechada. Ao apagar a face solta, o modelo de antes tem pontos cruzados e o de
    /// depois não, e A fecha do avesso: só o escopo de pontos cruzados do antes a pega.
    #[test]
    fn guarda_pontos_cruzados_do_antes_apagar_a_face_que_os_cruza() {
        let mut livre = partida();
        let a = grupo(&livre, "A");
        livre
            .operar(None, |m| {
                // um triângulo solto longe, que já deixa o grupo solto com arestas abertas (a checagem por grupo só
                // deixa passar o que não abre um grupo fechado)
                let longe = [
                    m.vertex_in(p(2.0, 0.0, 0.0), None),
                    m.vertex_in(p(2.0, 0.2, 0.0), None),
                    m.vertex_in(p(2.2, 0.1, 0.0), None),
                ];
                poe_face(m, &longe, None);
                let cantos = [
                    ponto(m, p(0.4, 0.0, 0.4)),
                    ponto(m, p(0.4, 0.4, 0.4)),
                    m.vertex_in(p(0.6, 0.2, 0.4), None),
                ];
                poe_face(m, &cantos, None);
                Ok(())
            })
            .expect("a face solta entra");
        // virar A com a face presa: livre (a porta recusaria, porque a face solta toca o sólido fechado de A)
        livre
            .operar(None, |m| {
                vira(m, a);
                Ok(())
            })
            .expect("virar A com a face presa é aceito");
        let solta = face_que_divide_aresta(livre.modelo(), a);
        let r = compara(&mut livre, |m| m.delete(&[solta]));
        assert!(matches!(r, Err(ErroLivre::SolidoAvesso { .. })), "{r:?}");
    }

    /// Guarda de pontos cruzados do `depois`: A está aberta, e uma face solta, com os pontos de A, a fecha do avesso.
    /// Antes da operação nenhum ponto é compartilhado entre grupos; depois, é, e só o escopo de pontos cruzados do
    /// depois pega a casca.
    #[test]
    fn guarda_pontos_cruzados_do_depois_fechar_com_face_solta_do_avesso() {
        let mut livre = partida();
        let a = grupo(&livre, "A");
        livre
            .operar(None, |m| {
                let cantos = [
                    m.vertex_in(p(2.0, 0.0, 0.0), None),
                    m.vertex_in(p(2.0, 0.2, 0.0), None),
                    m.vertex_in(p(2.2, 0.1, 0.0), None),
                ];
                poe_face(m, &cantos, None);
                Ok(())
            })
            .expect("uma face solta, para o grupo solto ter arestas abertas");
        let (tampo, cantos) = face_do_plano(livre.modelo(), a, 0.4);
        livre
            .operar(None, |m| m.delete(&[tampo]))
            .expect("tira o tampo de A (fica aberta)");
        compara(&mut livre, |m| {
            vira(m, a);
            Ok(())
        })
        .expect("virar a caixa aberta é aceito");
        let tampo_do_avesso: Vec<Id> = cantos.iter().rev().copied().collect();
        let r = compara(&mut livre, |m| {
            poe_face(m, &tampo_do_avesso, None);
            Ok(())
        });
        assert!(matches!(r, Err(ErroLivre::SolidoAvesso { .. })), "{r:?}");
    }

    /// Guarda do grupo de antes da face que troca de grupo: A tem uma casca do avesso que já estava (ela não conta, pois
    /// não mudou), e uma face isolada de A vai para o solto. Só o grupo de antes (A) põe A no escopo do `antes`; sem ele,
    /// a casca de A conta de um lado e não do outro, e a porta recusaria por ela. A resposta certa é `Ok`.
    #[test]
    fn guarda_grupo_de_antes_da_face_que_troca() {
        let mut livre = partida();
        let a = grupo(&livre, "A");
        livre
            .operar(None, |m| {
                let longe = [
                    m.vertex_in(p(2.0, 0.0, 0.0), None),
                    m.vertex_in(p(2.0, 0.2, 0.0), None),
                    m.vertex_in(p(2.2, 0.1, 0.0), None),
                ];
                poe_face(m, &longe, None);
                let isolada = [
                    m.vertex_in(p(3.0, 0.0, 0.0), Some(a)),
                    m.vertex_in(p(3.0, 0.2, 0.0), Some(a)),
                    m.vertex_in(p(3.2, 0.1, 0.0), Some(a)),
                ];
                poe_face(m, &isolada, Some(a));
                vira(m, a);
                Ok(())
            })
            .expect("a caixa de A fica do avesso (fechada), com uma face isolada dela");
        let isolada = triangulo_do_grupo(livre.modelo(), Some(a));
        let r = compara(&mut livre, |m| {
            m.faces.get_mut(&isolada).expect("face").group = None;
            Ok(())
        });
        assert_eq!(r, Ok(()));
    }

    /// Guarda de `grupos_mudados` para a face que existia no antes e some (ou muda) no depois: a face apagada, do
    /// grupo A, deixa a casca de A fechada do avesso. Sem ponto cruzado, só o grupo dela marca o escopo.
    #[test]
    fn guarda_face_que_sai_do_grupo_fecha_a_casca_do_avesso() {
        let mut livre = partida();
        let a = grupo(&livre, "A");
        livre
            .operar(None, |m| {
                let cantos = [
                    ponto(m, p(0.4, 0.0, 0.4)),
                    ponto(m, p(0.4, 0.4, 0.4)),
                    m.vertex_in(p(0.6, 0.2, 0.4), Some(a)),
                ];
                poe_face(m, &cantos, Some(a));
                Ok(())
            })
            .expect("a face presa entra no grupo A");
        compara(&mut livre, |m| {
            vira(m, a);
            Ok(())
        })
        .expect("virar A com a face presa é aceito");
        let presa = triangulo_do_grupo(livre.modelo(), Some(a));
        let r = compara(&mut livre, |m| m.delete(&[presa]));
        assert!(matches!(r, Err(ErroLivre::SolidoAvesso { .. })), "{r:?}");
    }

    /// Guarda de `grupos_mudados` para a face nova (só no depois): um tampo novo, no grupo A, fecha a caixa aberta do
    /// avesso. Sem ponto cruzado, só o grupo da face nova marca o escopo.
    #[test]
    fn guarda_face_nova_no_grupo_fecha_a_casca_do_avesso() {
        let mut livre = partida();
        let a = grupo(&livre, "A");
        let (tampo, cantos) = face_do_plano(livre.modelo(), a, 0.4);
        livre
            .operar(None, |m| m.delete(&[tampo]))
            .expect("tira o tampo de A (fica aberta)");
        compara(&mut livre, |m| {
            vira(m, a);
            Ok(())
        })
        .expect("virar a caixa aberta é aceito");
        let tampo_do_avesso: Vec<Id> = cantos.iter().rev().copied().collect();
        let r = compara(&mut livre, |m| {
            poe_face(m, &tampo_do_avesso, Some(a));
            Ok(())
        });
        assert!(matches!(r, Err(ErroLivre::SolidoAvesso { .. })), "{r:?}");
    }
}
