//! Grava as plantas de luz e de força com eletroduto em arco e em tracejado, quadro preenchido e a
//! legenda de instalações, para a auditoria com o ezdxf (`tests/auditar_ezdxf.py`).
//!
//! Uso: `cargo run -p cad2d --example gravar_instalacoes -- <pasta de saída>`.

use std::path::PathBuf;
use std::process::ExitCode;

use cad2d::vistas::{Escopo, ParametrosVista, gerar_planta_do_caderno, para_dxf};
use modelo::{
    Ambiente, ApoioDoPonto, Comodo, ConteudoDaPlanta, Eletroduto, EstadoDoEletroduto, Fase, Id,
    Nivel, PercursoDoEletroduto, Ponto, PontoPlanta, Projeto, TipoDePonto, Uuid,
};

fn id<T>(n: u128) -> Id<T> {
    Id::de_uuid(Uuid::from_u128(n))
}

/// Um ponto no piso do cômodo 5, em `(x, y)` mm, com altura (ou `A DEFINIR`).
fn ponto(tipo: TipoDePonto, (x, y): (f64, f64), altura: Option<f64>, observacao: &str) -> Ponto {
    Ponto {
        tipo,
        apoio: ApoioDoPonto::Piso {
            comodo: id::<Comodo>(5),
            ponto: PontoPlanta::novo(x, y),
        },
        altura,
        cano: Vec::new(),
        potencia_w: None,
        comandos: Vec::new(),
        circuito: None,
        observacao: observacao.to_owned(),
        fase: Fase::Construir,
        etiquetas: vec![],
    }
}

fn eletroduto(a: u128, b: u128, percurso: PercursoDoEletroduto, flecha: f64) -> Eletroduto {
    Eletroduto {
        a: id(100 + a),
        b: id(100 + b),
        percurso,
        flecha,
        estado: EstadoDoEletroduto::Manual,
    }
}

/// Um cômodo de 3600 x 2800 mm com um quadro, três luzes e duas tomadas, e quatro eletrodutos: reto no
/// teto, em arco no teto, tracejado no piso (luz) e tracejado no piso (força).
fn projeto() -> Projeto {
    let mut p = Projeto::novo("Instalações de exemplo");
    p.transacao("instalações de exemplo", |tx| {
        let nivel: Id<Nivel> = id(1);
        tx.inserir_com_id(
            nivel,
            Nivel {
                nome: "Térreo".into(),
                elevacao: 0.0,
                pe_direito: 2700.0,
                ordem: 0,
                etiquetas: vec![],
            },
        )?;
        let amb: Id<Ambiente> = id(2);
        tx.inserir_com_id(
            amb,
            Ambiente {
                nome: "Sala".into(),
                pe_direito: 2700.0,
                ordem: 0,
                nivel: Some(nivel),
                etiquetas: vec![],
                codigo: 1,
            },
        )?;
        tx.inserir_com_id(
            id::<Comodo>(5),
            Comodo {
                nome: "Sala".into(),
                nivel,
                ambiente: Some(amb),
                pe_direito: None,
                contorno: vec![
                    PontoPlanta::novo(0.0, 0.0),
                    PontoPlanta::novo(3600.0, 0.0),
                    PontoPlanta::novo(3600.0, 2800.0),
                    PontoPlanta::novo(0.0, 2800.0),
                ],
                etiquetas: vec![],
                medidas_travadas: Vec::new(),
            },
        )?;
        let pontos = [
            ponto(TipoDePonto::Quadro, (100.0, 100.0), Some(1500.0), "QD1"),
            ponto(TipoDePonto::LuzDeTeto, (1500.0, 1000.0), None, ""),
            ponto(TipoDePonto::LuzDeTeto, (3000.0, 1000.0), None, ""),
            ponto(TipoDePonto::LuzDeTeto, (3000.0, 2000.0), None, ""),
            ponto(TipoDePonto::TomadaBaixa, (500.0, 500.0), Some(300.0), ""),
            ponto(TipoDePonto::TomadaBaixa, (1500.0, 500.0), Some(300.0), ""),
        ];
        for (i, q) in pontos.into_iter().enumerate() {
            tx.inserir_com_id(id(100 + i as u128), q)?;
        }
        let eletrodutos = [
            eletroduto(0, 1, PercursoDoEletroduto::Teto, 0.0),
            eletroduto(1, 2, PercursoDoEletroduto::Teto, 300.0),
            eletroduto(2, 3, PercursoDoEletroduto::Piso, 0.0),
            eletroduto(4, 5, PercursoDoEletroduto::Piso, 0.0),
        ];
        for (i, e) in eletrodutos.into_iter().enumerate() {
            tx.inserir_com_id(id(200 + i as u128), e)?;
        }
        Ok::<(), modelo::Erro>(())
    })
    .expect("o projeto de exemplo é válido");
    p
}

fn main() -> ExitCode {
    let Some(saida) = std::env::args_os().nth(1).map(PathBuf::from) else {
        eprintln!("uso: gravar_instalacoes <pasta de saída>");
        return ExitCode::FAILURE;
    };
    let p = projeto();
    let nivel: Id<Nivel> = id(1);
    let casos = [
        ("instalacoes-luz.dxf", ConteudoDaPlanta::Luz),
        ("instalacoes-forca.dxf", ConteudoDaPlanta::Forca),
    ];
    let mut falhas = 0;
    for (nome, conteudo) in casos {
        let vista = gerar_planta_do_caderno(
            &p,
            Escopo::Nivel(Some(nivel)),
            conteudo,
            &ParametrosVista::default(),
        );
        let resultado = para_dxf(&vista).map_err(|e| e.to_string()).and_then(|g| {
            std::fs::write(saida.join(nome), &g.bytes)
                .map(|()| g.avisos.len())
                .map_err(|e| e.to_string())
        });
        match resultado {
            Ok(avisos) => println!("ok    {nome} ({avisos} aviso(s))"),
            Err(e) => {
                println!("ERRO  {nome}: {e}");
                falhas += 1;
            }
        }
    }
    if falhas > 0 {
        ExitCode::FAILURE
    } else {
        ExitCode::SUCCESS
    }
}
