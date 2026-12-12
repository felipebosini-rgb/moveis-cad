//! Gera a coleção sintética de blocos defeituosos (GLB, OBJ e .skp) + gabaritos `.laudo.json`.
//!
//! Uso: `cargo run -p inspecao --example gerar_blocos -- <pasta_destino>`

use std::path::PathBuf;

use inspecao::gabarito::{GabaritoEsperado, ItemGabarito};
use inspecao::sinteticos::{BlocoSintetico, gerar_colecao_padrao, gravar_colecao_em};
use inspecao::{Codigo, Gravidade};
use openskp::create::{DefinitionOptions, FaceOptions, InstanceOptions, create};

fn gerar_skp_oculto() -> BlocoSintetico {
    let mut b = create();
    let mut def = b
        .add_component_definition("Oculto", &DefinitionOptions::default())
        .expect("def");
    def.add_face(
        &[
            [0.0, 0.0, 0.0],
            [20.0, 0.0, 0.0],
            [20.0, 20.0, 0.0],
            [0.0, 20.0, 0.0],
        ],
        &FaceOptions::default(),
    )
    .expect("face");
    let handle = def.close().expect("close");
    b.add_face(
        &[
            [0.0, 0.0, 0.0],
            [40.0, 0.0, 0.0],
            [40.0, 40.0, 0.0],
            [0.0, 40.0, 0.0],
        ],
        &FaceOptions::default(),
    )
    .expect("face raiz");
    b.add_instance(
        handle,
        &InstanceOptions {
            hidden: true,
            ..Default::default()
        },
    )
    .expect("inst oculta");

    BlocoSintetico {
        nome_arquivo: "b15_skp_oculto.skp".into(),
        bytes: b.to_bytes().expect("bytes skp"),
        esperado: GabaritoEsperado {
            achados: vec![ItemGabarito {
                codigo: Codigo::B15,
                gravidade: Gravidade::Informacao,
                parte: None,
                quantidade: 1,
            }],
        },
    }
}

fn main() {
    let pasta = std::env::args()
        .nth(1)
        .map(PathBuf::from)
        .unwrap_or_else(|| std::env::temp_dir().join("axiordos_q0_blocos"));
    let mut blocos = gerar_colecao_padrao();
    blocos.push(gerar_skp_oculto());
    gravar_colecao_em(&pasta, &blocos).expect("gravar coleção sintética");
    println!(
        "Gerados {} blocos sintéticos com gabaritos .laudo.json.",
        blocos.len()
    );
}
