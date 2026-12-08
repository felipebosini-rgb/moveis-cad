//! Receita com trechos (PR F1): chaves, posição em X, ajustes por trecho, divisão inserida
//! num trecho, verificações entre trechos vizinhos e equivalência com 1 trecho.

mod comum;

use std::collections::BTreeSet;

use chapas::verificacao::{Nivel, verificar};
use chapas::{IdsSequenciais, recalcular_movel};
use comum::*;
use modelo::Papel;
use modelo::*;

fn balcao() -> Receita {
    chapas::pontos_de_partida::balcao(&materiais_partida(), &ferragens_partida())
}

/// Trecho do balcão com os nós `base`, `base + 1` e `base + 2` (vão, prateleiras, frente).
fn trecho_com_nos(base: u32, largura: f64, profundidade: f64) -> Trecho {
    let mut t = balcao().trechos.remove(0);
    t.caixa.largura = mm(largura);
    t.caixa.profundidade = mm(profundidade);
    t.interior.no = base;
    match &mut t.interior.conteudo {
        Conteudo::Livre(itens) => match &mut itens[0] {
            Item::PrateleirasRegulaveis { no, .. } => *no = base + 1,
            outro => panic!("item inesperado {outro:?}"),
        },
        outro => panic!("conteúdo inesperado {outro:?}"),
    }
    t.frentes[0].no = base + 2;
    t.frentes[0].cobre = vec![base];
    t
}

/// Receita com um trecho por par (largura, profundidade); nós 0..3 no A, 3..6 no B, 6..9 no C.
fn receita_de(medidas: &[(f64, f64)]) -> Receita {
    let mut r = balcao();
    r.trechos = medidas
        .iter()
        .enumerate()
        .map(|(i, (l, p))| trecho_com_nos(3 * i as u32, *l, *p))
        .collect();
    r.proximo_no = 3 * medidas.len() as u32;
    r
}

fn canto(virada: Lado, passa: Passa) -> Canto {
    Canto {
        virada,
        passa,
        tipo: TipoDeCanto::Cego,
        regua: Medida::ZERO,
    }
}

/// Um L: o A (800 × 560) passa e o B (600 × 450) para à direita dele.
fn dois() -> Receita {
    let mut r = receita_de(&[(800.0, 560.0), (600.0, 450.0)]);
    r.cantos = vec![canto(Lado::Direita, Passa::Primeiro)];
    r
}

/// Um U: o B (600 × 450) é o fundo, passa nos dois cantos; A e C são as asas.
fn tres() -> Receita {
    let mut r = receita_de(&[(800.0, 560.0), (600.0, 450.0), (850.0, 350.0)]);
    r.cantos = vec![
        canto(Lado::Esquerda, Passa::Segundo),
        canto(Lado::Direita, Passa::Primeiro),
    ];
    r
}

fn aj(alvo: Alvo, mudanca: Mudanca) -> Ajuste {
    Ajuste { alvo, mudanca }
}

fn menos_dois(chave: Chave) -> Ajuste {
    aj(
        Alvo::Chapa(chave),
        Mudanca::Medida {
            campo: Campo::Comprimento,
            valor: Valor::Somar(mm(-2.0)),
        },
    )
}

fn chaves(g: &chapas::Geracao) -> Vec<Chave> {
    g.chapas
        .iter()
        .filter_map(|c| c.chapa.chave().cloned())
        .collect()
}

fn da_chave<'a>(g: &'a chapas::Geracao, k: &Chave) -> &'a Chapa {
    &g.chapas
        .iter()
        .find(|c| c.chapa.chave() == Some(k))
        .unwrap_or_else(|| panic!("sem chapa {k}"))
        .chapa
}

/// Serializa tirando os identificadores gerados (os da fonte sequencial dependem de quantas
/// peças vêm antes), para comparar peças de gerações diferentes.
fn sem_ids<T: serde::Serialize>(v: &T) -> serde_json::Value {
    fn limpa(v: &mut serde_json::Value) {
        match v {
            serde_json::Value::String(s) => {
                if Uuid::parse_str(s).is_ok_and(|u| u.as_u128() >= INICIO_IDS) {
                    *s = "id".into();
                }
            }
            serde_json::Value::Array(a) => a.iter_mut().for_each(limpa),
            serde_json::Value::Object(o) => o.values_mut().for_each(limpa),
            _ => {}
        }
    }
    let mut j = serde_json::to_value(v).expect("json");
    limpa(&mut j);
    j
}

fn faixa_x(c: &Chapa) -> (Medida, Medida) {
    let caixa = chapas::geometria::caixa_envolvente(c).expect("geometria");
    caixa.faixa(chapas::geometria::Eixo::X)
}

#[test]
fn dois_e_tres_trechos_geram_sem_pendencia_e_com_o_trecho_certo() {
    for (r, n) in [(dois(), 2u8), (tres(), 3u8)] {
        let g = gerar_simples(&r, &[]);
        assert!(g.pendencias.is_empty(), "{:?}", g.pendencias);
        assert!(g.ajustes_orfaos.is_empty());
        for t in 0..n {
            let nos: BTreeSet<u32> = (3 * u32::from(t)..3 * u32::from(t) + 3).collect();
            let do_trecho: Vec<_> = chaves(&g).into_iter().filter(|k| k.trecho == t).collect();
            assert!(!do_trecho.is_empty(), "trecho {t} sem chapas");
            // Todo nó de chapa do trecho t pertence ao trecho t (nós das divisões e itens).
            for k in &do_trecho {
                assert!(
                    nos.contains(&k.no) || k.no == 3 * u32::from(t),
                    "{k} fora dos nós do trecho {t}"
                );
                assert_eq!(r.trecho_do_no(k.no), Some(usize::from(t)), "{k}");
            }
        }
        assert!(chaves(&g).iter().all(|k| k.trecho < n));
        // As ferragens ficam no trecho das chapas que unem.
        for f in &g.ferragens {
            let k = f.ferragem.chave().expect("chave de ferragem");
            let t = k.chapas.primeira.trecho;
            assert!(t < n);
            if let Some(s) = &k.chapas.segunda {
                assert_eq!(s.trecho, t, "ferragem une trechos diferentes: {k:?}");
            }
        }
    }
}

#[test]
fn larguras_e_profundidades_de_cada_trecho_valem() {
    // Cada trecho sai com a sua largura (ao longo do canto) e a sua profundidade (para a frente).
    let g = gerar_simples(&tres(), &[]);
    let (_, y_b) = envelope_do_corpo(&g, 1);
    let (_, y_a) = envelope_do_corpo(&g, 0);
    let (_, y_c) = envelope_do_corpo(&g, 2);
    assert_eq!(y_b.1 - y_b.0, 450.0, "profundidade do B");
    assert_eq!(y_a.1 - y_a.0, 800.0, "largura do A ao longo da frente do B");
    assert_eq!(y_c.1 - y_c.0, 850.0, "largura do C ao longo da frente do B");
    assert_eq!(
        envelope_do_corpo(&g, 0).0.1 - envelope_do_corpo(&g, 0).0.0,
        560.0
    );
}
#[test]
fn nenhuma_chave_repetida() {
    for r in [dois(), tres()] {
        let g = gerar_simples(&r, &[]);
        let cs = chaves(&g);
        let unicas: BTreeSet<_> = cs.iter().cloned().collect();
        assert_eq!(cs.len(), unicas.len(), "chave de chapa repetida");
        assert_eq!(cs.len(), g.chapas.len(), "chapa sem chave");
        let fs: Vec<_> = g
            .ferragens
            .iter()
            .filter_map(|f| f.ferragem.chave().cloned())
            .collect();
        let unicas: BTreeSet<_> = fs.iter().cloned().collect();
        assert_eq!(fs.len(), unicas.len(), "chave de ferragem repetida");
        assert_eq!(fs.len(), g.ferragens.len(), "ferragem sem chave");
        // Cada trecho tem as mesmas peças de um balcão (10 chapas, 28 ferragens no de partida;
        // aqui só a contagem relativa importa: os trechos iguais em estrutura têm o mesmo número).
        let por_trecho = |t: u8| cs.iter().filter(|k| k.trecho == t).count();
        assert_eq!(por_trecho(0), por_trecho(1));
    }
}

/// Envelope (X, Y) das peças de corpo do trecho (sem frentes), em mm.
fn envelope_do_corpo(g: &chapas::Geracao, trecho: u8) -> ((f64, f64), (f64, f64)) {
    let mut x = (f64::MAX, f64::MIN);
    let mut y = (f64::MAX, f64::MIN);
    for c in &g.chapas {
        let Some(k) = c.chapa.chave() else { continue };
        let corpo = matches!(
            k.papel,
            Papel::LateralEsquerda
                | Papel::LateralDireita
                | Papel::Base
                | Papel::Tampo
                | Papel::Fundo
                | Papel::Rodape
        );
        if k.trecho != trecho || !corpo {
            continue;
        }
        let caixa = chapas::geometria::caixa_envolvente(&c.chapa).expect("geometria");
        let (x0, x1) = caixa.faixa(chapas::geometria::Eixo::X);
        let (y0, y1) = caixa.faixa(chapas::geometria::Eixo::Y);
        x = (x.0.min(x0.mm()), x.1.max(x1.mm()));
        y = (y.0.min(y0.mm()), y.1.max(y1.mm()));
    }
    (x, y)
}

#[test]
fn trechos_saem_retos_e_o_canto_os_posiciona() {
    // U (tres()): B 600 × 450 é o fundo; A 800 × 560 à esquerda; C 850 × 350 à direita.
    let g = gerar_simples(&tres(), &[]);
    assert_eq!(envelope_do_corpo(&g, 1), ((0.0, 600.0), (0.0, 450.0)));
    assert_eq!(envelope_do_corpo(&g, 0), ((0.0, 560.0), (-800.0, 0.0)));
    assert_eq!(envelope_do_corpo(&g, 2), ((250.0, 600.0), (-850.0, 0.0)));
}
#[test]
fn ajuste_no_trecho_b_nao_atinge_o_a_e_sobrevive_ao_recalculo() {
    // A prateleira regulável do trecho B (nó 4) e a do A (nó 1) têm a mesma posição.
    let k_a = Chave::no_trecho(0, 1, Papel::PrateleiraRegulavel, 0);
    let k_b = Chave::no_trecho(1, 4, Papel::PrateleiraRegulavel, 0);
    let sem = gerar_simples(&dois(), &[]);
    let com = gerar_simples(&dois(), &[menos_dois(k_b.clone())]);
    assert!(com.ajustes_orfaos.is_empty());
    assert_eq!(
        da_chave(&com, &k_b).comprimento,
        da_chave(&sem, &k_b).comprimento - mm(2.0)
    );
    assert_eq!(da_chave(&com, &k_a), da_chave(&sem, &k_a));
    // Ajuste de trecho que não existe é órfão.
    let orfao = gerar_simples(
        &dois(),
        &[menos_dois(Chave::no_trecho(
            2,
            7,
            Papel::PrateleiraRegulavel,
            0,
        ))],
    );
    assert_eq!(orfao.ajustes_orfaos, vec![0]);

    // No projeto: recalcula, muda a largura do B, recalcula de novo.
    let mut p = projeto_com(Some(dois()));
    p.transacao("ajuste", |tx| {
        tx.alterar(id::<Movel>(MOVEL), |m| {
            m.ajustes.push(menos_dois(k_b.clone()))
        })
    })
    .expect("ajuste");
    let mut ids = IdsSequenciais::novo(INICIO_IDS);
    recalcular_movel(&mut p, id(MOVEL), &mut ids).expect("1º");
    let por_chave = |p: &Projeto, k: &Chave| {
        p.chapas_do_movel(id(MOVEL))
            .find(|(_, c)| c.chave() == Some(k))
            .map(|(i, c)| (i, c.clone()))
            .expect("chapa")
    };
    let (id_b, antes_b) = por_chave(&p, &k_b);
    let (_, antes_a) = por_chave(&p, &k_a);
    assert_eq!(antes_b.comprimento, da_chave(&com, &k_b).comprimento);
    assert_eq!(antes_a.comprimento, da_chave(&sem, &k_a).comprimento);

    p.transacao("alargar B", |tx| {
        tx.alterar(id::<Movel>(MOVEL), |m| {
            m.receita.as_mut().unwrap().trechos[1].caixa.largura = mm(700.0);
        })
    })
    .expect("alargar");
    let (resumo, _) = recalcular_movel(&mut p, id(MOVEL), &mut ids).expect("2º");
    assert!(resumo.pendencias.is_empty());
    let (id_b2, depois_b) = por_chave(&p, &k_b);
    let (_, depois_a) = por_chave(&p, &k_a);
    assert_eq!(id_b, id_b2, "a chapa do B manteve o identificador");
    assert_eq!(depois_a.comprimento, antes_a.comprimento, "o A não mudou");
    let mut r = dois();
    r.trechos[1].caixa.largura = mm(700.0);
    let esperado = gerar_simples(&r, &[menos_dois(k_b.clone())]);
    assert_eq!(depois_b.comprimento, da_chave(&esperado, &k_b).comprimento);
    assert!(
        depois_b.comprimento > antes_b.comprimento,
        "B alargou e manteve o -2"
    );
    assert_eq!(p.obter(id::<Movel>(MOVEL)).unwrap().ajustes.len(), 1);
}

#[test]
fn divisao_no_trecho_a_nao_muda_as_chaves_do_b() {
    let mut r = tres();
    let antes = gerar_simples(&r, &[]);
    let prateleiras =
        std::mem::replace(&mut r.trechos[0].interior.conteudo, Conteudo::Livre(vec![]));
    r.trechos[0].interior.conteudo = Conteudo::Dividido {
        sentido: Sentido::Vertical,
        partes: vec![
            Parte::nova(
                Tamanho::Proporcao(1),
                Vao {
                    no: 9,
                    conteudo: prateleiras,
                },
            ),
            Parte::nova(
                Tamanho::Proporcao(1),
                Vao {
                    no: 10,
                    conteudo: Conteudo::Livre(vec![]),
                },
            ),
        ],
    };
    r.proximo_no = 11;
    let depois = gerar_simples(&r, &[]);
    assert!(depois.pendencias.is_empty(), "{:?}", depois.pendencias);
    let do_trecho = |g: &chapas::Geracao, t: u8| -> Vec<Chave> {
        chaves(g).into_iter().filter(|k| k.trecho == t).collect()
    };
    for t in [1, 2] {
        assert_eq!(do_trecho(&antes, t), do_trecho(&depois, t), "trecho {t}");
        // E as chapas do B e do C saem iguais, não só as chaves.
        for k in do_trecho(&antes, t) {
            assert_eq!(
                sem_ids(da_chave(&antes, &k)),
                sem_ids(da_chave(&depois, &k)),
                "{k}"
            );
        }
    }
    let a_antes = do_trecho(&antes, 0);
    let a_depois = do_trecho(&depois, 0);
    for k in &a_antes {
        assert!(a_depois.contains(k), "sumiu {k}");
    }
    // A divisória nova leva o nó da divisão, no trecho A.
    assert!(a_depois.contains(&Chave::no_trecho(0, 9, Papel::Divisoria, 0)));
    // As ferragens do B e do C também não mudam.
    let ferr = |g: &chapas::Geracao, t: u8| -> Vec<ChaveFerragem> {
        g.ferragens
            .iter()
            .filter_map(|f| f.ferragem.chave().cloned())
            .filter(|k| k.chapas.primeira.trecho == t)
            .collect()
    };
    for t in [1, 2] {
        assert_eq!(ferr(&antes, t), ferr(&depois, t));
    }
}

#[test]
fn verificacoes_nao_acusam_conflito_entre_trechos_vizinhos() {
    // O balcão sozinho não acusa nada. L e U, com a frente do trecho que passa cobrindo a
    // largura toda, batem na caixa que para: o aviso de atravessamento tem que aparecer
    // (é a verificação de canto), e nenhum erro.
    let achados_de = |r: Receita| {
        let mut p = projeto_com(Some(r));
        let mut ids = IdsSequenciais::novo(INICIO_IDS);
        recalcular_movel(&mut p, id(MOVEL), &mut ids).expect("recalcular");
        verificar(&p)
            .into_iter()
            .map(|a| (a.nivel, a.codigo.as_str().to_string(), a.mensagem))
            .collect::<Vec<_>>()
    };
    let um = achados_de(balcao());
    assert!(
        um.iter().all(|a| a.0 != Nivel::Erro),
        "o balcão sozinho já acusa: {um:#?}"
    );
    for r in [dois(), tres()] {
        let achados = achados_de(r);
        let erros: Vec<_> = achados.iter().filter(|a| a.0 == Nivel::Erro).collect();
        assert!(erros.is_empty(), "{erros:#?}");
        assert!(
            achados.iter().any(|a| a.1 == "CH016"
                && a.2.contains("trecho B")
                && a.2.contains("se atravessam")),
            "a frente do canto tem que bater na caixa que para: {achados:#?}"
        );
    }
}
#[test]
fn um_trecho_gera_o_mesmo_que_a_receita_equivalente() {
    // Receita de 1 trecho montada por `um_trecho` a partir das mesmas partes.
    let base = balcao();
    let t = base.trechos[0].clone();
    let equivalente = Receita::um_trecho(
        base.motor,
        t.caixa,
        t.interior,
        t.frentes,
        base.padrao.clone(),
        base.proximo_no,
    );
    assert_eq!(equivalente, base);
    let g1 = gerar_simples(&base, &[]);
    let g2 = gerar_simples(&equivalente, &[]);
    assert_eq!(g1, g2);
    assert!(chaves(&g1).iter().all(|k| k.trecho == 0));
    assert_eq!(g1.chapas.len(), 10);
    assert_eq!(g1.ferragens.len(), 28);

    // O trecho A de uma receita de 2 trechos gera as mesmas chapas e ferragens do A sozinho.
    let g = gerar_simples(&dois(), &[]);
    let sozinho = gerar_simples(&receita_de(&[(800.0, 560.0)]), &[]);
    let do_a: Vec<&Chapa> = g
        .chapas
        .iter()
        .filter(|c| c.chapa.chave().is_some_and(|k| k.trecho == 0))
        .map(|c| &c.chapa)
        .collect();
    let so: Vec<&Chapa> = sozinho.chapas.iter().map(|c| &c.chapa).collect();
    assert_eq!(sem_ids(&do_a), sem_ids(&so));
    let ferr_a: Vec<&FerragemAplicada> = g
        .ferragens
        .iter()
        .filter(|f| {
            f.ferragem
                .chave()
                .is_some_and(|k| k.chapas.primeira.trecho == 0)
        })
        .map(|f| &f.ferragem)
        .collect();
    let ferr_so: Vec<&FerragemAplicada> = sozinho.ferragens.iter().map(|f| &f.ferragem).collect();
    assert_eq!(sem_ids(&ferr_a), sem_ids(&ferr_so));
}

#[test]
fn chave_do_trecho_a_grava_o_mesmo_json_de_antes() {
    let k = Chave::nova(1, Papel::Base, 0);
    assert_eq!(k, Chave::no_trecho(0, 1, Papel::Base, 0));
    let json = serde_json::to_string(&k).expect("json");
    assert!(!json.contains("trecho"), "{json}");
    let b = serde_json::to_string(&Chave::no_trecho(1, 1, Papel::Base, 0)).expect("json");
    assert!(b.contains("trecho"), "{b}");
}

#[test]
fn mudar_a_largura_do_a_desloca_o_b_e_mantem_ids_e_ajustes_do_b() {
    let k_b = Chave::no_trecho(1, 4, Papel::PrateleiraRegulavel, 0);
    let mut p = projeto_com(Some(dois()));
    p.transacao("ajuste", |tx| {
        tx.alterar(id::<Movel>(MOVEL), |m| {
            m.ajustes.push(menos_dois(k_b.clone()))
        })
    })
    .expect("ajuste");
    let mut ids = IdsSequenciais::novo(INICIO_IDS);
    recalcular_movel(&mut p, id(MOVEL), &mut ids).expect("1º");
    let do_b = |p: &Projeto| {
        p.chapas_do_movel(id(MOVEL))
            .filter(|(_, c)| c.chave().is_some_and(|k| k.trecho == 1))
            .map(|(i, c)| (c.chave().unwrap().clone(), (i, c.clone())))
            .collect::<std::collections::BTreeMap<_, _>>()
    };
    let antes = do_b(&p);
    assert!(antes.len() > 1);

    p.transacao("alargar A", |tx| {
        tx.alterar(id::<Movel>(MOVEL), |m| {
            m.receita.as_mut().unwrap().trechos[0].caixa.largura = mm(900.0);
        })
    })
    .expect("alargar");
    let (resumo, _) = recalcular_movel(&mut p, id(MOVEL), &mut ids).expect("2º");
    assert!(resumo.pendencias.is_empty());
    let depois = do_b(&p);
    assert_eq!(
        antes.keys().collect::<Vec<_>>(),
        depois.keys().collect::<Vec<_>>(),
        "as chaves do B não mudam"
    );
    for (k, (id_antes, c_antes)) in &antes {
        let (id_depois, c_depois) = &depois[k];
        assert_eq!(id_antes, id_depois, "{k}: o identificador se mantém");
        assert_eq!(c_antes.comprimento, c_depois.comprimento, "{k}");
        assert_eq!(
            faixa_x(c_depois).0 - faixa_x(c_antes).0,
            mm(100.0),
            "{k}: o B anda a diferença da largura do A"
        );
    }
    assert_eq!(p.obter(id::<Movel>(MOVEL)).unwrap().ajustes.len(), 1);
}
