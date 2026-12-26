//! Contexto da conversão: o decodificador, o índice do arquivo (tipos, relações e propriedades,
//! indexados uma vez), a unidade de comprimento e os cachês de placement.
//!
//! Nada aqui varre o arquivo por elemento: cada relação é decodificada uma vez, e os mapas que
//! ela alimenta (`Relacoes`, `propriedades`) são consultados por id.

use std::collections::hash_map::Entry;
use std::collections::{BTreeMap, HashMap, HashSet};

use ifc_lite_core::{DecodedEntity, EntityDecoder};

use super::geom::{Deslocamento, Transformacao, de_eixos_2d, de_eixos_3d};
use super::guid::{id_deterministico, id_do_guid};
use super::marcas::{DonoDoGuid, DonosDoGuid};
use super::tipos::{AvisoIfc, Contagem, MotivoReferencia, OpcoesConversao, PendenteDeReferencia};
use crate::Controle;
use crate::erro::Erro;
use crate::escaneio::{self, Registro};
use crate::formato;
use crate::opcoes::Opcoes;
use modelo::Id;

/// Propriedades lidas por conjunto `IfcPropertySet` (o resto do conjunto é ignorado, com aviso
/// IR017 quando o limite corta).
pub(super) const PROPRIEDADES_MAXIMAS_POR_CONJUNTO: usize = 256;
/// Propriedades decodificadas no arquivo inteiro. Passado disso, as restantes são ignoradas (IR017).
/// O limite conta **todas** as propriedades decodificadas, não só as que `interessa`: ele limita o
/// trabalho de decodificação, que é o que pode estourar o tempo num arquivo hostil. A consequência
/// honesta, num arquivo grande e legítimo, é que o `Status` ou o `Axiordos.*` de um objeto que vem
/// depois do limite se perde (com o aviso IR017, uma vez). Os três arquivos do corpus ficam longe
/// do limite (6,6 mil a 32 mil propriedades).
pub(super) const PROPRIEDADES_MAXIMAS_NO_ARQUIVO: usize = 2_000_000;
/// Registros entre duas conferências de tempo na indexação (`Contexto::novo`).
const REGISTROS_ENTRE_CONFERENCIAS: usize = 4096;
/// Níveis de referência encadeada de unidades (`IfcConversionBasedUnit` dentro de outra).
const PROFUNDIDADE_MAXIMA_UNIDADES: u32 = 8;

/// Relações do arquivo, já indexadas por elemento.
#[derive(Default)]
pub(super) struct Relacoes {
    /// Parede (`RelatingBuildingElement`) → aberturas (`RelatedOpeningElement`).
    pub aberturas_da_parede: HashMap<u32, Vec<u32>>,
    /// Abertura → parede hospedeira.
    pub parede_da_abertura: HashMap<u32, u32>,
    /// Abertura → elementos que a preenchem (porta, janela, outro).
    pub preenchimentos: HashMap<u32, Vec<u32>>,
    /// Elemento preenchedor → abertura que ele preenche.
    pub abertura_do_preenchimento: HashMap<u32, u32>,
    /// Elemento → estrutura espacial (pavimento) onde está contido.
    pub contido_em: HashMap<u32, u32>,
    /// Filho → pai na agregação (pavimento → cômodo).
    pub agregado_em: HashMap<u32, u32>,
    /// Revestimento → cômodos que ele cobre.
    pub cobre: HashMap<u32, Vec<u32>>,
    /// Elemento → entidade do material associado.
    pub material: HashMap<u32, u32>,
    /// Elemento (ou tipo) → eixo da espessura, do `IfcMaterialLayerSetUsage` associado a ele. Só é
    /// lido com `OpcoesDoRevit::eixo_pela_espessura`; senão, fica vazio.
    pub eixo_da_espessura: HashMap<u32, EixoLocal>,
    /// Elemento → entidade de tipo associada (`IfcRelDefinesByType`).
    pub tipo_do_elemento: HashMap<u32, u32>,
    /// Vãos citados por mais de uma parede (`IfcRelVoidsElement` deveria ser 1:1). Vão assim não é
    /// de nenhuma parede só: vai para referência (ver `ler_aberturas`).
    pub vaos_citados_por_mais_de_uma_parede: HashSet<u32>,
}

/// Eixo horizontal do placement de um elemento.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum EixoLocal {
    X,
    Y,
}

/// Valor de uma propriedade (de um conjunto `IfcPropertySet`).
#[derive(Debug, Clone, PartialEq)]
pub(super) enum Valor {
    Texto(String),
    Numero(f64),
}

/// Uma propriedade lida de um conjunto. Só as que a conversão usa (ver `interessa`).
#[derive(Debug, Clone, PartialEq)]
pub(super) struct PropriedadeLida {
    pub conjunto: String,
    pub nome: String,
    pub valor: Valor,
}

/// Propriedades que a conversão lê: `Axiordos.{Fase, Ambiente, PeDireito, Acabamento}` (o
/// exportador) e `Status` dos `Pset_*Common` (o padrão IFC de fase).
fn interessa(conjunto: &str, nome: &str) -> bool {
    match conjunto {
        "Axiordos" => matches!(nome, "Fase" | "Ambiente" | "PeDireito" | "Acabamento"),
        c => c.starts_with("Pset_") && c.ends_with("Common") && nome == "Status",
    }
}

/// Fatores de milímetros por unidade do prefixo SI (`None` = `$`, sem prefixo).
fn fator_do_prefixo(prefixo: Option<&str>) -> Option<f64> {
    Some(match prefixo {
        None => 1.0,
        Some("EXA") => 1e18,
        Some("PETA") => 1e15,
        Some("TERA") => 1e12,
        Some("GIGA") => 1e9,
        Some("MEGA") => 1e6,
        Some("KILO") => 1e3,
        Some("HECTO") => 1e2,
        Some("DECA") => 1e1,
        Some("DECI") => 1e-1,
        Some("CENTI") => 1e-2,
        Some("MILLI") => 1e-3,
        Some("MICRO") => 1e-6,
        Some("NANO") => 1e-9,
        Some("PICO") => 1e-12,
        Some("FEMTO") => 1e-15,
        Some("ATTO") => 1e-18,
        Some(_) => return None,
    })
}

/// Tipos lidos pela conversão (os que aparecem nas contagens, mesmo com zero). Os subtipos
/// `StandardCase` e `ElementedCase` são contados pelo próprio nome, e convertidos como o tipo base.
pub(super) const TIPOS_LIDOS: &[&str] = &[
    "IFCBUILDINGSTOREY",
    "IFCWALL",
    "IFCWALLSTANDARDCASE",
    "IFCWALLELEMENTEDCASE",
    "IFCOPENINGELEMENT",
    "IFCOPENINGSTANDARDCASE",
    "IFCDOOR",
    "IFCDOORSTANDARDCASE",
    "IFCWINDOW",
    "IFCWINDOWSTANDARDCASE",
    "IFCSPACE",
    "IFCCOVERING",
    "IFCCOLUMN",
    "IFCCOLUMNSTANDARDCASE",
    "IFCBEAM",
    "IFCBEAMSTANDARDCASE",
    "IFCSLAB",
    "IFCSLABSTANDARDCASE",
    "IFCSLABELEMENTEDCASE",
];

/// Tipos de parede convertidos (o `StandardCase` e o `ElementedCase` são paredes).
pub(super) const TIPOS_PAREDE: &[&str] =
    &["IFCWALL", "IFCWALLSTANDARDCASE", "IFCWALLELEMENTEDCASE"];
/// Tipos de vão (`IfcOpeningElement` e subtipos `StandardCase`).
pub(super) const TIPOS_VAO: &[&str] = &["IFCOPENINGELEMENT", "IFCOPENINGSTANDARDCASE"];
/// Tipos de porta, e de janela, que preenchem um vão.
pub(super) const TIPOS_PORTA: &[&str] = &["IFCDOOR", "IFCDOORSTANDARDCASE"];
pub(super) const TIPOS_JANELA: &[&str] = &["IFCWINDOW", "IFCWINDOWSTANDARDCASE"];

/// Contexto de uma conversão. Vive dentro da thread de conversão.
pub(super) struct Contexto<'a> {
    /// O texto do arquivo (a geração de malhas das referências lê direto dele).
    pub texto: &'a [u8],
    /// Nome do esquema da biblioteca (`IFC2X3`, `IFC4`, `IFC4X3_ADD2`), para a geração de malhas.
    pub esquema: &'static str,
    /// Índices (em `registros`) dos produtos com representação (`IfcProduct` com `Representation`).
    pub produtos: Vec<usize>,
    pub dec: EntityDecoder<'a>,
    pub opcoes: OpcoesConversao,
    pub controle: Controle<'a>,
    pub registros: Vec<Registro>,
    pub indice_registro: HashMap<u32, usize>,
    /// Ids (`#n`) de cada tipo (nome em maiúsculas), na ordem do arquivo.
    pub por_tipo: HashMap<String, Vec<u32>>,
    /// Milímetros por unidade de comprimento do arquivo.
    pub mm: f64,
    pub unidade: String,
    pub relacoes: Relacoes,
    /// Conjuntos de propriedades de cada elemento, na ordem das relações (a primeira vence).
    /// Guarda o id do conjunto; o conteúdo fica em `conjuntos`, uma vez por conjunto.
    pub propriedades: HashMap<u32, Vec<u32>>,
    /// Propriedades lidas de cada conjunto (só as de `interessa`, até o limite por conjunto).
    pub conjuntos: HashMap<u32, Vec<PropriedadeLida>>,
    /// Propriedades decodificadas até agora, no arquivo inteiro (limite `PROPRIEDADES_MAXIMAS_NO_ARQUIVO`).
    pub propriedades_lidas: usize,
    /// Se o aviso IR017 (limite de propriedades) já saiu, para não repetir.
    pub avisou_limite_propriedades: bool,
    /// Cachê de placements do mundo, **sem** o deslocamento (por id do `IfcLocalPlacement`).
    pub placements: HashMap<u32, Transformacao>,
    /// Deslocamento do arquivo (zero até `calcular_deslocamento`).
    pub deslocamento: Deslocamento,
    /// De qual objeto veio o deslocamento (para o relatório).
    pub origem_do_deslocamento: &'static str,
    /// Altitude do `IfcSite` no mundo, em mm (informativo).
    pub altitude_do_site: Option<f64>,
    pub avisos: Vec<AvisoIfc>,
    /// GlobalId já usado como Id de um objeto, com o número do registro que o tomou. Quem tomou um
    /// GUID e depois vai para referência (ou é ignorado) o solta (`liberar_guid`), para que o
    /// objeto que o recebe na referência ganhe o mesmo Id sem IR004.
    pub guids_usados: HashMap<String, u32>,
    /// Os Ids dados a cada GlobalId, para as marcas do Revit (`marcas.rs`). Vazio sem `OpcoesDoRevit::marcar`.
    pub donos_do_guid: DonosDoGuid,
    pub contagens: BTreeMap<String, Contagem>,
    pub pendentes: Vec<PendenteDeReferencia>,
    /// Elementos já contados fora dos tipos lidos (vão ou preenchedor de outro tipo, com IR013), para
    /// não contar de novo como produto sem conversão (`ler_outros_produtos`).
    pub ja_contados: HashSet<u32>,
}

impl<'a> Contexto<'a> {
    /// Escaneia o texto e monta o índice. Falha só se o arquivo não tem cabeçalho ou dados (o que
    /// a leitura já recusou); o resto vira aviso.
    pub(super) fn novo(
        texto: &'a [u8],
        esquema: &'static str,
        opcoes: OpcoesConversao,
        controle: Controle<'a>,
    ) -> Result<Self, Erro> {
        let cabecalho = formato::ler_cabecalho(texto)?;
        let escaneio = escaneio::escanear(texto, cabecalho, &Opcoes::default(), &controle)?;
        let produtos = escaneio.produtos_com_representacao;
        let registros = escaneio.registros;
        let mut indice_registro = HashMap::with_capacity(registros.len());
        let mut por_tipo: HashMap<String, Vec<u32>> = HashMap::new();
        for (i, r) in registros.iter().enumerate() {
            // Um arquivo pode ter dezenas de milhões de registros: o tempo é conferido aqui também.
            if i % REGISTROS_ENTRE_CONFERENCIAS == 0 {
                controle.conferir()?;
            }
            indice_registro.insert(r.id, i);
            por_tipo
                .entry(r.tipo.to_ascii_uppercase())
                .or_default()
                .push(r.id);
        }
        let mut contagens = BTreeMap::new();
        for tipo in TIPOS_LIDOS {
            let lidos = por_tipo.get(*tipo).map_or(0, Vec::len);
            contagens.insert(
                (*tipo).to_string(),
                Contagem {
                    lidos,
                    ..Contagem::default()
                },
            );
        }
        Ok(Self {
            texto,
            esquema,
            produtos,
            dec: EntityDecoder::new(texto),
            opcoes,
            controle,
            registros,
            indice_registro,
            por_tipo,
            mm: 1.0,
            unidade: "METRE".to_string(),
            relacoes: Relacoes::default(),
            propriedades: HashMap::new(),
            conjuntos: HashMap::new(),
            propriedades_lidas: 0,
            avisou_limite_propriedades: false,
            placements: HashMap::new(),
            deslocamento: Deslocamento::default(),
            origem_do_deslocamento: "nenhuma",
            altitude_do_site: None,
            avisos: Vec::new(),
            guids_usados: HashMap::new(),
            donos_do_guid: HashMap::new(),
            contagens,
            pendentes: Vec::new(),
            ja_contados: HashSet::new(),
        })
    }

    /// Ids de um tipo (nome em maiúsculas), em ordem de arquivo.
    pub(super) fn ids_do_tipo(&self, tipo: &str) -> Vec<u32> {
        self.por_tipo.get(tipo).cloned().unwrap_or_default()
    }

    /// Confere o tempo máximo e o cancelamento (a conversão para entre elementos).
    pub(super) fn conferir_tempo(&self) -> Result<(), Erro> {
        self.controle.conferir()
    }

    /// Decodifica um registro pelo índice que a conversão já tem (`indice_registro`). `None` se ele
    /// não existe ou não pode ser lido.
    ///
    /// Não usa `decode_by_id` da ifc-lite: esse monta o índice do arquivo inteiro na primeira
    /// chamada (uma varredura que nenhuma conferência de tempo interrompe), e guarda em cachê toda
    /// entidade que decodifica, que cresce com o arquivo e só sai no fim. `decode_at_uncached` lê
    /// o registro pelo mesmo texto e não guarda nada.
    pub(super) fn decodificar(&self, id: u32) -> Option<DecodedEntity> {
        let r = self.registros.get(*self.indice_registro.get(&id)?)?;
        self.dec.decode_at_uncached(r.inicio, r.fim).ok()
    }

    /// Tamanho do texto de um registro, em bytes (zero se ele não existe).
    pub(super) fn tamanho_do_registro(&self, id: u32) -> usize {
        self.indice_registro
            .get(&id)
            .map_or(0, |&i| self.registros[i].fim - self.registros[i].inicio)
    }

    /// Tipo IFC de um registro, em maiúsculas.
    pub(super) fn tipo_de(&self, id: u32) -> Option<String> {
        self.indice_registro
            .get(&id)
            .map(|&i| self.registros[i].tipo.to_ascii_uppercase())
    }

    pub(super) fn aviso(
        &mut self,
        codigo: &'static str,
        global_id: Option<&str>,
        nome: Option<&str>,
        texto: impl Into<String>,
    ) {
        self.avisos.push(AvisoIfc {
            codigo,
            global_id: global_id.map(str::to_string),
            nome: nome.map(str::to_string),
            texto: texto.into(),
        });
    }

    pub(super) fn contar(&mut self, tipo: &str, desfecho: Desfecho) {
        let c = self.contagens.entry(tipo.to_string()).or_default();
        match desfecho {
            Desfecho::Nativo => c.nativos += 1,
            Desfecho::Referencia => c.para_referencia += 1,
            Desfecho::Ignorado => c.ignorados += 1,
        }
    }

    /// Conta um elemento que não estava em `TIPOS_LIDOS` (citado numa relação e de tipo que a
    /// conversão não lê): entra em `lidos` e no desfecho dele, para o invariante fechar.
    pub(super) fn contar_extra(&mut self, tipo: &str, desfecho: Desfecho) {
        self.contagens.entry(tipo.to_string()).or_default().lidos += 1;
        self.contar(tipo, desfecho);
    }

    /// Troca o desfecho de um elemento já contado (ex.: uma parede nativa que vira referência
    /// porque um vão dela não virou nativo). O total `lidos` não muda.
    pub(super) fn trocar_desfecho(&mut self, tipo: &str, de: Desfecho, para: Desfecho) {
        let c = self.contagens.entry(tipo.to_string()).or_default();
        match de {
            Desfecho::Nativo => c.nativos -= 1,
            Desfecho::Referencia => c.para_referencia -= 1,
            Desfecho::Ignorado => c.ignorados -= 1,
        }
        self.contar(tipo, para);
    }

    /// Lê a unidade de comprimento do `IfcUnitAssignment` do projeto (`IfcSIUnit` ou
    /// `IfcConversionBasedUnit` de `LENGTHUNIT`). Sem unidade: aviso IR001 e metro (padrão do IFC).
    pub(super) fn ler_unidade(&mut self) {
        self.mm = 1000.0;
        let projeto = self.ids_do_tipo("IFCPROJECT").first().copied();
        let atribuicao = projeto
            .and_then(|p| self.decodificar(p))
            .and_then(|e| e.get_ref(8));
        let unidades = atribuicao
            .and_then(|a| self.decodificar(a))
            .and_then(|e| e.get_refs(0))
            .unwrap_or_default();
        let mut comprimento_ilegivel = false;
        for u in unidades {
            let Some(e) = self.decodificar(u) else {
                continue;
            };
            if e.get(1).and_then(|v| v.as_enum()) != Some("LENGTHUNIT") {
                continue;
            }
            let achado = match self.tipo_de(u).as_deref() {
                Some("IFCSIUNIT") => self.fator_de_unidade_si(&e),
                Some("IFCCONVERSIONBASEDUNIT") => {
                    let nome = e.get_string(2).unwrap_or("").to_string();
                    self.fator_de_conversao(e.get_ref(3), 0).map(|f| (f, nome))
                }
                _ => None,
            };
            match achado {
                Some((fator_m, nome)) => {
                    self.mm = fator_m * 1000.0;
                    self.unidade = nome;
                    return;
                }
                None => comprimento_ilegivel = true,
            }
        }
        let texto = if comprimento_ilegivel {
            "unidade de comprimento ilegível (não é metro SI nem conversão para metro): usado o metro (padrão do IFC)"
        } else {
            "unidade de comprimento não declarada no arquivo: usado o metro (padrão do IFC)"
        };
        self.aviso("IR001", None, None, texto);
    }

    /// Metros por unidade de uma `IfcSIUnit` de comprimento que é METRE (com prefixo ou sem).
    /// `None` se a unidade não é o metro.
    fn fator_de_unidade_si(&self, e: &DecodedEntity) -> Option<(f64, String)> {
        if e.get(3).and_then(|v| v.as_enum()) != Some("METRE") {
            return None;
        }
        let prefixo = e.get(2).and_then(|v| v.as_enum());
        fator_do_prefixo(prefixo).map(|f| (f, format!("{}METRE", prefixo.unwrap_or(""))))
    }

    /// Metros por unidade de um `IfcMeasureWithUnit` (valor × unidade). A unidade é uma `IfcSIUnit`
    /// METRE, ou outra `IfcConversionBasedUnit` (pé sobre polegada, polegada sobre milímetro...),
    /// resolvida de forma recursiva e com limite de profundidade. Qualquer outra coisa: `None`.
    fn fator_de_conversao(&mut self, medida: Option<u32>, profundidade: u32) -> Option<f64> {
        if profundidade > PROFUNDIDADE_MAXIMA_UNIDADES {
            return None;
        }
        let medida = self.decodificar(medida?)?;
        let valor = medida.get(0)?.as_float()?;
        let unidade_id = medida.get_ref(1)?;
        let unidade = self.decodificar(unidade_id)?;
        let por_unidade = match self.tipo_de(unidade_id).as_deref() {
            Some("IFCSIUNIT") => self.fator_de_unidade_si(&unidade)?.0,
            Some("IFCCONVERSIONBASEDUNIT") => {
                if unidade.get(1).and_then(|v| v.as_enum()) != Some("LENGTHUNIT") {
                    return None;
                }
                self.fator_de_conversao(unidade.get_ref(3), profundidade + 1)?
            }
            _ => return None,
        };
        let fator = valor * por_unidade;
        (fator.is_finite() && fator > 0.0).then_some(fator)
    }

    /// Indexa as relações que a conversão usa. Cada uma é decodificada uma vez, com a conferência
    /// de tempo em cada uma (a thread para logo depois do prazo).
    pub(super) fn ler_relacoes(&mut self) -> Result<(), Erro> {
        let mut rel = Relacoes::default();
        for id in self.ids_do_tipo("IFCRELVOIDSELEMENT") {
            self.conferir_tempo()?;
            if let Some(e) = self.decodificar(id)
                && let (Some(parede), Some(abertura)) = (e.get_ref(4), e.get_ref(5))
            {
                rel.aberturas_da_parede
                    .entry(parede)
                    .or_default()
                    .push(abertura);
                match rel.parede_da_abertura.get(&abertura) {
                    None => {
                        rel.parede_da_abertura.insert(abertura, parede);
                    }
                    Some(&outra) if outra != parede => {
                        rel.vaos_citados_por_mais_de_uma_parede.insert(abertura);
                    }
                    Some(_) => {}
                }
            }
        }
        for id in self.ids_do_tipo("IFCRELFILLSELEMENT") {
            self.conferir_tempo()?;
            if let Some(e) = self.decodificar(id)
                && let (Some(abertura), Some(preenchedor)) = (e.get_ref(4), e.get_ref(5))
            {
                rel.preenchimentos
                    .entry(abertura)
                    .or_default()
                    .push(preenchedor);
                rel.abertura_do_preenchimento
                    .entry(preenchedor)
                    .or_insert(abertura);
            }
        }
        for id in self.ids_do_tipo("IFCRELCONTAINEDINSPATIALSTRUCTURE") {
            self.conferir_tempo()?;
            if let Some(e) = self.decodificar(id)
                && let Some(estrutura) = e.get_ref(5)
            {
                for el in e.get_refs(4).unwrap_or_default() {
                    rel.contido_em.entry(el).or_insert(estrutura);
                }
            }
        }
        for id in self.ids_do_tipo("IFCRELAGGREGATES") {
            self.conferir_tempo()?;
            if let Some(e) = self.decodificar(id)
                && let Some(pai) = e.get_ref(4)
            {
                for filho in e.get_refs(5).unwrap_or_default() {
                    rel.agregado_em.entry(filho).or_insert(pai);
                }
            }
        }
        for id in self.ids_do_tipo("IFCRELCOVERSSPACES") {
            self.conferir_tempo()?;
            if let Some(e) = self.decodificar(id)
                && let Some(espaco) = e.get_ref(4)
            {
                for cobertura in e.get_refs(5).unwrap_or_default() {
                    rel.cobre.entry(cobertura).or_default().push(espaco);
                }
            }
        }
        for id in self.ids_do_tipo("IFCRELASSOCIATESMATERIAL") {
            self.conferir_tempo()?;
            if let Some(e) = self.decodificar(id)
                && let Some(material) = e.get_ref(5)
            {
                let eixo = self.eixo_do_uso_das_camadas(material);
                for obj in e.get_refs(4).unwrap_or_default() {
                    rel.material.entry(obj).or_insert(material);
                    if let Some(eixo) = eixo {
                        rel.eixo_da_espessura.entry(obj).or_insert(eixo);
                    }
                }
            }
        }
        for id in self.ids_do_tipo("IFCRELDEFINESBYTYPE") {
            self.conferir_tempo()?;
            if let Some(e) = self.decodificar(id)
                && let Some(tipo) = e.get_ref(5)
            {
                for obj in e.get_refs(4).unwrap_or_default() {
                    rel.tipo_do_elemento.entry(obj).or_insert(tipo);
                }
            }
        }
        self.relacoes = rel;
        self.ler_propriedades()
    }

    /// O eixo da espessura que um `IfcMaterialLayerSetUsage` declara (`LayerSetDirection`: `AXIS1` é o
    /// X do placement do elemento, `AXIS2` é o Y). `None` se o material não é um uso, se a direção é
    /// outra (`AXIS3` é a de laje) ou se a opção está desligada.
    fn eixo_do_uso_das_camadas(&self, material: u32) -> Option<EixoLocal> {
        if !self.opcoes.revit.eixo_pela_espessura
            || self.tipo_de(material).as_deref() != Some("IFCMATERIALLAYERSETUSAGE")
        {
            return None;
        }
        let uso = self.decodificar(material)?;
        match uso.get(1)?.as_enum()?.to_ascii_uppercase().as_str() {
            "AXIS1" => Some(EixoLocal::X),
            "AXIS2" => Some(EixoLocal::Y),
            _ => None,
        }
    }

    /// Indexa os conjuntos de propriedades ligados aos elementos (`IfcRelDefinesByProperties`) por
    /// **referência**: cada objeto guarda os ids dos seus conjuntos, e cada conjunto é lido uma vez,
    /// só com as propriedades de `interessa`. Não copia o conjunto para cada objeto (o que dava
    /// objetos × propriedades em memória). Limites: `PROPRIEDADES_MAXIMAS_POR_CONJUNTO` por conjunto
    /// e `PROPRIEDADES_MAXIMAS_NO_ARQUIVO` no total; o que passa disso sai com aviso IR017.
    fn ler_propriedades(&mut self) -> Result<(), Erro> {
        let mut por_objeto: HashMap<u32, Vec<u32>> = HashMap::new();
        let mut conjuntos: HashMap<u32, Vec<PropriedadeLida>> = HashMap::new();
        for id in self.ids_do_tipo("IFCRELDEFINESBYPROPERTIES") {
            self.conferir_tempo()?;
            let Some(e) = self.decodificar(id) else {
                continue;
            };
            let (Some(conjunto_id), objetos) = (e.get_ref(5), e.get_refs(4).unwrap_or_default())
            else {
                continue;
            };
            if let std::collections::hash_map::Entry::Vacant(vaga) = conjuntos.entry(conjunto_id) {
                vaga.insert(self.ler_conjunto(conjunto_id)?);
            }
            for obj in objetos {
                por_objeto.entry(obj).or_default().push(conjunto_id);
            }
        }
        self.propriedades = por_objeto;
        self.conjuntos = conjuntos;
        Ok(())
    }

    /// As propriedades de um conjunto que a conversão lê, com os limites de
    /// `ler_propriedades`.
    fn ler_conjunto(&mut self, conjunto_id: u32) -> Result<Vec<PropriedadeLida>, Erro> {
        let mut lidas = Vec::new();
        let Some(conjunto) = self.decodificar(conjunto_id) else {
            return Ok(lidas);
        };
        let Some(nome_conjunto) = conjunto.get_string(2).map(str::to_string) else {
            return Ok(lidas);
        };
        let props = conjunto.get_refs(4).unwrap_or_default();
        for (indice, prop_id) in props.into_iter().enumerate() {
            self.conferir_tempo()?;
            if indice >= PROPRIEDADES_MAXIMAS_POR_CONJUNTO
                || self.propriedades_lidas >= PROPRIEDADES_MAXIMAS_NO_ARQUIVO
            {
                self.avisar_limite_de_propriedades(conjunto_id);
                break;
            }
            self.propriedades_lidas += 1;
            let Some(prop) = self.decodificar(prop_id) else {
                continue;
            };
            let Some(nome) = prop.get_string(0).map(str::to_string) else {
                continue;
            };
            if !interessa(&nome_conjunto, &nome) {
                continue;
            }
            let valor = match self.tipo_de(prop_id).as_deref() {
                Some("IFCPROPERTYSINGLEVALUE") => prop.get(2).and_then(|v| {
                    v.as_string()
                        .map(|s| Valor::Texto(s.to_string()))
                        .or_else(|| v.as_float().map(Valor::Numero))
                }),
                Some("IFCPROPERTYENUMERATEDVALUE") => prop
                    .get_list(2)
                    .and_then(|itens| itens.first())
                    .and_then(|v| v.as_string())
                    .map(|s| Valor::Texto(s.to_string())),
                _ => None,
            };
            if let Some(valor) = valor {
                lidas.push(PropriedadeLida {
                    conjunto: nome_conjunto.clone(),
                    nome,
                    valor,
                });
            }
        }
        Ok(lidas)
    }

    /// Aviso IR017, uma vez por arquivo, quando o limite de propriedades corta um conjunto.
    fn avisar_limite_de_propriedades(&mut self, conjunto_id: u32) {
        if self.avisou_limite_propriedades {
            return;
        }
        self.avisou_limite_propriedades = true;
        self.aviso(
            "IR017",
            None,
            None,
            format!(
                "conjunto de propriedades #{conjunto_id} passou do limite de leitura ({PROPRIEDADES_MAXIMAS_POR_CONJUNTO} por conjunto, {PROPRIEDADES_MAXIMAS_NO_ARQUIVO} no arquivo): o resto é ignorado"
            ),
        );
    }

    /// Valor de uma propriedade de um elemento, pelo conjunto e pelo nome.
    pub(super) fn propriedade(&self, id: u32, conjunto: &str, nome: &str) -> Option<&Valor> {
        // A primeira relação (na ordem do arquivo) que traz a propriedade vence.
        for pset in self.propriedades.get(&id)? {
            let lidas = self.conjuntos.get(pset)?;
            if let Some(p) = lidas
                .iter()
                .find(|p| p.conjunto == conjunto && p.nome == nome)
            {
                return Some(&p.valor);
            }
        }
        None
    }

    /// Texto de uma propriedade (`None` se não existe ou não é texto).
    pub(super) fn propriedade_texto(&self, id: u32, conjunto: &str, nome: &str) -> Option<&str> {
        match self.propriedade(id, conjunto, nome)? {
            Valor::Texto(s) => Some(s.as_str()),
            Valor::Numero(_) => None,
        }
    }

    /// Número de uma propriedade (medida de comprimento, em unidades do arquivo).
    pub(super) fn propriedade_numero(&self, id: u32, conjunto: &str, nome: &str) -> Option<f64> {
        match self.propriedade(id, conjunto, nome)? {
            Valor::Numero(n) => Some(*n),
            Valor::Texto(_) => None,
        }
    }

    /// Valor do atributo `Status` de qualquer conjunto `Pset_*Common` do elemento.
    /// Só conta `Pset_*Common` (o padrão IFC de fase), e a escolha é a primeira relação do
    /// arquivo, então o resultado não depende da ordem de um mapa.
    pub(super) fn status(&self, id: u32) -> Option<&str> {
        for pset in self.propriedades.get(&id)? {
            for p in self.conjuntos.get(pset)? {
                if p.nome == "Status"
                    && p.conjunto.starts_with("Pset_")
                    && p.conjunto.ends_with("Common")
                    && let Valor::Texto(s) = &p.valor
                {
                    return Some(s.as_str());
                }
            }
        }
        None
    }

    /// O Id do objeto a partir do GlobalId. Se o GUID é inválido ou repetido, o objeto entra com
    /// um Id determinístico pelo número do registro (`express`), com aviso IR004. O GUID fica
    /// com o `express` que o tomou (ver `liberar_guid`).
    pub(super) fn id_novo_ou_do_guid<T>(
        &mut self,
        express: u32,
        guid: &str,
        nome: Option<&str>,
    ) -> Id<T> {
        let de_registro =
            || id_deterministico::<T>(&format!("{}#{express}", std::any::type_name::<T>()));
        let id = match id_do_guid::<T>(guid) {
            Some(id) => match self.guids_usados.entry(guid.to_string()) {
                Entry::Vacant(vaga) => {
                    vaga.insert(express);
                    id
                }
                Entry::Occupied(_) => {
                    self.aviso(
                        "IR004",
                        Some(guid),
                        nome,
                        "GlobalId repetido no arquivo: o objeto entrou com um identificador novo",
                    );
                    de_registro()
                }
            },
            None => {
                self.aviso(
                    "IR004",
                    Some(guid),
                    nome,
                    "GlobalId inválido: o objeto entrou com um identificador novo",
                );
                de_registro()
            }
        };
        self.anotar_dono(guid, id, nome, false);
        id
    }

    /// Anota que o GlobalId `guid` leva ao objeto `id`, para as marcas do Revit. `pelo_vao`: ver [`DonoDoGuid`].
    pub(super) fn anotar_dono<T>(
        &mut self,
        guid: &str,
        id: Id<T>,
        nome: Option<&str>,
        pelo_vao: bool,
    ) {
        if self.opcoes.revit.marcar {
            self.donos_do_guid
                .entry(guid.to_string())
                .or_default()
                .push(DonoDoGuid {
                    id: id.uuid(),
                    nome: nome.map(str::to_string),
                    pelo_vao,
                });
        }
    }

    /// Solta o GlobalId que o registro `express` tomou em `id_novo_ou_do_guid`. Usado quando o
    /// objeto vai para referência (ou some) e outro objeto do mesmo GUID vai ganhar o Id dele, como
    /// a parede rebaixada e a porta do vão que ela tinha. Só solta se o próprio `express` for o dono:
    /// um GUID repetido de verdade continua com o primeiro que o tomou.
    pub(super) fn liberar_guid(&mut self, guid: &str, express: u32) {
        if self.guids_usados.get(guid) == Some(&express) {
            self.guids_usados.remove(guid);
        }
    }

    /// Placement do mundo de um `IfcLocalPlacement`, em mm, **já deslocado** (ver `Deslocamento`).
    /// Toda medida de obra do conversor passa por aqui, então todas ficam no mesmo referencial.
    pub(super) fn placement_do_mundo(
        &mut self,
        id: u32,
    ) -> Result<Transformacao, MotivoReferencia> {
        let bruto = self.placement_bruto(id)?;
        Ok(self.deslocamento.trasladar(bruto))
    }

    /// Placement do mundo do arquivo, em mm, sem o deslocamento. Percorre a cadeia de pais até o
    /// primeiro sem pai (com cachê), com o limite de profundidade e a conferência de ciclo. A
    /// origem resultante passa do limite de sanidade (`LIMITE_DE_SANIDADE_MM`, 1e12 mm) é recusada.
    pub(super) fn placement_bruto(&mut self, id: u32) -> Result<Transformacao, MotivoReferencia> {
        let mut cadeia: Vec<(u32, Transformacao)> = Vec::new();
        let mut visitados: HashSet<u32> = HashSet::new();
        let mut atual = Some(id);
        let base = loop {
            let Some(a) = atual else {
                break Transformacao::IDENTIDADE;
            };
            if let Some(t) = self.placements.get(&a) {
                break *t;
            }
            if cadeia.len() as u32 >= self.opcoes.profundidade_maxima_placement {
                return Err(MotivoReferencia::PlacementProfundo);
            }
            if !visitados.insert(a) {
                return Err(MotivoReferencia::PlacementCiclico);
            }
            if self.tipo_de(a).as_deref() != Some("IFCLOCALPLACEMENT") {
                return Err(MotivoReferencia::PlacementAusente);
            }
            let e = self
                .decodificar(a)
                .ok_or(MotivoReferencia::PlacementAusente)?;
            let local_id = e.get_ref(1).ok_or(MotivoReferencia::PlacementAusente)?;
            let local = self.eixos_de_placement(local_id)?;
            cadeia.push((a, local));
            atual = e.get_ref(0);
        };
        let mut mundo = base;
        for (a, local) in cadeia.iter().rev() {
            mundo = mundo.compor(local);
            if !mundo.finita() {
                return Err(MotivoReferencia::ValorNaoFinito);
            }
            self.placements.insert(*a, mundo);
        }
        if mundo
            .t
            .iter()
            .any(|v| v.abs() > super::geom::LIMITE_DE_SANIDADE_MM)
        {
            return Err(MotivoReferencia::CoordenadaForaDoLimite);
        }
        Ok(mundo)
    }

    /// Escolhe a origem do deslocamento e o calcula. A origem é o `IfcBuilding` (o edifício), senão
    /// o `IfcSite`, senão o primeiro `IfcBuildingStorey`, todos com o placement no mundo. Se o
    /// escolhido não serve (origem não finita ou fora do limite de sanidade), aviso IR015 e sem
    /// deslocamento. Chamado uma vez, depois de `ler_unidade` e antes de qualquer geometria.
    ///
    /// Sem `IfcBuilding` nem `IfcSite`, o zero vertical é o zero do edifício que o pavimento declara:
    /// a cota do placement menos o atributo `Elevation` dele (sem `Elevation`, zero). Assim o primeiro
    /// pavimento do arquivo (pode ser o subsolo, com Elevation -3000) não vira zero e deixa os outros
    /// deslocados; e a elevação dele sai como o arquivo diz.
    pub(super) fn calcular_deslocamento(&mut self) {
        if let Some(site) = self.ids_do_tipo("IFCSITE").first().copied()
            && let Ok(t) = self.placement_bruto_do_produto(site)
        {
            self.altitude_do_site = Some(t.t[2]);
        }
        let escolhas: [(&str, &'static str); 3] = [
            ("IFCBUILDING", "IfcBuilding"),
            ("IFCSITE", "IfcSite"),
            ("IFCBUILDINGSTOREY", "IfcBuildingStorey"),
        ];
        for (tipo, nome) in escolhas {
            let Some(produto) = self.ids_do_tipo(tipo).first().copied() else {
                continue;
            };
            let Some(e) = self.decodificar(produto) else {
                continue;
            };
            let Some(placement) = e.get_ref(5) else {
                continue;
            };
            // Elevação declarada do pavimento (atributo 9), em mm: só o pavimento usa.
            let elevacao_declarada = e.get_float(9).map(|v| v * self.mm);
            match self.placement_bruto(placement) {
                Ok(t) => match Deslocamento::da_origem(t.t) {
                    Some(mut d) => {
                        if nome == "IfcBuildingStorey" {
                            d.z = match elevacao_declarada {
                                Some(e) if e.is_finite() => t.t[2] - e,
                                _ => 0.0,
                            };
                        }
                        self.deslocamento = d;
                        self.origem_do_deslocamento = nome;
                    }
                    None => self.aviso(
                        "IR015",
                        None,
                        None,
                        format!("origem do {nome} fora do limite de sanidade: sem deslocamento"),
                    ),
                },
                Err(motivo) => self.aviso(
                    "IR015",
                    None,
                    None,
                    format!("origem do {nome} não serve ({motivo}): sem deslocamento"),
                ),
            }
            return;
        }
    }

    /// Placement de um produto (qualquer entidade com o atributo 5 = `ObjectPlacement`), sem o
    /// deslocamento.
    fn placement_bruto_do_produto(
        &mut self,
        produto: u32,
    ) -> Result<Transformacao, MotivoReferencia> {
        let placement = self
            .decodificar(produto)
            .and_then(|e| e.get_ref(5))
            .ok_or(MotivoReferencia::PlacementAusente)?;
        self.placement_bruto(placement)
    }

    /// Placement local (`IfcAxis2Placement3D`, ou 2D, que vale no plano XY).
    pub(super) fn eixos_de_placement(
        &mut self,
        id: u32,
    ) -> Result<Transformacao, MotivoReferencia> {
        match self.tipo_de(id).as_deref() {
            Some("IFCAXIS2PLACEMENT3D") => self.eixos_3d(id),
            Some("IFCAXIS2PLACEMENT2D") => self.eixos_2d(id),
            Some(outro) => Err(MotivoReferencia::GeometriaNaoSuportada(outro.to_string())),
            None => Err(MotivoReferencia::PlacementAusente),
        }
    }

    pub(super) fn eixos_3d(&mut self, id: u32) -> Result<Transformacao, MotivoReferencia> {
        let e = self
            .decodificar(id)
            .ok_or(MotivoReferencia::PlacementAusente)?;
        let origem = match e.get_ref(0) {
            Some(p) => self.ponto_3d(p),
            None => Some([0.0; 3]),
        }
        .ok_or(MotivoReferencia::ValorNaoFinito)?;
        let eixo_z = match e.get_ref(1) {
            Some(d) => Some(self.direcao(d).ok_or(MotivoReferencia::ValorNaoFinito)?),
            None => None,
        };
        let ref_x = match e.get_ref(2) {
            Some(d) => Some(self.direcao(d).ok_or(MotivoReferencia::ValorNaoFinito)?),
            None => None,
        };
        de_eixos_3d(origem, eixo_z, ref_x).ok_or(MotivoReferencia::ValorNaoFinito)
    }

    pub(super) fn eixos_2d(&mut self, id: u32) -> Result<Transformacao, MotivoReferencia> {
        let e = self
            .decodificar(id)
            .ok_or(MotivoReferencia::PlacementAusente)?;
        let origem = match e.get_ref(0) {
            Some(p) => self.ponto_2d(p),
            None => Some([0.0; 2]),
        }
        .ok_or(MotivoReferencia::ValorNaoFinito)?;
        let ref_x = match e.get_ref(1) {
            Some(d) => Some(self.direcao_2d(d).ok_or(MotivoReferencia::ValorNaoFinito)?),
            None => None,
        };
        de_eixos_2d(origem, ref_x).ok_or(MotivoReferencia::ValorNaoFinito)
    }

    /// Coordenadas de um `IfcCartesianPoint` 2D, em mm.
    pub(super) fn ponto_2d(&mut self, id: u32) -> Option<[f64; 2]> {
        let c = self.coordenadas(id)?;
        let (x, y) = (c.first()?, c.get(1)?);
        let p = [x * self.mm, y * self.mm];
        p.iter().all(|v| v.is_finite()).then_some(p)
    }

    /// Coordenadas de um `IfcCartesianPoint` 3D (ou 2D, com Z zero), em mm.
    pub(super) fn ponto_3d(&mut self, id: u32) -> Option<[f64; 3]> {
        let c = self.coordenadas(id)?;
        let x = c.first()? * self.mm;
        let y = c.get(1)? * self.mm;
        let z = c.get(2).copied().unwrap_or(0.0) * self.mm;
        let p = [x, y, z];
        p.iter().all(|v| v.is_finite()).then_some(p)
    }

    /// Direção (`IfcDirection`) 3D, sem unidade. Não é normalizada aqui.
    pub(super) fn direcao(&mut self, id: u32) -> Option<[f64; 3]> {
        let c = self.coordenadas(id)?;
        let p = [*c.first()?, *c.get(1)?, c.get(2).copied().unwrap_or(0.0)];
        p.iter().all(|v| v.is_finite()).then_some(p)
    }

    /// Direção 2D (`IfcDirection` de duas coordenadas).
    pub(super) fn direcao_2d(&mut self, id: u32) -> Option<[f64; 2]> {
        let c = self.coordenadas(id)?;
        let p = [*c.first()?, *c.get(1)?];
        p.iter().all(|v| v.is_finite()).then_some(p)
    }

    /// Lista de números do atributo `0` de um `IfcCartesianPoint` ou `IfcDirection`.
    fn coordenadas(&mut self, id: u32) -> Option<Vec<f64>> {
        let e = self.decodificar(id)?;
        let lista = e.get_list(0)?;
        Some(lista.iter().filter_map(|v| v.as_float()).collect())
    }
}

/// Como um elemento terminou: nativo, para referência ou ignorado (com aviso).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Desfecho {
    Nativo,
    Referencia,
    Ignorado,
}
