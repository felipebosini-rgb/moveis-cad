//! Paredes e aberturas: `IfcWall` (e `IfcWallStandardCase`) vira `Parede`, e `IfcOpeningElement`
//! com seu preenchimento (`IfcDoor`, `IfcWindow` ou nada) vira `Abertura`.
//!
//! **Parede nativa** só quando: o placement é vertical; o corpo é um único `IfcExtrudedAreaSolid`
//! de um retângulo alinhado ao X do placement, com extrusão vertical; não há booleano nem item
//! mapeado; a base está no piso do pavimento (1 mm); comprimento, espessura e altura são positivos.
//!
//! **Eixo e lado**: o eixo é a linha X do placement (a origem do placement) quando ela coincide com
//! uma face ou com a linha do meio do retângulo; senão, a linha do meio (lado `Centro`). O lado é
//! medido ao longo da normal à esquerda do sentido início→fim, como em `EixoDeParede::faixa`.

use std::collections::{HashMap, HashSet};

use ifc_lite_core::DecodedEntity;
use modelo::{Abertura, Fase, Id, LadoReferencia, Parede, PontoPlanta, TipoAbertura};

use super::contexto::{Contexto, Desfecho};
use super::forma::{Extrusao, cota_no_mundo, retangulo_alinhado};
use super::geom::{
    TOLERANCIA_ANGULAR, TOLERANCIA_ELEVACAO_MM, TOLERANCIA_MM, Transformacao, e_vertical_unitario,
    proximo, unitario,
};
use super::niveis::NivelLido;
use super::tipos::{MotivoReferencia, PendenteDeReferencia};
use crate::erro::Erro;

/// Geometria de uma parede nativa, em mm, no mundo do arquivo.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct ParedeGeo {
    /// Início do eixo (plano, mm).
    pub inicio: [f64; 2],
    /// Fim do eixo (plano, mm).
    pub fim: [f64; 2],
    /// Vetor unitário de início para fim.
    pub u: [f64; 2],
    pub comprimento: f64,
    pub espessura: f64,
    pub altura: f64,
    /// Faces da parede, medidas ao longo da normal à esquerda a partir do início (`lo <= hi`).
    pub lo: f64,
    pub hi: f64,
    /// Cota (Z do mundo) da base da parede.
    pub base_z: f64,
    pub lado: LadoReferencia,
}

/// Uma parede nativa, pronta para virar `Parede` (falta só o ambiente).
#[derive(Debug, Clone)]
pub(super) struct ParedeLida {
    pub express: u32,
    pub id: Id<Parede>,
    /// Pavimento (índice em `Contexto` niveis).
    pub nivel: usize,
    pub geo: ParedeGeo,
    pub fase: Fase,
    /// Nome do ambiente que o arquivo pede (conjunto `Axiordos`, `Ambiente`), se houver.
    pub ambiente_nome: Option<String>,
}

/// Uma abertura nativa.
#[derive(Debug, Clone, PartialEq)]
pub(super) struct AberturaLida {
    pub express: u32,
    pub id: Id<Abertura>,
    pub parede: Id<Parede>,
    pub tipo: TipoAbertura,
    pub posicao: f64,
    pub largura: f64,
    pub altura: f64,
    pub peitoril: f64,
    pub fase: Fase,
}

/// Tolerância de posição (início, fim, peitoril) das aberturas dentro da parede, em mm.
const TOLERANCIA_ABERTURA_MM: f64 = TOLERANCIA_MM;

/// Plano (x, y) de um ponto local, depois de levado pelo placement.
pub(super) fn plano(m: &Transformacao, p: [f64; 3]) -> [f64; 2] {
    let q = m.aplicar(p);
    [q[0], q[1]]
}

/// Se todas as coordenadas são finitas e cabem no limite do modelo (`COORDENADA_MAXIMA`).
pub(super) fn dentro_do_limite(pontos: &[[f64; 2]]) -> bool {
    pontos
        .iter()
        .flatten()
        .all(|v| v.is_finite() && v.abs() <= modelo::COORDENADA_MAXIMA)
}

/// O lado de referência para uma faixa de faces (`lo`, `hi`) em torno de um eixo de espessura
/// `e`. `None` se a faixa não é um dos três casos (não deveria acontecer com o eixo escolhido).
pub(super) fn lado_do_eixo(lo: f64, hi: f64, e: f64) -> Option<LadoReferencia> {
    if proximo(lo, -e) && proximo(hi, 0.0) {
        Some(LadoReferencia::Esquerdo)
    } else if proximo(lo, 0.0) && proximo(hi, e) {
        Some(LadoReferencia::Direito)
    } else if proximo(lo, -e / 2.0) && proximo(hi, e / 2.0) {
        Some(LadoReferencia::Centro)
    } else {
        None
    }
}

impl Contexto<'_> {
    /// Geometria da parede nativa, ou o motivo de ela ficar para referência. Devolve também o
    /// placement do mundo (para conferir o eixo da representação `Axis`).
    pub(super) fn ler_geometria_da_parede(
        &mut self,
        e: &DecodedEntity,
        cota_do_nivel: f64,
    ) -> Result<(ParedeGeo, Transformacao), MotivoReferencia> {
        let placement_id = e.get_ref(5).ok_or(MotivoReferencia::PlacementAusente)?;
        let m = self.placement_do_mundo(placement_id)?;
        if !m.e_vertical() {
            return Err(MotivoReferencia::PlacementInclinado);
        }
        let item = self.item_do_corpo(e)?;
        let extrusao = self.extrusao(item)?;
        let r = retangulo_alinhado(&extrusao.pontos)?;
        let comprimento = r.x1 - r.x0;
        let espessura = r.y1 - r.y0;
        let altura = extrusao.profundidade;
        if !(comprimento > 0.0 && espessura > 0.0 && altura > 0.0) {
            return Err(MotivoReferencia::DimensaoNula);
        }
        let base_z = cota_no_mundo(&m, extrusao.z).min(cota_no_mundo(&m, extrusao.z_topo()));
        if (base_z - cota_do_nivel).abs() > TOLERANCIA_ELEVACAO_MM {
            return Err(MotivoReferencia::BaseForaDoPisoDoNivel);
        }
        // Eixo: a linha X do placement, se ela casa com uma face ou com o meio; senão, o meio.
        let sigma = m.r[2][2];
        let meio = (r.y0 + r.y1) / 2.0;
        let a = if [r.y0, r.y1, meio].iter().any(|v| v.abs() <= TOLERANCIA_MM) {
            0.0
        } else {
            meio
        };
        let f0 = sigma * (r.y0 - a);
        let f1 = sigma * (r.y1 - a);
        let (lo, hi) = (f0.min(f1), f0.max(f1));
        let lado = lado_do_eixo(lo, hi, espessura).ok_or(MotivoReferencia::EixoNaoIdentificado)?;
        let inicio = plano(&m, [r.x0, a, 0.0]);
        let fim = plano(&m, [r.x1, a, 0.0]);
        if !dentro_do_limite(&[inicio, fim]) {
            return Err(MotivoReferencia::CoordenadaForaDoLimite);
        }
        let u = unitario([fim[0] - inicio[0], fim[1] - inicio[1], 0.0])
            .ok_or(MotivoReferencia::DimensaoNula)?;
        Ok((
            ParedeGeo {
                inicio,
                fim,
                u: [u[0], u[1]],
                comprimento,
                espessura,
                altura,
                lo,
                hi,
                base_z,
                lado,
            },
            m,
        ))
    }

    /// Confere o eixo da representação `Axis` (uma polilinha de dois pontos) com o eixo lido. `None`
    /// se o elemento não tem essa representação; `Some(false)` se discorda.
    pub(super) fn confere_eixo_axis(
        &mut self,
        e: &DecodedEntity,
        m: &Transformacao,
        geo: &ParedeGeo,
    ) -> Option<bool> {
        let itens = self.itens_da_representacao(e, "Axis").ok()??;
        let curva = *itens.first()?;
        if self.tipo_de(curva).as_deref() != Some("IFCPOLYLINE") {
            return None;
        }
        let polilinha = self.decodificar(curva)?;
        let ids = polilinha.get_refs(0)?;
        if ids.len() != 2 {
            return None;
        }
        let a = self.ponto_2d(ids[0])?;
        let b = self.ponto_2d(ids[1])?;
        let (pa, pb) = (plano(m, [a[0], a[1], 0.0]), plano(m, [b[0], b[1], 0.0]));
        let direto = |p: [f64; 2], q: [f64; 2]| {
            (p[0] - q[0]).abs() <= TOLERANCIA_MM && (p[1] - q[1]).abs() <= TOLERANCIA_MM
        };
        Some(
            (direto(pa, geo.inicio) && direto(pb, geo.fim))
                || (direto(pa, geo.fim) && direto(pb, geo.inicio)),
        )
    }

    /// Geometria de uma abertura dentro de uma parede nativa: posição, largura, altura e peitoril.
    /// `Err` com `AberturaSaiDaParede` quando ela passa do vão.
    pub(super) fn ler_geometria_da_abertura(
        &mut self,
        e: &DecodedEntity,
        parede: &ParedeGeo,
    ) -> Result<(f64, f64, f64, f64), MotivoReferencia> {
        let placement_id = e.get_ref(5).ok_or(MotivoReferencia::PlacementAusente)?;
        let m = self.placement_do_mundo(placement_id)?;
        let item = self.item_do_corpo(e)?;
        let extrusao = self.extrusao_livre(item)?;
        let dir_mundo = m.girar(extrusao.direcao);
        if !e_vertical_unitario(dir_mundo) {
            // Extrusão ao longo da espessura (normal da parede, como o Revit grava os vãos): a
            // planta do vão sai do perfil no plano (s, z) da parede. Qualquer outra direção é
            // inclinada.
            let ao_longo_da_espessura = dir_mundo[2].abs() <= TOLERANCIA_ANGULAR
                && (dir_mundo[0] * parede.u[0] + dir_mundo[1] * parede.u[1]).abs()
                    <= TOLERANCIA_ANGULAR;
            if ao_longo_da_espessura {
                return vao_na_espessura(&m, &extrusao, parede);
            }
            return Err(MotivoReferencia::ExtrusaoInclinada);
        }
        if !m.e_vertical() {
            return Err(MotivoReferencia::PlacementInclinado);
        }
        if !e_vertical_unitario(extrusao.normal_do_perfil) {
            return Err(MotivoReferencia::PlanoDoPerfilInclinado);
        }
        let r = retangulo_alinhado(&extrusao.pontos)?;
        // Cantos da planta da abertura, no sistema (s, n) da parede: s ao longo do eixo a partir do
        // início, n ao longo da normal à esquerda.
        let nl = [-parede.u[1], parede.u[0]];
        let cantos = [(r.x0, r.y0), (r.x1, r.y0), (r.x1, r.y1), (r.x0, r.y1)];
        let mut sn: Vec<(f64, f64)> = Vec::with_capacity(4);
        for (x, y) in cantos {
            let p = plano(&m, [x, y, 0.0]);
            let d = [p[0] - parede.inicio[0], p[1] - parede.inicio[1]];
            sn.push((
                d[0] * parede.u[0] + d[1] * parede.u[1],
                d[0] * nl[0] + d[1] * nl[1],
            ));
        }
        let s0 = sn.iter().map(|c| c.0).fold(f64::INFINITY, f64::min);
        let s1 = sn.iter().map(|c| c.0).fold(f64::NEG_INFINITY, f64::max);
        let n0 = sn.iter().map(|c| c.1).fold(f64::INFINITY, f64::min);
        let n1 = sn.iter().map(|c| c.1).fold(f64::NEG_INFINITY, f64::max);
        let mut ocupados = [false; 4];
        for (s, n) in &sn {
            let cs = if proximo(*s, s0) {
                0
            } else if proximo(*s, s1) {
                1
            } else {
                return Err(MotivoReferencia::AberturaNaoAlinhada);
            };
            let cn = if proximo(*n, n0) {
                0
            } else if proximo(*n, n1) {
                1
            } else {
                return Err(MotivoReferencia::AberturaNaoAlinhada);
            };
            let canto = cn * 2 + cs;
            if ocupados[canto] {
                return Err(MotivoReferencia::AberturaNaoAlinhada);
            }
            ocupados[canto] = true;
        }
        // Dentro da espessura da parede (com tolerância): senão a abertura não está nesta parede.
        if n1 < parede.lo - TOLERANCIA_MM || n0 > parede.hi + TOLERANCIA_MM {
            return Err(MotivoReferencia::AberturaSaiDaParede);
        }
        let base = cota_no_mundo(&m, extrusao.z).min(cota_no_mundo(&m, extrusao.z_topo()));
        let topo = cota_no_mundo(&m, extrusao.z).max(cota_no_mundo(&m, extrusao.z_topo()));
        let largura = s1 - s0;
        let altura = topo - base;
        if !(largura > 0.0 && altura > 0.0) {
            return Err(MotivoReferencia::DimensaoNula);
        }
        let posicao = s0;
        let peitoril = base - parede.base_z;
        let sai = posicao < -TOLERANCIA_ABERTURA_MM
            || posicao + largura > parede.comprimento + TOLERANCIA_ABERTURA_MM
            || peitoril < -TOLERANCIA_ABERTURA_MM
            || peitoril + altura > parede.altura + TOLERANCIA_ABERTURA_MM;
        if sai {
            return Err(MotivoReferencia::AberturaSaiDaParede);
        }
        Ok((posicao, largura, altura, peitoril))
    }

    /// Tipo da abertura pelo que a preenche. Sem preenchimento: vão. Porta e janela: o tipo do
    /// elemento. Outro elemento: motivo (a abertura fica para referência).
    pub(super) fn tipo_do_vao(
        &mut self,
        abertura: u32,
    ) -> Result<(TipoAbertura, Option<u32>), MotivoReferencia> {
        let preenchedor = self
            .relacoes
            .preenchimentos
            .get(&abertura)
            .and_then(|v| v.first().copied());
        let Some(p) = preenchedor else {
            return Ok((TipoAbertura::Vao, None));
        };
        match self.tipo_de(p).as_deref() {
            Some("IFCDOOR") => Ok((TipoAbertura::Porta, Some(p))),
            Some("IFCWINDOW") => Ok((TipoAbertura::Janela, Some(p))),
            outro => Err(MotivoReferencia::PreenchimentoDeOutroTipo(
                outro.unwrap_or("desconhecido").to_string(),
            )),
        }
    }

    /// Fase de um elemento: `Axiordos.Fase` (o nosso exportador) vale; senão o `Status` dos
    /// `Pset_*Common` (EXISTING, DEMOLISH, NEW); sem nada, existente.
    pub(super) fn fase_do_elemento(&self, id: u32) -> Fase {
        if let Some(f) = self.propriedade_texto(id, "Axiordos", "Fase") {
            match f.to_ascii_lowercase().as_str() {
                "existente" => return Fase::Existente,
                "demolir" => return Fase::Demolir,
                "construir" => return Fase::Construir,
                _ => {}
            }
        }
        match self.status(id).map(str::to_ascii_uppercase).as_deref() {
            Some("DEMOLISH") => Fase::Demolir,
            Some("NEW") => Fase::Construir,
            _ => Fase::Existente,
        }
    }

    /// Pendência de um elemento (para `pendentes_de_referencia`).
    pub(super) fn pendente(
        &mut self,
        express: u32,
        guid: &str,
        tipo: &str,
        nome: &str,
        motivo: MotivoReferencia,
    ) {
        self.pendentes.push(PendenteDeReferencia {
            id_express: express,
            global_id: guid.to_string(),
            tipo_ifc: tipo.to_string(),
            nome: nome.to_string(),
            motivo,
        });
    }
}

/// Resultado dos vãos: as aberturas nativas e como cada elemento de vão terminou.
#[derive(Debug, Default)]
pub(super) struct ResultadoAberturas {
    pub aberturas: Vec<AberturaLida>,
    /// Desfecho de cada `IfcOpeningElement` (por número do registro).
    pub desfecho_do_vao: HashMap<u32, Desfecho>,
    /// Preenchedores (porta ou janela) escolhidos para virar a abertura de um vão.
    pub preenchedor_escolhido: HashSet<u32>,
}

impl Contexto<'_> {
    /// Lê as paredes (`IfcWall` e `IfcWallStandardCase`), em ordem de arquivo.
    pub(super) fn ler_paredes(
        &mut self,
        niveis: &[NivelLido],
        nivel_de: &HashMap<u32, usize>,
    ) -> Result<Vec<ParedeLida>, Erro> {
        let mut ids: Vec<(u32, &'static str)> = Vec::new();
        for tipo in ["IFCWALL", "IFCWALLSTANDARDCASE"] {
            ids.extend(self.ids_do_tipo(tipo).into_iter().map(|id| (id, tipo)));
        }
        ids.sort_by_key(|(id, _)| *id);
        let limite = self.opcoes.aberturas_maximas_por_parede;
        let mut lidas = Vec::new();
        for (id, tipo) in ids {
            self.conferir_tempo()?;
            let Some(e) = self.decodificar(id) else {
                self.contar(tipo, Desfecho::Ignorado);
                self.aviso(
                    "IR009",
                    None,
                    None,
                    format!("parede #{id} ilegível: ignorada"),
                );
                continue;
            };
            let guid = e.get_string(0).unwrap_or("").to_string();
            let nome = e.get_string(2).unwrap_or("").to_string();
            if e.get_ref(6).is_none() {
                self.contar(tipo, Desfecho::Ignorado);
                self.aviso(
                    "IR011",
                    Some(&guid),
                    Some(&nome),
                    "parede sem representação: ignorada",
                );
                continue;
            }
            let Some(nivel) = self
                .relacoes
                .contido_em
                .get(&id)
                .and_then(|c| nivel_de.get(c))
                .copied()
            else {
                self.contar(tipo, Desfecho::Referencia);
                self.pendente(id, &guid, tipo, &nome, MotivoReferencia::SemPavimento);
                continue;
            };
            let cota = niveis[nivel].elevacao;
            let (geo, m) = match self.ler_geometria_da_parede(&e, cota) {
                Ok(x) => x,
                Err(motivo) => {
                    self.contar(tipo, Desfecho::Referencia);
                    self.pendente(id, &guid, tipo, &nome, motivo);
                    continue;
                }
            };
            let aberturas = self
                .relacoes
                .aberturas_da_parede
                .get(&id)
                .map_or(0, Vec::len);
            if aberturas > limite {
                self.contar(tipo, Desfecho::Referencia);
                self.aviso(
                    "IR014",
                    Some(&guid),
                    Some(&nome),
                    format!("parede com {aberturas} aberturas (o limite é {limite}): vai para referência"),
                );
                self.pendente(
                    id,
                    &guid,
                    tipo,
                    &nome,
                    MotivoReferencia::AberturasDemaisNaParede,
                );
                continue;
            }
            if self.confere_eixo_axis(&e, &m, &geo) == Some(false) {
                self.aviso(
                    "IR005",
                    Some(&guid),
                    Some(&nome),
                    "o eixo da representação Axis não coincide com o eixo lido do corpo: vale o corpo",
                );
            }
            let fase = self.fase_do_elemento(id);
            let ambiente_nome = self
                .propriedade_texto(id, "Axiordos", "Ambiente")
                .filter(|s| !s.trim().is_empty())
                .map(str::to_string);
            let id_parede = self.id_novo_ou_do_guid::<Parede>(id, &guid, Some(&nome));
            self.contar(tipo, Desfecho::Nativo);
            lidas.push(ParedeLida {
                express: id,
                id: id_parede,
                nivel,
                geo,
                fase,
                ambiente_nome,
            });
        }
        Ok(lidas)
    }

    /// Lê os vãos (`IfcOpeningElement`) das paredes nativas e conta o que cada um virou.
    pub(super) fn ler_aberturas(
        &mut self,
        paredes: &[ParedeLida],
    ) -> Result<ResultadoAberturas, Erro> {
        const TIPO: &str = "IFCOPENINGELEMENT";
        let indice: HashMap<u32, usize> = paredes
            .iter()
            .enumerate()
            .map(|(i, p)| (p.express, i))
            .collect();
        let mut res = ResultadoAberturas::default();
        for id in self.ids_do_tipo(TIPO) {
            self.conferir_tempo()?;
            let Some(e) = self.decodificar(id) else {
                self.contar(TIPO, Desfecho::Ignorado);
                self.aviso("IR009", None, None, format!("vão #{id} ilegível: ignorado"));
                res.desfecho_do_vao.insert(id, Desfecho::Ignorado);
                continue;
            };
            let guid = e.get_string(0).unwrap_or("").to_string();
            let nome = e.get_string(2).unwrap_or("").to_string();
            let Some(parede_express) = self.relacoes.parede_da_abertura.get(&id).copied() else {
                self.contar(TIPO, Desfecho::Ignorado);
                self.aviso(
                    "IR013",
                    Some(&guid),
                    Some(&nome),
                    "vão sem parede hospedeira: ignorado",
                );
                res.desfecho_do_vao.insert(id, Desfecho::Ignorado);
                continue;
            };
            let Some(&idx) = indice.get(&parede_express) else {
                self.contar(TIPO, Desfecho::Referencia);
                self.pendente(
                    id,
                    &guid,
                    TIPO,
                    &nome,
                    MotivoReferencia::ParedeHospedeiraNaoNativa,
                );
                res.desfecho_do_vao.insert(id, Desfecho::Referencia);
                continue;
            };
            let parede = &paredes[idx];
            let (tipo_vao, preenchedor) = match self.tipo_do_vao(id) {
                Ok(x) => x,
                Err(motivo) => {
                    self.contar(TIPO, Desfecho::Referencia);
                    self.pendente(id, &guid, TIPO, &nome, motivo);
                    res.desfecho_do_vao.insert(id, Desfecho::Referencia);
                    continue;
                }
            };
            match self.ler_geometria_da_abertura(&e, &parede.geo) {
                Err(motivo) => {
                    if motivo == MotivoReferencia::AberturaSaiDaParede {
                        self.aviso(
                            "IR007",
                            Some(&guid),
                            Some(&nome),
                            "o vão sai da parede: vai para referência",
                        );
                    }
                    self.contar(TIPO, Desfecho::Referencia);
                    self.pendente(id, &guid, TIPO, &nome, motivo);
                    res.desfecho_do_vao.insert(id, Desfecho::Referencia);
                }
                Ok((posicao, largura, altura, peitoril)) => {
                    // A abertura leva o Id do preenchedor (porta ou janela); o vão sem folha leva o
                    // do próprio vazio (pendência do PR 3: esse Id não volta ao original).
                    let (guid_do_objeto, nome_do_objeto) = match preenchedor {
                        Some(p) => match self.decodificar(p) {
                            Some(e_p) => (
                                e_p.get_string(0).unwrap_or("").to_string(),
                                e_p.get_string(2).unwrap_or("").to_string(),
                            ),
                            None => (guid.clone(), nome.clone()),
                        },
                        None => (guid.clone(), nome.clone()),
                    };
                    let id_abertura = self.id_novo_ou_do_guid::<Abertura>(
                        id,
                        &guid_do_objeto,
                        Some(&nome_do_objeto),
                    );
                    let fase = self.fase_do_elemento(preenchedor.unwrap_or(id));
                    if matches!(tipo_vao, TipoAbertura::Porta | TipoAbertura::Janela) {
                        self.aviso(
                            "IR006",
                            Some(&guid_do_objeto),
                            Some(&nome_do_objeto),
                            "sentido de abertura não lido: a convenção de lado do IFC não foi confirmada",
                        );
                    }
                    self.contar(TIPO, Desfecho::Nativo);
                    res.desfecho_do_vao.insert(id, Desfecho::Nativo);
                    if let Some(p) = preenchedor {
                        res.preenchedor_escolhido.insert(p);
                    }
                    res.aberturas.push(AberturaLida {
                        express: id,
                        id: id_abertura,
                        parede: parede.id,
                        tipo: tipo_vao,
                        posicao,
                        largura,
                        altura,
                        peitoril,
                        fase,
                    });
                }
            }
        }
        Ok(res)
    }

    /// Conta portas e janelas pelo que o vão delas virou: o preenchedor escolhido de um vão nativo
    /// é nativo; os outros, e os de vão não nativo, vão para referência; sem vão, ignorados.
    pub(super) fn contar_preenchedores(&mut self, res: &ResultadoAberturas) -> Result<(), Erro> {
        for tipo in ["IFCDOOR", "IFCWINDOW"] {
            for id in self.ids_do_tipo(tipo) {
                self.conferir_tempo()?;
                let Some(e) = self.decodificar(id) else {
                    self.contar(tipo, Desfecho::Ignorado);
                    self.aviso(
                        "IR009",
                        None,
                        None,
                        format!("elemento #{id} ilegível: ignorado"),
                    );
                    continue;
                };
                let guid = e.get_string(0).unwrap_or("").to_string();
                let nome = e.get_string(2).unwrap_or("").to_string();
                let Some(vao) = self.relacoes.abertura_do_preenchimento.get(&id).copied() else {
                    self.contar(tipo, Desfecho::Ignorado);
                    self.aviso(
                        "IR013",
                        Some(&guid),
                        Some(&nome),
                        "porta ou janela sem vão: ignorada",
                    );
                    continue;
                };
                match res.desfecho_do_vao.get(&vao).copied() {
                    Some(Desfecho::Nativo) if res.preenchedor_escolhido.contains(&id) => {
                        self.contar(tipo, Desfecho::Nativo);
                    }
                    Some(Desfecho::Nativo) => {
                        self.contar(tipo, Desfecho::Referencia);
                        self.pendente(id, &guid, tipo, &nome, MotivoReferencia::PreenchimentoExtra);
                    }
                    Some(Desfecho::Referencia) => {
                        self.contar(tipo, Desfecho::Referencia);
                        self.pendente(id, &guid, tipo, &nome, MotivoReferencia::VaoNaoNativo);
                    }
                    _ => {
                        self.contar(tipo, Desfecho::Ignorado);
                        self.aviso(
                            "IR013",
                            Some(&guid),
                            Some(&nome),
                            "porta ou janela cujo vão ficou de fora: ignorada",
                        );
                    }
                }
            }
        }
        Ok(())
    }
}

/// Vão extrudado ao longo da espessura da parede (a direção da extrusão é a normal da parede): a
/// planta do vão é o retângulo (s, z) do perfil, e a espessura é o trecho em n. Devolve a mesma
/// tupla de `ler_geometria_da_abertura`: (posição, largura, altura, peitoril).
fn vao_na_espessura(
    m: &Transformacao,
    extrusao: &Extrusao,
    parede: &ParedeGeo,
) -> Result<(f64, f64, f64, f64), MotivoReferencia> {
    if extrusao.pontos.len() != 4 {
        return Err(MotivoReferencia::PerfilNaoRetangular);
    }
    let nl = [-parede.u[1], parede.u[0]];
    let mut sz: Vec<(f64, f64)> = Vec::with_capacity(4);
    let mut ns: Vec<f64> = Vec::with_capacity(4);
    for p in &extrusao.pontos {
        let q = m.aplicar(*p);
        let d = [q[0] - parede.inicio[0], q[1] - parede.inicio[1]];
        sz.push((d[0] * parede.u[0] + d[1] * parede.u[1], q[2]));
        ns.push(d[0] * nl[0] + d[1] * nl[1]);
    }
    // O perfil tem de estar num plano paralelo à parede.
    let n_base = ns[0];
    if !ns.iter().all(|n| proximo(*n, n_base)) {
        return Err(MotivoReferencia::AberturaNaoAlinhada);
    }
    let dir = m.girar(extrusao.direcao);
    let avanco = (dir[0] * nl[0] + dir[1] * nl[1]) * extrusao.profundidade;
    let (n0, n1) = if avanco >= 0.0 {
        (n_base, n_base + avanco)
    } else {
        (n_base + avanco, n_base)
    };
    let s0 = sz.iter().map(|c| c.0).fold(f64::INFINITY, f64::min);
    let s1 = sz.iter().map(|c| c.0).fold(f64::NEG_INFINITY, f64::max);
    let z0 = sz.iter().map(|c| c.1).fold(f64::INFINITY, f64::min);
    let z1 = sz.iter().map(|c| c.1).fold(f64::NEG_INFINITY, f64::max);
    let mut ocupados = [false; 4];
    for (s, z) in &sz {
        let cs = if proximo(*s, s0) {
            0
        } else if proximo(*s, s1) {
            1
        } else {
            return Err(MotivoReferencia::AberturaNaoAlinhada);
        };
        let cz = if proximo(*z, z0) {
            0
        } else if proximo(*z, z1) {
            1
        } else {
            return Err(MotivoReferencia::AberturaNaoAlinhada);
        };
        let canto = cz * 2 + cs;
        if ocupados[canto] {
            return Err(MotivoReferencia::AberturaNaoAlinhada);
        }
        ocupados[canto] = true;
    }
    let largura = s1 - s0;
    let altura = z1 - z0;
    if !(largura > 0.0 && altura > 0.0) {
        return Err(MotivoReferencia::DimensaoNula);
    }
    if n1 < parede.lo - TOLERANCIA_MM || n0 > parede.hi + TOLERANCIA_MM {
        return Err(MotivoReferencia::AberturaSaiDaParede);
    }
    let peitoril = z0 - parede.base_z;
    let sai = s0 < -TOLERANCIA_ABERTURA_MM
        || s0 + largura > parede.comprimento + TOLERANCIA_ABERTURA_MM
        || peitoril < -TOLERANCIA_ABERTURA_MM
        || peitoril + altura > parede.altura + TOLERANCIA_ABERTURA_MM;
    if sai {
        return Err(MotivoReferencia::AberturaSaiDaParede);
    }
    Ok((s0, largura, altura, peitoril))
}

/// Pontos do plano (mm) como `PontoPlanta`, na mesma ordem.
pub(super) fn pontos_planta(pontos: &[[f64; 2]]) -> Vec<PontoPlanta> {
    pontos
        .iter()
        .map(|p| PontoPlanta::novo(p[0], p[1]))
        .collect()
}
