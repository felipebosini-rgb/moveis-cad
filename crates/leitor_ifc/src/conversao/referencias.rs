//! Referências com malha (PR 3): o que não virou nativo ganha a malha da ifc-lite e vira um objeto de
//! malha (`ObjetoMalha`), com um .glb da forma (`glb.rs`) e a posição em `posicao`.
//!
//! Regras:
//!
//! - **Só os pendentes têm malha.** Objeto nativo não pede geometria: a malha é gerada só para os
//!   elementos de `pendentes_de_referencia`, com as mesmas contas, limites, cancelamento e teto de
//!   800 MB da leitura (`geometria::gerar_de_elementos`).
//! - **Coordenadas:** o mundo do elemento é `origem_mm + posicao` (f64); subtrai-se o **mesmo**
//!   `Deslocamento` das paredes (horizontal e zero vertical). A translação do objeto é esse centro,
//!   e a malha guarda só as posições relativas a ele.
//! - **Sem malha** (a ifc-lite falhou ou estourou um limite): o elemento sai de
//!   `pendentes_de_referencia`, conta como ignorado e leva o aviso IR020 com o motivo.
//! - **Aberturas** (`IfcOpeningElement`) nunca têm malha própria: o furo é da malha da parede. Sem
//!   o furo (a parede tem mais aberturas que a malha aplica, ou `aplicar_vazios = false`), a abertura
//!   sai com IR020 com o motivo certo, e a parede sai com IR022 (malha sem os furos).
//! - **Id:** o UUID do GlobalId (`id_novo_ou_do_guid`), como o dos nativos.
//! - **Ambiente:** o do cômodo nativo que contém o elemento; senão o do pavimento (decidido na
//!   conversão, em `mod.rs`).
//! - **Cota:** a `posicao` é relativa ao nível do ambiente, como a do `Movel` (a conversão subtrai a
//!   elevação; ver `mod.rs`).

use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use modelo::{COORDENADA_MAXIMA, Id, ObjetoMalha, Transformacao};

use super::contexto::{Contexto, Desfecho, TIPOS_LIDOS, TIPOS_VAO};
use super::glb;
use super::tipos::{MotivoReferencia, PendenteDeReferencia};
use crate::erro::Erro;
use crate::geometria::{self, Elementos, MalhaLida, MalhasDeElementos};

/// Níveis de estrutura espacial que se sobem para achar o pavimento de um elemento.
const PROFUNDIDADE_DA_ESTRUTURA: u32 = 8;

/// Um pendente com malha, com o que o `ObjetoMalha` precisa (o ambiente sai na conversão).
pub(super) struct Pronta {
    pub pendente: PendenteDeReferencia,
    pub id: Id<ObjetoMalha>,
    pub nome: String,
    /// Pavimento (índice em `niveis`), quando o elemento está num.
    pub nivel: Option<usize>,
    /// Ambiente do cômodo nativo que contém o elemento, quando há.
    pub ambiente_do_comodo: Option<Id<modelo::Ambiente>>,
    pub posicao: Transformacao,
    pub glb: Arc<[u8]>,
}

impl Contexto<'_> {
    /// Os produtos com corpo que a conversão não lê (lajes, pilares, vigas, escadas, móveis, o terreno
    /// `IfcSite` com corpo...) viram pendentes, com o motivo `TipoNaoConvertido`. Os tipos lidos e o
    /// que já foi contado como vão ou preenchedor (IR013) ficam de fora. Sem corpo, o produto nem
    /// está em `produtos` (e a estrutura espacial sem corpo, como o `IfcSite` sem terreno, não conta).
    pub(super) fn ler_outros_produtos(&mut self) -> Result<(), Erro> {
        let mut outros: Vec<(u32, String)> = Vec::new();
        for &indice in &self.produtos {
            let registro = &self.registros[indice];
            let tipo = registro.tipo.to_ascii_uppercase();
            let ja_tratado =
                TIPOS_LIDOS.contains(&tipo.as_str()) || self.ja_contados.contains(&registro.id);
            if !ja_tratado {
                outros.push((registro.id, tipo));
            }
        }
        for (i, (id, tipo)) in outros.into_iter().enumerate() {
            if i % 256 == 0 {
                self.conferir_tempo()?;
            }
            let (guid, nome) = self
                .decodificar(id)
                .map(|e| {
                    (
                        e.get_string(0).unwrap_or("").to_string(),
                        e.get_string(2).unwrap_or("").to_string(),
                    )
                })
                .unwrap_or_default();
            self.contar_extra(&tipo, Desfecho::Referencia);
            self.pendente(
                id,
                &guid,
                &tipo,
                &nome,
                MotivoReferencia::TipoNaoConvertido(tipo.clone()),
            );
        }
        Ok(())
    }

    /// Monta as referências a partir de `pendentes`. Quem não tem malha sai com aviso IR020 e
    /// conta como ignorado. Ao fim, `pendentes` tem só os que viraram objeto de malha.
    pub(super) fn montar_referencias(
        &mut self,
        nivel_de: &HashMap<u32, usize>,
        comodos: &[super::espacos::ComodoLido],
        comodo_de: &HashMap<u32, usize>,
    ) -> Result<Vec<Pronta>, Erro> {
        let pendentes = std::mem::take(&mut self.pendentes);
        let mut prontas = Vec::with_capacity(pendentes.len());
        if pendentes.is_empty() {
            return Ok(prontas);
        }
        // Aberturas ficam de fora da geração: o furo é da malha da parede, e uma malha própria taparia
        // o furo (com `aplicar_vazios = false`, o furo nem é aplicado: ver `causa_do_vao`).
        let ids: HashSet<u32> = pendentes
            .iter()
            .filter(|p| !TIPOS_VAO.contains(&p.tipo_ifc.as_str()))
            .map(|p| p.id_express)
            .collect();
        let furos_aplicados = self.opcoes.geometria.aplicar_vazios;
        let MalhasDeElementos {
            malhas,
            falhas,
            sem_vazios,
            avisos,
        } = {
            let elementos = Elementos {
                registros: &self.registros,
                produtos: &self.produtos,
                esquema: self.esquema,
            };
            geometria::gerar_de_elementos(
                self.texto,
                &elementos,
                &self.opcoes.geometria,
                &self.controle,
                &ids,
            )?
        };
        // O relatório da geração (etapa 0) não se perde: cada aviso dele vai para a conversão.
        for texto in avisos {
            self.aviso("IR022", None, None, texto);
        }
        let mut por_registro: HashMap<u32, MalhaLida> =
            malhas.into_iter().map(|m| (m.id_express, m)).collect();
        // Hospedeiros com malha: os que têm os furos, e os que saíram sem eles (mais aberturas que o
        // limite da malha). Só para dizer a causa certa a cada abertura.
        let com_furos: HashSet<u32> = por_registro
            .keys()
            .filter(|k| !sem_vazios.contains(k))
            .copied()
            .collect();
        let sem_furos: HashSet<u32> = por_registro
            .keys()
            .filter(|k| sem_vazios.contains(k))
            .copied()
            .collect();
        let mut biblioteca = glb::Biblioteca::default();
        let deslocamento = self.deslocamento;

        for p in pendentes {
            self.conferir_tempo()?;
            let Some(malha) = por_registro.remove(&p.id_express) else {
                let causa = match falhas.get(&p.id_express) {
                    Some(motivo) => motivo.clone(),
                    None if TIPOS_VAO.contains(&p.tipo_ifc.as_str()) => {
                        self.causa_do_vao(&p, furos_aplicados, &com_furos, &sem_furos)
                    }
                    None => "a ifc-lite não gerou malha para o elemento".into(),
                };
                self.desistir_da_referencia(&p, &causa);
                continue;
            };
            if sem_furos.contains(&p.id_express) {
                let limite = self.opcoes.geometria.aberturas_maximas_por_hospedeiro;
                let texto = format!(
                    "referência sem os furos: o elemento tem mais de {limite} aberturas, e a malha dele sai com o corpo cheio (as aberturas dele não viram referência)"
                );
                let nome = (!p.nome.is_empty()).then_some(p.nome.as_str());
                self.aviso("IR022", Some(&p.global_id), nome, texto);
            }
            let origem = malha.origem_mm;
            let translacao = [
                origem[0] - deslocamento.x,
                origem[1] - deslocamento.y,
                origem[2] - deslocamento.z,
            ];
            if translacao.iter().any(|c| c.abs() > COORDENADA_MAXIMA) {
                self.desistir_da_referencia(
                    &p,
                    "a posição da malha passa do limite de coordenadas do modelo",
                );
                continue;
            }
            let nome = nome_do_objeto(&p.nome, &p.tipo_ifc);
            let id =
                self.id_novo_ou_do_guid::<ObjetoMalha>(p.id_express, &p.global_id, Some(&nome));
            // O nó do .glb leva o tipo IFC, não o nome: com o nome, cópias com nomes diferentes não se
            // deduplicariam. O nome do objeto fica no `ObjetoMalha`.
            let glb = biblioteca.guardar(glb::escrever(
                &nome_ifc(&p.tipo_ifc),
                &malha.posicoes,
                &malha.normais,
                &malha.indices,
            ));
            if p.tipo_ifc == "IFCFURNITURE" && self.e_movel_do_axiordos(p.id_express) {
                let texto =
                    "móvel do Axiordos: importado como referência; para editar, use o .axarq";
                self.aviso(
                    "IR021",
                    Some(p.global_id.as_str()),
                    Some(nome.as_str()),
                    texto,
                );
            }
            let nivel = self.nivel_do_elemento(p.id_express, nivel_de);
            let ambiente_do_comodo = self
                .comodo_do_elemento(p.id_express, comodo_de)
                .map(|i| comodos[i].ambiente_id);
            prontas.push(Pronta {
                pendente: p,
                id,
                nome,
                nivel,
                ambiente_do_comodo,
                posicao: Transformacao::translacao(translacao[0], translacao[1], translacao[2]),
                glb,
            });
        }
        self.pendentes = prontas.iter().map(|r| r.pendente.clone()).collect();
        Ok(prontas)
    }

    /// Um pendente que não virou referência: sai de `pendentes`, conta como ignorado e leva o aviso.
    fn desistir_da_referencia(&mut self, p: &PendenteDeReferencia, causa: &str) {
        self.trocar_desfecho(&p.tipo_ifc, Desfecho::Referencia, Desfecho::Ignorado);
        let motivo = p.motivo.to_string();
        let nome = (!p.nome.is_empty()).then_some(p.nome.as_str());
        self.aviso(
            "IR020",
            Some(&p.global_id),
            nome,
            format!("não é nativo ({motivo}) e não tem malha de referência ({causa}): ignorado"),
        );
    }

    /// O pavimento do elemento: sobe a cadeia de estrutura espacial a partir dele. Cada passo vai ao
    /// que o contém (`IfcRelContainedInSpatialStructure`) ou, se não há, ao que o agrega
    /// (`IfcRelAggregates`): assim a cortina de vidro de um pavimento leva os montantes que só são
    /// agregados a ela, e um elemento contido num espaço chega ao pavimento do espaço. Com limite de
    /// profundidade e proteção contra ciclo.
    pub(super) fn nivel_do_elemento(
        &self,
        express: u32,
        nivel_de: &HashMap<u32, usize>,
    ) -> Option<usize> {
        let mut atual = express;
        let mut visitados: HashSet<u32> = HashSet::new();
        visitados.insert(atual);
        for _ in 0..PROFUNDIDADE_DA_ESTRUTURA {
            let pai = self
                .relacoes
                .contido_em
                .get(&atual)
                .or_else(|| self.relacoes.agregado_em.get(&atual))
                .copied()?;
            if let Some(&i) = nivel_de.get(&pai) {
                return Some(i);
            }
            if !visitados.insert(pai) {
                return None;
            }
            atual = pai;
        }
        None
    }

    /// A causa de uma abertura sem malha. Com `aplicar_vazios = false` o furo não foi aplicado, e a
    /// abertura fica fora do modelo. Com os furos, a causa depende da parede hospedeira: se ela tem
    /// malha com os furos, eles estão lá; se saiu sem eles, a abertura não tem onde ser vista.
    fn causa_do_vao(
        &self,
        p: &PendenteDeReferencia,
        furos_aplicados: bool,
        com_furos: &HashSet<u32>,
        sem_furos: &HashSet<u32>,
    ) -> String {
        if !furos_aplicados {
            return "os furos não foram aplicados (aplicar_vazios = false): a abertura fica fora do modelo"
                .into();
        }
        match self.relacoes.parede_da_abertura.get(&p.id_express) {
            Some(parede) if com_furos.contains(parede) => {
                "a abertura não tem malha própria: o furo fica na malha da parede".into()
            }
            Some(parede) if sem_furos.contains(parede) => format!(
                "a parede tem mais aberturas que a malha aplica ({}): a malha dela sai sem os furos, e a abertura não tem malha própria",
                self.opcoes.geometria.aberturas_maximas_por_hospedeiro
            ),
            _ => {
                "a parede hospedeira não virou referência com malha: a abertura fica de fora".into()
            }
        }
    }

    /// O cômodo nativo que contém o elemento (`IfcRelContainedInSpatialStructure` para um `IfcSpace`).
    pub(super) fn comodo_do_elemento(
        &self,
        express: u32,
        comodo_de: &HashMap<u32, usize>,
    ) -> Option<usize> {
        let estrutura = self.relacoes.contido_em.get(&express)?;
        comodo_de.get(estrutura).copied()
    }

    /// Móvel exportado pelo Axiordos: traz o conjunto `Axiordos` (Fase ou Ambiente, que o exportador
    /// sempre grava).
    fn e_movel_do_axiordos(&self, express: u32) -> bool {
        self.propriedade(express, "Axiordos", "Fase").is_some()
            || self.propriedade(express, "Axiordos", "Ambiente").is_some()
    }
}

/// Nome do `ObjetoMalha`: o `Name` do elemento, ou "<Tipo IFC> sem nome"; com nome, o tipo vai entre
/// parênteses (ex.: "Laje 01 (IfcSlab)").
fn nome_do_objeto(nome: &str, tipo: &str) -> String {
    let tipo = nome_ifc(tipo);
    if nome.trim().is_empty() {
        format!("{tipo} sem nome")
    } else {
        format!("{nome} ({tipo})")
    }
}

/// O nome IFC na caixa de sempre (`IfcSlab`), para os tipos comuns. O STEP não guarda a caixa, então
/// o resto sai como está no arquivo (em maiúsculas).
fn nome_ifc(tipo: &str) -> String {
    const TABELA: &[(&str, &str)] = &[
        ("IFCBEAM", "IfcBeam"),
        ("IFCBUILDINGELEMENTPROXY", "IfcBuildingElementProxy"),
        ("IFCCOLUMN", "IfcColumn"),
        ("IFCCOVERING", "IfcCovering"),
        ("IFCCURTAINWALL", "IfcCurtainWall"),
        ("IFCDOOR", "IfcDoor"),
        ("IFCDOORSTANDARDCASE", "IfcDoorStandardCase"),
        ("IFCFOOTING", "IfcFooting"),
        ("IFCFURNITURE", "IfcFurniture"),
        ("IFCMEMBER", "IfcMember"),
        ("IFCOPENINGELEMENT", "IfcOpeningElement"),
        ("IFCOPENINGSTANDARDCASE", "IfcOpeningStandardCase"),
        ("IFCPLATE", "IfcPlate"),
        ("IFCRAILING", "IfcRailing"),
        ("IFCRAMP", "IfcRamp"),
        ("IFCROOF", "IfcRoof"),
        ("IFCSLAB", "IfcSlab"),
        ("IFCSPACE", "IfcSpace"),
        ("IFCSTAIR", "IfcStair"),
        ("IFCSTAIRFLIGHT", "IfcStairFlight"),
        ("IFCWALL", "IfcWall"),
        ("IFCWALLSTANDARDCASE", "IfcWallStandardCase"),
        ("IFCWALLELEMENTEDCASE", "IfcWallElementedCase"),
        ("IFCWINDOW", "IfcWindow"),
        ("IFCWINDOWSTANDARDCASE", "IfcWindowStandardCase"),
    ];
    TABELA
        .iter()
        .find(|(t, _)| *t == tipo)
        .map_or_else(|| tipo.to_string(), |(_, n)| (*n).to_string())
}

#[cfg(test)]
mod testes {
    use super::{nome_do_objeto, nome_ifc};

    #[test]
    fn nome_com_tipo_entre_parenteses_e_sem_nome() {
        assert_eq!(nome_do_objeto("Laje 01", "IFCSLAB"), "Laje 01 (IfcSlab)");
        assert_eq!(nome_do_objeto("", "IFCSLAB"), "IfcSlab sem nome");
        assert_eq!(nome_do_objeto("   ", "IFCSTAIR"), "IfcStair sem nome");
        assert_eq!(nome_ifc("IFCXYZ"), "IFCXYZ");
    }
}
