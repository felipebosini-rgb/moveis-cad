//! Chamada (LEADER): a linha com seta que aponta para uma anotação.
//!
//! Os mesmos campos que o leitor de DXF do `cad2d` lê (caso A5): estilo, bandeiras, vértices, os três
//! vetores (direção horizontal e os dois deslocamentos) e a ligação à anotação. A anotação (o handle
//! do texto, da tolerância ou do bloco) vira a entidade da **mesma lista** quando a lista inteira já
//! foi convertida; de tipo que não é lido, ou de outra lista, a chamada fica sem ligação, com aviso.

use std::collections::HashSet;

use acadrust::entities::Leader;
use acadrust::types::Handle;
use modelo::{Chamada, Entidade2D, Forma2D, Id};

use super::entidades::cor;
use super::{Ctx, v3};

impl Ctx<'_> {
    /// LEADER -> `Forma2D::Chamada`. A ligação à anotação é resolvida depois (`resolver_chamadas`).
    pub(super) fn chamada(&mut self, l: &Leader) -> Forma2D {
        if l.vertices.len() < 2 {
            // O mesmo aviso do DXF: o documento guarda a chamada, mas o DXF exige 2 vértices.
            self.avisar(format!(
                "LEADER com {} vértice(s): o DXF exige pelo menos 2; lida, mas não será gravada.",
                l.vertices.len()
            ));
        }
        if !l.annotation_handle.is_null() {
            self.anotacoes.push((l.common.handle, l.annotation_handle));
        }
        Forma2D::Chamada(Chamada {
            estilo: l.dimension_style.clone(),
            seta: l.arrow_enabled,
            caminho: i32::from(l.path_type.to_value()),
            tipo_anotacao: i32::from(l.creation_type.to_value()),
            direcao_gancho: i32::from(l.hookline_direction.to_value()),
            com_gancho: l.hookline_enabled,
            altura_anotacao: l.text_height,
            largura_anotacao: l.text_width,
            vertices: l.vertices.iter().map(v3).collect(),
            cor_da_chamada: cor(&l.override_color).0,
            anotacao: None,
            direcao_horizontal: v3(&l.horizontal_direction),
            deslocamento_do_bloco: v3(&l.block_offset),
            deslocamento_da_anotacao: v3(&l.annotation_offset),
        })
    }

    /// Liga cada chamada da lista à anotação dela, se está na mesma lista (e não é a própria
    /// chamada). As que ficam sem ligação são contadas num aviso só.
    pub(super) fn resolver_chamadas(&mut self, lista: &mut [Entidade2D]) {
        let pendentes: Vec<(Handle, Handle)> = std::mem::take(&mut self.anotacoes);
        if pendentes.is_empty() {
            return;
        }
        let da_lista: HashSet<Id<Entidade2D>> = lista.iter().map(|e| e.id).collect();
        let mut perdidas = 0usize;
        for (handle_chamada, handle_anotacao) in pendentes {
            let Some(id) = self.ids.get(&handle_chamada).copied() else {
                continue; // a chamada foi descartada (número não finito)
            };
            let alvo = self
                .ids
                .get(&handle_anotacao)
                .copied()
                .filter(|a| *a != id && da_lista.contains(a));
            if alvo.is_none() {
                perdidas += 1;
            }
            if let Some(Forma2D::Chamada(c)) =
                lista.iter_mut().find(|e| e.id == id).map(|e| &mut e.forma)
            {
                c.anotacao = alvo;
            }
        }
        if perdidas > 0 {
            self.avisar(format!(
                "{perdidas} chamada(s) (LEADER) ficaram sem a anotação ligada: o texto é de tipo \
                 não lido ou está em outra lista."
            ));
        }
    }
}
