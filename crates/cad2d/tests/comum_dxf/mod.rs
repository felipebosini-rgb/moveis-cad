//! Auxiliares dos testes do DXF da prancha (etapa 6D): a prancha A3 de aceite, o `ezdxf` como
//! ferramenta de conferência (só se o `python3` e o `ezdxf` existem) e leituras do documento lido.
//!
//! Quem usa declara também `mod comum_prancha; mod comum_vistas;` (este módulo os chama por
//! `crate::`).
#![allow(dead_code)]

use std::path::PathBuf;
use std::process::Command;

use modelo::{
    DirecaoCardeal, Documento2D, EscopoDaVista, Forma2D, Id, Janela, LadoReferencia, Prancha,
    Projeto, TipoDaVista,
};

use crate::comum_prancha::{criar_prancha, janela_de_vista, pr_na_folha, vista_nova};
use crate::comum_vistas::{ambiente, parede};

/// A3 com a planta 1:50 e a elevação 1:25 de uma parede de 5000 mm (as mesmas medidas do aceite do
/// PDF). Devolve o projeto e a prancha.
pub fn projeto_a3() -> (Projeto, Id<Prancha>) {
    let mut p = Projeto::novo("Casa dos testes");
    let amb = ambiente(&mut p, "Sala", None);
    let a = parede(
        &mut p,
        amb,
        (0.0, 0.0),
        (5000.0, 0.0),
        150.0,
        LadoReferencia::Centro,
    );
    parede(
        &mut p,
        amb,
        (1000.0, 3000.0),
        (4000.0, 3000.0),
        150.0,
        LadoReferencia::Centro,
    );
    let planta = vista_nova(
        &mut p,
        "Planta baixa",
        50,
        TipoDaVista::Planta {
            escopo: EscopoDaVista::Nivel { nivel: None },
        },
    );
    let elevacao = vista_nova(
        &mut p,
        "Elevação parede sul",
        25,
        TipoDaVista::Elevacao {
            parede: a,
            olhando_para: DirecaoCardeal::Norte,
        },
    );
    let (prancha, desenho) = criar_prancha(&mut p, "Planta e elevação", 1);
    pr_na_folha(
        &mut p,
        desenho,
        janela_de_vista(
            2,
            Some(planta),
            (95.0, 160.0),
            (130.0, 120.0),
            (2500.0, 1500.0),
        ),
    );
    pr_na_folha(
        &mut p,
        desenho,
        janela_de_vista(
            3,
            Some(elevacao),
            (290.0, 175.0),
            (240.0, 130.0),
            (2500.0, 1350.0),
        ),
    );
    (p, prancha)
}

/// As janelas (VIEWPORT) da folha `folha` do documento lido.
pub fn janelas(d: &Documento2D, folha: usize) -> Vec<Janela> {
    d.folhas[folha]
        .entidades
        .iter()
        .filter_map(|e| match &e.forma {
            Forma2D::Janela(j) => Some(j.clone()),
            _ => None,
        })
        .collect()
}

/// O resultado do `conferir_dxf_prancha.py`.
pub type FatosDoEzdxf = serde_json::Value;

fn tem_ezdxf() -> bool {
    Command::new("python3")
        .args(["-I", "-c", "import ezdxf"])
        .output()
        .is_ok_and(|o| o.status.success())
}

/// Grava `bytes` numa pasta temporária própria e roda a conferência do ezdxf. `None` (com um aviso no
/// erro padrão) se o `python3` ou o `ezdxf` não existem: o teste não falha por falta da ferramenta.
/// Com a ferramenta, o `audit` do ezdxf com erro derruba o teste.
pub fn conferir_com_o_ezdxf(bytes: &[u8], nome: &str) -> Option<FatosDoEzdxf> {
    if !tem_ezdxf() {
        eprintln!("python3 com ezdxf não encontrado: conferência do ezdxf pulada ({nome})");
        return None;
    }
    let pasta: PathBuf =
        std::env::temp_dir().join(format!("cad2d-dxf-{nome}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&pasta);
    std::fs::create_dir_all(&pasta).expect("pasta temporária");
    let arquivo = pasta.join(format!("{nome}.dxf"));
    std::fs::write(&arquivo, bytes).expect("gravar");
    let script = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests")
        .join("conferir_dxf_prancha.py");
    let saida = Command::new("python3")
        .arg("-I")
        .arg(&script)
        .arg(&arquivo)
        .output()
        .expect("rodar o python3");
    let _ = std::fs::remove_dir_all(&pasta);
    let texto = String::from_utf8_lossy(&saida.stdout).into_owned();
    assert!(
        saida.status.success(),
        "o ezdxf reprovou {nome}: {texto}\n{}",
        String::from_utf8_lossy(&saida.stderr)
    );
    Some(serde_json::from_str(&texto).expect("JSON do script"))
}
