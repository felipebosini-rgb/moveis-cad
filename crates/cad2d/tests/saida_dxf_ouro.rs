//! O arquivo de ouro do DXF da prancha (etapa 6D): uma prancha A4 paisagem com **uma** parede
//! (uma só entidade na vista, para a ordem de geração não entrar no ouro), a janela de planta 1:50
//! e o carimbo padrão como bloco com atributos.
//!
//! O teste compara os bytes com `tests/ouro_dxf/prancha_ouro.dxf`. **Mudar o ouro precisa de
//! motivo**: ele existe para pegar mudança de bytes que ninguém pediu (ordem de grupos, formato de
//! número, handles). Quando a mudança for de propósito, regrave com
//!
//! `CAD2D_REGRAVAR_OURO=1 cargo test -p cad2d --test saida_dxf_ouro`
//!
//! e escreva o motivo na seção "Etapa 6D" do `docs/cad2d-rastreio.md`.

mod comum_dxf;
mod comum_prancha;
mod comum_vistas;

use std::path::PathBuf;

use cad2d::saida::dxf::*;
use comum_prancha::*;
use comum_vistas::*;
use modelo::{
    EscopoDaVista, FormatoDaPrancha, LadoReferencia, Orientacao, Prancha, Projeto, SerieDePapel,
    TipoDaVista,
};

fn gerar() -> Vec<u8> {
    let mut p = Projeto::novo("Ouro");
    let amb = ambiente(&mut p, "Sala", None);
    parede(
        &mut p,
        amb,
        (0.0, 0.0),
        (3000.0, 0.0),
        150.0,
        LadoReferencia::Centro,
    );
    let planta = vista_nova(
        &mut p,
        "Planta",
        50,
        TipoDaVista::Planta {
            escopo: EscopoDaVista::Nivel { nivel: None },
        },
    );
    let (pr, d) = p
        .transacao("prancha", |tx| {
            let id = tx.criar_prancha(Prancha::nova(
                "Ouro",
                1,
                FormatoDaPrancha::Normalizado {
                    serie: SerieDePapel::A4,
                    orientacao: Orientacao::Paisagem,
                },
            ))?;
            let d = tx.garantir_desenho_da_prancha(id)?;
            Ok((id, d))
        })
        .expect("prancha")
        .0;
    pr_na_folha(
        &mut p,
        d,
        janela_de_vista(
            2,
            Some(planta),
            (100.0, 100.0),
            (120.0, 80.0),
            (1500.0, 0.0),
        ),
    );
    let opcoes = OpcoesDoDxf {
        hoje: "2026-12-07".into(),
        ..OpcoesDoDxf::default()
    };
    gerar_dxf_das_pranchas(&p, &[pr], &opcoes)
        .expect("gerar")
        .bytes
}

fn caminho_do_ouro(nome: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests")
        .join("ouro_dxf")
        .join(nome)
}

#[test]
fn o_dxf_da_prancha_e_estavel_byte_a_byte() {
    let a = gerar();
    let b = gerar();
    assert_eq!(a, b, "duas gerações seguidas dão os mesmos bytes");
    let ouro = caminho_do_ouro("prancha_ouro.dxf");
    if std::env::var_os("CAD2D_REGRAVAR_OURO").is_some() {
        std::fs::write(&ouro, &a).unwrap();
        eprintln!("ouro regravado em {}", ouro.display());
        return;
    }
    let esperado = std::fs::read(&ouro).unwrap_or_else(|e| {
        panic!(
            "falta o ouro {}: {e}. Gere com CAD2D_REGRAVAR_OURO=1",
            ouro.display()
        )
    });
    if a != esperado {
        // Os bytes podem diferir só num número, na última casa (1 ulp de seno/cosseno entre
        // Windows e Linux). Isso passa; qualquer outra diferença falha.
        if let Err(motivo) = so_numeros_dentro_da_tolerancia(&esperado, &a) {
            panic!(
                "o DXF mudou em relação ao ouro: {motivo}.\n\
                 Se a mudança é de propósito, regrave com CAD2D_REGRAVAR_OURO=1 e registre o motivo no rastreio."
            );
        }
    }
}

/// Tolerância relativa para números do DXF no ouro. Um ulp de `f64` em magnitude 1000 é ~1e-13;
/// 1e-9 cobre o ruído de bibliotecas de matemática diferentes sem aceitar mudança de verdade.
const TOLERANCIA_DO_OURO: f64 = 1e-9;

/// Igual linha a linha, exceto por números que diferem dentro de [`TOLERANCIA_DO_OURO`].
/// Os fins de linha (CRLF) e os demais caracteres têm de ser iguais.
fn so_numeros_dentro_da_tolerancia(esperado: &[u8], novo: &[u8]) -> Result<(), String> {
    // O DXF sai em cp1252 (acentos não são UTF-8), então a comparação é por bytes de linha.
    let xs: Vec<&[u8]> = esperado.split(|&b| b == b'\n').collect();
    let ys: Vec<&[u8]> = novo.split(|&b| b == b'\n').collect();
    if xs.len() != ys.len() {
        return Err(format!("{} linhas no ouro, {} no novo", xs.len(), ys.len()));
    }
    for (i, (l, r)) in xs.iter().zip(ys.iter()).enumerate() {
        if l == r {
            continue;
        }
        let (lt, rt) = (trim_fim_de_linha(l), trim_fim_de_linha(r));
        if lt == rt {
            continue; // só o fim de linha difere
        }
        let numeros = (numero_de_linha(lt), numero_de_linha(rt));
        if let (Some(a), Some(b)) = numeros
            && (a - b).abs() <= TOLERANCIA_DO_OURO * a.abs().max(1.0)
        {
            continue;
        }
        return Err(format!(
            "linha {}: ouro {:?}, novo {:?}",
            i + 1,
            String::from_utf8_lossy(lt),
            String::from_utf8_lossy(rt)
        ));
    }
    Ok(())
}

fn trim_fim_de_linha(linha: &[u8]) -> &[u8] {
    linha.strip_suffix(b"\r").unwrap_or(linha)
}

/// O número da linha, se ela for só um número finito.
fn numero_de_linha(linha: &[u8]) -> Option<f64> {
    let texto = std::str::from_utf8(linha).ok()?.trim();
    texto.parse::<f64>().ok().filter(|v| v.is_finite())
}

#[test]
fn o_ouro_aceita_so_o_ultimo_digito_do_numero_e_recusa_o_resto() {
    let ouro = b"0\r\nLINE\r\n10\r\n-70.7106781186547\r\nEOF\r\n";
    // Último dígito de um número (1 ulp entre plataformas): passa.
    let so_digito = b"0\r\nLINE\r\n10\r\n-70.7106781186548\r\nEOF\r\n";
    assert!(so_numeros_dentro_da_tolerancia(ouro, so_digito).is_ok());
    // Número em outra ordem de grandeza: falha.
    let outro_numero = b"0\r\nLINE\r\n10\r\n-70.7107\r\nEOF\r\n";
    assert!(so_numeros_dentro_da_tolerancia(ouro, outro_numero).is_err());
    // Texto diferente: falha.
    let outro_texto = b"0\r\nARC\r\n10\r\n-70.7106781186547\r\nEOF\r\n";
    assert!(so_numeros_dentro_da_tolerancia(ouro, outro_texto).is_err());
    // Linha a mais: falha.
    let mais_linhas = b"0\r\nLINE\r\n10\r\n-70.7106781186547\r\n999\r\nEOF\r\n";
    assert!(so_numeros_dentro_da_tolerancia(ouro, mais_linhas).is_err());
}
