//! Se um recurso ficou sem uso depois de tirar objetos. É a regra única de `excluir_blocos` (em
//! `peso.rs`), de `Sessao::tirar_do_arquiteto` (em `sessao/trava_do_arquiteto.rs`) e de
//! `remover_recurso_sem_uso` (em `sessao/eletro.rs`), que a importação e a quarentena também usam.

use modelo::{Id, Recurso, VistaProjeto};

/// Se o recurso ficou sem uso: nenhuma malha (atual ou original), imagem ou índice o cita. Regra
/// de `excluir_blocos` e de `tirar_do_arquiteto`.
pub(crate) fn recurso_sem_uso(projeto: VistaProjeto<'_>, id_rec: Id<Recurso>) -> bool {
    let citado_por_imagem = projeto.materiais().iter().any(|(_, m)| {
        m.textura == Some(id_rec)
            || m.aparencia
                .as_ref()
                .and_then(|a| a.mapas.as_ref())
                .is_some_and(|mapas| {
                    mapas.relevo == Some(id_rec) || mapas.rugosidade == Some(id_rec)
                })
    });
    !citado_por_imagem
        && !projeto
            .malhas()
            .iter()
            .any(|(_, m)| m.recurso == id_rec || m.recurso_original == Some(id_rec))
        && !crate::sessao::arquiteto::indice_citado(&projeto, id_rec)
        && projeto.recursos().contem(id_rec)
}
