//! Propriedades do motor com receitas aleatórias (proptest).

mod comum;

use std::collections::BTreeSet;

use chapas::geometria::{Aabb, caixa_envolvente};
use chapas::medidas::dividir;
use chapas::regras::colisao::dentro_da_peca;
use chapas::{IdsSequenciais, chaves_previstas, recalcular_movel};
use comum::receitas::{montar, receita_gen, tamanho};
use comum::*;
use modelo::*;
use proptest::prelude::*;

const DECIMO: i32 = 100;

/// A caixa do móvel inteiro: largura × profundidade (mais a frente de 18 adiante) × altura
/// (mais os pés ou o rodapé).
fn envolvente(r: &Receita) -> Aabb {
    let extra = match r.trechos[0].caixa.base {
        Base::Pes { altura, .. } | Base::Rodape { altura, .. } => altura,
        Base::Chao | Base::Suspenso => Medida::ZERO,
    };
    Aabb::de_faixas(
        (Medida::ZERO, r.trechos[0].caixa.largura),
        (mm(-18.0), r.trechos[0].caixa.profundidade),
        (Medida::ZERO, r.trechos[0].caixa.altura + extra),
    )
}

proptest! {
    #![proptest_config(ProptestConfig { cases: 2000, ..ProptestConfig::default() })]

    #[test]
    fn partes_somam_o_vao(total in 1000i32..3_000_000, ts in proptest::collection::vec(tamanho(), 1..6)) {
        let total = Medida::de_um(total / DECIMO * DECIMO);
        let partes = dividir(total, &ts);
        prop_assert_eq!(partes.len(), ts.len());
        prop_assert_eq!(partes.iter().fold(Medida::ZERO, |a, b| a + *b), total);
        for p in &partes {
            prop_assert_eq!(p.um() % DECIMO, 0);
        }
    }

    #[test]
    fn geracao_valida(g in receita_gen()) {
        let r = montar(&g);
        let ger = gerar_simples(&r, &[]);
        // Determinismo.
        prop_assert_eq!(&gerar_simples(&r, &[]), &ger);
        // Chaves únicas e todas previstas.
        let prev = chaves_previstas(&r, &[], &catalogo()).unwrap();
        let mut vistas = BTreeSet::new();
        for c in &ger.chapas {
            let k = c.chapa.chave().cloned();
            prop_assert!(k.is_some());
            let k = k.unwrap();
            prop_assert!(prev.chapas.contains(&k), "chave não prevista {}", k);
            prop_assert!(vistas.insert(k.clone()), "chave repetida {}", k);
        }
        let mut vistas = BTreeSet::new();
        for f in &ger.ferragens {
            let k = f.ferragem.chave().cloned().unwrap();
            prop_assert!(prev.ferragens.contains(&k), "ferragem não prevista {}", k);
            prop_assert!(vistas.insert(k.clone()), "ferragem repetida {}", k);
        }
        let ids: BTreeSet<_> = ger.chapas.iter().map(|c| c.id.uuid())
            .chain(ger.ferragens.iter().map(|f| f.id.uuid())).collect();
        prop_assert_eq!(ids.len(), ger.chapas.len() + ger.ferragens.len());

        let env = envolvente(&r);
        let caixas: Vec<(Papel, Aabb)> = ger.chapas.iter()
            .map(|c| (c.chapa.papel.clone(), caixa_envolvente(&c.chapa).unwrap()))
            .collect();
        for c in &ger.chapas {
            let ch = &c.chapa;
            // Medidas positivas, múltiplas de 0,1 mm.
            for m in [ch.comprimento, ch.largura, ch.espessura] {
                prop_assert!(m > Medida::ZERO, "{:?} {}", ch.papel, m);
                prop_assert_eq!(m.um() % DECIMO, 0, "{:?} {}", ch.papel, m);
            }
            // Usinagens dentro da peça.
            for u in &ch.usinagens {
                prop_assert!(dentro_da_peca(u, ch.dimensoes()), "{:?} fora: {:?}", ch.papel, u);
            }
        }
        for (p, a) in &caixas {
            prop_assert!(env.contem(a), "{:?} fora do móvel: {:?} em {:?}", p, a, env);
        }
        // Nenhum par de chapas se atravessa, exceto o fundo dentro do rasgo.
        for (i, (pa, a)) in caixas.iter().enumerate() {
            for (pb, b) in &caixas[i + 1..] {
                if *pa == Papel::Fundo || *pb == Papel::Fundo {
                    continue;
                }
                prop_assert!(!a.se_atravessam(b), "{:?} atravessa {:?}: {:?} {:?}", pa, pb, a, b);
            }
        }
    }
}

proptest! {
    #![proptest_config(ProptestConfig { cases: 128, ..ProptestConfig::default() })]

    /// Recalcular duas vezes não muda nada; mudar a largura mantém os ids das chaves que
    /// continuam.
    #[test]
    fn idempotencia_e_ids_mantidos(g in receita_gen(), nova_largura in 3000u32..16000) {
        let r = montar(&g);
        let mut p = projeto_com(Some(r));
        let mut ids = IdsSequenciais::novo(INICIO_IDS);
        recalcular_movel(&mut p, id(MOVEL), &mut ids).unwrap();
        let antes = p.clone();
        let (resumo, _) = recalcular_movel(&mut p, id(MOVEL), &mut ids).unwrap();
        prop_assert!(resumo.e_vazio(), "{:?}", resumo);
        prop_assert_eq!(&p, &antes);

        let ids_de = |p: &Projeto| -> std::collections::BTreeMap<Alvo, Uuid> {
            p.chapas_do_movel(id(MOVEL)).filter_map(|(i, c)| c.chave().map(|k| (Alvo::Chapa(k.clone()), i.uuid())))
                .chain(p.ferragens_do_movel(id(MOVEL)).filter_map(|(i, f)| f.chave().map(|k| (Alvo::Ferragem(k.clone()), i.uuid()))))
                .collect()
        };
        let ids_antes = ids_de(&p);
        p.transacao("largura", |tx| tx.alterar(id::<Movel>(MOVEL), |m| {
            if let Some(r) = m.receita.as_mut() {
                r.trechos[0].caixa.largura = mm(f64::from(nova_largura) / 10.0);
            }
        })).unwrap();
        recalcular_movel(&mut p, id(MOVEL), &mut ids).unwrap();
        for (k, u) in ids_de(&p) {
            if let Some(v) = ids_antes.get(&k) {
                prop_assert_eq!(*v, u, "id trocado em {}", k);
            }
        }
    }
}
