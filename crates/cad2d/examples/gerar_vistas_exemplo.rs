//! Gera, de um projeto de exemplo, as vistas (planta, elevação, corte, detalhe) em SVG e em DXF:
//! `cargo run -p cad2d --example gerar_vistas_exemplo -- <pasta de saída>`.
//!
//! O projeto de exemplo é uma sala em L com porta, janela, vão e três móveis (um girado a 90
//! graus). As vistas são geradas do modelo, nunca gravadas no `.axarq`.

#[path = "../tests/comum_vistas/mod.rs"]
mod comum;

use std::path::{Path, PathBuf};

use cad2d::gravar_dxf_com_cotas;
use cad2d::vistas::{
    Escopo, Olhar, ParametrosVista, Vista, gerar_corte, gerar_detalhe_do_movel, gerar_elevacao,
    gerar_planta, para_svg,
};
use modelo::{LadoPorta, LadoReferencia, PontoPlanta, Projeto, TipoAbertura, Transformacao};

fn projeto_de_exemplo() -> (
    Projeto,
    modelo::Id<modelo::Parede>,
    modelo::Id<modelo::Movel>,
) {
    use comum::*;
    let mut p = Projeto::novo("Exemplo das vistas");
    let amb = ambiente(&mut p, "Sala e cozinha", None);
    let c = LadoReferencia::Centro;
    // Sala em L: 6000 x 4000 com um recorte de 2500 x 1500 no canto superior direito.
    let sul = parede(&mut p, amb, (0.0, 0.0), (6000.0, 0.0), 150.0, c);
    let _leste = parede(&mut p, amb, (6000.0, 0.0), (6000.0, 2500.0), 150.0, c);
    let _recorte_h = parede(&mut p, amb, (6000.0, 2500.0), (3500.0, 2500.0), 150.0, c);
    let _recorte_v = parede(&mut p, amb, (3500.0, 2500.0), (3500.0, 4000.0), 150.0, c);
    let norte = parede(&mut p, amb, (3500.0, 4000.0), (0.0, 4000.0), 150.0, c);
    let oeste = parede(&mut p, amb, (0.0, 4000.0), (0.0, 0.0), 150.0, c);
    // Divisória em T (encosta no meio da parede sul).
    let _div = parede(&mut p, amb, (2200.0, 0.0), (2200.0, 1800.0), 100.0, c);
    abertura(
        &mut p,
        sul,
        TipoAbertura::Porta,
        700.0,
        900.0,
        sentido(LadoPorta::Esquerda, true),
    );
    abertura(&mut p, sul, TipoAbertura::Janela, 3200.0, 1600.0, None);
    abertura(&mut p, oeste, TipoAbertura::Vao, 1000.0, 1200.0, None);
    abertura(
        &mut p,
        norte,
        TipoAbertura::Porta,
        600.0,
        800.0,
        sentido(LadoPorta::Direita, false),
    );
    // O balcão encosta na parede sul, com a frente para dentro da sala (girado 180 graus).
    let balcao = movel(
        &mut p,
        amb,
        "Balcão",
        Transformacao::rotacao_z(180.0).com_translacao(4200.0, 750.0, 0.0),
        (1800.0, 600.0, 900.0),
    );
    encostar(&mut p, balcao, sul);
    let _ = movel(
        &mut p,
        amb,
        "Armário (girado)",
        Transformacao::rotacao_z(90.0).com_translacao(5925.0, 800.0, 0.0),
        (1200.0, 500.0, 2200.0),
    );
    let _ = movel(
        &mut p,
        amb,
        "Aéreo",
        Transformacao::rotacao_z(180.0).com_translacao(4200.0, 500.0, 1500.0),
        (1800.0, 350.0, 700.0),
    );
    (p, sul, balcao)
}

fn gravar(pasta: &Path, nome: &str, mut v: Vista, escala: f64) {
    std::fs::write(
        pasta.join(format!("{nome}.svg")),
        para_svg(&mut v.documento, escala),
    )
    .expect("gravar o SVG");
    let g = gravar_dxf_com_cotas(&v.documento).expect("gravar o DXF");
    std::fs::write(pasta.join(format!("{nome}.dxf")), g.bytes).expect("gravar o DXF");
    for a in &v.avisos {
        eprintln!("[{nome}] aviso: {:?}: {}", a.codigo, a.mensagem);
    }
    for a in &g.avisos {
        eprintln!("[{nome}] aviso do DXF: {a}");
    }
}

fn main() {
    let pasta = PathBuf::from(
        std::env::args()
            .nth(1)
            .expect("uso: gerar_vistas_exemplo <pasta de saída>"),
    );
    std::fs::create_dir_all(&pasta).expect("criar a pasta");
    let (projeto, sul, balcao) = projeto_de_exemplo();
    let parametros = ParametrosVista::default();
    let (amb, _) = projeto.ambientes().iter().next().expect("ambiente");
    let planta = gerar_planta(&projeto, Escopo::Ambiente(amb), &parametros);
    gravar(&pasta, "planta", planta, parametros.escala);
    let elevacao = gerar_elevacao(&projeto, sul, Olhar::ParaDireita, &parametros);
    gravar(&pasta, "elevacao-sul", elevacao, parametros.escala);
    let corte = gerar_corte(
        &projeto,
        Escopo::Ambiente(amb),
        PontoPlanta::novo(-500.0, 600.0),
        PontoPlanta::novo(6500.0, 600.0),
        Olhar::ParaDireita,
        &parametros,
    );
    gravar(&pasta, "corte-aa", corte, parametros.escala);
    let detalhe = gerar_detalhe_do_movel(&projeto, balcao, &parametros);
    gravar(&pasta, "detalhe-balcao", detalhe, parametros.escala);
}
