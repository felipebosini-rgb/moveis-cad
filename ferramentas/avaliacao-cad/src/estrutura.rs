//! Estrutura de produtos do IR: quantas vezes cada corpo e cada malha solta aparecem e com qual
//! transformação. Percorre as definições de topo para baixo, compondo a transformação de cada
//! ocorrência (instância). Um corpo que nenhuma definição lista entra uma vez, na raiz, com
//! observação. Ocorrências suprimidas na fonte não entram.

use crate::indice::Indice;
use cadmpeg_ir::CadIr;
use cadmpeg_ir::design::selection::StepRef;
use cadmpeg_ir::ids::{BodyId, ProductDefinitionId};
use cadmpeg_ir::products::ProductDefinition;
use cadmpeg_ir::tessellation::Tessellation;
use cadmpeg_ir::tessellation::TessellationId;
use cadmpeg_ir::transform::Transform;
use std::collections::{BTreeMap, HashSet};

/// Profundidade máxima da estrutura. Acima disso é ciclo ou arquivo estragado: o ramo é ignorado.
const PROFUNDIDADE_MAXIMA: usize = 64;

/// O que é montado: um corpo do IR, ou uma malha solta de uma definição.
#[derive(Clone, Copy)]
pub enum Alvo<'a> {
    Corpo(&'a BodyId),
    Malha(&'a Tessellation),
    /// Malha de render guardada sem corpo no IR (R1): Brep cuja topologia não monta.
    RenderSemCorpo(&'a Tessellation),
}

/// Uma colocação do alvo no modelo: o alvo mais a transformação acumulada (`None` é identidade).
#[derive(Clone, Copy)]
pub struct Colocacao<'a> {
    pub alvo: Alvo<'a>,
    pub transformacao: Option<Transform>,
}

/// O resultado do percurso: as colocações, os motivos do que ficou de fora e as observações.
#[derive(Default)]
pub struct Percurso<'a> {
    pub colocacoes: Vec<Colocacao<'a>>,
    pub motivos: BTreeMap<String, usize>,
    pub observacoes: Vec<String>,
}

impl<'a> Percurso<'a> {
    fn motivo(&mut self, texto: &str) {
        *self.motivos.entry(texto.to_string()).or_insert(0) += 1;
    }
}

/// Percorre a estrutura de produtos do IR e devolve cada colocação de corpo e de malha solta.
pub fn percorrer<'a>(ir: &'a CadIr, indice: &Indice<'a>) -> Percurso<'a> {
    let placed: HashSet<&ProductDefinitionId> = indice
        .ocorrencias
        .values()
        .map(|occurrence| &occurrence.prototype)
        .collect();
    let mut caminhada = Caminhada {
        indice,
        percurso: Percurso::default(),
        corpos_montados: HashSet::new(),
        malhas_montadas: HashSet::new(),
        suprimidas: 0,
    };
    for definicao in &ir.model.product_definitions {
        if placed.contains(&definicao.id) {
            continue;
        }
        let mut pilha = Vec::new();
        caminhada.visitar(definicao, None, None, &mut pilha);
    }

    // Corpos que nenhuma definição lista (nem como corpo de instância) entram uma vez, na raiz.
    let listados: HashSet<&BodyId> = ir
        .model
        .product_definitions
        .iter()
        .flat_map(|definicao| {
            definicao.bodies.iter().chain(
                definicao
                    .instance_bodies
                    .iter()
                    .flat_map(|instancia| &instancia.bodies),
            )
        })
        .collect();
    let mut na_raiz_corpos = 0usize;
    for corpo in &ir.geometry.bodies {
        if !caminhada.corpos_montados.contains(&corpo.id) && !listados.contains(&corpo.id) {
            caminhada.percurso.colocacoes.push(Colocacao {
                alvo: Alvo::Corpo(&corpo.id),
                transformacao: None,
            });
            na_raiz_corpos += 1;
        }
    }
    let mut na_raiz_malhas = 0usize;
    for &(malha, definicao) in &indice.soltas {
        if caminhada.malhas_montadas.contains(&malha.id)
            || indice.definicoes.contains_key(definicao)
        {
            continue;
        }
        caminhada.percurso.colocacoes.push(Colocacao {
            alvo: Alvo::Malha(malha),
            transformacao: None,
        });
        na_raiz_malhas += 1;
    }
    // D1: malha sem dono (`Meshed::Unresolved`, STEP AP242 só tesselado) é geometria solta na raiz.
    for &malha in &indice.nao_estabelecidas {
        caminhada.percurso.colocacoes.push(Colocacao {
            alvo: Alvo::Malha(malha),
            transformacao: None,
        });
        na_raiz_malhas += 1;
    }
    // R1: malha de render sem corpo (Brep em fallback, ou extrusão só com malha de cache).
    let mut na_raiz_renders = 0usize;
    for &malha in &indice.renders_sem_corpo {
        caminhada.percurso.colocacoes.push(Colocacao {
            alvo: Alvo::RenderSemCorpo(malha),
            transformacao: None,
        });
        na_raiz_renders += 1;
    }

    let mut percurso = caminhada.percurso;
    if caminhada.suprimidas > 0 {
        percurso.observacoes.push(format!(
            "ocorrências suprimidas na fonte, não montadas: {}",
            caminhada.suprimidas
        ));
    }
    if na_raiz_corpos > 0 {
        percurso.observacoes.push(format!(
            "corpos fora da estrutura de produtos, montados na raiz: {na_raiz_corpos}"
        ));
    }
    if na_raiz_malhas > 0 {
        percurso.observacoes.push(format!(
            "malhas soltas fora da estrutura de produtos, montadas na raiz: {na_raiz_malhas}"
        ));
    }
    if na_raiz_renders > 0 {
        percurso.observacoes.push(format!(
            "malhas de render sem corpo no IR (Brep sem topologia montada, ou extrusão só com malha de cache), montadas na raiz: {na_raiz_renders}"
        ));
    }
    percurso
}

struct Caminhada<'a, 'i> {
    indice: &'i Indice<'a>,
    percurso: Percurso<'a>,
    corpos_montados: HashSet<&'a BodyId>,
    malhas_montadas: HashSet<&'a TessellationId>,
    suprimidas: usize,
}

impl<'a> Caminhada<'a, '_> {
    /// Monta uma definição com a transformação acumulada `transformacao`. `substitutos` são os
    /// corpos que a instância mostra no lugar dos corpos da definição (`instance_bodies`).
    fn visitar(
        &mut self,
        definicao: &'a ProductDefinition,
        transformacao: Option<Transform>,
        substitutos: Option<&'a [BodyId]>,
        pilha: &mut Vec<&'a ProductDefinitionId>,
    ) {
        if pilha.contains(&&definicao.id) {
            self.percurso
                .motivo("ciclo na estrutura de produtos: ocorrência ignorada");
            return;
        }
        if pilha.len() >= PROFUNDIDADE_MAXIMA {
            self.percurso
                .motivo("estrutura de produtos com mais de 64 níveis: ramo ignorado");
            return;
        }
        pilha.push(&definicao.id);

        let corpos: &'a [BodyId] = substitutos.unwrap_or(&definicao.bodies);
        for corpo in corpos {
            if self.indice.corpos.contains_key(corpo) {
                self.corpos_montados.insert(corpo);
                self.percurso.colocacoes.push(Colocacao {
                    alvo: Alvo::Corpo(corpo),
                    transformacao,
                });
            } else {
                self.percurso
                    .motivo("corpo citado pela estrutura ausente do IR");
            }
        }
        if let Some(malhas) = self.indice.malhas_de_definicao.get(&definicao.id) {
            for malha in malhas {
                self.malhas_montadas.insert(&malha.id);
                self.percurso.colocacoes.push(Colocacao {
                    alvo: Alvo::Malha(malha),
                    transformacao,
                });
            }
        }

        for ocorrencia_id in &definicao.occurrences {
            let Some(&ocorrencia) = self.indice.ocorrencias.get(ocorrencia_id) else {
                self.percurso
                    .motivo("ocorrência listada pela definição ausente do IR");
                continue;
            };
            if ocorrencia.suppressed == Some(true) {
                self.suprimidas += 1;
                continue;
            }
            let Some(&prototipo) = self.indice.definicoes.get(&ocorrencia.prototype) else {
                self.percurso
                    .motivo("ocorrência de definição ausente do IR");
                continue;
            };
            let combinada = match compor(transformacao, ocorrencia.transform) {
                Ok(combinada) => combinada,
                Err(motivo) => {
                    self.percurso.motivo(&motivo);
                    continue;
                }
            };
            let substituto = definicao
                .instance_bodies
                .iter()
                .find(|instancia| {
                    matches!(
                        instancia.occurrence.0.as_slice(),
                        [passo] if matches!(&passo.occurrence, StepRef::Occurrence(id) if *id == ocorrencia.id)
                    )
                })
                .map(|instancia| instancia.bodies.as_slice());
            self.visitar(prototipo, combinada, substituto, pilha);
        }
        pilha.pop();
    }
}

/// Compõe a transformação acumulada com a da ocorrência: o pai `a` aplicado ao filho `b`.
/// `None` é a identidade.
fn compor(
    acumulada: Option<Transform>,
    local: Option<Transform>,
) -> Result<Option<Transform>, String> {
    match (acumulada, local) {
        (None, None) => Ok(None),
        (Some(a), None) => Ok(Some(a)),
        (None, Some(b)) => Ok(Some(b)),
        (Some(a), Some(b)) => a.compose(b).map(Some).map_err(|_| {
            "transformação de ocorrência que não compõe (ocorrência ignorada)".to_string()
        }),
    }
}
