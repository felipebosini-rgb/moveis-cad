//! Cabeçalho, camadas, tipos de linha e estilos de texto.
//!
//! As tabelas começam com o que o documento novo traz (camada `0`, `Continuous`, `Standard`) e
//! cada registro do DWG entra no lugar do que tem o mesmo nome: é o que o leitor de DXF faz.

use acadrust::Color;
use acadrust::tables::LineType;
use modelo::{Camada, ESPESSURA_PADRAO, EstiloTexto, TipoLinha, mesmo_nome};

use super::{Ctx, graus};
use acadrust::types::LineWeight;

/// Espessura de linha do DWG -> centésimos de mm do documento (-1 camada, -2 bloco, -3 padrão).
pub(crate) fn espessura(peso: &LineWeight) -> i32 {
    match peso {
        LineWeight::ByLayer => modelo::ESPESSURA_POR_CAMADA,
        LineWeight::ByBlock => modelo::ESPESSURA_POR_BLOCO,
        LineWeight::Default => ESPESSURA_PADRAO,
        LineWeight::Value(v) => i32::from(*v),
    }
}

impl Ctx<'_> {
    /// `$INSUNITS` e `$LTSCALE`.
    pub(super) fn cabecalho(&mut self) {
        self.saida.unidade = i32::from(self.doc.header.insertion_units);
        self.saida.escala_tipos_linha = self.doc.header.linetype_scale;
        if !self.saida.escala_tipos_linha.is_finite() {
            self.saida.escala_tipos_linha = 1.0;
            self.avisar("$LTSCALE com número inválido: usado 1.");
        }
    }

    pub(super) fn tabelas(&mut self) {
        self.camadas();
        self.tipos_de_linha();
        self.estilos_de_texto();
    }

    fn camadas(&mut self) {
        let doc = self.doc;
        for layer in doc.layers.iter() {
            if layer.name.is_empty() || layer.flags.xref_dependent {
                continue;
            }
            self.camada_por_handle
                .insert(layer.handle, layer.name.clone());
            let mut camada = self
                .saida
                .camada(&layer.name)
                .cloned()
                .unwrap_or_else(|| Camada::nova(&layer.name));
            camada.nome = layer.name.clone();
            camada.congelada = layer.flags.frozen;
            camada.travada = layer.flags.locked;
            camada.ligada = !layer.flags.off;
            match layer.color {
                Color::Index(n) => camada.cor = i32::from(n).max(1),
                Color::Rgb { r, g, b } => {
                    camada.cor = i32::from(layer.color.approximate_index()).clamp(1, 255);
                    camada.cor_rgb = Some(u32::from_be_bytes([0, r, g, b]));
                }
                _ => {}
            }
            if !layer.line_type.is_empty() {
                camada.tipo_linha = layer.line_type.clone();
            }
            camada.espessura = if self.espessura_antiga {
                ESPESSURA_PADRAO
            } else {
                espessura(&layer.line_weight)
            };
            camada.imprime = layer.is_plottable;
            match self.saida.camada_mut(&layer.name) {
                Some(existente) => *existente = camada,
                None => self.saida.camadas.push(camada),
            }
        }
    }

    fn tipos_de_linha(&mut self) {
        let doc = self.doc;
        for lt in doc.line_types.iter() {
            if lt.name.is_empty()
                || lt.xref_dependent
                || lt.name.eq_ignore_ascii_case("ByBlock")
                || lt.name.eq_ignore_ascii_case("ByLayer")
            {
                continue;
            }
            let mut tipo = TipoLinha::novo(&lt.name);
            tipo.descricao = lt.description.clone();
            tipo.elementos = lt.elements.iter().map(|e| e.length).collect();
            if tipo.elementos.iter().any(|e| !e.is_finite()) {
                self.avisar(format!(
                    "Tipo de linha {} tem número inválido; os traços foram descartados.",
                    lt.name
                ));
                tipo.elementos.clear();
            }
            if tem_complexo(lt) {
                self.avisar(format!(
                    "Tipo de linha {} tem texto ou forma; só os traços foram lidos.",
                    lt.name
                ));
            }
            match self
                .saida
                .tipos_linha
                .iter_mut()
                .find(|t| mesmo_nome(&t.nome, &lt.name))
            {
                Some(existente) => *existente = tipo,
                None => self.saida.tipos_linha.push(tipo),
            }
        }
    }

    fn estilos_de_texto(&mut self) {
        let doc = self.doc;
        for ts in doc.text_styles.iter() {
            if ts.name.is_empty() || ts.xref_dependent || ts.is_shape_file {
                continue;
            }
            let mut estilo = EstiloTexto::novo(&ts.name);
            estilo.fonte = ts.font_file.clone();
            estilo.fonte_grande = ts.big_font_file.clone();
            estilo.altura = ts.height;
            estilo.fator_largura = ts.width_factor;
            estilo.inclinacao = graus(ts.oblique_angle);
            estilo.geracao = i32::from(ts.flags.backward) * 2 + i32::from(ts.flags.upside_down) * 4;
            estilo.ultima_altura = ts.last_height;
            let finito = [
                estilo.altura,
                estilo.fator_largura,
                estilo.inclinacao,
                estilo.ultima_altura,
            ]
            .iter()
            .all(|v| v.is_finite());
            if !finito {
                self.avisar(format!(
                    "Estilo de texto {} tem número inválido; o estilo foi descartado.",
                    ts.name
                ));
                continue;
            }
            match self
                .saida
                .estilos_texto
                .iter_mut()
                .find(|e| mesmo_nome(&e.nome, &ts.name))
            {
                Some(existente) => *existente = estilo,
                None => self.saida.estilos_texto.push(estilo),
            }
        }
    }
}

/// O tipo de linha tem elemento com texto ou forma?
fn tem_complexo(lt: &LineType) -> bool {
    lt.elements.iter().any(|e| e.complex.is_some())
}
