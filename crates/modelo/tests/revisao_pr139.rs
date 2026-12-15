//! Correções da revisão do PR 139 no modelo (R2): a parede de comprimento zero.

mod comum;

use comum::*;
use modelo::*;

/// Um arquivo com uma parede de comprimento zero (as pontas no mesmo ponto), no JSON do projeto.
/// A transação não deixa montar esse caso; o arquivo gravado antes da regra pode ter.
fn zera_a_parede(v: &mut serde_json::Value) -> bool {
    match v {
        serde_json::Value::Object(m) => {
            if m.contains_key("lado_referencia")
                && m.contains_key("espessura")
                && let Some(inicio) = m.get("inicio").cloned()
            {
                m.insert("fim".into(), inicio);
                return true;
            }
            m.values_mut().any(zera_a_parede)
        }
        serde_json::Value::Array(a) => a.iter_mut().any(zera_a_parede),
        _ => false,
    }
}

/// R2: a edição do usuário não deixa parede de comprimento zero. Um movimento que junta as pontas
/// de uma parede é recusado, e o projeto não muda.
#[test]
fn parede_de_comprimento_zero_e_recusada_na_edicao_do_usuario() {
    let mut p = exemplo();
    let antes = json(&p);
    let erro = p
        .transacao("juntar as pontas", |tx| {
            tx.alterar(id::<Parede>(PAREDE), |w| w.fim = w.inicio)
                .map(drop)
        })
        .expect_err("a parede de comprimento zero devia ser recusada");
    assert!(
        matches!(erro, Erro::ParedeSemComprimento { .. }),
        "erro inesperado: {erro}"
    );
    assert_eq!(json(&p), antes, "o projeto mudou depois da recusa");
}

/// R2: a regra é da edição do usuário, não de abrir arquivo. Um arquivo com parede de comprimento
/// zero abre, confere e regrava (como os arquivos antigos dos PRs 133 e 135).
#[test]
fn arquivo_com_parede_de_comprimento_zero_abre_e_regrava() {
    let mut v = serde_json::to_value(exemplo()).expect("serializa");
    assert!(zera_a_parede(&mut v), "a parede não está no JSON");
    let p: Projeto = serde_json::from_value(v).expect("o arquivo abre");
    p.validar().expect("o projeto aberto valida");
    let texto = serde_json::to_string(&p).expect("regrava");
    let de_novo: Projeto = serde_json::from_str(&texto).expect("o arquivo regravado reabre");
    assert_eq!(serde_json::to_string(&de_novo).expect("serializa"), texto);
}
