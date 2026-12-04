//! Desfazer e refazer: sequências aleatórias, limite, fusão de passos.

mod comum;

use comum::*;
use modelo::*;
use proptest::prelude::*;

/// Uma operação do usuário, escolhida pelo proptest. Os índices escolhem objetos existentes
/// (módulo a quantidade), para a maioria das operações dar certo.
#[derive(Clone, Debug)]
enum Op {
    NovoAmbiente(String),
    NovoMovel(usize),
    RenomearMovel(usize, String),
    MoverMovel(usize, i32),
    NovaChapa(usize, i32),
    MudarChapa(usize, i32),
    RemoverChapa(usize),
    RemoverMovelCascata(usize),
    RemoverAmbienteCascata(usize),
    RemoverMaterial,
    RenomearProjeto(String),
    Arrastar(usize, Vec<i32>),
}

fn op() -> impl Strategy<Value = Op> {
    let nome = "[a-z]{1,6}";
    prop_oneof![
        nome.prop_map(Op::NovoAmbiente),
        any::<usize>().prop_map(Op::NovoMovel),
        (any::<usize>(), nome).prop_map(|(i, n)| Op::RenomearMovel(i, n)),
        (any::<usize>(), -5000..5000i32).prop_map(|(i, x)| Op::MoverMovel(i, x)),
        (any::<usize>(), 1..30000i32).prop_map(|(i, d)| Op::NovaChapa(i, d)),
        (any::<usize>(), 0..30000i32).prop_map(|(i, d)| Op::MudarChapa(i, d)),
        any::<usize>().prop_map(Op::RemoverChapa),
        any::<usize>().prop_map(Op::RemoverMovelCascata),
        any::<usize>().prop_map(Op::RemoverAmbienteCascata),
        Just(Op::RemoverMaterial),
        nome.prop_map(Op::RenomearProjeto),
        (any::<usize>(), prop::collection::vec(-100..100i32, 1..6))
            .prop_map(|(i, xs)| Op::Arrastar(i, xs)),
    ]
}

fn escolher<T>(tabela: &Tabela<T>, i: usize) -> Option<Id<T>> {
    let n = tabela.len();
    if n == 0 {
        None
    } else {
        tabela.ids().nth(i % n)
    }
}

fn nova_chapa(movel: Id<Movel>, decimos: i32) -> Chapa {
    let mut c = nicho();
    c.movel = movel;
    c.comprimento = Medida::de_decimos(decimos);
    c
}

/// Executa a operação; devolve `false` se ela foi recusada ou não mudou nada.
fn executar(p: &mut Projeto, h: &mut Historico, op: &Op) -> bool {
    if let Op::Arrastar(i, xs) = op {
        let Some(m) = escolher(p.moveis(), *i) else {
            return false;
        };
        for (k, x) in xs.iter().enumerate() {
            let ((), r) = p
                .transacao("arrastar", |tx| {
                    tx.alterar(m, |m| {
                        m.posicao = Transformacao::translacao(f64::from(*x), 0.0, 0.0);
                    })
                })
                .unwrap();
            if k == 0 {
                h.registrar(r);
            } else {
                h.fundir_com_ultimo(r);
            }
        }
        return true;
    }
    let resultado = match op {
        Op::NovoAmbiente(nome) => p.transacao("novo ambiente", |tx| {
            tx.inserir(Ambiente {
                nome: nome.clone(),
                pe_direito: 2600.0,
                ordem: 0,
            });
            Ok(())
        }),
        Op::NovoMovel(i) => {
            let Some(a) = escolher(p.ambientes(), *i) else {
                return false;
            };
            p.transacao("novo móvel", |tx| {
                let mut m = movel();
                m.ambiente = a;
                m.encostado_em = None;
                m.receita = None;
                tx.inserir(m);
                Ok(())
            })
        }
        Op::RenomearMovel(i, nome) => {
            let Some(m) = escolher(p.moveis(), *i) else {
                return false;
            };
            p.transacao("renomear", |tx| tx.alterar(m, |m| m.nome = nome.clone()))
        }
        Op::MoverMovel(i, x) => {
            let Some(m) = escolher(p.moveis(), *i) else {
                return false;
            };
            p.transacao("mover", |tx| {
                tx.alterar(m, |m| {
                    m.posicao = Transformacao::rotacao_z(f64::from(*x));
                })
            })
        }
        Op::NovaChapa(i, d) => {
            let Some(m) = escolher(p.moveis(), *i) else {
                return false;
            };
            p.transacao("nova chapa", |tx| {
                tx.inserir(nova_chapa(m, *d));
                Ok(())
            })
        }
        Op::MudarChapa(i, d) => {
            let Some(c) = escolher(p.chapas(), *i) else {
                return false;
            };
            p.transacao("medida", |tx| {
                tx.alterar(c, |c| c.largura = Medida::de_decimos(*d))
            })
        }
        Op::RemoverChapa(i) => {
            let Some(c) = escolher(p.chapas(), *i) else {
                return false;
            };
            p.transacao("remover chapa", |tx| tx.remover(c).map(drop))
        }
        Op::RemoverMovelCascata(i) => {
            let Some(m) = escolher(p.moveis(), *i) else {
                return false;
            };
            p.transacao("remover móvel", |tx| tx.remover_movel_em_cascata(m))
        }
        Op::RemoverAmbienteCascata(i) => {
            let Some(a) = escolher(p.ambientes(), *i) else {
                return false;
            };
            p.transacao("remover ambiente", |tx| tx.remover_ambiente_em_cascata(a))
        }
        // Quase sempre recusado (o material é usado): não pode mudar nada.
        Op::RemoverMaterial => p.transacao("remover material", |tx| {
            tx.remover(id::<Material>(MDF15)).map(drop)
        }),
        Op::RenomearProjeto(nome) => p.transacao("renomear projeto", |tx| {
            tx.alterar_meta(|m| m.nome = nome.clone());
            Ok(())
        }),
        Op::Arrastar(..) => unreachable!(),
    };
    match resultado {
        Ok(((), r)) => {
            let vazio = r.e_vazio();
            h.registrar(r);
            !vazio
        }
        Err(_) => false,
    }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(64))]

    #[test]
    fn desfazer_tudo_volta_ao_inicio_e_refazer_tudo_volta_ao_fim(
        ops in prop::collection::vec(op(), 1..60)
    ) {
        let inicial = exemplo();
        let mut p = inicial.clone();
        let mut h = Historico::novo(10_000);
        for op in &ops {
            let antes = json(&p);
            let registrou = executar(&mut p, &mut h, op);
            if !registrou {
                // Operação recusada ou sem efeito não muda nada.
                prop_assert_eq!(json(&p), antes);
            }
            p.validar().unwrap();
        }
        let fim = p.clone();
        let passos = h.passos_desfazer();

        let mut desfeitos = 0;
        while h.desfazer(&mut p).unwrap().is_some() {
            desfeitos += 1;
            p.validar().unwrap();
        }
        prop_assert_eq!(desfeitos, passos);
        prop_assert_eq!(json(&p), json(&inicial));
        prop_assert_eq!(&p, &inicial);

        while h.refazer(&mut p).unwrap().is_some() {}
        prop_assert_eq!(json(&p), json(&fim));
        prop_assert_eq!(&p, &fim);
    }
}

fn renomear(p: &mut Projeto, nome: &str) -> Registro {
    p.transacao("renomear", |tx| {
        tx.alterar_meta(|m| m.nome = nome.into());
        Ok(())
    })
    .unwrap()
    .1
}

#[test]
fn limite_do_historico() {
    let mut p = Projeto::novo("0");
    let mut h = Historico::novo(3);
    assert_eq!(Historico::default().limite(), LIMITE_PADRAO);
    assert_eq!(LIMITE_PADRAO, 200);
    for i in 1..=5 {
        let r = renomear(&mut p, &i.to_string());
        h.registrar(r);
    }
    assert_eq!(h.passos_desfazer(), 3);
    for _ in 0..3 {
        h.desfazer(&mut p).unwrap();
    }
    assert_eq!(h.desfazer(&mut p).unwrap(), None);
    // Os dois passos mais antigos foram descartados.
    assert_eq!(p.meta().nome, "2");

    h.definir_limite(1);
    assert_eq!(h.passos_desfazer(), 0);
    assert_eq!(h.passos_refazer(), 3);

    let mut h = Historico::novo(0);
    h.registrar(renomear(&mut p, "x"));
    assert!(!h.pode_desfazer());
}

#[test]
fn registrar_limpa_refazer_e_vazio_e_ignorado() {
    let mut p = Projeto::novo("0");
    let mut h = Historico::default();
    h.registrar(renomear(&mut p, "1"));
    h.registrar(renomear(&mut p, "2"));
    assert_eq!(h.proximo_desfazer(), Some("renomear"));
    assert_eq!(h.desfazer(&mut p).unwrap().as_deref(), Some("renomear"));
    assert_eq!(p.meta().nome, "1");
    assert!(h.pode_refazer());
    assert_eq!(h.proximo_refazer(), Some("renomear"));
    h.registrar(Registro::vazio("nada"));
    assert!(h.pode_refazer(), "registro vazio não limpa o refazer");
    h.registrar(renomear(&mut p, "3"));
    assert!(!h.pode_refazer());
    assert_eq!(h.refazer(&mut p).unwrap(), None);
    h.limpar();
    assert!(!h.pode_desfazer());
}

#[test]
fn desfazer_que_nao_confere_nao_muda_nada() {
    let mut p = Projeto::novo("0");
    let mut h = Historico::default();
    h.registrar(renomear(&mut p, "1"));
    // Alteração fora do histórico: o passo não confere mais.
    renomear(&mut p, "fora");
    let antes = p.clone();
    let erro = h.desfazer(&mut p).unwrap_err();
    assert!(matches!(erro, Erro::RegistroNaoConfere { .. }));
    assert_eq!(p, antes);
    assert_eq!(h.passos_desfazer(), 1);
}

#[test]
fn arrastar_e_um_passo_so() {
    let mut p = exemplo();
    let mut h = Historico::default();
    h.registrar(renomear(&mut p, "antes do arrasto"));
    let depois_do_nome = p.clone();
    let m = id::<Movel>(BALCAO);
    for x in 0..100 {
        let ((), r) = p
            .transacao("arrastar", |tx| {
                tx.alterar(m, |m| {
                    m.posicao = Transformacao::translacao(f64::from(x), 0.0, 0.0);
                })
            })
            .unwrap();
        if x == 0 {
            h.registrar(r);
        } else {
            h.fundir_com_ultimo(r);
        }
    }
    assert_eq!(h.passos_desfazer(), 2);
    assert_eq!(h.proximo_desfazer(), Some("arrastar"));
    h.desfazer(&mut p).unwrap();
    assert_eq!(p, depois_do_nome);
    h.refazer(&mut p).unwrap();
    assert_eq!(
        p.obter(m).unwrap().posicao,
        Transformacao::translacao(99.0, 0.0, 0.0)
    );

    // Fundir sem passo anterior registra; fundir que anula remove o passo.
    let mut h = Historico::default();
    let r1 = renomear(&mut p, "a");
    let r2 = renomear(&mut p, "antes do arrasto");
    let r_volta = renomear(&mut p, "a");
    let r_ida = renomear(&mut p, "antes do arrasto");
    h.fundir_com_ultimo(r1);
    assert_eq!(h.passos_desfazer(), 1);
    h.fundir_com_ultimo(r2);
    assert_eq!(h.passos_desfazer(), 0);
    h.registrar(r_volta);
    h.fundir_com_ultimo(r_ida);
    assert_eq!(h.passos_desfazer(), 0);
}
