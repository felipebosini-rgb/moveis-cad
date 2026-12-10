//! Contexto da conversão: o decodificador, o índice do arquivo (tipos, relações e propriedades,
//! indexados uma vez), a unidade de comprimento e os cachês de placement.
//!
//! Nada aqui varre o arquivo por elemento: cada relação é decodificada uma vez, e os mapas que
//! ela alimenta (`Relacoes`, `propriedades`) são consultados por id.

use std::collections::{BTreeMap, HashMap, HashSet};

use ifc_lite_core::{DecodedEntity, EntityDecoder};

use super::geom::{Transformacao, de_eixos_2d, de_eixos_3d};
use super::guid::{id_deterministico, id_do_guid};
use super::tipos::{AvisoIfc, Contagem, MotivoReferencia, OpcoesConversao, PendenteDeReferencia};
use crate::Controle;
use crate::erro::Erro;
use crate::escaneio::{self, Registro};
use crate::formato;
use crate::opcoes::Opcoes;
use modelo::Id;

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
}

/// Valor de uma propriedade (de um conjunto `IfcPropertySet`).
#[derive(Debug, Clone, PartialEq)]
pub(super) enum Valor {
    Texto(String),
    Numero(f64),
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

/// Tipos lidos pela conversão (os que aparecem nas contagens, mesmo com zero).
pub(super) const TIPOS_LIDOS: &[&str] = &[
    "IFCBUILDINGSTOREY",
    "IFCWALL",
    "IFCWALLSTANDARDCASE",
    "IFCOPENINGELEMENT",
    "IFCDOOR",
    "IFCWINDOW",
    "IFCSPACE",
    "IFCCOVERING",
];

/// Contexto de uma conversão. Vive dentro da thread de conversão.
pub(super) struct Contexto<'a> {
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
    /// Propriedades por elemento: `"Conjunto/Propriedade"` → valor (a primeira vence).
    pub propriedades: HashMap<u32, HashMap<String, Valor>>,
    /// Cachê de placements do mundo (por id do `IfcLocalPlacement`).
    pub placements: HashMap<u32, Transformacao>,
    pub avisos: Vec<AvisoIfc>,
    pub guids_usados: HashSet<String>,
    pub contagens: BTreeMap<String, Contagem>,
    pub pendentes: Vec<PendenteDeReferencia>,
}

impl<'a> Contexto<'a> {
    /// Escaneia o texto e monta o índice. Falha só se o arquivo não tem cabeçalho ou dados (o que
    /// a leitura já recusou); o resto vira aviso.
    pub(super) fn novo(
        texto: &'a [u8],
        opcoes: OpcoesConversao,
        controle: Controle<'a>,
    ) -> Result<Self, Erro> {
        let cabecalho = formato::ler_cabecalho(texto)?;
        let escaneio = escaneio::escanear(texto, cabecalho, &Opcoes::default(), &controle)?;
        let registros = escaneio.registros;
        let mut indice_registro = HashMap::with_capacity(registros.len());
        let mut por_tipo: HashMap<String, Vec<u32>> = HashMap::new();
        for (i, r) in registros.iter().enumerate() {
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
            placements: HashMap::new(),
            avisos: Vec::new(),
            guids_usados: HashSet::new(),
            contagens,
            pendentes: Vec::new(),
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

    /// Decodifica um registro. `None` se ele não existe ou não pode ser lido.
    pub(super) fn decodificar(&mut self, id: u32) -> Option<DecodedEntity> {
        self.dec.decode_by_id(id).ok()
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
        for u in unidades {
            let Some(e) = self.decodificar(u) else {
                continue;
            };
            if e.get(1).and_then(|v| v.as_enum()) != Some("LENGTHUNIT") {
                continue;
            }
            let achado = match self.tipo_de(u).as_deref() {
                Some("IFCSIUNIT") => {
                    let prefixo = e.get(2).and_then(|v| v.as_enum());
                    fator_do_prefixo(prefixo).map(|f| {
                        let nome = format!("{}METRE", prefixo.unwrap_or(""));
                        (f, nome)
                    })
                }
                Some("IFCCONVERSIONBASEDUNIT") => {
                    let nome = e.get_string(2).unwrap_or("").to_string();
                    self.fator_de_conversao(e.get_ref(3)).map(|f| (f, nome))
                }
                _ => None,
            };
            if let Some((fator_m, nome)) = achado {
                self.mm = fator_m * 1000.0;
                self.unidade = nome;
                return;
            }
        }
        self.aviso(
            "IR001",
            None,
            None,
            "unidade de comprimento não declarada no arquivo: usado o metro (padrão do IFC)",
        );
    }

    /// Metros por unidade de uma `IfcConversionBasedUnit` (`IfcMeasureWithUnit`: valor × unidade
    /// SI do arquivo).
    fn fator_de_conversao(&mut self, medida: Option<u32>) -> Option<f64> {
        let medida = self.decodificar(medida?)?;
        let valor = medida.get(0)?.as_float()?;
        let unidade = self.decodificar(medida.get_ref(1)?)?;
        let prefixo = unidade.get(2).and_then(|v| v.as_enum());
        let fator = valor * fator_do_prefixo(prefixo)?;
        (fator.is_finite() && fator > 0.0).then_some(fator)
    }

    /// Indexa as relações que a conversão usa. Cada uma é decodificada uma vez.
    pub(super) fn ler_relacoes(&mut self) {
        let mut rel = Relacoes::default();
        for id in self.ids_do_tipo("IFCRELVOIDSELEMENT") {
            if let Some(e) = self.decodificar(id)
                && let (Some(parede), Some(abertura)) = (e.get_ref(4), e.get_ref(5))
            {
                rel.aberturas_da_parede
                    .entry(parede)
                    .or_default()
                    .push(abertura);
                rel.parede_da_abertura.entry(abertura).or_insert(parede);
            }
        }
        for id in self.ids_do_tipo("IFCRELFILLSELEMENT") {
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
            if let Some(e) = self.decodificar(id)
                && let Some(estrutura) = e.get_ref(5)
            {
                for el in e.get_refs(4).unwrap_or_default() {
                    rel.contido_em.entry(el).or_insert(estrutura);
                }
            }
        }
        for id in self.ids_do_tipo("IFCRELAGGREGATES") {
            if let Some(e) = self.decodificar(id)
                && let Some(pai) = e.get_ref(4)
            {
                for filho in e.get_refs(5).unwrap_or_default() {
                    rel.agregado_em.entry(filho).or_insert(pai);
                }
            }
        }
        for id in self.ids_do_tipo("IFCRELCOVERSSPACES") {
            if let Some(e) = self.decodificar(id)
                && let Some(espaco) = e.get_ref(4)
            {
                for cobertura in e.get_refs(5).unwrap_or_default() {
                    rel.cobre.entry(cobertura).or_default().push(espaco);
                }
            }
        }
        for id in self.ids_do_tipo("IFCRELASSOCIATESMATERIAL") {
            if let Some(e) = self.decodificar(id)
                && let Some(material) = e.get_ref(5)
            {
                for obj in e.get_refs(4).unwrap_or_default() {
                    rel.material.entry(obj).or_insert(material);
                }
            }
        }
        self.relacoes = rel;
        self.ler_propriedades();
    }

    /// Lê os conjuntos de propriedades ligados aos elementos (`IfcRelDefinesByProperties`).
    fn ler_propriedades(&mut self) {
        let mut mapa: HashMap<u32, HashMap<String, Valor>> = HashMap::new();
        for id in self.ids_do_tipo("IFCRELDEFINESBYPROPERTIES") {
            let Some(e) = self.decodificar(id) else {
                continue;
            };
            let (Some(conjunto_id), objetos) = (e.get_ref(5), e.get_refs(4).unwrap_or_default())
            else {
                continue;
            };
            let Some(conjunto) = self.decodificar(conjunto_id) else {
                continue;
            };
            let Some(nome_conjunto) = conjunto.get_string(2).map(str::to_string) else {
                continue;
            };
            let mut props: Vec<(String, Valor)> = Vec::new();
            for prop_id in conjunto.get_refs(4).unwrap_or_default() {
                let Some(prop) = self.decodificar(prop_id) else {
                    continue;
                };
                let Some(nome) = prop.get_string(0).map(str::to_string) else {
                    continue;
                };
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
                    props.push((format!("{nome_conjunto}/{nome}"), valor));
                }
            }
            for obj in objetos {
                let entrada = mapa.entry(obj).or_default();
                for (chave, valor) in &props {
                    entrada
                        .entry(chave.clone())
                        .or_insert_with(|| valor.clone());
                }
            }
        }
        self.propriedades = mapa;
    }

    /// Valor de uma propriedade de um elemento, pelo conjunto e pelo nome.
    pub(super) fn propriedade(&self, id: u32, conjunto: &str, nome: &str) -> Option<&Valor> {
        self.propriedades
            .get(&id)?
            .get(&format!("{conjunto}/{nome}"))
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
    pub(super) fn status(&self, id: u32) -> Option<&str> {
        let mapa = self.propriedades.get(&id)?;
        mapa.iter().find_map(|(chave, valor)| {
            if chave.ends_with("/Status") {
                match valor {
                    Valor::Texto(s) => Some(s.as_str()),
                    Valor::Numero(_) => None,
                }
            } else {
                None
            }
        })
    }

    /// O Id do objeto a partir do GlobalId. Se o GUID é inválido ou repetido, o objeto entra com
    /// um Id determinístico pelo número do registro (`express`), com aviso IR004.
    pub(super) fn id_novo_ou_do_guid<T>(
        &mut self,
        express: u32,
        guid: &str,
        nome: Option<&str>,
    ) -> Id<T> {
        let de_registro =
            || id_deterministico::<T>(&format!("{}#{express}", std::any::type_name::<T>()));
        match id_do_guid::<T>(guid) {
            Some(id) => {
                if self.guids_usados.insert(guid.to_string()) {
                    id
                } else {
                    self.aviso(
                        "IR004",
                        Some(guid),
                        nome,
                        "GlobalId repetido no arquivo: o objeto entrou com um identificador novo",
                    );
                    de_registro()
                }
            }
            None => {
                self.aviso(
                    "IR004",
                    Some(guid),
                    nome,
                    "GlobalId inválido: o objeto entrou com um identificador novo",
                );
                de_registro()
            }
        }
    }

    /// Placement do mundo de um `IfcLocalPlacement`, em mm. Percorre a cadeia de pais até o
    /// primeiro sem pai (com cachê), com o limite de profundidade e a conferência de ciclo.
    pub(super) fn placement_do_mundo(
        &mut self,
        id: u32,
    ) -> Result<Transformacao, MotivoReferencia> {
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
        Ok(mundo)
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
