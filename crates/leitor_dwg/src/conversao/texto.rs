//! TEXT, ATTDEF, MTEXT, INSERT e os ATTRIB dentro do INSERT.

use acadrust::entities::{
    AttributeDefinition, AttributeEntity, Insert, MText, Text, TextHorizontalAlignment,
    TextVerticalAlignment,
};
use acadrust::types::Vector3;
use modelo::{Atributo, DefinicaoAtributo, Forma2D, Insercao, Texto, TextoMultilinha, Vetor3D};

use super::entidades::propriedades;
use super::{Ctx, graus, v3};

fn alinhamento_h(h: TextHorizontalAlignment) -> i32 {
    match h {
        TextHorizontalAlignment::Left => 0,
        TextHorizontalAlignment::Center => 1,
        TextHorizontalAlignment::Right => 2,
        TextHorizontalAlignment::Aligned => 3,
        TextHorizontalAlignment::Middle => 4,
        TextHorizontalAlignment::Fit => 5,
    }
}

fn alinhamento_v(v: TextVerticalAlignment) -> i32 {
    match v {
        TextVerticalAlignment::Baseline => 0,
        TextVerticalAlignment::Bottom => 1,
        TextVerticalAlignment::Middle => 2,
        TextVerticalAlignment::Top => 3,
    }
}

/// O ponto de alinhamento vale (e é gravado) só com alinhamento diferente do padrão; no padrão
/// o leitor de DXF o iguala à posição, e a conversão faz o mesmo.
fn ponto_de_alinhamento(h: i32, v: i32, posicao: Vetor3D, alinhamento: Option<&Vector3>) -> Vetor3D {
    if h == 0 && v == 0 {
        posicao
    } else {
        alinhamento.map_or(posicao, v3)
    }
}

impl Ctx<'_> {
    pub(super) fn texto_simples(&mut self, t: &Text) -> Forma2D {
        let h = alinhamento_h(t.horizontal_alignment);
        let v = alinhamento_v(t.vertical_alignment);
        let posicao = v3(&t.insertion_point);
        Forma2D::Texto(Texto {
            posicao,
            ponto_alinhamento: ponto_de_alinhamento(h, v, posicao, t.alignment_point.as_ref()),
            altura: t.height,
            rotacao: graus(t.rotation),
            fator_largura: t.width_factor,
            inclinacao: graus(t.oblique_angle),
            valor: t.value.clone(),
            estilo: t.style.clone(),
            alinhamento_h: h,
            alinhamento_v: v,
            espelho: i32::from(t.generation_flags),
        })
    }

    /// O texto de um ATTDEF ou de um ATTRIB (os dois têm os mesmos campos).
    #[allow(clippy::too_many_arguments)]
    fn texto_de_atributo(
        &self,
        valor: &str,
        posicao: &Vector3,
        alinhamento: &Vector3,
        altura: f64,
        rotacao: f64,
        fator_largura: f64,
        inclinacao: f64,
        estilo: &str,
        geracao: i16,
        h: i32,
        v: i32,
    ) -> Texto {
        let posicao = v3(posicao);
        Texto {
            posicao,
            ponto_alinhamento: ponto_de_alinhamento(h, v, posicao, Some(alinhamento)),
            altura,
            rotacao: graus(rotacao),
            fator_largura,
            inclinacao: graus(inclinacao),
            valor: valor.to_owned(),
            estilo: estilo.to_owned(),
            alinhamento_h: h,
            alinhamento_v: v,
            espelho: i32::from(geracao),
        }
    }

    pub(super) fn definicao_de_atributo(&mut self, d: &AttributeDefinition) -> Forma2D {
        let texto = self.texto_de_atributo(
            &d.default_value,
            &d.insertion_point,
            &d.alignment_point,
            d.height,
            d.rotation,
            d.width_factor,
            d.oblique_angle,
            &d.text_style,
            d.text_generation_flags,
            i32::from(d.horizontal_alignment.to_value()),
            i32::from(d.vertical_alignment.to_value()),
        );
        Forma2D::DefinicaoAtributo(DefinicaoAtributo {
            texto,
            etiqueta: d.tag.clone(),
            opcoes: d.flags.to_bits(),
            pergunta: d.prompt.clone(),
        })
    }

    fn atributo(&self, a: &AttributeEntity) -> Atributo {
        Atributo {
            comuns: propriedades(&a.common, &a.normal),
            texto: self.texto_de_atributo(
                &a.value,
                &a.insertion_point,
                &a.alignment_point,
                a.height,
                a.rotation,
                a.width_factor,
                a.oblique_angle,
                &a.text_style,
                a.text_generation_flags,
                i32::from(a.horizontal_alignment.to_value()),
                i32::from(a.vertical_alignment.to_value()),
            ),
            etiqueta: a.tag.clone(),
            opcoes: a.flags.to_bits(),
        }
    }

    pub(super) fn texto_multilinha(&mut self, m: &MText) -> Forma2D {
        Forma2D::TextoMultilinha(TextoMultilinha {
            posicao: v3(&m.insertion_point),
            altura: m.height,
            largura_caixa: m.rectangle_width,
            anexo: m.attachment_point as i32,
            direcao: m.drawing_direction as i32,
            rotacao: graus(m.rotation),
            valor: m.value.clone(),
            estilo: m.style.clone(),
            estilo_espacamento: m.line_spacing_style as i32,
            fator_espacamento: m.line_spacing_factor,
        })
    }

    pub(super) fn insercao(&mut self, i: &Insert) -> Forma2D {
        if i.is_array() || i.is_minsert() {
            self.avisar("Inserção em matriz (MINSERT) lida só com a primeira cópia.");
        }
        Forma2D::Insercao(Insercao {
            nome_bloco: i.block_name.clone(),
            posicao: v3(&i.insert_point),
            escala: Vetor3D::novo(i.x_scale(), i.y_scale(), i.z_scale()),
            rotacao: graus(i.rotation),
            atributos: i.attributes.iter().map(|a| self.atributo(a)).collect(),
        })
    }
}
