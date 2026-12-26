//! Cômodos e revestimentos: `IfcSpace` vira `Comodo` (com o `Ambiente` dele), e `IfcCovering`
//! ligado a um cômodo vira `Piso` (FLOORING) ou `Forro` (CEILING).
//!
//! - Cômodo: o contorno é o perfil da extrusão levado ao plano do mundo; precisa ser polígono
//!   simples com até 5.000 pontos. Nome: `LongName`, senão `Name`. Base até 300 mm acima ou abaixo
//!   do piso do nível (`DESNIVEL_MAXIMO_DO_COMODO_MM`; acima de 1 mm sai `IR019`, e o contorno
//!   vai para o piso). Pé-direito: do piso do nível até o topo do espaço, `None` se igual ao do
//!   nível (0,1 mm).
//! - Piso e forro: espessura é a profundidade da extrusão (zero, sem corpo: lido o que há, com
//!   aviso IR008). Forro: altura é a cota da face de baixo menos a cota do pavimento; deve caber
//!   (`altura + espessura <= pé-direito efetivo`, com tolerância de 0,1 mm: ver `prender_forro`).
//!   Contorno `None` quando é o do cômodo.

use std::collections::{BTreeMap, HashMap};

use modelo::{
    Ambiente, COORDENADA_MAXIMA, Comodo, Fase, Forro, Id, Material, Piso, TipoMaterial,
    poligono_contido_em, poligono_simples,
};

use super::contexto::{Contexto, Desfecho};
use super::forma::{contorno_no_mundo, cota_no_mundo};
use super::geom::{TOLERANCIA_ELEVACAO_MM, TOLERANCIA_MM, Transformacao, proximo};

use super::guid::id_deterministico;
use super::niveis::{NivelLido, plausivel};
use super::paredes::{dentro_do_limite, pontos_planta};
use super::tipos::MotivoReferencia;
use crate::erro::Erro;

/// Quanto a base de um `IfcSpace` pode ficar acima ou abaixo do piso do nível e o cômodo ainda
/// ser nativo (com aviso IR019). O cômodo é só um contorno no piso: o Revit sobe a base do
/// espaço alguns milímetros (13 e 19 mm no Duplex_A); acima disto o espaço é outra coisa (mezanino,
/// nível mal atribuído) e vai para referência. Não é a regra de 1 mm da parede (ver a
/// `BaseForaDoPisoDoNivel` das paredes em `docs/leitor-ifc-conversao.md`).
pub(crate) const DESNIVEL_MAXIMO_DO_COMODO_MM: f64 = 300.0;

/// Um cômodo nativo, com o ambiente que ele cria.
#[derive(Debug, Clone)]
pub(super) struct ComodoLido {
    pub express: u32,
    pub id: Id<Comodo>,
    /// Pavimento (índice em `niveis`).
    pub nivel: usize,
    pub comodo: Comodo,
    pub ambiente_id: Id<Ambiente>,
    pub ambiente: Ambiente,
    /// O ambiente tem a altura do cômodo, e não o pé-direito presumido do pavimento.
    pub altura_no_ambiente: bool,
    /// Pé-direito efetivo (o do cômodo, ou o do pavimento).
    pub pe_efetivo: f64,
}

/// Um revestimento nativo: piso ou forro, já com o Id escolhido. O `String` é o acabamento de reserva (ver
/// `Conversao::acabamentos_de_reserva`).
#[derive(Debug, Clone, PartialEq)]
pub(super) enum RevestimentoLido {
    Piso(Id<Piso>, Piso, bool, String),
    Forro(Id<Forro>, Forro, bool, String),
}

/// Prende a altura e a espessura de um forro ao pé-direito efetivo do cômodo. A validação do modelo
/// recusa `altura + espessura > pé-direito` sem tolerância, então um excesso de até 0,1 mm (ruído
/// do arquivo, como 1e-9 mm no topo) é cortado: primeiro na espessura, e na altura só se a altura
/// passar do pé-direito. Excesso maior: `None` (o forro não cabe). Com a soma em `f64` na mesma
/// ordem da validação, o resultado sempre passa nela.
pub(super) fn prender_forro(altura: f64, espessura: f64, pe: f64) -> Option<(f64, f64)> {
    if altura + espessura <= pe {
        return Some((altura, espessura));
    }
    if altura + espessura - pe > TOLERANCIA_MM {
        return None;
    }
    if altura >= pe {
        return Some((pe, 0.0));
    }
    // altura < pe: a maior espessura que cabe. O arredondamento pode deixar a soma um ulp acima,
    // então desce a espessura um ulp de cada vez (ela é positiva aqui).
    let mut e = pe - altura;
    while altura + e > pe {
        e = f64::from_bits(e.to_bits() - 1);
    }
    Some((altura, e))
}

/// Duas listas de pontos são o mesmo contorno (mesmos vértices, qualquer ordem, dentro de 0,1 mm).
fn mesmo_contorno(a: &[[f64; 2]], b: &[[f64; 2]]) -> bool {
    if a.len() != b.len() {
        return false;
    }
    let perto = |p: [f64; 2], q: [f64; 2]| proximo(p[0], q[0]) && proximo(p[1], q[1]);
    a.iter().all(|p| b.iter().any(|q| perto(*p, *q)))
        && b.iter().all(|q| a.iter().any(|p| perto(*p, *q)))
}

/// Revestimentos lidos e materiais extraídos deles.
pub(super) type RevestimentosLidos = (Vec<RevestimentoLido>, Vec<(Id<Material>, Material)>);

impl Contexto<'_> {
    /// Lê os cômodos. `nivel_de` leva o registro do pavimento ao índice em `niveis`.
    pub(super) fn ler_comodos(
        &mut self,
        niveis: &[NivelLido],
        nivel_de: &HashMap<u32, usize>,
    ) -> Result<Vec<ComodoLido>, Erro> {
        const TIPO: &str = "IFCSPACE";
        let mut lidos = Vec::new();
        for id in self.ids_do_tipo(TIPO) {
            self.conferir_tempo()?;
            let Some(e) = self.decodificar(id) else {
                self.contar(TIPO, Desfecho::Ignorado);
                self.aviso(
                    "IR009",
                    None,
                    None,
                    format!("cômodo #{id} ilegível: ignorado"),
                );
                continue;
            };
            let guid = e.get_string(0).unwrap_or("").to_string();
            let nome = e
                .get_string(7)
                .filter(|s| !s.trim().is_empty())
                .or_else(|| e.get_string(2).filter(|s| !s.trim().is_empty()))
                .unwrap_or("Cômodo sem nome")
                .to_string();
            if e.get_ref(6).is_none() {
                self.contar(TIPO, Desfecho::Ignorado);
                self.aviso(
                    "IR011",
                    Some(&guid),
                    Some(&nome),
                    "cômodo sem representação: ignorado",
                );
                continue;
            }
            let nivel_idx = self
                .relacoes
                .agregado_em
                .get(&id)
                .or_else(|| self.relacoes.contido_em.get(&id))
                .and_then(|p| nivel_de.get(p))
                .copied();
            let resultado = self.ler_contorno_do_comodo(&e, niveis, nivel_idx);
            match resultado {
                Err(motivo) => {
                    self.contar(TIPO, Desfecho::Referencia);
                    self.pendente(id, &guid, TIPO, &nome, motivo);
                }
                Ok((nivel, contorno, pe_direito, desnivel)) => {
                    if desnivel.abs() > TOLERANCIA_ELEVACAO_MM {
                        self.aviso(
                            "IR019",
                            Some(&guid),
                            Some(&nome),
                            format!(
                                "base do cômodo {desnivel:.1} mm fora do piso do nível: o contorno foi posto no piso"
                            ),
                        );
                    }
                    let nivel_id = niveis[nivel].id;
                    let pe_efetivo = pe_direito.unwrap_or(niveis[nivel].pe_direito);
                    let comodo_id = self.id_novo_ou_do_guid::<Comodo>(id, &guid, Some(&nome));
                    // Pelo Id do cômodo (GlobalId, já desambiguado para GlobalId repetido), não pelo
                    // número express: o número muda quando o programa renumera o arquivo.
                    let ambiente_id =
                        id_deterministico::<Ambiente>(&format!("ambiente-comodo#{comodo_id}"));
                    // Com o pé-direito do pavimento presumido, a altura do próprio cômodo vale mais, se é plausível.
                    let altura_no_ambiente =
                        niveis[nivel].pe_presumido.is_some() && pe_direito.is_some_and(plausivel);
                    let ambiente = Ambiente {
                        nome: nome.clone(),
                        pe_direito: match pe_direito {
                            Some(pe) if altura_no_ambiente => pe,
                            _ => niveis[nivel].pe_direito,
                        },
                        ordem: 0,
                        nivel: Some(nivel_id),
                        etiquetas: Vec::new(),
                        codigo: 0,
                    };
                    let comodo = Comodo {
                        nome,
                        nivel: nivel_id,
                        ambiente: Some(ambiente_id),
                        contorno: pontos_planta(&contorno),
                        pe_direito,
                        etiquetas: Vec::new(),
                        medidas_travadas: Vec::new(),
                    };
                    self.contar(TIPO, Desfecho::Nativo);
                    lidos.push(ComodoLido {
                        express: id,
                        id: comodo_id,
                        nivel,
                        comodo,
                        ambiente_id,
                        ambiente,
                        altura_no_ambiente,
                        pe_efetivo,
                    });
                }
            }
        }
        Ok(lidos)
    }

    /// Nível, contorno e pé-direito do cômodo, ou o motivo de ele não ser nativo.
    #[allow(clippy::type_complexity)]
    fn ler_contorno_do_comodo(
        &mut self,
        e: &ifc_lite_core::DecodedEntity,
        niveis: &[NivelLido],
        nivel_idx: Option<usize>,
    ) -> Result<(usize, Vec<[f64; 2]>, Option<f64>, f64), MotivoReferencia> {
        let nivel = nivel_idx.ok_or(MotivoReferencia::SemPavimento)?;
        let placement_id = e.get_ref(5).ok_or(MotivoReferencia::PlacementAusente)?;
        let m = self.placement_do_mundo(placement_id)?;
        if !m.e_vertical() {
            return Err(MotivoReferencia::PlacementInclinado);
        }
        let item = self.item_do_corpo(e)?;
        let extrusao = self.extrusao(item)?;
        // A base do cômodo tem de estar até `DESNIVEL_MAXIMO_DO_COMODO_MM` do piso do pavimento. Sem
        // isso, um espaço de outro nível (mezanino) viraria cômodo nativo no piso.
        let base = cota_no_mundo(&m, extrusao.z).min(cota_no_mundo(&m, extrusao.z_topo()));
        let topo = cota_no_mundo(&m, extrusao.z).max(cota_no_mundo(&m, extrusao.z_topo()));
        let desnivel = base - niveis[nivel].elevacao;
        if desnivel.abs() > DESNIVEL_MAXIMO_DO_COMODO_MM {
            return Err(MotivoReferencia::BaseForaDoPisoDoNivel);
        }
        let contorno = contorno_no_mundo(&extrusao.pontos, &m);
        if !dentro_do_limite(&contorno) {
            return Err(MotivoReferencia::CoordenadaForaDoLimite);
        }
        if contorno.len() > self.opcoes.pontos_maximos_polilinha {
            return Err(MotivoReferencia::PolilinhaComPontosDemais);
        }
        if let Err(defeito) = poligono_simples(&pontos_planta(&contorno)) {
            return Err(MotivoReferencia::ContornoNaoSimples(format!("{defeito:?}")));
        }
        // O cômodo é um contorno no piso do nível: o pé-direito conta do piso do nível até o topo
        // do espaço (o Revit costuma subir a base do espaço alguns milímetros acima do piso).
        let pe = topo - niveis[nivel].elevacao;
        if pe.is_nan() || pe <= 0.0 {
            return Err(MotivoReferencia::BaseForaDoPisoDoNivel);
        }
        let pe_nivel = niveis[nivel].pe_direito;
        // Sem repetir o pé-direito presumido: quando a pessoa o corrigir, a altura do cômodo é a do arquivo.
        let pe_direito = if proximo(pe, pe_nivel) && niveis[nivel].pe_presumido.is_none() {
            None
        } else {
            Some(pe)
        };
        Ok((nivel, contorno, pe_direito, desnivel))
    }

    /// Lê pisos e forros ligados a cômodos nativos (por relação ou contenção geométrica).
    pub(super) fn ler_revestimentos(
        &mut self,
        niveis: &[NivelLido],
        nivel_de: &HashMap<u32, usize>,
        comodos: &[ComodoLido],
        comodo_de: &HashMap<u32, usize>,
    ) -> Result<RevestimentosLidos, Erro> {
        const TIPO: &str = "IFCCOVERING";
        let mut lidos = Vec::new();
        let mut materiais: BTreeMap<Id<Material>, Material> = BTreeMap::new();
        for id in self.ids_do_tipo(TIPO) {
            self.conferir_tempo()?;
            let Some(e) = self.decodificar(id) else {
                self.contar(TIPO, Desfecho::Ignorado);
                self.aviso(
                    "IR009",
                    None,
                    None,
                    format!("revestimento #{id} ilegível: ignorado"),
                );
                continue;
            };
            let guid = e.get_string(0).unwrap_or("").to_string();
            let nome = e.get_string(2).unwrap_or("").to_string();
            let predefinido = e
                .get(8)
                .and_then(|v| v.as_enum())
                .unwrap_or("$")
                .to_string();
            let Some(placement_id) = e.get_ref(5) else {
                self.contar(TIPO, Desfecho::Ignorado);
                self.aviso(
                    "IR011",
                    Some(&guid),
                    Some(&nome),
                    "revestimento sem placement: ignorado",
                );
                continue;
            };
            let resultado = self.ler_revestimento(
                id,
                &e,
                &predefinido,
                placement_id,
                niveis,
                nivel_de,
                comodos,
                comodo_de,
                &mut materiais,
            );
            match resultado {
                Ok(r) => {
                    self.contar(TIPO, Desfecho::Nativo);
                    lidos.push(r);
                }
                Err(motivo) => {
                    self.contar(TIPO, Desfecho::Referencia);
                    self.pendente(id, &guid, TIPO, &nome, motivo);
                }
            }
        }
        Ok((lidos, materiais.into_iter().collect()))
    }

    #[allow(clippy::too_many_arguments)]
    fn ler_revestimento(
        &mut self,
        id: u32,
        e: &ifc_lite_core::DecodedEntity,
        predefinido: &str,
        placement_id: u32,
        niveis: &[NivelLido],
        nivel_de: &HashMap<u32, usize>,
        comodos: &[ComodoLido],
        comodo_de: &HashMap<u32, usize>,
        materiais: &mut BTreeMap<Id<Material>, Material>,
    ) -> Result<RevestimentoLido, MotivoReferencia> {
        if predefinido != "FLOORING" && predefinido != "CEILING" {
            return Err(MotivoReferencia::TipoDeRevestimentoNaoConvertido(
                predefinido.to_string(),
            ));
        }
        let m: Transformacao = self.placement_do_mundo(placement_id)?;
        if !m.e_vertical() {
            return Err(MotivoReferencia::PlacementInclinado);
        }
        let guid = e.get_string(0).unwrap_or("").to_string();
        let nome = e.get_string(2).unwrap_or("").to_string();

        // Corpo (opcional): sem corpo, espessura zero e contorno do cômodo.
        let corpo = match self.itens_da_representacao(e, "Body")? {
            None => None,
            Some(itens) if itens.is_empty() => None,
            Some(itens) if itens.len() == 1 => Some(self.extrusao(itens[0])?),
            Some(_) => return Err(MotivoReferencia::VariosItensNoCorpo),
        };
        let geom = match &corpo {
            Some(x) => {
                let base = cota_no_mundo(&m, x.z).min(cota_no_mundo(&m, x.z_topo()));
                let pontos = contorno_no_mundo(&x.pontos, &m);
                if !dentro_do_limite(&pontos) {
                    return Err(MotivoReferencia::CoordenadaForaDoLimite);
                }
                if let Err(defeito) = poligono_simples(&pontos_planta(&pontos)) {
                    return Err(MotivoReferencia::ContornoNaoSimples(format!("{defeito:?}")));
                }
                Some((x.profundidade, base, pontos))
            }
            None => None,
        };

        // Cômodo: relação explícita (`IfcRelCoversSpaces` ou `IfcSpace`), ou contenção geométrica
        // quando não há relação direta com o espaço.
        let espacos = self.relacoes.cobre.get(&id).cloned().unwrap_or_default();
        let indice = match espacos.as_slice() {
            [unico] => *comodo_de
                .get(unico)
                .ok_or(MotivoReferencia::SemComodoNativo)?,
            [] => match self.relacoes.contido_em.get(&id).copied() {
                Some(c) if self.tipo_de(c).as_deref() == Some("IFCSPACE") => {
                    *comodo_de.get(&c).ok_or(MotivoReferencia::SemComodoNativo)?
                }
                contido => {
                    let Some((_, base_z, pontos)) = geom.as_ref() else {
                        return Err(MotivoReferencia::SemComodoNativo);
                    };
                    let nivel_filtro = contido.and_then(|c| nivel_de.get(&c).copied());
                    comodo_por_geometria(
                        comodos,
                        niveis,
                        nivel_filtro,
                        pontos,
                        *base_z,
                        predefinido == "CEILING",
                    )
                    .ok_or(MotivoReferencia::SemComodoNativo)?
                }
            },
            _ => return Err(MotivoReferencia::SemComodoNativo),
        };
        let comodo = &comodos[indice];
        let nivel = &niveis[comodo.nivel];
        let (espessura, base_z, contorno) = match geom {
            Some((profundidade, base, pontos)) => {
                let contorno_do_revestimento = if mesmo_contorno(&pontos, &comodo_contorno(comodo))
                {
                    None
                } else {
                    let regiao = pontos_planta(&pontos);
                    if !poligono_contido_em(&regiao, &comodo.comodo.contorno) {
                        self.aviso(
                            "IR023",
                            Some(&guid),
                            Some(&nome),
                            "a região do revestimento sai do contorno do cômodo: vale a região do arquivo, para conferir",
                        );
                    }
                    Some(regiao)
                };
                (profundidade, base, contorno_do_revestimento)
            }
            None => {
                self.aviso(
                    "IR008",
                    Some(&guid),
                    Some(&nome),
                    "revestimento sem corpo: espessura zero (lido o que o arquivo traz)",
                );
                (0.0, cota_no_mundo(&m, 0.0), None)
            }
        };
        let altura = base_z - nivel.elevacao;
        if altura.abs() > COORDENADA_MAXIMA {
            return Err(MotivoReferencia::CoordenadaForaDoLimite);
        }
        let nome_mat = self
            .nome_do_material(id)
            .map(|m| m.trim().to_string())
            .filter(|m| !m.is_empty());
        // A reserva é o acabamento quando o arquivo não diz nenhum: a reimportação a guarda para saber se a pessoa
        // digitou o dela (ver `preservar_piso`).
        let reserva = if nome.trim().is_empty() {
            if predefinido == "CEILING" {
                "Forro".to_string()
            } else {
                "Piso".to_string()
            }
        } else {
            nome.clone()
        };
        let acabamento = self
            .propriedade_texto(id, "Axiordos", "Acabamento")
            .map(str::to_string)
            .or_else(|| nome_mat.clone())
            .filter(|s| !s.trim().is_empty())
            .unwrap_or_else(|| reserva.clone());
        let fase_lida = self.fase_do_elemento(id);
        let fase = fase_lida.unwrap_or(Fase::Existente);
        if predefinido == "CEILING" {
            if altura <= 0.0 {
                return Err(MotivoReferencia::AlturaNaoPositiva);
            }
            let Some((altura, espessura)) = prender_forro(altura, espessura, comodo.pe_efetivo)
            else {
                return Err(MotivoReferencia::AlturaDoForroNaoCabe);
            };
            let material = registrar_material(nome_mat.as_deref(), materiais);
            let id_forro = self.id_novo_ou_do_guid::<Forro>(id, &guid, Some(&nome));
            Ok(RevestimentoLido::Forro(
                id_forro,
                Forro {
                    comodo: comodo.id,
                    acabamento,
                    material,
                    altura,
                    espessura,
                    contorno,
                    fase,
                    etiquetas: Vec::new(),
                },
                fase_lida.is_some(),
                reserva,
            ))
        } else {
            let material = registrar_material(nome_mat.as_deref(), materiais);
            let id_piso = self.id_novo_ou_do_guid::<Piso>(id, &guid, Some(&nome));
            Ok(RevestimentoLido::Piso(
                id_piso,
                Piso {
                    comodo: comodo.id,
                    acabamento,
                    material,
                    espessura,
                    contorno,
                    fase,
                    etiquetas: Vec::new(),
                },
                fase_lida.is_some(),
                reserva,
            ))
        }
    }

    /// Nome do material associado ao elemento (`IfcMaterial`, ou o nome do conjunto de camadas).
    fn nome_do_material(&mut self, id: u32) -> Option<String> {
        let material = self.relacoes.material.get(&id).copied()?;
        let e = self.decodificar(material)?;
        match self.tipo_de(material).as_deref() {
            Some("IFCMATERIAL") => e.get_string(0).map(str::to_string),
            Some("IFCMATERIALLAYERSETUSAGE") => {
                let conjunto = self.decodificar(e.get_ref(0)?)?;
                conjunto.get_string(1).map(str::to_string)
            }
            Some("IFCMATERIALLAYERSET") => e.get_string(1).map(str::to_string),
            _ => None,
        }
    }
}

fn registrar_material(
    nome_mat: Option<&str>,
    materiais: &mut BTreeMap<Id<Material>, Material>,
) -> Option<Id<Material>> {
    let m_nome = nome_mat?;
    let id_mat = id_deterministico::<Material>(&format!("material#{}", m_nome.to_lowercase()));
    materiais.entry(id_mat).or_insert_with(|| Material {
        nome: m_nome.to_string(),
        codigo: String::new(),
        revisao: 0,
        codigos_externos: BTreeMap::new(),
        tipo: TipoMaterial::Outro,
        cor: None,
        textura: None,
        aparencia: None,
    });
    Some(id_mat)
}

/// O contorno do cômodo, em pontos do plano (para comparar com o do revestimento).
fn comodo_contorno(comodo: &ComodoLido) -> Vec<[f64; 2]> {
    comodo.comodo.contorno.iter().map(|p| [p.x, p.y]).collect()
}

fn ponto_no_poligono(x: f64, y: f64, poligono: &[modelo::PontoPlanta]) -> bool {
    let n = poligono.len();
    if n < 3 {
        return false;
    }
    let mut dentro = false;
    let mut j = n - 1;
    for i in 0..n {
        let pi = poligono[i];
        let pj = poligono[j];
        if ((pi.y > y) != (pj.y > y)) && (x < (pj.x - pi.x) * (y - pi.y) / (pj.y - pi.y) + pi.x) {
            dentro = !dentro;
        }
        j = i;
    }
    dentro
}

fn comodo_por_geometria(
    comodos: &[ComodoLido],
    niveis: &[NivelLido],
    nivel_filtro: Option<usize>,
    pontos: &[[f64; 2]],
    base_z: f64,
    e_forro: bool,
) -> Option<usize> {
    if pontos.is_empty() {
        return None;
    }
    let planta = pontos_planta(pontos);
    let cx = pontos.iter().map(|p| p[0]).sum::<f64>() / (pontos.len() as f64);
    let cy = pontos.iter().map(|p| p[1]).sum::<f64>() / (pontos.len() as f64);
    let mut melhor: Option<(bool, f64, usize)> = None;
    for (i, c) in comodos.iter().enumerate() {
        if let Some(nf) = nivel_filtro
            && c.nivel != nf
        {
            continue;
        }
        let elev = niveis[c.nivel].elevacao;
        if e_forro {
            if base_z <= elev || base_z > elev + c.pe_efetivo + 50.0 {
                continue;
            }
        } else if base_z < elev - 50.0 || base_z > elev + c.pe_efetivo + 50.0 {
            continue;
        }
        let contido = poligono_contido_em(&planta, &c.comodo.contorno);
        if !contido && !ponto_no_poligono(cx, cy, &c.comodo.contorno) {
            continue;
        }
        let dist = if e_forro {
            base_z - elev
        } else {
            (base_z - elev).abs()
        };
        let melhor_agora = match melhor {
            None => true,
            Some((melhor_contido, melhor_dist, _)) => {
                (contido && !melhor_contido) || (contido == melhor_contido && dist < melhor_dist)
            }
        };
        if melhor_agora {
            melhor = Some((contido, dist, i));
        }
    }
    melhor.map(|(_, _, i)| i)
}
