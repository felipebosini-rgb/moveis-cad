//! DIMENSION: as sete cotas que o documento representa e os ajustes da cota (XDATA
//! ACAD/DSTYLE).
//!
//! A conversão dá o que o leitor de DXF do `cad2d` daria para o que o gravador de DXF da
//! `acadrust` escreve: cada campo vai para o mesmo grupo (ver `write_dimension_base` e
//! `write_dimension_*` da biblioteca). Em particular:
//!
//! - raio: o grupo 10 é o `angle_vertex` (o centro) e o 15 é o `definition_point`; diâmetro:
//!   o 10 é o `definition_point` e o 15 é o `angle_vertex`;
//! - o texto (grupo 1) é o `text_override()`; vazio = a medida;
//! - ângulos em radianos viram graus (`text_rotation`, grupo 53, e `rotation` da linear, 50);
//!   `horizontal_direction` (51) e `ext_line_rotation` (52) o documento não guarda;
//! - o 42 já vem multiplicado pelo DIMLFAC: nas cotas linear e alinhada o documento guarda a
//!   medida sem o fator;
//! - ARC_DIMENSION e LARGE_RADIAL_DIMENSION o documento não representa: são contadas.
//!
//! A associatividade (DIMASSOC) é convertida em `associacoes`, no fim da conversão.

use acadrust::entities::{Dimension, DimensionBase};
use acadrust::types::{DxfVersion, Handle};
use acadrust::xdata::{ExtendedData, XDataValue};
use cad2d::documento::{codigo_de_estilo_cota, codigo_de_seta, fator_de_escala_linear};
use modelo::{Cota, Forma2D, TipoCota};

use super::{Ctx, graus, v3};

impl Ctx<'_> {
    /// Converte a cota. `None`: tipo que o documento não representa (contado).
    pub(super) fn cota(&mut self, d: &Dimension) -> Option<Forma2D> {
        let mut c = Cota::default();
        // Bits do grupo 70 do DXF (sem o 0x20 e o 0x80, que `preencher_base` trata).
        let bits_tipo;
        match d {
            Dimension::Linear(x) => {
                bits_tipo = TipoCota::Linear.bits();
                c.ponto_definicao = v3(&x.definition_point);
                c.ponto13 = v3(&x.first_point);
                c.ponto14 = v3(&x.second_point);
                c.rotacao = graus(x.rotation);
            }
            Dimension::Aligned(x) => {
                bits_tipo = TipoCota::Alinhada.bits();
                c.ponto_definicao = v3(&x.definition_point);
                c.ponto13 = v3(&x.first_point);
                c.ponto14 = v3(&x.second_point);
            }
            Dimension::Radius(x) => {
                bits_tipo = TipoCota::Raio.bits();
                // No raio o grupo 10 é o centro e o 15 é o ponto no círculo.
                c.ponto_definicao = v3(&x.angle_vertex);
                c.ponto15 = v3(&x.definition_point);
                c.comprimento_guia = x.leader_length;
            }
            Dimension::Diameter(x) => {
                bits_tipo = TipoCota::Diametro.bits();
                c.ponto_definicao = v3(&x.definition_point);
                c.ponto15 = v3(&x.angle_vertex);
                c.comprimento_guia = x.leader_length;
            }
            Dimension::Angular2Ln(x) => {
                bits_tipo = TipoCota::Angular2Linhas.bits();
                c.ponto_definicao = v3(&x.definition_point);
                c.ponto13 = v3(&x.first_point);
                c.ponto14 = v3(&x.second_point);
                c.ponto15 = v3(&x.angle_vertex);
                c.ponto16 = v3(&x.dimension_arc);
            }
            Dimension::Angular3Pt(x) => {
                bits_tipo = TipoCota::Angular3Pontos.bits();
                c.ponto_definicao = v3(&x.definition_point);
                c.ponto13 = v3(&x.first_point);
                c.ponto14 = v3(&x.second_point);
                c.ponto15 = v3(&x.angle_vertex);
            }
            Dimension::Ordinate(x) => {
                bits_tipo = TipoCota::Ordenada.bits();
                c.ponto_definicao = v3(&x.definition_point);
                c.ponto13 = v3(&x.feature_location);
                c.ponto14 = v3(&x.leader_endpoint);
                c.ordenada_em_x = x.is_ordinate_type_x;
            }
            Dimension::Arc(_) => {
                self.ignorar("ARC_DIMENSION");
                return None;
            }
            Dimension::LargeRadial(_) => {
                self.ignorar("LARGE_RADIAL_DIMENSION");
                return None;
            }
        }
        c.tipo = TipoCota::de_bits(bits_tipo);
        self.preencher_base(&mut c, d.base());
        if self.doc.version < DxfVersion::AC1015 {
            // O DWG de R13 e R14 não guarda a medida (grupo 42): calcula pela geometria, como o
            // gravador de DXF faria com o mesmo desenho.
            c.medida = d.stored_measurement();
        } else if let Dimension::Ordinate(x) = d {
            // O leitor de DWG da `acadrust` 0.6.9 descarta o 42 guardado da ordenada e o
            // recalcula pela geometria (sem o DIMLFAC). O AutoCAD guarda a medida com o fator:
            // multiplica-se por ele abaixo, depois dos ajustes da cota.
            c.medida = x.measurement();
        }
        self.ajustes_da_cota(&mut c, &d.base().common.extended_data);
        if matches!(d, Dimension::Ordinate(_)) && self.doc.version >= DxfVersion::AC1015 {
            let com_fator = c.medida * fator_de_escala_linear(&self.saida, &c);
            if com_fator.is_finite() {
                c.medida = com_fator;
            }
        }
        self.medida_sem_fator(&mut c);
        Some(Forma2D::Cota(c))
    }

    /// Campos que todas as cotas têm (a base da DIMENSION).
    fn preencher_base(&mut self, c: &mut Cota, base: &DimensionBase) {
        c.nome_bloco = base.block_name.clone();
        c.estilo = if base.style_name.is_empty() {
            "Standard".to_owned()
        } else {
            base.style_name.clone()
        };
        c.texto = base.text_override().unwrap_or_default().to_owned();
        c.ponto_texto = v3(&base.text_middle_point);
        c.medida = base.actual_measurement;
        c.rotacao_texto = graus(base.text_rotation);
        c.anexo = base.attachment_point as i32;
        c.texto_movido = base.text_user_positioned;
    }

    /// O 42 do arquivo já vem multiplicado pelo DIMLFAC; o programa guarda a medida sem o
    /// fator, só nas cotas linear e alinhada (as que ele recalcula). O ajuste da cota vale mais
    /// que o estilo (já convertido antes das entidades).
    fn medida_sem_fator(&mut self, c: &mut Cota) {
        if !matches!(c.tipo, TipoCota::Linear | TipoCota::Alinhada) {
            return;
        }
        if self.doc.version < DxfVersion::AC1015 {
            // R13 e R14: a medida foi calculada pela geometria (o arquivo não a guarda), e a
            // geometria já é a medida sem o fator.
            return;
        }
        let sem_fator = c.medida / fator_de_escala_linear(&self.saida, c);
        if sem_fator.is_finite() {
            c.medida = sem_fator;
        } else {
            // Fator minúsculo: a divisão estoura. A medida fica como veio.
            self.avisar(
                "Fator de escala linear (DIMLFAC) minúsculo demais: a medida da cota ficou como \
                 veio no arquivo, sem a divisão pelo fator.",
            );
        }
    }

    /// Ajustes da cota no XDATA: registro ACAD, texto DSTYLE, `{`, pares (código do DIMSTYLE
    /// como inteiro curto, valor), `}`. Os blocos de seta (341 a 344) e o estilo de texto (340)
    /// vêm por handle e são guardados pelo nome. Fica de fora o que o documento não guarda.
    fn ajustes_da_cota(&mut self, c: &mut Cota, dados: &ExtendedData) {
        let Some(valores) = dados.records().iter().find_map(|r| {
            let abre = r.application_name.trim().eq_ignore_ascii_case("ACAD")
                && matches!(r.values.first(), Some(XDataValue::String(s))
                    if s.trim().eq_ignore_ascii_case("DSTYLE"))
                && matches!(r.values.get(1), Some(XDataValue::ControlString(s))
                    if s.trim() == "{");
            if abre { r.values.get(2..) } else { None }
        }) else {
            return;
        };
        let mut descartou = false;
        let mut k = 0;
        while let (Some(XDataValue::Integer16(codigo)), Some(valor)) =
            (valores.get(k), valores.get(k + 1))
        {
            let codigo = i32::from(*codigo);
            k += 2;
            match valor {
                XDataValue::Handle(h) if codigo == 340 => {
                    match self.estilo_de_texto_do_ajuste(*h) {
                        Some(nome) => c.ajustar(codigo, nome),
                        None => descartou = true,
                    }
                }
                XDataValue::Handle(h) if codigo_de_seta(codigo) => match self.bloco_do_ajuste(*h) {
                    Some(nome) => c.ajustar(codigo, nome),
                    None => descartou = true,
                },
                _ if !codigo_de_estilo_cota(codigo) => descartou = true,
                XDataValue::String(s) => c.ajustar(codigo, s.clone()),
                XDataValue::Real(r) if !r.is_finite() => descartou = true,
                XDataValue::Real(r) => c.ajustar(codigo, real_como_no_dxf(*r)),
                XDataValue::Integer16(i) => c.ajustar(codigo, i.to_string()),
                _ => descartou = true,
            }
        }
        if descartou {
            self.avisar(
                "Ajuste de cota não lido (estilo de texto ou variável sem suporte). O desenho da \
                 cota fica igual, mas, se a cota for recalculada, volta ao valor do estilo.",
            );
        }
    }

    /// Nome do bloco pelo handle do BLOCK_RECORD. Handle nulo = nenhum bloco (seta cheia):
    /// `Some("")`. `None`: nenhum bloco com esse handle.
    fn bloco_do_ajuste(&self, handle: Handle) -> Option<String> {
        if handle.is_null() {
            return Some(String::new());
        }
        self.nome_de_bloco.get(&handle).cloned()
    }

    /// Nome do estilo de texto pelo handle. Handle nulo = `Standard`. `None`: nenhum estilo com
    /// esse handle.
    fn estilo_de_texto_do_ajuste(&self, handle: Handle) -> Option<String> {
        if handle.is_null() {
            return Some("Standard".to_owned());
        }
        self.nome_de_estilo_de_texto.get(&handle).cloned()
    }
}

/// O número como o gravador de DXF da `acadrust` o escreve (o leitor de DXF guarda esse texto):
/// o menor texto que volta ao mesmo valor, com `.0` se for inteiro; notação científica nos
/// extremos. Quem chama já descartou o não finito (o gravador o escreveria como `0.0`).
fn real_como_no_dxf(v: f64) -> String {
    let a = v.abs();
    if a != 0.0 && !(1e-15..1e15).contains(&a) {
        return format!("{v:.16e}");
    }
    let mut texto = format!("{v}");
    if !texto.contains('.') {
        texto.push_str(".0");
    }
    texto
}

// ---------------------------------------------------------------------------------------
// Cota associativa (DIMASSOC)
// ---------------------------------------------------------------------------------------

use acadrust::objects::{AssocDimensionReference, AssociativeData, ObjectType};
use modelo::{Entidade2D, Id, LigacaoCota};
use std::collections::HashMap;

/// Onde uma entidade ficou no documento: no modelo ou na folha de índice dado.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Lista {
    Modelo,
    Folha(usize),
}

impl Ctx<'_> {
    /// Onde cada entidade ficou (lista e posição), montado uma vez: procurar uma por uma seria
    /// quadrático em desenho com milhares de cotas. As posições não mudam durante a ligação.
    fn indice_de_entidades(&self) -> HashMap<Id<Entidade2D>, (Lista, usize)> {
        let mut m = HashMap::new();
        for (p, e) in self.saida.modelo.iter().enumerate() {
            m.entry(e.id).or_insert((Lista::Modelo, p));
        }
        for (f, folha) in self.saida.folhas.iter().enumerate() {
            for (p, e) in folha.entidades.iter().enumerate() {
                m.entry(e.id).or_insert((Lista::Folha(f), p));
            }
        }
        m
    }

    fn entidade_em(&self, lista: Lista, posicao: usize) -> Option<&Entidade2D> {
        match lista {
            Lista::Modelo => self.saida.modelo.get(posicao),
            Lista::Folha(f) => self.saida.folhas.get(f)?.entidades.get(posicao),
        }
    }

    fn entidade_em_mut(&mut self, lista: Lista, posicao: usize) -> Option<&mut Entidade2D> {
        match lista {
            Lista::Modelo => self.saida.modelo.get_mut(posicao),
            Lista::Folha(f) => self.saida.folhas.get_mut(f)?.entidades.get_mut(posicao),
        }
    }

    /// Liga as pontas das cotas às entidades pelos objetos DIMASSOC, como o leitor de DXF.
    /// Só vale a ligação entre entidades da mesma lista (modelo ou a mesma folha); entidade
    /// dentro de bloco, de outro espaço ou referência que o documento não trata deixa a ponta
    /// solta, e a conversão avisa uma vez.
    pub(super) fn associacoes(&mut self) {
        let doc = self.doc;
        // Ordem estável: pelo handle do objeto.
        let mut objetos: Vec<_> = doc
            .objects
            .iter()
            .filter_map(|(h, o)| match o {
                ObjectType::Associative(a) => match &a.data {
                    AssociativeData::DimensionAssociation(d) if !d.dimension.is_null() => {
                        Some((*h, d))
                    }
                    _ => None,
                },
                _ => None,
            })
            .collect();
        objetos.sort_by_key(|(h, _)| *h);
        if objetos.is_empty() {
            return;
        }
        self.saida.tem_associacao = true;
        let indice = self.indice_de_entidades();
        let mut soltas = 0usize;
        for (_, assoc) in objetos {
            let Some(id_cota) = self.ids.get(&assoc.dimension).copied() else {
                continue;
            };
            let Some((lista, pos)) = indice.get(&id_cota).copied() else {
                continue;
            };
            if !matches!(
                self.entidade_em(lista, pos).map(|e| &e.forma),
                Some(Forma2D::Cota(_))
            ) {
                continue;
            }
            let bits = assoc.associativity & 15;
            let mut ligacoes: [Option<LigacaoCota>; 4] = [None; 4];
            let correntes_validas = (0..4)
                .filter(|j| bits & (1 << j) != 0)
                .all(|j| assoc.references[j].len() <= 1);
            for (j, ligacao_j) in ligacoes.iter_mut().enumerate() {
                if bits & (1 << j) == 0 {
                    continue;
                }
                let referencia = assoc.references[j].first();
                // Com ponta encadeada o leitor de DXF não consegue casar bits e pontas:
                // todas ficam soltas.
                let Some(ligacao) = (correntes_validas)
                    .then(|| referencia_tratada(referencia))
                    .flatten()
                else {
                    soltas += 1;
                    continue;
                };
                let alvo = referencia
                    .and_then(|r| r.xrefs.first())
                    .and_then(|h| self.ids.get(h).copied())
                    .and_then(|id| indice.get(&id).map(|(l, p)| (id, *l, *p)))
                    .filter(|(_, l, p)| {
                        *l == lista
                            && !matches!(
                                self.entidade_em(*l, *p).map(|e| &e.forma),
                                Some(Forma2D::Cota(_))
                            )
                    });
                match alvo {
                    Some((id_alvo, _, _)) => {
                        let mut l = ligacao;
                        l.entidade = Some(id_alvo);
                        *ligacao_j = Some(l);
                    }
                    None => soltas += 1,
                }
            }
            if let Some(e) = self.entidade_em_mut(lista, pos)
                && let Forma2D::Cota(c) = &mut e.forma
            {
                c.ligacao_espaco = i32::from(assoc.trans_space);
                c.ligacao_rotacao = i32::from(assoc.rotated_type);
                for (j, l) in ligacoes.iter().enumerate() {
                    if let Some(l) = l {
                        c.ligacoes[j] = *l;
                    }
                }
            }
        }
        if soltas > 0 {
            self.avisar(format!(
                "{soltas} ponta(s) de cota associativa ficaram soltas: a entidade está dentro de \
                 bloco, em outro espaço, é de tipo não lido ou a referência não é tratada nesta versão."
            ));
        }
    }
}

/// A ligação que uma referência `AcDbOsnapPointRef` descreve, ou `None` se o documento não a
/// trata (outra classe, mais de um objeto, interseção, caminho externo): a mesma regra do
/// leitor de DXF.
fn referencia_tratada(r: Option<&AssocDimensionReference>) -> Option<LigacaoCota> {
    let padrao = AssocDimensionReference::default();
    let r = r.unwrap_or(&padrao);
    if !r.class_name.eq_ignore_ascii_case("AcDbOsnapPointRef") {
        return None;
    }
    if r.xrefs.len() > 1
        || !r.xref_paths.is_empty()
        || !r.intersection_objects.is_empty()
        || !r.intersection_xref_paths.is_empty()
    {
        return None;
    }
    if !r.osnap_distance.is_finite()
        || !(r.osnap_point.x.is_finite()
            && r.osnap_point.y.is_finite()
            && r.osnap_point.z.is_finite())
    {
        // Número inválido: a ponta fica solta (e contada), nunca com NaN no documento.
        return None;
    }
    let guarda_principal =
        AssocDimensionReference::stores_main_subentity(r.osnap_type, r.xrefs.len());
    Some(LigacaoCota {
        entidade: None,
        osnap: i32::from(r.osnap_type),
        subentidade: if guarda_principal {
            r.main_subent_type
        } else {
            2
        },
        marcador: if guarda_principal {
            r.main_gs_marker
        } else {
            0
        },
        parametro: r.osnap_distance,
        ponto: v3(&r.osnap_point),
        ultimo: 0,
        objeto: None,
    })
}
