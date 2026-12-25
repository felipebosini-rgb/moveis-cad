//! E1: a receita sorteada chega até a exportação sem derrubar nada e sem sair calada.
//!
//! Para cada móvel do gerador compartilhado (`cc::receitas`) e cada perfil de fábrica, a
//! exportação ou sai, ou é recusada com erros e sem avisos pendentes. Quando sai, sai igual de
//! novo. No perfil com plano de corte, nenhuma peça sai maior que a área útil da chapa.

#![allow(dead_code)]

#[path = "../../chapas/tests/comum/mod.rs"]
mod cc;

use std::cell::Cell;
use std::collections::BTreeSet;

use cc::receitas::{ReceitaGen, montar, receita_gen};
use fabricacao::{
    ErroExportacao, Exportacao, Nivel, PecaFabricacao, Perfil, chave_do_aviso, exportar,
    pecas_do_projeto, perfis_de_fabrica, verificar_exportacao,
};
use modelo::{Conferencia, ItemFerragem, Projeto, Receita, TipoMaterial, Veio};
use proptest::prelude::*;
use proptest::test_runner::{Config, RngAlgorithm, TestRng, TestRunner};

const DATA: &str = "2026-12-24";

/// Receitas sorteadas por teste (o mesmo número de antes, com `ProptestConfig::with_cases`).
const CASOS: u32 = 48;

/// O projeto com a receita: numerado, ferragens conferidas e recalculado (igual ao `balcao` de
/// `motor_dxf`). `None` se o recálculo recusa a receita.
fn projeto_com_receita(r: Receita) -> Option<Projeto> {
    let mut proj = cc::projeto_com(Some(r));
    proj.transacao("conferir", |tx| {
        tx.numerar_moveis_sem_numero();
        for (i, _) in cc::itens() {
            tx.alterar(i, |it: &mut ItemFerragem| {
                it.conferido_em = Some(Conferencia {
                    data: DATA.into(),
                    por: "teste".into(),
                })
            })?;
        }
        Ok(())
    })
    .expect("conferir");
    chapas::recalcular_movel(
        &mut proj,
        cc::id(cc::MOVEL),
        &mut chapas::IdsSequenciais::novo(cc::INICIO_IDS),
    )
    .ok()?;
    Some(proj)
}

/// `None` quando a receita sorteada é recusada pelo recálculo.
fn projeto_da(g: &ReceitaGen) -> Option<Projeto> {
    projeto_com_receita(montar(g))
}

/// O perfil de fábrica de índice 2, com o plano de corte ligado.
fn perfil_com_plano() -> Perfil {
    let mut p = perfis_de_fabrica().remove(2);
    p.identificacao.saidas.plano = true;
    p
}

/// A exportação com todos os avisos aceitos, como faria a ciência do usuário.
fn exportar_aceitando(proj: &Projeto, p: &Perfil) -> Result<Exportacao, ErroExportacao> {
    let aceitos: BTreeSet<String> = verificar_exportacao(proj, p)
        .iter()
        .filter(|v| v.nivel == Nivel::Aviso)
        .map(chave_do_aviso)
        .collect();
    exportar(proj, p, DATA, &aceitos)
}

/// Roda `teste` em `CASOS` receitas sorteadas com semente fixa: a mesma sequência em toda
/// execução, então o teste não depende da sorte. `teste` devolve `true` quando o caso chegou à
/// conferência final dele, e `false` quando a receita ficou de fora antes (recálculo recusado,
/// exportação que não saiu, ou plano que não saiu). Devolve quantos casos chegaram. Um caso que falha derruba o teste.
fn sortear_receitas(teste: impl Fn(ReceitaGen) -> Result<bool, TestCaseError>) -> u32 {
    // Sem persistência de falhas: a semente é fixa, então a falha volta sozinha em toda execução.
    let config = Config {
        failure_persistence: None,
        ..Config::with_cases(CASOS)
    };
    let mut corredor =
        TestRunner::new_with_rng(config, TestRng::deterministic_rng(RngAlgorithm::ChaCha));
    let chegaram = Cell::new(0u32);
    let resultado = corredor.run(&receita_gen(), |g| {
        if teste(g)? {
            chegaram.set(chegaram.get() + 1);
        }
        Ok(())
    });
    if let Err(erro) = resultado {
        panic!("{erro}");
    }
    chegaram.get()
}

/// A conta de `cabe_na_chapa` com as medidas em micrômetros: a chapa (comprimento, largura), o
/// refilo, a medida de corte (comprimento, largura), e o veio do material e da peça. A área útil
/// é a chapa menos duas vezes o refilo.
fn cabe_com_medidas(
    chapa: (i64, i64),
    refilo: i64,
    corte: (i64, i64),
    tem_veio: bool,
    veio: Veio,
) -> bool {
    let folga = 2 * refilo;
    let (a, b) = (chapa.0 - folga, chapa.1 - folga);
    let (c, l) = corte;
    let normal = c <= a && l <= b;
    let girada = c <= b && l <= a;
    match (tem_veio, veio) {
        // Material sem veio, ou peça sem veio: cabe nas duas posições.
        (false, _) | (true, Veio::Indiferente) => normal || girada,
        // Veio ao longo do comprimento da peça: só na posição normal.
        (true, Veio::Comprimento) => normal,
        // Veio ao longo da largura da peça: só girada.
        (true, Veio::Largura) => girada,
    }
}

/// A peça cabe na área útil da chapa do material: a medida de corte contra o comprimento e a
/// largura da chapa menos duas vezes o refilo. Sem veio no material, ou peça `Veio::Indiferente`,
/// cabe em qualquer das duas posições. Com veio no material, `Veio::Comprimento` só cabe na
/// posição normal e `Veio::Largura` só cabe girada.
fn cabe_na_chapa(proj: &Projeto, peca: &PecaFabricacao) -> Result<bool, String> {
    let material = proj
        .materiais()
        .obter(peca.material)
        .ok_or_else(|| format!("a peça {} não tem material", peca.numero))?;
    let TipoMaterial::Chapa {
        comprimento,
        largura,
        tem_veio,
        refilo,
        ..
    } = &material.tipo
    else {
        return Err(format!("a peça {} não é de chapa", peca.numero));
    };
    Ok(cabe_com_medidas(
        (i64::from(comprimento.um()), i64::from(largura.um())),
        i64::from(refilo.um()),
        (
            i64::from(peca.comprimento_corte.um()),
            i64::from(peca.largura_corte.um()),
        ),
        *tem_veio,
        peca.veio,
    ))
}

// Mínimos de casos que chegam à conferência final, por teste: metade do que a primeira execução
// com a semente fixa mostrou (48, 23 e 23 casos de 48; ver o `eprintln!` de cada teste).
/// Metade de 48: o teste de exportar ou recusar confere quase todo caso.
const MINIMO_EXPORTA_OU_RECUSA: u32 = 24;
/// Metade de 23: a exportação sai só em parte das receitas.
const MINIMO_EXPORTA_DUAS_VEZES: u32 = 11;
/// Metade de 23: só as receitas que a exportação deixa sair chegam ao plano.
const MINIMO_PLANO_CABE: u32 = 11;

#[test]
fn movel_sorteado_exporta_ou_e_recusado_com_motivo() {
    // Em todo perfil de fábrica, a exportação sai ou é recusada com erro e sem aviso pendente.
    // Erro de perfil e falha de DXF não podem aparecer. Chega à conferência quem tem projeto.
    let chegaram = sortear_receitas(|g| {
        let Some(proj) = projeto_da(&g) else {
            return Ok(false);
        };
        for p in perfis_de_fabrica() {
            let nome = p.identificacao.nome.clone();
            match exportar_aceitando(&proj, &p) {
                Ok(_) => {}
                Err(ErroExportacao::Bloqueada {
                    erros,
                    avisos_pendentes,
                }) => {
                    prop_assert!(!erros.is_empty(), "{nome}: recusada sem erro");
                    prop_assert!(
                        avisos_pendentes.is_empty(),
                        "{nome}: aviso sem ciência: {avisos_pendentes:?}"
                    );
                }
                Err(outro) => {
                    return Err(TestCaseError::fail(format!("{nome}: {outro}")));
                }
            }
        }
        Ok(true)
    });
    eprintln!("exporta_ou_recusa: {chegaram} de {CASOS} casos chegaram à conferência");
    assert!(
        chegaram >= MINIMO_EXPORTA_OU_RECUSA,
        "só {chegaram} de {CASOS} casos chegaram à conferência (mínimo {MINIMO_EXPORTA_OU_RECUSA})"
    );
}

#[test]
fn exportar_duas_vezes_da_os_mesmos_bytes() {
    // Quando a exportação sai, uma segunda chamada devolve os mesmos bytes. Chega à conferência
    // quem sai pelo menos em um perfil.
    let chegaram = sortear_receitas(|g| {
        let Some(proj) = projeto_da(&g) else {
            return Ok(false);
        };
        let mut chegou = false;
        for p in perfis_de_fabrica() {
            let nome = p.identificacao.nome.clone();
            let Ok(primeira) = exportar_aceitando(&proj, &p) else {
                continue;
            };
            match exportar_aceitando(&proj, &p) {
                Ok(segunda) => {
                    prop_assert_eq!(primeira.arquivos, segunda.arquivos, "{}", nome);
                    chegou = true;
                }
                Err(e) => {
                    return Err(TestCaseError::fail(format!(
                        "{nome}: a segunda chamada recusou: {e}"
                    )));
                }
            }
        }
        Ok(chegou)
    });
    eprintln!("exporta_duas_vezes: {chegaram} de {CASOS} casos chegaram à conferência");
    assert!(
        chegaram >= MINIMO_EXPORTA_DUAS_VEZES,
        "só {chegaram} de {CASOS} casos chegaram à conferência (mínimo {MINIMO_EXPORTA_DUAS_VEZES})"
    );
}

#[test]
fn peca_do_plano_cabe_na_chapa() {
    // No plano de corte, toda peça cabe na chapa do material. Se não couber, a exportação não
    // pode sair com o plano. Plano que não sai tem de dizer por quê: um erro do plano ou um erro
    // de verificação que bloqueia o plano. Só conta como caso que chegou quem sai com o plano e
    // tem as peças conferidas: plano que não sai, mesmo com motivo, não entra no mínimo.
    let chegaram = sortear_receitas(|g| {
        let Some(proj) = projeto_da(&g) else {
            return Ok(false);
        };
        let p = perfil_com_plano();
        let Ok(saida) = exportar_aceitando(&proj, &p) else {
            return Ok(false);
        };
        if !saida.geradas.plano {
            let tem_motivo = saida.erro_plano.is_some()
                || saida
                    .verificacoes
                    .iter()
                    .any(|v| v.nivel == Nivel::Erro && v.bloqueia.plano);
            prop_assert!(
                tem_motivo,
                "o plano não saiu e a saída não diz por quê (sem erro_plano e sem erro que bloqueie o plano)"
            );
            return Ok(false);
        }
        for peca in pecas_do_projeto(&proj, &p) {
            let cabe = cabe_na_chapa(&proj, &peca).map_err(TestCaseError::fail)?;
            prop_assert!(
                cabe,
                "a peça {} ({} x {} de corte) saiu no plano e não cabe na chapa",
                peca.numero,
                peca.comprimento_corte.mm(),
                peca.largura_corte.mm()
            );
        }
        Ok(true)
    });
    eprintln!("plano_cabe: {chegaram} de {CASOS} casos chegaram à conferência");
    assert!(
        chegaram >= MINIMO_PLANO_CABE,
        "só {chegaram} de {CASOS} casos chegaram à conferência (mínimo {MINIMO_PLANO_CABE})"
    );
}

/// Micrômetros de um valor em milímetros inteiro (1 mm = 1000 µm).
fn micras_de_mm(mm: i64) -> i64 {
    mm * 1_000
}

/// Peça de 1000 x 2000 mm numa chapa de 2750 x 1850 mm com refilo de 10 mm: a área útil é 2730 x
/// 1830 mm. Na posição normal, o 2000 mm não cabe no lado de 1830 mm; girada, cabe. Por isso só
/// cabe girada, e o veio decide.
#[test]
fn peca_que_so_cabe_girada_segue_o_veio() {
    let chapa = (micras_de_mm(2750), micras_de_mm(1850));
    let refilo = micras_de_mm(10);
    let corte = (micras_de_mm(1000), micras_de_mm(2000));
    let cabe = |tem_veio: bool, veio: Veio| cabe_com_medidas(chapa, refilo, corte, tem_veio, veio);

    assert!(
        cabe(false, Veio::Indiferente),
        "material sem veio: cabe girada"
    );
    assert!(cabe(true, Veio::Indiferente), "peça sem veio: cabe girada");
    assert!(
        !cabe(true, Veio::Comprimento),
        "veio ao longo do comprimento da peça: não cabe (só cabe girada)"
    );
    assert!(
        cabe(true, Veio::Largura),
        "veio ao longo da largura da peça: cabe girada"
    );
}

/// Balcão de 2900 mm de largura: a base passa de 2730 mm (a área útil da chapa de 2750 mm com
/// refilo de 10 mm). A exportação com o plano tem de ser recusada por `FB002`, citando a base.
#[test]
fn peca_maior_que_a_chapa_nao_sai_no_plano() {
    let mut r =
        chapas::pontos_de_partida::balcao(&cc::materiais_partida(), &cc::ferragens_partida());
    r.trechos[0].caixa.largura = cc::mm(2900.0);
    let proj = projeto_com_receita(r).expect("o balcão de 2900 mm tem de recalcular");
    let p = perfil_com_plano();
    let pecas = pecas_do_projeto(&proj, &p);
    let base = pecas
        .iter()
        .find(|pc| pc.comprimento_corte.mm() > 2730.0)
        .expect("uma peça de corte maior que 2730 mm");
    match exportar_aceitando(&proj, &p) {
        Err(ErroExportacao::Bloqueada {
            erros,
            avisos_pendentes,
        }) => {
            assert!(avisos_pendentes.is_empty(), "{avisos_pendentes:?}");
            assert!(
                erros.iter().any(|v| {
                    v.codigo == "FB002" && v.numero_peca.as_deref() == Some(base.numero.as_str())
                }),
                "FB002 da peça {} esperado: {erros:?}",
                base.numero
            );
        }
        outro => panic!("a exportação devia ser recusada por FB002: {outro:?}"),
    }
}
