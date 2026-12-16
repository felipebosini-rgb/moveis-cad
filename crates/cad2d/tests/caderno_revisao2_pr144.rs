//! Correções da 2ª revisão Opus do PR 144 (tela do caderno de arquitetura). Cada achado (S1 a S7) tem
//! aqui o seu teste, que falhava antes da correção. As sondas da revisão viraram testes.

#[path = "comum/casa_d7.rs"]
mod casa_d7;

use cad2d::caderno::{DadosDoCarimboDoCaderno, OpcoesDoCaderno, aplicar, gerar, gerar_com_dados};
use modelo::{Ambiente, Fase, Id, LadoReferencia, Parede, PontoPlanta, Prancha, Projeto};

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

/// S2 (2ª revisão, P5 incompleta): editar só a revisão ou a data do carimbo não preserva a prancha inteira. A
/// regeneração a substitui pela nova, com a revisão e a data editadas. As pranchas que conferem (as
/// gravadas pela versão da P5, sem edição) continuam conferindo: nenhuma é preservada.
#[test]
fn s2_revisao_e_data_editadas_nao_duplicam_a_prancha() {
    let mut casa = casa_d7::montar_casa_d7();
    let plano = gerar(&casa.projeto, &OpcoesDoCaderno::default());
    let res = aplicar(&mut casa.projeto, &plano).unwrap();
    let total = casa.projeto.pranchas().iter().count();
    let id_rev = res.pranchas_criadas[1];
    let id_data = res.pranchas_criadas[2];
    let nome_rev = casa.projeto.obter(id_rev).unwrap().nome.clone();
    let nome_data = casa.projeto.obter(id_data).unwrap().nome.clone();
    casa.projeto
        .transacao("revisão e data", |tx| {
            tx.alterar(id_rev, |p: &mut Prancha| p.carimbo.revisao = "R01".into())?;
            tx.alterar(id_data, |p: &mut Prancha| {
                p.carimbo.data = Some("2026-12-01".into())
            })
        })
        .unwrap();

    let plano2 = gerar(&casa.projeto, &OpcoesDoCaderno::default());
    let res2 = aplicar(&mut casa.projeto, &plano2).unwrap();
    assert!(
        res2.pranchas_preservadas.is_empty(),
        "editar revisão ou data preservou pranchas: {:?}",
        res2.pranchas_preservadas
    );
    assert_eq!(
        casa.projeto.pranchas().iter().count(),
        total,
        "a revisão e a data editadas duplicaram pranchas"
    );
    let com = |nome: &str| {
        casa.projeto
            .pranchas()
            .iter()
            .filter(|(_, p)| p.nome == nome)
            .map(|(_, p)| p.clone())
            .collect::<Vec<_>>()
    };
    let rev = com(&nome_rev);
    assert_eq!(rev.len(), 1);
    assert_eq!(rev[0].carimbo.revisao, "R01", "a revisão editada não foi levada");
    let dat = com(&nome_data);
    assert_eq!(dat.len(), 1);
    assert_eq!(
        dat[0].carimbo.data.as_deref(),
        Some("2026-12-01"),
        "a data editada não foi levada"
    );
}

/// Casa D7 com uma edícula de 3 x 3 m (eixo) num ambiente, com nível (o Térreo) ou sem nível.
fn com_edicula(sem_nivel: bool) -> Projeto {
    let mut casa = casa_d7::montar_casa_d7();
    let nivel_t = casa.nivel_terreo;
    casa.projeto
        .transacao("edícula", |tx| {
            let amb = tx.inserir(Ambiente {
                nome: "Edícula".into(),
                pe_direito: 2800.0,
                ordem: 2,
                nivel: if sem_nivel { None } else { Some(nivel_t) },
                etiquetas: vec![],
                codigo: 3,
            });
            let parede = |a: (f64, f64), b: (f64, f64)| Parede {
                ambiente: amb,
                nivel: None,
                inicio: PontoPlanta::novo(a.0, a.1),
                fim: PontoPlanta::novo(b.0, b.1),
                espessura: 150.0,
                altura: 2800.0,
                lado_referencia: LadoReferencia::Centro,
                material_face_esquerda: None,
                material_face_direita: None,
                fase: Fase::Existente,
                etiquetas: vec![],
            };
            tx.inserir(parede((12000.0, 0.0), (15000.0, 0.0)));
            tx.inserir(parede((15000.0, 0.0), (15000.0, 3000.0)));
            tx.inserir(parede((15000.0, 3000.0), (12000.0, 3000.0)));
            tx.inserir(parede((12000.0, 3000.0), (12000.0, 0.0)));
            Ok(())
        })
        .unwrap();
    casa.projeto
}

/// A área construída que o carimbo do caderno mostra.
fn area_construida(p: &Projeto) -> String {
    let plano = gerar_com_dados(
        p,
        &OpcoesDoCaderno::default(),
        &DadosDoCarimboDoCaderno::default(),
    );
    plano
        .carimbo
        .campos
        .get("AREA_CONSTRUIDA")
        .cloned()
        .unwrap_or_default()
}

/// S3 (2ª revisão): a parede de um ambiente sem nível, num projeto com níveis, entra na área construída uma só
/// vez (no nível mais baixo, como na planta). Esperado: 100,245 m² do Térreo e do Superior (casa D7) mais a
/// edícula de 3,15 x 3,15 m (9,9225 m²), 110,17 m².
#[test]
fn s3_parede_sem_nivel_conta_uma_vez_na_area_construida() {
    let com_nivel = area_construida(&com_edicula(false));
    let sem_nivel = area_construida(&com_edicula(true));
    assert_eq!(com_nivel, "110,17 m²");
    assert_eq!(
        sem_nivel, com_nivel,
        "a parede de ambiente sem nível contou duas vezes"
    );
}
