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

use std::collections::HashMap;

use modelo::{
    Ambiente, COORDENADA_MAXIMA, Comodo, Fase, Forro, Id, Piso, poligono_contido_em,
    poligono_simples,
};

use super::contexto::{Contexto, Desfecho};
use super::forma::{contorno_no_mundo, cota_no_mundo};
use super::geom::{TOLERANCIA_ELEVACAO_MM, TOLERANCIA_MM, Transformacao, proximo};

use super::guid::id_deterministico;
use super::niveis::NivelLido;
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
    /// Pé-direito efetivo (o do cômodo, ou o do pavimento).
    pub pe_efetivo: f64,
}

/// Um revestimento nativo: piso ou forro, já com o Id escolhido.
#[derive(Debug, Clone, PartialEq)]
pub(super) enum RevestimentoLido {
    Piso(Id<Piso>, Piso, bool),
    Forro(Id<Forro>, Forro, bool),
}

/// Prende a altura e a espessura de um forro ao pé-direito efetivo do cômodo. A validação do modelo
/// recusa `altura + espessura > pé-direito` sem tolerância, então um excesso de até 0,1 mm (ruído
/// do arquivo, como 1e-9 mm no topo) é cortado: primeiro na espessura, e na altura só se a altura
/// passar do pé-direito. Excesso maior: `None` (o forro não cabe). Com a soma em `f64` na mesma
/// ordem da validação, o resultado sempre passa nela.
fn prender_forro(altura: f64, espessura: f64, pe: f64) -> Option<(f64, f64)> {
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
                    let ambiente = Ambiente {
                        nome: nome.clone(),
                        pe_direito: niveis[nivel].pe_direito,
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
                    };
                    self.contar(TIPO, Desfecho::Nativo);
                    lidos.push(ComodoLido {
                        express: id,
                        id: comodo_id,
                        nivel,
                        comodo,
                        ambiente_id,
                        ambiente,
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
        let pe_direito = if proximo(pe, pe_nivel) {
            None
        } else {
            Some(pe)
        };
        Ok((nivel, contorno, pe_direito, desnivel))
    }

    /// Lê pisos e forros ligados a cômodos nativos.
    pub(super) fn ler_revestimentos(
        &mut self,
        niveis: &[NivelLido],
        comodos: &[ComodoLido],
        comodo_de: &HashMap<u32, usize>,
    ) -> Result<Vec<RevestimentoLido>, Erro> {
        const TIPO: &str = "IFCCOVERING";
        let mut lidos = Vec::new();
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
                comodos,
                comodo_de,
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
        Ok(lidos)
    }

    #[allow(clippy::too_many_arguments)]
    fn ler_revestimento(
        &mut self,
        id: u32,
        e: &ifc_lite_core::DecodedEntity,
        predefinido: &str,
        placement_id: u32,
        niveis: &[NivelLido],
        comodos: &[ComodoLido],
        comodo_de: &HashMap<u32, usize>,
    ) -> Result<RevestimentoLido, MotivoReferencia> {
        if predefinido != "FLOORING" && predefinido != "CEILING" {
            return Err(MotivoReferencia::TipoDeRevestimentoNaoConvertido(
                predefinido.to_string(),
            ));
        }
        // Cômodo: o que o revestimento cobre, ou o cômodo que o contém.
        let espacos = self.relacoes.cobre.get(&id).cloned().unwrap_or_default();
        let espaco = match espacos.as_slice() {
            [unico] => *unico,
            [] => match self.relacoes.contido_em.get(&id).copied() {
                Some(c) if self.tipo_de(c).as_deref() == Some("IFCSPACE") => c,
                _ => return Err(MotivoReferencia::SemComodoNativo),
            },
            _ => return Err(MotivoReferencia::SemComodoNativo),
        };
        let indice = *comodo_de
            .get(&espaco)
            .ok_or(MotivoReferencia::SemComodoNativo)?;
        let comodo = &comodos[indice];
        let nivel = &niveis[comodo.nivel];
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
        let (espessura, base_z, contorno) = match &corpo {
            Some(x) => {
                let base = cota_no_mundo(&m, x.z).min(cota_no_mundo(&m, x.z_topo()));
                let pontos = contorno_no_mundo(&x.pontos, &m);
                if !dentro_do_limite(&pontos) {
                    return Err(MotivoReferencia::CoordenadaForaDoLimite);
                }
                if let Err(defeito) = poligono_simples(&pontos_planta(&pontos)) {
                    return Err(MotivoReferencia::ContornoNaoSimples(format!("{defeito:?}")));
                }
                let contorno_do_revestimento = if mesmo_contorno(&pontos, &comodo_contorno(comodo))
                {
                    None
                } else {
                    let regiao = pontos_planta(&pontos);
                    if !poligono_contido_em(&regiao, &comodo.comodo.contorno) {
                        return Err(MotivoReferencia::ContornoForaDoComodo);
                    }
                    Some(regiao)
                };
                (x.profundidade, base, contorno_do_revestimento)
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
        let acabamento = self
            .propriedade_texto(id, "Axiordos", "Acabamento")
            .map(str::to_string)
            .or_else(|| self.nome_do_material(id))
            .filter(|s| !s.trim().is_empty())
            .unwrap_or_else(|| {
                if nome.trim().is_empty() {
                    if predefinido == "CEILING" {
                        "Forro".into()
                    } else {
                        "Piso".into()
                    }
                } else {
                    nome.clone()
                }
            });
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
            let id_forro = self.id_novo_ou_do_guid::<Forro>(id, &guid, Some(&nome));
            Ok(RevestimentoLido::Forro(
                id_forro,
                Forro {
                    comodo: comodo.id,
                    acabamento,
                    material: None,
                    altura,
                    espessura,
                    contorno,
                    fase,
                    etiquetas: Vec::new(),
                },
                fase_lida.is_some(),
            ))
        } else {
            let id_piso = self.id_novo_ou_do_guid::<Piso>(id, &guid, Some(&nome));
            Ok(RevestimentoLido::Piso(
                id_piso,
                Piso {
                    comodo: comodo.id,
                    acabamento,
                    material: None,
                    espessura,
                    contorno,
                    fase,
                    etiquetas: Vec::new(),
                },
                fase_lida.is_some(),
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

/// O contorno do cômodo, em pontos do plano (para comparar com o do revestimento).
fn comodo_contorno(comodo: &ComodoLido) -> Vec<[f64; 2]> {
    comodo.comodo.contorno.iter().map(|p| [p.x, p.y]).collect()
}
