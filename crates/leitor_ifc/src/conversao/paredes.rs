//! Paredes e aberturas: `IfcWall` (e `IfcWallStandardCase`) vira `Parede`, e `IfcOpeningElement`
//! com seu preenchimento (`IfcDoor`, `IfcWindow` ou nada) vira `Abertura`.
//!
//! **Parede nativa** só quando: o placement é vertical; o corpo é um único `IfcExtrudedAreaSolid`
//! de um retângulo alinhado ao X do placement, com extrusão vertical; não há booleano nem item
//! mapeado; a base está no piso do pavimento (1 mm); comprimento, espessura e altura são positivos.
//!
//! **Eixo e lado**: no retângulo, o eixo é a linha X do placement (a origem do placement) quando ela
//! coincide com uma face ou com a linha do meio; senão, a linha do meio (lado `Centro`). No trapézio
//! e no paralelogramo, o eixo é sempre a linha do meio (lado `Centro`). O lado é medido ao longo da
//! normal à esquerda do sentido início→fim, como em `EixoDeParede::faixa`.
//!
//! **Comprimento no Y** (só com `OpcoesDoRevit::eixo_pela_espessura`): quando a espessura é o X do
//! placement, a parede é lida num placement girado um quarto de volta (ver `QUARTO_DE_VOLTA`), em que
//! o comprimento volta a ser o X. Daí em diante vale tudo o que está acima, sem caso especial.
//!
//! **Ponta em degrau** (só com `OpcoesDoRevit::aceitar_pontas_em_degrau`): o contorno de faces paralelas
//! com escadinha só nas pontas entra reto até o ponto mais distante (ver `degrau.rs`).
//!
//! **Furo do Revit** (só com `OpcoesDoRevit::aceitar_furos_do_revit`): o vão em malha é lido em `furo.rs`, e o
//! vão vazio que só encosta na parede é ignorado, sem levar a parede para referência.

use std::collections::{BTreeMap, HashMap, HashSet};

use ifc_lite_core::DecodedEntity;
use modelo::{
    Abertura, COORDENADA_MAXIMA, DetalheDaEsquadria, Fase, Id, LadoPorta, LadoReferencia, Parede,
    PontoPlanta, SentidoAbertura, TipoAbertura, TipoDeFolha,
};

use super::contexto::{
    Contexto, Desfecho, EixoLocal, TIPOS_JANELA, TIPOS_PAREDE, TIPOS_PORTA, TIPOS_VAO,
};
use super::degrau::{PontasLidas, PontasSimplificadas, ler_pontas};
use super::forma::{Extrusao, cota_no_mundo, retangulo_alinhado, retangulo_de_pontas_em_angulo};
use super::furo::{conferir_travessia, extremos, ler_furo, ler_furo_com_marca};
use super::geom::{
    TOLERANCIA_ANGULAR, TOLERANCIA_ELEVACAO_MM, TOLERANCIA_MM, Transformacao, e_vertical_unitario,
    proximo, unitario,
};
use super::niveis::NivelLido;
use super::tipos::{
    MarcaDoGiro, MotivoReferencia, ParedeSimplificada, PeitorilSimplificado, PendenteDeReferencia,
};
use crate::erro::Erro;
use crate::opcoes::BYTES_MAXIMOS_DA_MALHA_DO_FURO;

/// O placement da parede de comprimento no Y, visto do placement do arquivo: o X novo é o **Y
/// positivo** do arquivo, e o Y novo é o X negativo (+90° em torno do Z local). É ele que fixa o sentido
/// da parede: do início para o fim é sempre o Y positivo do placement, como na parede de comprimento
/// no X é sempre o X positivo. É um giro, e não um espelho, então esquerda e direita continuam certas.
const QUARTO_DE_VOLTA: Transformacao = Transformacao {
    r: [[0.0, -1.0, 0.0], [1.0, 0.0, 0.0], [0.0, 0.0, 1.0]],
    t: [0.0, 0.0, 0.0],
};

/// Por que o eixo da parede é presumido, quando o arquivo não diz qual lado é a espessura (`IR029`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum EixoPresumido {
    /// Vale o lado maior como comprimento.
    LadoMaior,
    /// Os dois lados são iguais: vale o X do placement como comprimento.
    LadosIguais,
}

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
    /// Se a parede veio de um perfil de pontas em ângulo (trapézio ou paralelogramo). O eixo dela
    /// é sempre o da linha do meio, e o `Axis` do arquivo vai de canto a canto da face: a conferência
    /// do eixo (`IR005`) é pela reta, não pelas pontas.
    pub em_angulo: bool,
    /// As pontas do início e do fim, se alguma tem degrau (ver `PontasLidas::simplificada`).
    pub simplificada: Option<PontasSimplificadas>,
    /// Preenchido quando o comprimento foi escolhido sem o arquivo dizer qual lado é a espessura (só
    /// com `OpcoesDoRevit::eixo_pela_espessura`).
    pub eixo_presumido: Option<EixoPresumido>,
}

/// Uma parede nativa, pronta para virar `Parede` (falta só o ambiente).
#[derive(Debug, Clone)]
pub(super) struct ParedeLida {
    pub express: u32,
    pub id: Id<Parede>,
    /// Tipo IFC (ex.: `IFCWALLSTANDARDCASE`), para contar de novo se a parede for rebaixada.
    pub tipo: &'static str,
    pub global_id: String,
    pub nome: String,
    /// Pavimento (índice em `Contexto` niveis).
    pub nivel: usize,
    pub geo: ParedeGeo,
    pub fase: Option<Fase>,
    /// Nome do ambiente que o arquivo pede (conjunto `Axiordos`, `Ambiente`), se houver.
    pub ambiente_nome: Option<String>,
    /// O `Axis` do arquivo não confere com o eixo lido. O aviso (`IR005`) só sai se a parede
    /// ficar nativa (ver `avisar_eixos_divergentes`).
    pub eixo_diverge: bool,
}

/// Uma abertura nativa.
#[derive(Debug, Clone, PartialEq)]
pub(super) struct AberturaLida {
    pub express: u32,
    pub id: Id<Abertura>,
    /// O GlobalId que `id` tomou (o da porta ou janela, ou o do próprio vão): solto se a parede
    /// for para referência (`rebaixar_paredes_com_vao_nao_nativo`).
    pub guid: String,
    pub parede: Id<Parede>,
    pub tipo: TipoAbertura,
    pub posicao: f64,
    pub largura: f64,
    pub altura: f64,
    pub peitoril: f64,
    pub sentido: Option<SentidoAbertura>,
    /// Folha e número de folhas que o tipo de operação do arquivo diz (porta de correr ou dupla).
    pub detalhe: Option<DetalheDaEsquadria>,
    pub fase: Option<Fase>,
    /// Nome da porta, da janela ou do vão, para o aviso.
    pub nome: String,
    /// Quanto o fundo do furo desce abaixo do peitoril, em mm (zero no fundo plano).
    pub queda: f64,
    /// A marca do giro da folha no pé do vão, se a porta tem uma: (altura, quanto passa da lateral), em mm.
    pub marca: Option<[f64; 2]>,
}

/// Medidas de uma abertura na parede, em mm.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct AberturaGeo {
    pub posicao: f64,
    pub largura: f64,
    pub altura: f64,
    pub peitoril: f64,
    /// Ver `AberturaLida::queda`.
    pub queda: f64,
    /// Ver `AberturaLida::marca`.
    pub marca: Option<[f64; 2]>,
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
        let mut extrusao = self.extrusao(item)?;
        // O placement em que o comprimento é o X: o do arquivo ou, com a espessura no X, o girado.
        let (eixo_da_espessura, eixo_presumido) = self.lado_da_espessura(e.id, &extrusao.pontos);
        let m_eixo = match eixo_da_espessura {
            EixoLocal::Y => m,
            EixoLocal::X => {
                for p in &mut extrusao.pontos {
                    *p = [p[1], -p[0], p[2]];
                }
                m.compor(&QUARTO_DE_VOLTA)
            }
        };
        // Retângulo alinhado; senão, perfil de pontas em ângulo (trapézio ou paralelogramo), se a
        // opção estiver ligada; senão, com a opção do Revit, pontas em degrau. O resto continua
        // referência, com o motivo do retângulo.
        let em_angulo_ligado = self.opcoes.aceitar_pontas_em_angulo;
        let sem_degrau = |retangulo, em_angulo| PontasLidas {
            retangulo,
            em_angulo,
            simplificada: None,
        };
        let pontas = match retangulo_alinhado(&extrusao.pontos) {
            Ok(r) => sem_degrau(r, false),
            Err(motivo) => match retangulo_de_pontas_em_angulo(&extrusao.pontos) {
                Some(r) if em_angulo_ligado => sem_degrau(r, true),
                _ if !self.opcoes.revit.aceitar_pontas_em_degrau => return Err(motivo),
                _ if motivo == MotivoReferencia::RetanguloGiradoNoPlacement => return Err(motivo),
                _ => match ler_pontas(&extrusao.pontos)? {
                    p if p.em_angulo && !em_angulo_ligado => return Err(motivo),
                    p => p,
                },
            },
        };
        let PontasLidas {
            retangulo: r,
            em_angulo,
            simplificada,
        } = pontas;
        let comprimento = r.x1 - r.x0;
        let espessura = r.y1 - r.y0;
        let altura = extrusao.profundidade;
        if !(comprimento > 0.0 && espessura > 0.0 && altura > 0.0) {
            return Err(MotivoReferencia::DimensaoNula);
        }
        if [comprimento, espessura, altura]
            .iter()
            .any(|v| *v > COORDENADA_MAXIMA)
        {
            return Err(MotivoReferencia::CoordenadaForaDoLimite);
        }
        if espessura > super::geom::TETO_ESPESSURA_MM || altura > super::geom::TETO_ALTURA_MM {
            return Err(MotivoReferencia::MedidaAcimaDoTeto);
        }
        let base_z = cota_no_mundo(&m, extrusao.z).min(cota_no_mundo(&m, extrusao.z_topo()));
        if (base_z - cota_do_nivel).abs() > TOLERANCIA_ELEVACAO_MM {
            return Err(MotivoReferencia::BaseForaDoPisoDoNivel);
        }
        // Eixo. Retângulo: a linha X do placement, se ela casa com uma face ou com o meio; senão, o
        // meio. Trapézio ou paralelogramo: sempre o meio (decisão do usuário: parede editável pelo
        // eixo do meio). As pontas caem nos pontos médios delas, e a esquadria de dois cantos só se
        // junta se as duas paredes usam o mesmo tipo de linha (o cad2d junta até 1 mm).
        let sigma = m.r[2][2];
        let meio = (r.y0 + r.y1) / 2.0;
        let a = if !em_angulo && [r.y0, r.y1, meio].iter().any(|v| v.abs() <= TOLERANCIA_MM) {
            0.0
        } else {
            meio
        };
        let f0 = sigma * (r.y0 - a);
        let f1 = sigma * (r.y1 - a);
        let (lo, hi) = (f0.min(f1), f0.max(f1));
        let lado = lado_do_eixo(lo, hi, espessura).ok_or(MotivoReferencia::EixoNaoIdentificado)?;
        let inicio = plano(&m_eixo, [r.x0, a, 0.0]);
        let fim = plano(&m_eixo, [r.x1, a, 0.0]);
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
                em_angulo,
                simplificada,
                eixo_presumido,
            },
            m,
        ))
    }

    /// Qual eixo do placement é a espessura da parede, e se isso foi presumido.
    ///
    /// Sem `OpcoesDoRevit::eixo_pela_espessura`, é sempre o Y. Com ela, na ordem: o
    /// `IfcMaterialLayerSetUsage` da parede; o do tipo dela; o lado menor da caixa do contorno
    /// (presumido); e, com os lados iguais dentro de 0,1 mm, o Y (presumido). O uso vale mesmo quando
    /// contradiz o lado maior: é o caso da parede mais curta que grossa, e nele o Revit confirma o uso
    /// (números em `docs/leitor-ifc-conversao.md`).
    fn lado_da_espessura(
        &self,
        parede: u32,
        pontos: &[[f64; 3]],
    ) -> (EixoLocal, Option<EixoPresumido>) {
        if !self.opcoes.revit.eixo_pela_espessura {
            return (EixoLocal::Y, None);
        }
        let usos = &self.relacoes.eixo_da_espessura;
        let do_tipo = || usos.get(self.relacoes.tipo_do_elemento.get(&parede)?);
        if let Some(eixo) = usos.get(&parede).or_else(do_tipo) {
            return (*eixo, None);
        }
        let extensao = |k: usize| {
            let valores = pontos.iter().map(|p| p[k]);
            valores.clone().fold(f64::NEG_INFINITY, f64::max)
                - valores.fold(f64::INFINITY, f64::min)
        };
        let (x, y) = (extensao(0), extensao(1));
        if proximo(x, y) {
            (EixoLocal::Y, Some(EixoPresumido::LadosIguais))
        } else if y > x {
            (EixoLocal::X, Some(EixoPresumido::LadoMaior))
        } else {
            (EixoLocal::Y, Some(EixoPresumido::LadoMaior))
        }
    }

    /// Confere o eixo da representação `Axis` (uma polilinha de dois pontos) com o eixo lido. `None`
    /// se o elemento não tem essa representação; `Some(false)` se discorda.
    ///
    /// Parede de retângulo: as pontas do `Axis` têm de casar com as do eixo lido. Parede de
    /// trapézio ou paralelogramo (`em_angulo`): o `Axis` do ArchiCAD vai de canto a canto da face,
    /// e o eixo lido vai de meio a meio das pontas. Então só se confere a reta: o `Axis` tem de
    /// estar sobre uma das faces ou sobre a linha do meio, com a direção da parede. Na parede de ponta
    /// em degrau também: o `Axis` termina onde o Revit parou a linha da parede, e não no ponto mais
    /// distante.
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
        if geo.em_angulo || geo.simplificada.is_some() {
            // Coordenadas (s, n) de cada ponta no sistema da parede: s ao longo do eixo, n na normal.
            let nl = [-geo.u[1], geo.u[0]];
            let sn = |p: [f64; 2]| {
                let d = [p[0] - geo.inicio[0], p[1] - geo.inicio[1]];
                (
                    d[0] * geo.u[0] + d[1] * geo.u[1],
                    d[0] * nl[0] + d[1] * nl[1],
                )
            };
            let (sa, na) = sn(pa);
            let (sb, nb) = sn(pb);
            let meio = (geo.lo + geo.hi) / 2.0;
            let na_reta = [geo.lo, meio, geo.hi]
                .iter()
                .any(|k| (na - k).abs() <= TOLERANCIA_MM);
            let mesma_reta = (na - nb).abs() <= TOLERANCIA_MM && (sa - sb).abs() > TOLERANCIA_MM;
            return Some(na_reta && mesma_reta);
        }
        let direto = |p: [f64; 2], q: [f64; 2]| {
            (p[0] - q[0]).abs() <= TOLERANCIA_MM && (p[1] - q[1]).abs() <= TOLERANCIA_MM
        };
        Some(
            (direto(pa, geo.inicio) && direto(pb, geo.fim))
                || (direto(pa, geo.fim) && direto(pb, geo.inicio)),
        )
    }

    /// Geometria de uma abertura dentro de uma parede nativa: posição, largura, altura, peitoril, queda e a marca
    /// do giro (só porta, `e_porta`). `Err` com `AberturaSaiDaParede` quando ela passa do vão.
    pub(super) fn ler_geometria_da_abertura(
        &mut self,
        e: &DecodedEntity,
        parede: &ParedeGeo,
        e_porta: bool,
    ) -> Result<AberturaGeo, MotivoReferencia> {
        let placement_id = e.get_ref(5).ok_or(MotivoReferencia::PlacementAusente)?;
        let m = self.placement_do_mundo(placement_id)?;
        let itens = self
            .itens_da_representacao(e, "Body")?
            .ok_or(MotivoReferencia::SemRepresentacaoDeCorpo)?;
        if itens.is_empty() {
            return Err(MotivoReferencia::SemRepresentacaoDeCorpo);
        }
        // Acima do teto, o vão vai para referência sem percorrer os itens: a cobertura por células de
        // `formam_paralelepipedo` custa cúbico nos itens, e um arquivo hostil põe centenas num vão.
        if itens.len() > crate::opcoes::ITENS_MAXIMOS_DO_VAO {
            return Err(MotivoReferencia::VariosItensNoCorpo);
        }
        let mut caixas = Vec::with_capacity(itens.len());
        let mut s0_uni = f64::INFINITY;
        let mut s1_uni = f64::NEG_INFINITY;
        let mut n0_uni = f64::INFINITY;
        let mut n1_uni = f64::NEG_INFINITY;
        let mut z0_uni = f64::INFINITY;
        let mut z1_uni = f64::NEG_INFINITY;
        // Ponto mais baixo do fundo, quando o vão é uma malha de fundo inclinado.
        let mut mais_baixo = None;
        // A marca do giro da folha no pé, quando a porta tem uma (ver `ler_furo_com_marca`).
        let mut marca = None;
        let um_so = itens.len() == 1;
        for item in itens {
            let caixa = if um_so && self.e_malha_do_revit(item) {
                let mut malha = self.malha(item, &mut { BYTES_MAXIMOS_DA_MALHA_DO_FURO })?;
                for p in &mut malha.pontos {
                    *p = na_parede(&m, parede, *p);
                }
                let furo = match ler_furo(&malha, parede.lo, parede.hi) {
                    // A porta com a marca do giro: se o pé está na base da parede, o vão entra reto, sem a marca.
                    Err(MotivoReferencia::LateraisDoVaoNaoRetas) if e_porta => {
                        match ler_furo_com_marca(&malha, parede.lo, parede.hi) {
                            Ok(com) if (com.furo.piso - parede.base_z).abs() <= TOLERANCIA_MM => {
                                marca = Some([com.altura, com.alem_da_lateral]);
                                com.furo
                            }
                            _ => return Err(MotivoReferencia::LateraisDoVaoNaoRetas),
                        }
                    }
                    resultado => resultado?,
                };
                mais_baixo = Some(furo.mais_baixo);
                let ([s0, s1], [n0, n1]) = (furo.s, furo.n);
                (s0, s1, n0, n1, furo.piso, furo.topo)
            } else {
                let extrusao = self.extrusao_livre(item)?;
                caixa_da_extrusao_do_vao(&m, &extrusao, parede)?
            };
            let (s0, s1, n0, n1, z0, z1) = caixa;
            caixas.push(caixa);
            s0_uni = s0_uni.min(s0);
            s1_uni = s1_uni.max(s1);
            n0_uni = n0_uni.min(n0);
            n1_uni = n1_uni.max(n1);
            z0_uni = z0_uni.min(z0);
            z1_uni = z1_uni.max(z1);
        }
        // Em vãos com vários itens, exige que os sólidos formem um bloco contínuo (sem lacunas
        // que fariam dois recessos desconexos parecerem um único furo passante).
        if caixas.len() > 1 && !caixas_conectadas(&caixas, TOLERANCIA_MM) {
            return Err(MotivoReferencia::VariosItensNoCorpo);
        }
        // Com vários itens, a abertura é a caixa envolvente só se os sólidos formam essa caixa. Num vão
        // em L ou T, a envolvente sairia maior que o vão de verdade.
        if caixas.len() > 1 && !formam_paralelepipedo(&caixas) {
            return Err(MotivoReferencia::VariosItensNoCorpo);
        }
        conferir_travessia([n0_uni, n1_uni], [parede.lo, parede.hi])?;
        let largura = s1_uni - s0_uni;
        let altura = z1_uni - z0_uni;
        if !(largura > 0.0 && altura > 0.0) {
            return Err(MotivoReferencia::DimensaoNula);
        }
        let posicao = s0_uni;
        let peitoril = z0_uni - parede.base_z;
        let sai = posicao < -TOLERANCIA_ABERTURA_MM
            || posicao + largura > parede.comprimento + TOLERANCIA_ABERTURA_MM
            || peitoril < -TOLERANCIA_ABERTURA_MM
            || peitoril + altura > parede.altura + TOLERANCIA_ABERTURA_MM;
        if sai {
            return Err(MotivoReferencia::AberturaSaiDaParede);
        }
        let (posicao, largura, altura, peitoril) =
            prender_no_vao(parede, (posicao, largura, altura, peitoril))?;
        // O que desce abaixo da base da parede não a corta: a queda para na base.
        let queda = mais_baixo.map_or(0.0, |z| z0_uni - f64::max(z, parede.base_z));
        Ok(AberturaGeo {
            posicao,
            largura,
            altura,
            peitoril,
            queda: if queda > TOLERANCIA_MM { queda } else { 0.0 },
            marca,
        })
    }

    /// Se o item do vão é uma malha que as opções do Revit mandam ler como furo.
    fn e_malha_do_revit(&self, item: u32) -> bool {
        self.opcoes.revit.aceitar_furos_do_revit
            && matches!(
                self.tipo_de(item).as_deref(),
                Some("IFCTRIANGULATEDFACESET" | "IFCPOLYGONALFACESET")
            )
    }

    /// Se o vão só encosta na parede: a caixa dele toca a da parede (a até 0,1 mm), e o que as duas têm em
    /// comum é zero (até 0,1 mm) na espessura, no comprimento ou na altura. Um vão assim não tira material
    /// nenhum. O que está afastado da parede não entra: um vão longe da própria parede é sinal de que alguma
    /// das duas posições está errada.
    ///
    /// Com uma ponta em corte oblíquo, o comprimento vai só até o meio do corte, e a parede de verdade passa
    /// dele de um lado. Encostar no fim do comprimento não prova nada: só vale a espessura ou a altura.
    fn so_encosta(&mut self, e: &DecodedEntity, parede: &ParedeGeo) -> bool {
        let caixa_da_parede = [
            [0.0, parede.comprimento],
            [parede.lo, parede.hi],
            [parede.base_z, parede.base_z + parede.altura],
        ];
        let Some(caixa) = self.caixa_do_vao(e, parede) else {
            return false;
        };
        let em_comum = [0, 1, 2].map(|k| {
            let (a, b) = (caixa[k], caixa_da_parede[k]);
            a[1].min(b[1]) - a[0].max(b[0])
        });
        let onde_vale = if parede.em_angulo { 1.. } else { 0.. };
        em_comum.iter().all(|c| *c >= -TOLERANCIA_MM)
            && em_comum[onde_vale].iter().any(|c| *c <= TOLERANCIA_MM)
    }

    /// A caixa do corpo do vão nas coordenadas da parede (`s`, `n`, `z`), seja qual for a forma do perfil ou
    /// da malha. `None` se algum item não é extrusão nem malha que se leia.
    fn caixa_do_vao(&mut self, e: &DecodedEntity, parede: &ParedeGeo) -> Option<[[f64; 2]; 3]> {
        let m = self.placement_do_mundo(e.get_ref(5)?).ok()?;
        let itens = self.itens_da_representacao(e, "Body").ok()??;
        if itens.is_empty() || itens.len() > crate::opcoes::ITENS_MAXIMOS_DO_VAO {
            return None;
        }
        let mut pontos: Vec<[f64; 3]> = Vec::new();
        // Um teto só para todos os itens: um vão custa no máximo duas leituras dele, esta e a do furo.
        let mut restam = BYTES_MAXIMOS_DA_MALHA_DO_FURO;
        for item in itens {
            if self.e_malha_do_revit(item) {
                pontos.extend(self.malha(item, &mut restam).ok()?.pontos);
                continue;
            }
            let x = self.extrusao_livre(item).ok()?;
            for p in x.pontos {
                pontos.push(p);
                pontos.push([0, 1, 2].map(|k| p[k] + x.direcao[k] * x.profundidade));
            }
        }
        for p in &mut pontos {
            *p = na_parede(&m, parede, *p);
        }
        Some([0, 1, 2].map(|k| extremos(pontos.iter().map(|p| p[k]))))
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
            Some(t) if TIPOS_PORTA.contains(&t) => Ok((TipoAbertura::Porta, Some(p))),
            Some(t) if TIPOS_JANELA.contains(&t) => Ok((TipoAbertura::Janela, Some(p))),
            outro => Err(MotivoReferencia::PreenchimentoDeOutroTipo(
                outro.unwrap_or("desconhecido").to_string(),
            )),
        }
    }

    /// Fase de um elemento lida do arquivo: `Axiordos.Fase` (o nosso exportador) vale; senão o
    /// `Status` dos `Pset_*Common` (`EXISTING`, `DEMOLISH`, `NEW`). Devolve `None` quando nenhum
    /// dos dois traz um valor reconhecido (na primeira importação entra como `Existente`; na
    /// reimportação preserva a fase já marcada no projeto).
    pub(super) fn fase_do_elemento(&self, id: u32) -> Option<Fase> {
        if let Some(f) = self.propriedade_texto(id, "Axiordos", "Fase") {
            match f.to_ascii_lowercase().as_str() {
                "existente" => return Some(Fase::Existente),
                "demolir" => return Some(Fase::Demolir),
                "construir" => return Some(Fase::Construir),
                _ => {}
            }
        }
        match self.status(id).map(str::to_ascii_uppercase).as_deref() {
            Some("EXISTING") => Some(Fase::Existente),
            Some("DEMOLISH") => Some(Fase::Demolir),
            Some("NEW") => Some(Fase::Construir),
            _ => None,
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
            agregador_nativo: None,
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
    /// Vãos ignorados porque só encostam na parede (`IR032`), com o GlobalId e o nome, na ordem do arquivo: não
    /// a levam para referência. Se ela for por outro motivo, saem daqui e vão com ela.
    pub so_encostam: BTreeMap<u32, (String, String)>,
}

impl Contexto<'_> {
    /// Lê as paredes (`IfcWall`, `IfcWallStandardCase` e `IfcWallElementedCase`), em ordem de arquivo.
    pub(super) fn ler_paredes(
        &mut self,
        niveis: &[NivelLido],
        nivel_de: &HashMap<u32, usize>,
    ) -> Result<Vec<ParedeLida>, Erro> {
        let mut ids: Vec<(u32, &'static str)> = Vec::new();
        for tipo in TIPOS_PAREDE {
            ids.extend(self.ids_do_tipo(tipo).into_iter().map(|id| (id, *tipo)));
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
            let eixo_diverge = self.confere_eixo_axis(&e, &m, &geo) == Some(false);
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
                tipo,
                global_id: guid,
                nome,
                nivel,
                geo,
                fase,
                ambiente_nome,
                eixo_diverge,
            });
        }
        Ok(lidas)
    }

    /// `IR005` para as paredes que ficaram nativas: o `Axis` do arquivo não confere com o eixo do
    /// corpo, e vale o corpo. Chamado depois de `rebaixar_paredes_com_vao_nao_nativo`: a parede que
    /// vai para referência não recebe o aviso (o volume de avisos não é desalinhamento do arquivo).
    pub(super) fn avisar_eixos_divergentes(&mut self, paredes: &[ParedeLida]) {
        for p in paredes.iter().filter(|p| p.eixo_diverge) {
            self.aviso(
                "IR005",
                Some(&p.global_id),
                Some(&p.nome),
                "o eixo da representação Axis não coincide com o eixo lido do corpo: vale o corpo",
            );
        }
    }

    /// `IR029` para as paredes nativas cujo comprimento foi escolhido sem o arquivo dizer qual lado é a
    /// espessura. Como o `IR005`, só sai para a parede que ficou nativa.
    pub(super) fn avisar_eixos_presumidos(&mut self, paredes: &[ParedeLida]) {
        for p in paredes {
            let texto = match p.geo.eixo_presumido {
                None => continue,
                Some(EixoPresumido::LadoMaior) => {
                    "o arquivo não diz qual lado da parede é a espessura: o lado maior entrou como comprimento, confira"
                }
                Some(EixoPresumido::LadosIguais) => {
                    "o arquivo não diz qual lado da parede é a espessura, e os dois são iguais: o lado X do arquivo entrou como comprimento, confira"
                }
            };
            self.aviso("IR029", Some(&p.global_id), Some(&p.nome), texto);
        }
    }

    /// `IR030` para as paredes nativas com a ponta em degrau simplificada, com a forma de cada ponta, e
    /// a lista delas para quem marca o que conferir. Como o `IR005`, só a parede que ficou nativa entra.
    pub(super) fn avisar_pontas_simplificadas(
        &mut self,
        paredes: &[ParedeLida],
    ) -> Vec<ParedeSimplificada> {
        let mut lista = Vec::new();
        for p in paredes {
            let Some(PontasSimplificadas {
                pontas: [inicio, fim],
                trecho_cheio,
            }) = p.geo.simplificada
            else {
                continue;
            };
            self.aviso(
                "IR030",
                Some(&p.global_id),
                Some(&p.nome),
                format!(
                    "ponta em degrau simplificada: a parede entrou reta até o ponto mais distante ({inicio} no início e {fim} no fim)"
                ),
            );
            lista.push(ParedeSimplificada {
                parede: p.id,
                global_id: p.global_id.clone(),
                inicio,
                fim,
                trecho_cheio_mm: trecho_cheio,
                espessura_mm: p.geo.espessura,
            });
        }
        lista
    }

    /// `IR031` para as aberturas nativas cujo furo tinha o fundo inclinado, com a queda, e a lista delas para
    /// quem marca o que conferir. Como o `IR005`, só a que ficou nativa entra.
    pub(super) fn avisar_peitoris_simplificados(
        &mut self,
        aberturas: &[AberturaLida],
    ) -> Vec<PeitorilSimplificado> {
        let mut lista = Vec::new();
        for a in aberturas.iter().filter(|a| a.queda > 0.0) {
            self.aviso(
                "IR031",
                Some(&a.guid),
                Some(&a.nome),
                format!(
                    "fundo do furo inclinado: o peitoril entrou pela altura do trecho plano, e o ponto mais baixo fica {:.0} mm abaixo",
                    a.queda
                ),
            );
            lista.push(PeitorilSimplificado {
                abertura: a.id,
                parede: a.parede,
                global_id: a.guid.clone(),
                queda_mm: a.queda,
            });
        }
        lista
    }

    /// `IR035` para as portas nativas com a marca do giro da folha no pé do vão, com a altura e quanto ela passa
    /// da lateral, e a lista delas para quem marca o que conferir. Como o `IR031`, só a que ficou nativa entra.
    pub(super) fn avisar_marcas_do_giro(&mut self, aberturas: &[AberturaLida]) -> Vec<MarcaDoGiro> {
        let mut lista = Vec::new();
        for a in aberturas {
            let Some([altura, alem]) = a.marca else {
                continue;
            };
            self.aviso(
                "IR035",
                Some(&a.guid),
                Some(&a.nome),
                format!(
                    "marca do giro da folha no pé do vão, de {altura:.1} mm de altura, que passa {alem:.0} mm da lateral: o vão entrou reto, sem ela"
                ),
            );
            lista.push(MarcaDoGiro {
                abertura: a.id,
                parede: a.parede,
                global_id: a.guid.clone(),
                altura_mm: altura,
                alem_da_lateral_mm: alem,
            });
        }
        lista
    }

    /// `IR032` para os vãos que só encostam na parede. Como o `IR005`, só com a parede nativa: os da que foi
    /// para referência já saíram de `so_encostam`.
    pub(super) fn avisar_vaos_que_so_encostam(&mut self, res: &ResultadoAberturas) {
        for (guid, nome) in res.so_encostam.values() {
            self.aviso(
                "IR032",
                Some(guid),
                Some(nome),
                "o vão só encosta na parede e não a corta: ignorado",
            );
        }
    }

    /// Lê os vãos (`IfcOpeningElement` e o `StandardCase`) das paredes nativas e conta o que cada um
    /// virou, pelo próprio tipo. Vão citado por `IfcRelVoidsElement` de tipo que a conversão não lê
    /// vai como ignorado, com aviso IR013: a relação não some calada.
    pub(super) fn ler_aberturas(
        &mut self,
        paredes: &[ParedeLida],
    ) -> Result<ResultadoAberturas, Erro> {
        let indice: HashMap<u32, usize> = paredes
            .iter()
            .enumerate()
            .map(|(i, p)| (p.express, i))
            .collect();
        let mut res = ResultadoAberturas::default();
        let mut ids: Vec<(u32, &'static str)> = Vec::new();
        for tipo in TIPOS_VAO {
            ids.extend(self.ids_do_tipo(tipo).into_iter().map(|id| (id, *tipo)));
        }
        ids.sort_by_key(|(id, _)| *id);
        for (id, tipo) in ids {
            self.conferir_tempo()?;
            let Some(e) = self.decodificar(id) else {
                self.contar(tipo, Desfecho::Ignorado);
                self.aviso("IR009", None, None, format!("vão #{id} ilegível: ignorado"));
                res.desfecho_do_vao.insert(id, Desfecho::Ignorado);
                continue;
            };
            let guid = e.get_string(0).unwrap_or("").to_string();
            let nome = e.get_string(2).unwrap_or("").to_string();
            // Um vão citado por duas paredes (IfcRelVoidsElement é 1:1) não é de nenhuma delas só: vai
            // para referência, e as duas paredes que o citam vão junto (IR018, pela regra de vão que
            // não virou nativo). Sem isso, a abertura ficaria numa parede e a contagem na outra.
            if self
                .relacoes
                .vaos_citados_por_mais_de_uma_parede
                .contains(&id)
            {
                self.contar(tipo, Desfecho::Referencia);
                self.aviso(
                    "IR013",
                    Some(&guid),
                    Some(&nome),
                    "vão citado por mais de uma parede (IfcRelVoidsElement deveria ser 1:1): vai para referência, com as paredes que o citam",
                );
                self.pendente(
                    id,
                    &guid,
                    tipo,
                    &nome,
                    MotivoReferencia::VaoCitadoPorMaisDeUmaParede,
                );
                res.desfecho_do_vao.insert(id, Desfecho::Referencia);
                continue;
            }
            let Some(parede_express) = self.relacoes.parede_da_abertura.get(&id).copied() else {
                self.contar(tipo, Desfecho::Ignorado);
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
                self.contar(tipo, Desfecho::Referencia);
                self.pendente(
                    id,
                    &guid,
                    tipo,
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
                    self.contar(tipo, Desfecho::Referencia);
                    self.pendente(id, &guid, tipo, &nome, motivo);
                    res.desfecho_do_vao.insert(id, Desfecho::Referencia);
                    continue;
                }
            };
            match self.ler_geometria_da_abertura(&e, &parede.geo, tipo_vao == TipoAbertura::Porta) {
                Err(_)
                    if self.opcoes.revit.aceitar_furos_do_revit
                        && preenchedor.is_none()
                        && self.so_encosta(&e, &parede.geo) =>
                {
                    self.contar(tipo, Desfecho::Ignorado);
                    res.desfecho_do_vao.insert(id, Desfecho::Ignorado);
                    res.so_encostam.insert(id, (guid, nome));
                }
                Err(motivo) => {
                    if motivo == MotivoReferencia::AberturaSaiDaParede {
                        self.aviso(
                            "IR007",
                            Some(&guid),
                            Some(&nome),
                            "o vão sai da parede: vai para referência",
                        );
                    } else if motivo == MotivoReferencia::VaoNaoAtravessa {
                        self.aviso(
                            "IR007",
                            Some(&guid),
                            Some(&nome),
                            "o vão não atravessa a espessura da parede (recesso): vai para referência",
                        );
                    }
                    self.contar(tipo, Desfecho::Referencia);
                    self.pendente(id, &guid, tipo, &nome, motivo);
                    res.desfecho_do_vao.insert(id, Desfecho::Referencia);
                }
                Ok(geo) => {
                    // A abertura leva o Id do preenchedor (porta ou janela); o vão sem folha leva o
                    // do próprio vazio, que o exportador grava como GlobalId (`guid_ifc`), então o
                    // Id volta ao original.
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
                    if guid != guid_do_objeto {
                        self.anotar_dono(&guid, id_abertura, Some(&nome_do_objeto), true);
                    }
                    let fase = self.fase_do_elemento(preenchedor.unwrap_or(id));
                    let sentido =
                        preenchedor.and_then(|p| self.ler_sentido_abertura(p, &parede.geo));
                    if sentido.is_none()
                        && matches!(tipo_vao, TipoAbertura::Porta | TipoAbertura::Janela)
                    {
                        self.aviso(
                            "IR006",
                            Some(&guid_do_objeto),
                            Some(&nome_do_objeto),
                            "sentido de abertura não lido: o arquivo não diz a operação de giro simples, ou a posição da folha falta ou não está no plano da parede",
                        );
                    }
                    self.contar(tipo, Desfecho::Nativo);
                    res.desfecho_do_vao.insert(id, Desfecho::Nativo);
                    if let Some(p) = preenchedor {
                        res.preenchedor_escolhido.insert(p);
                    }
                    res.aberturas.push(AberturaLida {
                        express: id,
                        id: id_abertura,
                        guid: guid_do_objeto,
                        parede: parede.id,
                        tipo: tipo_vao,
                        posicao: geo.posicao,
                        largura: geo.largura,
                        altura: geo.altura,
                        peitoril: geo.peitoril,
                        sentido,
                        detalhe: if tipo_vao == TipoAbertura::Porta {
                            preenchedor.and_then(|p| self.ler_detalhe_esquadria(p))
                        } else {
                            None
                        },
                        fase,
                        nome: nome_do_objeto,
                        queda: geo.queda,
                        marca: geo.marca,
                    });
                }
            }
        }
        // Vãos citados por IfcRelVoidsElement que não são de nenhum tipo lido: ignorados, com aviso.
        let mut citados: Vec<u32> = self
            .relacoes
            .parede_da_abertura
            .keys()
            .copied()
            .filter(|v| !res.desfecho_do_vao.contains_key(v))
            .collect();
        citados.sort_unstable();
        for id in citados {
            self.conferir_tempo()?;
            let tipo = self
                .tipo_de(id)
                .unwrap_or_else(|| "DESCONHECIDO".to_string());
            let (guid, nome) = self
                .decodificar(id)
                .map(|e| {
                    (
                        e.get_string(0).unwrap_or("").to_string(),
                        e.get_string(2).unwrap_or("").to_string(),
                    )
                })
                .unwrap_or_default();
            self.contar_extra(&tipo, Desfecho::Ignorado);
            self.ja_contados.insert(id);
            self.aviso(
                "IR013",
                Some(&guid),
                Some(&nome),
                format!("vão de tipo {tipo}, que a conversão não lê: ignorado"),
            );
            res.desfecho_do_vao.insert(id, Desfecho::Ignorado);
        }
        Ok(res)
    }

    /// Uma parede nativa com um vão que não virou nativo vai inteira para referência (motivo
    /// `VaoNaoNativoNaParede`, aviso IR018 com o nome). Os vãos nativos dela e os que só encostam nela
    /// também vão, com `ParedeHospedeiraNaoNativa`: sem a parede nativa, nenhum vão tem onde furar. Assim
    /// nenhuma parede fica nativa sem o furo de uma porta ou janela que a atravessa.
    pub(super) fn rebaixar_paredes_com_vao_nao_nativo(
        &mut self,
        paredes: &mut Vec<ParedeLida>,
        res: &mut ResultadoAberturas,
    ) -> Result<(), Erro> {
        let mut mantidas = Vec::with_capacity(paredes.len());
        let mut rebaixadas: HashSet<Id<Parede>> = HashSet::new();
        for p in std::mem::take(paredes) {
            self.conferir_tempo()?;
            let vaos = self
                .relacoes
                .aberturas_da_parede
                .get(&p.express)
                .cloned()
                .unwrap_or_default();
            let algum_nao_nativo = vaos.iter().any(|v| {
                res.desfecho_do_vao.get(v) != Some(&Desfecho::Nativo)
                    && !res.so_encostam.contains_key(v)
            });
            if !algum_nao_nativo {
                mantidas.push(p);
                continue;
            }
            self.trocar_desfecho(p.tipo, Desfecho::Nativo, Desfecho::Referencia);
            // A parede e os vãos nativos dela perdem o objeto nativo: o GUID volta ao conjunto livre,
            // e a referência da parede (e da porta, que é a dona do GUID do vão) ganha o Id dele.
            self.liberar_guid(&p.global_id, p.express);
            self.pendente(
                p.express,
                &p.global_id,
                p.tipo,
                &p.nome,
                MotivoReferencia::VaoNaoNativoNaParede,
            );
            self.aviso(
                "IR018",
                Some(&p.global_id),
                Some(&p.nome),
                "parede com vão que não virou nativo: a parede inteira vai para referência",
            );
            for v in vaos {
                let de = if res.so_encostam.remove(&v).is_some() {
                    Desfecho::Ignorado
                } else {
                    Desfecho::Nativo
                };
                if res.desfecho_do_vao.get(&v) == Some(&de) {
                    let tipo_vao = self
                        .tipo_de(v)
                        .unwrap_or_else(|| "IFCOPENINGELEMENT".to_string());
                    let (guid, nome) = self
                        .decodificar(v)
                        .map(|e| {
                            (
                                e.get_string(0).unwrap_or("").to_string(),
                                e.get_string(2).unwrap_or("").to_string(),
                            )
                        })
                        .unwrap_or_default();
                    self.trocar_desfecho(&tipo_vao, de, Desfecho::Referencia);
                    self.pendente(
                        v,
                        &guid,
                        &tipo_vao,
                        &nome,
                        MotivoReferencia::ParedeHospedeiraNaoNativa,
                    );
                    res.desfecho_do_vao.insert(v, Desfecho::Referencia);
                }
            }
            rebaixadas.insert(p.id);
        }
        // Uma passada só para tirar as aberturas das paredes rebaixadas (não uma por parede). Antes,
        // soltam-se os GUIDs que elas tomaram (o da porta ou janela, no caso de vão com preenchedor).
        if !rebaixadas.is_empty() {
            let soltos: Vec<(String, u32)> = res
                .aberturas
                .iter()
                .filter(|a| rebaixadas.contains(&a.parede))
                .map(|a| (a.guid.clone(), a.express))
                .collect();
            for (guid, express) in soltos {
                self.liberar_guid(&guid, express);
            }
            res.aberturas.retain(|a| !rebaixadas.contains(&a.parede));
        }
        *paredes = mantidas;
        Ok(())
    }

    /// Conta portas e janelas (e os `StandardCase`) pelo que o vão delas virou: o preenchedor
    /// escolhido de um vão nativo é nativo; os outros, os de vão não nativo, e os sem vão (ou de
    /// vão que ficou de fora) vão para referência, com a própria malha. Preenchedor de outro tipo,
    /// citado por `IfcRelFillsElement`, também vai para referência (`PreenchimentoDeOutroTipo`).
    pub(super) fn contar_preenchedores(&mut self, res: &ResultadoAberturas) -> Result<(), Erro> {
        let mut ids: Vec<(u32, &'static str)> = Vec::new();
        for tipo in TIPOS_PORTA.iter().chain(TIPOS_JANELA) {
            ids.extend(self.ids_do_tipo(tipo).into_iter().map(|id| (id, *tipo)));
        }
        ids.sort_by_key(|(id, _)| *id);
        let lidos: HashSet<u32> = ids.iter().map(|(id, _)| *id).collect();
        for (id, tipo) in ids {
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
            // Porta ou janela sem vão, ou cujo vão não ficou nativo (ou ficou de fora): tem corpo, então
            // vai para referência com a própria malha, sem furo, em vez de sumir.
            let Some(vao) = self.relacoes.abertura_do_preenchimento.get(&id).copied() else {
                self.contar(tipo, Desfecho::Referencia);
                self.pendente(
                    id,
                    &guid,
                    tipo,
                    &nome,
                    MotivoReferencia::PortaOuJanelaSemVao,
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
                Some(Desfecho::Referencia) | Some(Desfecho::Ignorado) | None => {
                    self.contar(tipo, Desfecho::Referencia);
                    self.pendente(id, &guid, tipo, &nome, MotivoReferencia::VaoNaoNativo);
                }
            }
        }
        // Preenchedores de outro tipo (citados por IfcRelFillsElement): ignorados, com aviso.
        let mut outros: Vec<u32> = self
            .relacoes
            .abertura_do_preenchimento
            .keys()
            .copied()
            .filter(|p| !lidos.contains(p))
            .collect();
        outros.sort_unstable();
        for id in outros {
            self.conferir_tempo()?;
            let tipo = self
                .tipo_de(id)
                .unwrap_or_else(|| "DESCONHECIDO".to_string());
            let (guid, nome) = self
                .decodificar(id)
                .map(|e| {
                    (
                        e.get_string(0).unwrap_or("").to_string(),
                        e.get_string(2).unwrap_or("").to_string(),
                    )
                })
                .unwrap_or_default();
            // Com corpo, vai para referência (com a malha dele); sem corpo, sai como IR020 em
            // `montar_referencias`. Não some calado.
            self.contar_extra(&tipo, Desfecho::Referencia);
            self.ja_contados.insert(id);
            self.pendente(
                id,
                &guid,
                &tipo,
                &nome,
                MotivoReferencia::PreenchimentoDeOutroTipo(tipo.clone()),
            );
        }
        Ok(())
    }
}

impl Contexto<'_> {
    /// O tipo de operação da porta: o do próprio elemento e, se ele não traz (`$`), o do tipo dele.
    fn operacao_da_porta(&self, preenchedor: u32) -> Option<String> {
        let e = self.decodificar(preenchedor)?;
        // `NOTDEFINED` e `USERDEFINED` no elemento não dizem a operação: vale a do tipo, como sem valor.
        if let Some(valor) = e.get(11).and_then(|v| v.as_enum()) {
            let valor = valor.to_ascii_uppercase();
            if valor != "NOTDEFINED" && valor != "USERDEFINED" {
                return Some(valor);
            }
        }
        let tipo_id = *self.relacoes.tipo_do_elemento.get(&preenchedor)?;
        let et = self.decodificar(tipo_id)?;
        let tipo_nome = self.tipo_de(tipo_id).unwrap_or_default();
        let idx = if tipo_nome.ends_with("STYLE") { 8 } else { 10 };
        et.get(idx)
            .and_then(|v| v.as_enum())
            .map(str::to_ascii_uppercase)
    }

    /// O detalhe da esquadria que a operação diz: a porta de correr (`SLIDING_*`, `DOUBLE_DOOR_SLIDING`)
    /// tem uma folha de correr; a dupla (`DOUBLE_DOOR_*`) tem duas folhas. `DOUBLE_SWING_*` é o
    /// vai-e-vem de uma folha, não dupla. A porta de giro simples não tem detalhe (segue só com o sentido).
    fn ler_detalhe_esquadria(&self, preenchedor: u32) -> Option<DetalheDaEsquadria> {
        let operacao = self.operacao_da_porta(preenchedor)?;
        let correr = operacao.starts_with("SLIDING_") || operacao == "DOUBLE_DOOR_SLIDING";
        let duas_folhas = operacao.starts_with("DOUBLE_DOOR_");
        if !correr && !duas_folhas {
            return None;
        }
        Some(DetalheDaEsquadria {
            folha: if correr {
                TipoDeFolha::Correr
            } else {
                TipoDeFolha::Giro
            },
            folhas: if duas_folhas { 2 } else { 1 },
            material: None,
            acabamento: String::new(),
            codigo: None,
        })
    }

    fn ler_sentido_abertura(
        &mut self,
        preenchedor: u32,
        parede: &ParedeGeo,
    ) -> Option<SentidoAbertura> {
        // Só a folha de giro simples tem dobradiça de um lado. Porta de correr (`SLIDING_*`) e
        // dupla (`DOUBLE_DOOR_*`) não têm: mapeá-las para uma folha com dobradiça inventaria o arco de
        // giro. Sem dobradiça, o sentido fica `None` e sai o aviso IR006.
        let lado_da_operacao = |valor: &str| match valor.to_ascii_uppercase().as_str() {
            "SINGLE_SWING_LEFT" => Some(LadoPorta::Esquerda),
            "SINGLE_SWING_RIGHT" => Some(LadoPorta::Direita),
            _ => None,
        };
        let e = self.decodificar(preenchedor)?;
        let mut operacao = e
            .get(11)
            .and_then(|v| v.as_enum())
            .and_then(lado_da_operacao)
            .or_else(|| {
                e.get(10)
                    .and_then(|v| v.as_enum())
                    .and_then(lado_da_operacao)
            });
        if operacao.is_none()
            && let Some(tipo_id) = self.relacoes.tipo_do_elemento.get(&preenchedor).copied()
            && let Some(et) = self.decodificar(tipo_id)
        {
            let tipo_nome = self.tipo_de(tipo_id).unwrap_or_default();
            let idx = if tipo_nome.ends_with("STYLE") { 8 } else { 10 };
            operacao = et
                .get(idx)
                .and_then(|v| v.as_enum())
                .and_then(lado_da_operacao);
        }
        let operacao = operacao?;
        // Sem o placement da porta, ou com ele torto, não há como saber para que lado ela abre.
        let m = self.placement_do_mundo(e.get_ref(5)?).ok()?;
        // O IFC põe a dobradiça no X local negativo da porta em SINGLE_SWING_LEFT, e no positivo em
        // SINGLE_SWING_RIGHT. Se o X da porta aponta contra o início→fim da parede (`s < 0`), o negativo
        // cai no fim do vão. Por isso a conta é `(operação == LEFT) == (s < 0)`.
        let x = m.girar([1.0, 0.0, 0.0]);
        let y = m.girar([0.0, 1.0, 0.0]);
        let s = x[0] * parede.u[0] + x[1] * parede.u[1];
        let nl = [-parede.u[1], parede.u[0]];
        let nl_ref = if parede.lado == LadoReferencia::Direito {
            [-nl[0], -nl[1]]
        } else {
            nl
        };
        let r = y[0] * nl_ref[0] + y[1] * nl_ref[1];
        // Porta fora do plano da parede (girada, por exemplo): o X ou o Y não se alinham com ela.
        if s.abs() < 0.5 || r.abs() < 0.5 {
            return None;
        }
        let abre_para_referencia = r > 0.0;
        let dobradica_no_fim = (operacao == LadoPorta::Esquerda) == (s < 0.0);
        // O desenho do `cad2d` põe a dobradiça no fim quando `(dobradica == Esquerda) == ref_pos`, com
        // `ref_pos` verdadeiro fora do lado Direito. Aqui a conta é a inversa, para a mesma ponta.
        let ref_pos = parede.lado != LadoReferencia::Direito;
        let dobradica = if dobradica_no_fim == ref_pos {
            LadoPorta::Esquerda
        } else {
            LadoPorta::Direita
        };
        Some(SentidoAbertura {
            dobradica,
            abre_para_referencia,
        })
    }
}

/// Um ponto do vão nas coordenadas da parede: ao longo do comprimento a partir do início, na espessura
/// (como `ParedeGeo::lo` e `hi`) e a cota no mundo.
fn na_parede(m: &Transformacao, parede: &ParedeGeo, p: [f64; 3]) -> [f64; 3] {
    let q = m.aplicar(p);
    let d = [q[0] - parede.inicio[0], q[1] - parede.inicio[1]];
    let u = parede.u;
    [d[0] * u[0] + d[1] * u[1], d[1] * u[0] - d[0] * u[1], q[2]]
}

fn caixa_da_extrusao_do_vao(
    m: &Transformacao,
    extrusao: &Extrusao,
    parede: &ParedeGeo,
) -> Result<(f64, f64, f64, f64, f64, f64), MotivoReferencia> {
    let dir_mundo = m.girar(extrusao.direcao);
    if !e_vertical_unitario(dir_mundo) {
        let ao_longo_da_espessura = dir_mundo[2].abs() <= TOLERANCIA_ANGULAR
            && (dir_mundo[0] * parede.u[0] + dir_mundo[1] * parede.u[1]).abs()
                <= TOLERANCIA_ANGULAR;
        if ao_longo_da_espessura {
            return caixa_vao_na_espessura(m, extrusao, parede);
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
    let nl = [-parede.u[1], parede.u[0]];
    let cantos = [(r.x0, r.y0), (r.x1, r.y0), (r.x1, r.y1), (r.x0, r.y1)];
    let mut sn: Vec<(f64, f64)> = Vec::with_capacity(4);
    for (x, y) in cantos {
        let p = plano(m, [x, y, 0.0]);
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
    let base = cota_no_mundo(m, extrusao.z).min(cota_no_mundo(m, extrusao.z_topo()));
    let topo = cota_no_mundo(m, extrusao.z).max(cota_no_mundo(m, extrusao.z_topo()));
    Ok((s0, s1, n0, n1, base, topo))
}

/// Vão extrudado ao longo da espessura da parede (a direção da extrusão é a normal da parede): a
/// planta do vão é o retângulo (s, z) do perfil, e a espessura é o trecho em n.
fn caixa_vao_na_espessura(
    m: &Transformacao,
    extrusao: &Extrusao,
    parede: &ParedeGeo,
) -> Result<(f64, f64, f64, f64, f64, f64), MotivoReferencia> {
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
    Ok((s0, s1, n0, n1, z0, z1))
}

/// Prende a medida do vão à faixa do modelo depois da tolerância de 0,1 mm: posição e peitoril não
/// negativos (o modelo recusa número negativo, e o ruído do arquivo chega a -1e-12), e o vão dentro
/// do comprimento e da altura da parede. Só mexe no que a tolerância deixou passar. Largura ou
/// altura que não sobra positiva depois disso: o vão está fora da parede.
fn prender_no_vao(
    parede: &ParedeGeo,
    (posicao, largura, altura, peitoril): (f64, f64, f64, f64),
) -> Result<(f64, f64, f64, f64), MotivoReferencia> {
    let posicao = posicao.max(0.0);
    let peitoril = peitoril.max(0.0);
    let largura = largura.min(parede.comprimento - posicao);
    let altura = altura.min(parede.altura - peitoril);
    if !(largura > 0.0 && altura > 0.0) {
        return Err(MotivoReferencia::AberturaSaiDaParede);
    }
    Ok((posicao, largura, altura, peitoril))
}

/// Pontos do plano (mm) como `PontoPlanta`, na mesma ordem.
pub(super) fn pontos_planta(pontos: &[[f64; 2]]) -> Vec<PontoPlanta> {
    pontos
        .iter()
        .map(|p| PontoPlanta::novo(p[0], p[1]))
        .collect()
}

/// Uma caixa do vão: `(s0, s1, n0, n1, z0, z1)`.
type CaixaDoVao = (f64, f64, f64, f64, f64, f64);

fn formam_paralelepipedo(caixas: &[CaixaDoVao]) -> bool {
    let sobrepoe = |a: &CaixaDoVao, b: &CaixaDoVao| {
        let interseciona =
            |a0: f64, a1: f64, b0: f64, b1: f64| a1.min(b1) - a0.max(b0) > TOLERANCIA_MM;
        interseciona(a.0, a.1, b.0, b.1)
            && interseciona(a.2, a.3, b.2, b.3)
            && interseciona(a.4, a.5, b.4, b.5)
    };
    for i in 0..caixas.len() {
        for j in (i + 1)..caixas.len() {
            if sobrepoe(&caixas[i], &caixas[j]) {
                return false;
            }
        }
    }
    let cortes = |face: fn(&CaixaDoVao) -> (f64, f64)| -> Vec<f64> {
        let mut valores: Vec<f64> = caixas
            .iter()
            .flat_map(|c| {
                let (a, b) = face(c);
                [a, b]
            })
            .collect();
        valores.sort_by(f64::total_cmp);
        let mut reunidos: Vec<f64> = Vec::new();
        for v in valores {
            if reunidos
                .last()
                .is_none_or(|ultimo| v - ultimo > TOLERANCIA_MM)
            {
                reunidos.push(v);
            }
        }
        reunidos
    };
    let xs = cortes(|c| (c.0, c.1));
    let ys = cortes(|c| (c.2, c.3));
    let zs = cortes(|c| (c.4, c.5));
    let tol = TOLERANCIA_MM;
    for x in xs.windows(2) {
        for y in ys.windows(2) {
            for z in zs.windows(2) {
                let coberta = caixas.iter().any(|c| {
                    c.0 <= x[0] + tol
                        && c.1 >= x[1] - tol
                        && c.2 <= y[0] + tol
                        && c.3 >= y[1] - tol
                        && c.4 <= z[0] + tol
                        && c.5 >= z[1] - tol
                });
                if !coberta {
                    return false;
                }
            }
        }
    }
    true
}

/// Verifica se todas as caixas `(s0, s1, n0, n1, z0, z1)` formam um único componente conexo em 3D
/// (encostando ou se sobrepondo dentro de `tol`).
fn caixas_conectadas(caixas: &[(f64, f64, f64, f64, f64, f64)], tol: f64) -> bool {
    if caixas.len() <= 1 {
        return true;
    }
    let tocam = |a: (f64, f64, f64, f64, f64, f64), b: (f64, f64, f64, f64, f64, f64)| {
        a.0 <= b.1 + tol
            && b.0 <= a.1 + tol
            && a.2 <= b.3 + tol
            && b.2 <= a.3 + tol
            && a.4 <= b.5 + tol
            && b.4 <= a.5 + tol
    };
    let mut visitados = vec![false; caixas.len()];
    let mut fila = vec![0usize];
    visitados[0] = true;
    let mut total = 1usize;
    while let Some(i) = fila.pop() {
        for j in 0..caixas.len() {
            if !visitados[j] && tocam(caixas[i], caixas[j]) {
                visitados[j] = true;
                total += 1;
                fila.push(j);
            }
        }
    }
    total == caixas.len()
}
