//! Correções da 2ª revisão Opus do PR 144 (tela do caderno de arquitetura). Cada achado (S1 a S7) tem
//! aqui o seu teste, que falhava antes da correção. As sondas da revisão viraram testes.

#[path = "comum/casa_d7.rs"]
mod casa_d7;

use cad2d::caderno::{OpcoesDoCaderno, aplicar, gerar};
use modelo::{Id, Prancha, Projeto};

/// FNV-1a de 64 bits, igual ao do caderno (a impressão digital gravada em `ASSINATURA_CADERNO`).
fn fnv1a(bytes: &[u8]) -> u64 {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for b in bytes {
        h ^= u64::from(*b);
        h = h.wrapping_mul(0x0000_0100_0000_01b3);
    }
    h
}

/// Põe as pranchas do caderno como a main as deixava (antes do registro `CAMPOS_DO_CADERNO`): só
/// `ORIGEM_CADERNO`, `MODO_CADERNO` e a `FASE` que o caderno antigo gravava, com a impressão digital dela.
fn como_da_main(p: &mut Projeto, fase_antiga: &str) {
    let ids: Vec<Id<Prancha>> = p.pranchas().iter().map(|(id, _)| id).collect();
    for id in ids {
        let pr = p.obter(id).unwrap().clone();
        let (_, des) = p.vista().desenho_da_prancha(id).unwrap();
        let doc = des.documento.clone();
        let mut carimbo = pr.carimbo.clone();
        carimbo
            .campos
            .retain(|k, _| k == "ORIGEM_CADERNO" || k == "MODO_CADERNO");
        carimbo
            .campos
            .insert("FASE".to_owned(), fase_antiga.to_owned());
        let mut para_hash = carimbo.clone();
        para_hash.campos.remove("ORIGEM_CADERNO");
        para_hash.campos.remove("MODO_CADERNO");
        let texto = serde_json::to_string(&(
            &pr.nome,
            pr.numero,
            &pr.formato,
            &pr.margens,
            &para_hash,
            &doc,
        ))
        .unwrap();
        carimbo.campos.insert(
            "ASSINATURA_CADERNO".to_owned(),
            format!("{:016x}", fnv1a(texto.as_bytes())),
        );
        p.transacao("como da main", |tx| {
            tx.alterar(id, |x: &mut Prancha| x.carimbo = carimbo.clone())
        })
        .unwrap();
    }
}

/// A FASE de cada prancha criada numa geração.
fn fases_das(projeto: &Projeto, ids: &[Id<Prancha>]) -> Vec<String> {
    ids.iter()
        .map(|id| {
            projeto
                .obter(*id)
                .unwrap()
                .carimbo
                .campos
                .get("FASE")
                .cloned()
                .unwrap_or_default()
        })
        .collect()
}

/// S1 (2ª revisão, regressão da P5): a prancha gerada pela main não tem o registro dos campos. A FASE que o
/// caderno antigo gravou ("Projeto Executivo" ou "CONFERIR") não é edição à mão: a fase escolhida na
/// regeneração vale, e continua valendo nas gerações seguintes.
#[test]
fn s1_fase_gravada_pelo_caderno_antigo_nao_vira_edicao_a_mao() {
    for fase_antiga in ["Projeto Executivo", "CONFERIR"] {
        let mut casa = casa_d7::montar_casa_d7();
        let plano = gerar(&casa.projeto, &OpcoesDoCaderno::default());
        aplicar(&mut casa.projeto, &plano).unwrap();
        como_da_main(&mut casa.projeto, fase_antiga);
        let total = casa.projeto.pranchas().iter().count();

        let op = OpcoesDoCaderno {
            fase: "Anteprojeto".into(),
            ..OpcoesDoCaderno::default()
        };
        let plano2 = gerar(&casa.projeto, &op);
        let res = aplicar(&mut casa.projeto, &plano2).unwrap();
        let fases = fases_das(&casa.projeto, &res.pranchas_criadas);
        assert_eq!(
            casa.projeto.pranchas().iter().count(),
            total,
            "a regeneração não pode duplicar pranchas (antiga FASE «{fase_antiga}»)"
        );
        assert!(
            fases.iter().all(|f| f == "Anteprojeto"),
            "FASE antiga «{fase_antiga}» levada como edição à mão: {fases:?}"
        );

        let op3 = OpcoesDoCaderno {
            fase: "Projeto legal".into(),
            ..OpcoesDoCaderno::default()
        };
        let plano3 = gerar(&casa.projeto, &op3);
        let res3 = aplicar(&mut casa.projeto, &plano3).unwrap();
        let fases3 = fases_das(&casa.projeto, &res3.pranchas_criadas);
        assert!(
            fases3.iter().all(|f| f == "Projeto legal"),
            "a FASE ficou presa na terceira geração: {fases3:?}"
        );
    }
}
