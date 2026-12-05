//! Gera `modelo.ifc` do projeto de exemplo da bateria de testes, para conferir o arquivo em
//! outro leitor de IFC (ver `ferramentas/validar_ifc.py`).
//!
//! `cargo run -p ifc --example gerar_exemplo -- <pasta de saída> [leve]`

#[path = "../tests/comum/mod.rs"]
mod comum;

use std::path::Path;

fn main() {
    let mut args = std::env::args().skip(1);
    let pasta = args.next().expect("pasta de saída");
    let leve = args.next().as_deref() == Some("leve");
    let projeto = comum::projeto_completo();
    let perfil = ifc::perfis_de_fabrica().remove(usize::from(leve));
    let exportacao = ifc::exportar(&projeto, &perfil, 1_796_434_386).expect("exportar");
    for aviso in &exportacao.avisos {
        println!("{aviso}");
    }
    let destino =
        ifc::gravar_pasta(Path::new(&pasta), "exemplo", &perfil, &exportacao).expect("gravar");
    println!("{}", destino.display());
}
