//! Desfazer e refazer: sequências aleatórias, limite, grupos (arrasto).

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
    RemoverChapaCascata(usize),
    NovaFerragem(usize, i32),
    RemoverFerragemCascata(usize),
    NovoAjuste(usize, String),
    MudarReceita(usize, i32),
    AceitarAviso(usize),
    NovaCena(String),
    MudarCena(usize, i32),
    NovoDesenho(String),
    MudarDesenho(usize, String),
    InserirERemover,
    MetaEObjetos(usize, String),
    FalhaDepoisDeMudancas(usize),
    RemoverMovelCascata(usize),
    RemoverAmbienteCascata(usize),
    RemoverMaterial,
    RenomearProjeto(String),
    /// Arrasto em grupo; com `true` o primeiro movimento não muda nada.
    Arrastar(usize, Vec<i32>, bool),
    Desfazer,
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
        any::<usize>().prop_map(Op::RemoverChapaCascata),
        (any::<usize>(), 0..5000i32).prop_map(|(i, d)| Op::NovaFerragem(i, d)),
        any::<usize>().prop_map(Op::RemoverFerragemCascata),
        (any::<usize>(), nome).prop_map(|(i, n)| Op::NovoAjuste(i, n)),
        (any::<usize>(), 1000..20000i32).prop_map(|(i, d)| Op::MudarReceita(i, d)),
        any::<usize>().prop_map(Op::AceitarAviso),
        nome.prop_map(Op::NovaCena),
        (any::<usize>(), 1..170i32).prop_map(|(i, g)| Op::MudarCena(i, g)),
        nome.prop_map(Op::NovoDesenho),
        (any::<usize>(), nome).prop_map(|(i, n)| Op::MudarDesenho(i, n)),
        Just(Op::InserirERemover),
        (any::<usize>(), nome).prop_map(|(i, n)| Op::MetaEObjetos(i, n)),
        any::<usize>().prop_map(Op::FalhaDepoisDeMudancas),
        any::<usize>().prop_map(Op::RemoverMovelCascata),
        any::<usize>().prop_map(Op::RemoverAmbienteCascata),
        Just(Op::RemoverMaterial),
        nome.prop_map(Op::RenomearProjeto),
        (
            any::<usize>(),
            prop::collection::vec(-100..100i32, 1..6),
            any::<bool>()
        )
            .prop_map(|(i, xs, nulo)| Op::Arrastar(i, xs, nulo)),
        Just(Op::Desfazer),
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

/// Executa uma transação e confere o registro: aplicado a uma cópia do estado anterior dá o
/// estado posterior, o inverso volta ao anterior, e o registro volta igual do JSON. Em caso
/// de recusa, confere que nada mudou.
fn transacionar(
    p: &mut Projeto,
    nome: &str,
    f: impl FnOnce(&mut Tx<'_>) -> Result<(), Erro>,
) -> Option<Registro> {
    let antes = p.clone();
    let antes_json = json(p);
    match p.transacao(nome, f) {
        Ok(((), r)) => {
            let mut copia = antes.clone();
            copia
                .aplicar(&r)
                .expect("o registro se aplica ao estado anterior");
            assert_eq!(&copia, p, "aplicar o registro dá o estado posterior");
            copia
                .aplicar(&r.inverso())
                .expect("o inverso se aplica ao estado posterior");
            assert_eq!(copia, antes, "o inverso volta ao estado anterior");
            let texto = serde_json::to_string(&r).expect("registro em JSON");
            let lido: Registro = serde_json::from_str(&texto).expect("registro do JSON");
            assert_eq!(lido, r, "ida e volta do registro em JSON");
            p.validar().expect("projeto válido depois da transação");
            Some(r)
        }
        Err(_) => {
            assert_eq!(json(p), antes_json, "recusa não muda nada");
            None
        }
    }
}

/// Executa a operação e registra no histórico. Devolve o nome do passo novo, se a operação
/// mudou alguma coisa.
fn executar(p: &mut Projeto, h: &mut Historico, op: &Op) -> Option<String> {
    let registrar = |h: &mut Historico, r: Option<Registro>| {
        let r = r?;
        let nome = r.nome.clone();
        let mudou = !r.e_vazio();
        h.registrar(r);
        mudou.then_some(nome)
    };
    match op {
        Op::Arrastar(i, xs, primeiro_nulo) => {
            let m = escolher(p.moveis(), *i)?;
            let inicio = p.obter(m)?.posicao;
            h.iniciar_grupo("arrastar");
            let mut posicoes: Vec<Transformacao> = Vec::new();
            if *primeiro_nulo {
                posicoes.push(inicio);
            }
            posicoes.extend(
                xs.iter()
                    .map(|x| Transformacao::translacao(f64::from(*x), 0.0, 0.0)),
            );
            let fim = posicoes.last().copied();
            for pos in posicoes {
                let r = transacionar(p, "mover", |tx| tx.alterar(m, |m| m.posicao = pos))
                    .expect("mover não é recusado");
                h.registrar_no_grupo(r).expect("o arrasto é contínuo");
            }
            h.encerrar_grupo();
            (fim != Some(inicio)).then(|| "arrastar".to_owned())
        }
        Op::Desfazer => {
            h.desfazer(p).expect("desfazer confere");
            None
        }
        _ => {
            let r = executar_transacao(p, op);
            registrar(h, r)
        }
    }
}

fn executar_transacao(p: &mut Projeto, op: &Op) -> Option<Registro> {
    match op {
        Op::NovoAmbiente(nome) => transacionar(p, "novo ambiente", |tx| {
            tx.inserir(Ambiente {
                codigo: 0,
                nome: nome.clone(),
                pe_direito: 2600.0,
                ordem: 0,
                nivel: None,
                etiquetas: vec![],
            });
            Ok(())
        }),
        Op::NovoMovel(i) => {
            let a = escolher(p.ambientes(), *i)?;
            transacionar(p, "novo móvel", |tx| {
                let mut m = movel();
                m.ambiente = a;
                m.encostado_em = None;
                m.receita = None;
                tx.inserir(m);
                Ok(())
            })
        }
        Op::RenomearMovel(i, nome) => {
            let m = escolher(p.moveis(), *i)?;
            transacionar(p, "renomear", |tx| tx.alterar(m, |m| m.nome = nome.clone()))
        }
        Op::MoverMovel(i, x) => {
            let m = escolher(p.moveis(), *i)?;
            transacionar(p, "mover", |tx| {
                tx.alterar(m, |m| m.posicao = Transformacao::rotacao_z(f64::from(*x)))
            })
        }
        Op::NovaChapa(i, d) => {
            let m = escolher(p.moveis(), *i)?;
            transacionar(p, "nova chapa", |tx| {
                tx.inserir(nova_chapa(m, *d));
                Ok(())
            })
        }
        Op::MudarChapa(i, d) => {
            let c = escolher(p.chapas(), *i)?;
            transacionar(p, "medida", |tx| {
                tx.alterar(c, |c| c.largura = Medida::de_decimos(*d))
            })
        }
        Op::RemoverChapa(i) => {
            let c = escolher(p.chapas(), *i)?;
            transacionar(p, "remover chapa", |tx| tx.remover(c).map(drop))
        }
        Op::RemoverChapaCascata(i) => {
            let c = escolher(p.chapas(), *i)?;
            transacionar(p, "remover chapa e dependentes", |tx| {
                tx.remover_chapa_em_cascata(c)
            })
        }
        Op::NovaFerragem(i, d) => {
            let c = escolher(p.chapas(), *i)?;
            let movel = p.obter(c)?.movel;
            transacionar(p, "nova ferragem", |tx| {
                let mut f = dobradica_aplicada();
                f.movel = movel;
                f.origem = Origem::Manual;
                f.chapas = vec![c];
                f.posicao = Medida::de_decimos(*d);
                let fid = tx.inserir(f);
                tx.alterar(c, |c| {
                    c.usinagens.push(Usinagem::Furo {
                        face: Face::Principal,
                        x: Medida::de_decimos(*d),
                        y: mm(37.0),
                        diametro: mm(5.0),
                        profundidade: mm(10.0),
                        passante: false,
                        escareado: false,
                        origem: OrigemUsinagem::Ferragem(fid),
                    })
                })
            })
        }
        Op::RemoverFerragemCascata(i) => {
            let f = escolher(p.ferragens(), *i)?;
            transacionar(p, "remover ferragem", |tx| {
                tx.remover_ferragem_em_cascata(f)
            })
        }
        Op::NovoAjuste(i, nota) => {
            let m = escolher(p.moveis(), *i)?;
            transacionar(p, "ajuste", |tx| {
                tx.alterar(m, |m| {
                    m.ajustes.push(Ajuste {
                        alvo: Alvo::Chapa(chave_porta()),
                        mudanca: Mudanca::Nota(nota.clone()),
                    })
                })
            })
        }
        Op::MudarReceita(i, d) => {
            let m = escolher(p.moveis(), *i)?;
            transacionar(p, "mudar receita", |tx| {
                tx.alterar(m, |m| {
                    if let Some(r) = &mut m.receita {
                        r.trechos[0].caixa.largura = Medida::de_decimos(*d);
                        r.padrao.folgas.entre_portas = Medida::de_decimos(*d % 50);
                    }
                })
            })
        }
        Op::AceitarAviso(i) => {
            let c = escolher(p.chapas(), *i)?;
            transacionar(p, "ciente", |tx| {
                tx.inserir(AvisoAceito {
                    codigo: "FURO_PERTO_DA_BORDA".into(),
                    objetos: vec![RefObjeto::Chapa(c)],
                    impressao: 42,
                });
                Ok(())
            })
        }
        Op::NovaCena(nome) => transacionar(p, "nova cena", |tx| {
            let mut c = cena();
            c.nome = nome.clone();
            c.ambiente = None;
            tx.inserir(c);
            Ok(())
        }),
        Op::MudarCena(i, graus) => {
            let c = escolher(p.cenas(), *i)?;
            transacionar(p, "câmera", |tx| {
                tx.alterar(c, |c| {
                    c.camera.projecao = Projecao::Perspectiva {
                        campo_de_visao: f64::from(*graus) / 3.0,
                    }
                })
            })
        }
        Op::NovoDesenho(nome) => transacionar(p, "novo desenho", |tx| {
            tx.inserir(Desenho2D {
                dono: DonoDesenho::Projeto,
                nome: nome.clone(),
                documento: Documento2D::novo(),
                origem: modelo::OrigemDesenho::Livre,
            });
            Ok(())
        }),
        Op::MudarDesenho(i, conteudo) => {
            let d = escolher(p.desenhos(), *i)?;
            transacionar(p, "desenhar", |tx| {
                tx.alterar(d, |d| d.documento.legado_texto = Some(conteudo.clone()))
            })
        }
        Op::InserirERemover => transacionar(p, "inserir e remover", |tx| {
            let e = tx.inserir(etiqueta());
            tx.alterar(e, |e| e.visivel = false)?;
            tx.remover(e).map(drop)
        }),
        Op::MetaEObjetos(i, nome) => {
            let m = escolher(p.moveis(), *i)?;
            transacionar(p, "renomear tudo", |tx| {
                tx.alterar_meta(|meta| meta.nome = nome.clone());
                tx.alterar(m, |m| m.nome = nome.clone())?;
                tx.inserir(etiqueta());
                Ok(())
            })
        }
        Op::FalhaDepoisDeMudancas(i) => {
            let m = escolher(p.moveis(), *i);
            transacionar(p, "falha", |tx| {
                tx.alterar_meta(|meta| meta.nome = "não fica".into());
                tx.inserir(etiqueta());
                if let Some(m) = m {
                    tx.remover_movel_em_cascata(m)?;
                }
                tx.inserir(ambiente());
                Err(Erro::Recusado("cancelado no meio".into()))
            })
        }
        Op::RemoverMovelCascata(i) => {
            let m = escolher(p.moveis(), *i)?;
            transacionar(p, "remover móvel", |tx| tx.remover_movel_em_cascata(m))
        }
        Op::RemoverAmbienteCascata(i) => {
            let a = escolher(p.ambientes(), *i)?;
            transacionar(p, "remover ambiente", |tx| {
                tx.remover_ambiente_em_cascata(a)
            })
        }
        // Quase sempre recusado (o material é usado): não pode mudar nada.
        Op::RemoverMaterial => transacionar(p, "remover material", |tx| {
            tx.remover(id::<Material>(MDF15)).map(drop)
        }),
        Op::RenomearProjeto(nome) => transacionar(p, "renomear projeto", |tx| {
            tx.alterar_meta(|m| m.nome = nome.clone());
            Ok(())
        }),
        Op::Arrastar(..) | Op::Desfazer => None,
    }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(64))]

    /// Sequência aleatória de ações: cada transação confere o registro (aplicar, inverso,
    /// JSON); cada ação que muda algo vira exatamente um passo com o nome dela; desfazer tudo
    /// volta ao início e refazer tudo volta ao fim.
    #[test]
    fn desfazer_tudo_volta_ao_inicio_e_refazer_tudo_volta_ao_fim(
        ops in prop::collection::vec(op(), 1..60)
    ) {
        let inicial = exemplo();
        let mut p = inicial.clone();
        let mut h = Historico::novo(10_000);
        for op in &ops {
            let passos = h.passos_desfazer();
            let antes = json(&p);
            let passo = executar(&mut p, &mut h, op);
            match (&passo, op) {
                (Some(nome), _) => {
                    // Um passo por ação, com o nome da ação.
                    prop_assert_eq!(h.passos_desfazer(), passos + 1, "{:?}", op);
                    prop_assert_eq!(h.proximo_desfazer(), Some(nome.as_str()));
                    prop_assert!(!h.pode_refazer());
                }
                (None, Op::Desfazer) => {
                    prop_assert_eq!(h.passos_desfazer(), passos.saturating_sub(1));
                }
                (None, _) => {
                    // Ação recusada ou sem efeito: nada muda, nem o histórico.
                    prop_assert_eq!(json(&p), antes, "{:?}", op);
                    prop_assert_eq!(h.passos_desfazer(), passos, "{:?}", op);
                }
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

        for _ in 0..passos {
            prop_assert!(h.refazer(&mut p).unwrap().is_some());
        }
        prop_assert_eq!(json(&p), json(&fim));
        prop_assert_eq!(&p, &fim);
    }
}

/// Sequência que falhou no GitHub: girar uma volta inteira e arrastar para o mesmo lugar.
/// Operação recusada ou sem efeito não muda o projeto; desfazer tudo volta ao inicial.
#[test]
fn girar_uma_volta_e_arrastar_para_o_mesmo_lugar_nao_muda_nada() {
    let inicial = exemplo();
    let mut p = inicial.clone();
    let mut h = Historico::novo(10_000);
    assert!(executar(&mut p, &mut h, &Op::MoverMovel(0, -360)).is_some());
    p.validar().unwrap();
    let antes = json(&p);
    let passo = executar(&mut p, &mut h, &Op::Arrastar(0, vec![0], false));
    assert!(passo.is_none(), "o arrasto volta ao mesmo lugar");
    assert_eq!(json(&p), antes, "sem efeito, não muda o projeto");
    p.validar().unwrap();
    while h.desfazer(&mut p).unwrap().is_some() {}
    assert_eq!(json(&p), json(&inicial));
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
fn refazer_respeita_o_limite() {
    let mut p = Projeto::novo("0");
    let mut h = Historico::novo(3);
    for i in 1..=3 {
        h.registrar(renomear(&mut p, &i.to_string()));
    }
    for _ in 0..3 {
        h.desfazer(&mut p).unwrap();
    }
    // Baixa o limite com os passos na pilha de refazer, e refaz tudo.
    h.definir_limite(2);
    for _ in 0..3 {
        h.refazer(&mut p).unwrap();
    }
    assert_eq!(p.meta().nome, "3");
    assert_eq!(h.passos_desfazer(), 2, "refazer não passa do limite");
    h.desfazer(&mut p).unwrap();
    h.desfazer(&mut p).unwrap();
    assert_eq!(h.desfazer(&mut p).unwrap(), None);
    assert_eq!(p.meta().nome, "1");
}

#[test]
fn registrar_limpa_refazer_e_vazio_e_ignorado() {
    let mut p = Projeto::novo("0");
    let mut h = Historico::default();
    h.registrar(renomear(&mut p, "1"));
    h.registrar(renomear(&mut p, "2"));
    assert_eq!(h.proximo_desfazer(), Some("renomear"));
    let desfeito = h.desfazer(&mut p).unwrap().expect("havia o que desfazer");
    assert_eq!(desfeito.nome, "renomear");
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

/// O registro devolvido por `desfazer` e `refazer` é o efetivamente aplicado: reaplicá-lo
/// numa cópia do projeto de antes dá o projeto de depois (é o que a recuperação grava).
#[test]
fn desfazer_e_refazer_devolvem_o_registro_aplicado() {
    let mut p = Projeto::novo("0");
    let mut h = Historico::default();
    h.registrar(renomear(&mut p, "1"));
    h.registrar(renomear(&mut p, "2"));

    let antes_de_desfazer = p.clone();
    let desfeito = h.desfazer(&mut p).unwrap().expect("desfaz");
    assert_eq!(desfeito.nome, "renomear");
    assert!(!desfeito.e_vazio());
    let mut replay = antes_de_desfazer;
    replay.aplicar(&desfeito).unwrap();
    assert_eq!(replay, p);
    assert_eq!(p.meta().nome, "1");

    let antes_de_refazer = p.clone();
    let refeito = h.refazer(&mut p).unwrap().expect("refaz");
    assert_eq!(refeito.nome, "renomear");
    let mut replay = antes_de_refazer;
    replay.aplicar(&refeito).unwrap();
    assert_eq!(replay, p);
    assert_eq!(p.meta().nome, "2");

    // Nada a desfazer ou refazer: nenhum registro.
    assert_eq!(h.refazer(&mut p).unwrap(), None);
    h.limpar();
    assert_eq!(h.desfazer(&mut p).unwrap(), None);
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
    assert_eq!(
        erro,
        Erro::RegistroNaoConfere {
            objeto: IdQualquer::meta()
        }
    );
    assert_eq!(p, antes);
    assert_eq!(h.passos_desfazer(), 1);
}

/// Arrasta o móvel pelas posições dadas, num grupo.
fn arrastar(p: &mut Projeto, h: &mut Historico, posicoes: &[Transformacao]) {
    let m = id::<Movel>(BALCAO);
    h.iniciar_grupo("arrastar");
    for pos in posicoes {
        let ((), r) = p
            .transacao("mover", |tx| tx.alterar(m, |m| m.posicao = *pos))
            .unwrap();
        h.registrar_no_grupo(r).unwrap();
    }
    h.encerrar_grupo();
}

#[test]
fn arrastar_e_um_passo_so() {
    let mut p = exemplo();
    let mut h = Historico::default();
    h.registrar(renomear(&mut p, "antes do arrasto"));
    let depois_do_nome = p.clone();
    let m = id::<Movel>(BALCAO);
    let posicoes: Vec<_> = (0..100)
        .map(|x| Transformacao::translacao(f64::from(x), 0.0, 0.0))
        .collect();
    arrastar(&mut p, &mut h, &posicoes);
    assert_eq!(h.passos_desfazer(), 2);
    assert_eq!(h.proximo_desfazer(), Some("arrastar"));
    h.desfazer(&mut p).unwrap();
    assert_eq!(p, depois_do_nome);
    h.refazer(&mut p).unwrap();
    assert_eq!(
        p.obter(m).unwrap().posicao,
        Transformacao::translacao(99.0, 0.0, 0.0)
    );
}

#[test]
fn arrasto_com_primeiro_movimento_nulo_e_passo_proprio() {
    // Prova da revisão: com o primeiro movimento sem mudança, o arrasto era fundido no
    // passo anterior.
    let mut p = exemplo();
    let mut h = Historico::default();
    h.registrar(renomear(&mut p, "Casa"));
    let depois_do_nome = p.clone();
    let pos0 = p.obter(id::<Movel>(BALCAO)).unwrap().posicao;
    arrastar(
        &mut p,
        &mut h,
        &[
            pos0,
            pos0.com_translacao(10.0, 0.0, 0.0),
            pos0.com_translacao(20.0, 0.0, 0.0),
        ],
    );
    assert_eq!(h.passos_desfazer(), 2, "o arrasto virou passo próprio");
    assert_eq!(h.proximo_desfazer(), Some("arrastar"));
    h.desfazer(&mut p).unwrap();
    assert_eq!(p, depois_do_nome, "desfazer o arrasto não desfaz o nome");
    assert_eq!(h.proximo_desfazer(), Some("renomear"));
}

#[test]
fn arrasto_logo_depois_de_desfazer_e_passo_proprio() {
    let mut p = exemplo();
    let mut h = Historico::default();
    h.registrar(renomear(&mut p, "A"));
    h.registrar(renomear(&mut p, "B"));
    h.desfazer(&mut p).unwrap();
    let so_a = p.clone();
    assert!(h.pode_refazer());
    arrastar(
        &mut p,
        &mut h,
        &[
            Transformacao::translacao(5.0, 0.0, 0.0),
            Transformacao::translacao(6.0, 0.0, 0.0),
        ],
    );
    assert!(!h.pode_refazer(), "o arrasto limpa o refazer");
    assert_eq!(h.passos_desfazer(), 2);
    h.desfazer(&mut p).unwrap();
    assert_eq!(p, so_a);
    assert_eq!(p.meta().nome, "A");
}

#[test]
fn grupo_sem_mudanca_nao_vira_passo_e_ida_e_volta_some() {
    let mut p = exemplo();
    let mut h = Historico::default();
    h.registrar(renomear(&mut p, "A"));
    let pos0 = p.obter(id::<Movel>(BALCAO)).unwrap().posicao;
    // Vai e volta ao mesmo lugar.
    arrastar(&mut p, &mut h, &[pos0.com_translacao(10.0, 0.0, 0.0), pos0]);
    assert_eq!(h.passos_desfazer(), 1);
    assert_eq!(h.proximo_desfazer(), Some("renomear"));
    // Grupo vazio.
    h.iniciar_grupo("nada");
    h.registrar_no_grupo(Registro::vazio("x")).unwrap();
    h.encerrar_grupo();
    assert_eq!(h.passos_desfazer(), 1);
}

#[test]
fn grupo_aberto_conta_como_passo_e_desfazer_encerra() {
    let mut p = exemplo();
    let mut h = Historico::default();
    h.iniciar_grupo("arrastar");
    assert_eq!(h.grupo_aberto(), Some("arrastar"));
    assert!(!h.pode_desfazer(), "grupo ainda vazio");
    let ((), r) = p
        .transacao("mover", |tx| {
            tx.alterar(id::<Movel>(BALCAO), |m| {
                m.posicao = Transformacao::translacao(1.0, 0.0, 0.0)
            })
        })
        .unwrap();
    h.registrar_no_grupo(r).unwrap();
    assert_eq!(h.passos_desfazer(), 1);
    assert_eq!(h.proximo_desfazer(), Some("arrastar"));
    let desfeito = h.desfazer(&mut p).unwrap().expect("desfaz o arrasto");
    assert_eq!(desfeito.nome, "arrastar");
    assert_eq!(h.grupo_aberto(), None);
    assert_eq!(p, exemplo());
}

#[test]
fn registro_que_nao_continua_o_grupo_e_recusado() {
    let mut p = exemplo();
    let mut h = Historico::default();
    h.iniciar_grupo("arrastar");
    let ((), r1) = p
        .transacao("mover", |tx| {
            tx.alterar(id::<Movel>(BALCAO), |m| m.nome = "1".into())
        })
        .unwrap();
    h.registrar_no_grupo(r1).unwrap();
    // Outra transação muda o mesmo objeto por fora do grupo.
    renomear_movel(&mut p, "fora");
    let ((), r3) = p
        .transacao("mover", |tx| {
            tx.alterar(id::<Movel>(BALCAO), |m| m.nome = "3".into())
        })
        .unwrap();
    let erro = h.registrar_no_grupo(r3).unwrap_err();
    assert_eq!(
        erro,
        Erro::RegistrosDesconexos {
            objeto: IdQualquer::de(id::<Movel>(BALCAO))
        }
    );
    assert_eq!(h.grupo_aberto(), Some("arrastar"));
    assert_eq!(h.passos_desfazer(), 1);
}

fn renomear_movel(p: &mut Projeto, nome: &str) {
    p.transacao("renomear móvel", |tx| {
        tx.alterar(id::<Movel>(BALCAO), |m| m.nome = nome.into())
    })
    .unwrap();
}

#[test]
fn registrar_no_grupo_sem_grupo_registra_passo() {
    let mut p = Projeto::novo("0");
    let mut h = Historico::default();
    h.registrar_no_grupo(renomear(&mut p, "1")).unwrap();
    assert_eq!(h.passos_desfazer(), 1);
    assert_eq!(h.grupo_aberto(), None);
}

#[test]
fn id_do_topo_identifica_o_passo_e_sobrevive_a_desfazer_e_refazer() {
    let mut p = Projeto::novo("0");
    let mut h = Historico::default();
    assert_eq!(h.id_do_topo(), None);
    h.registrar(renomear(&mut p, "1"));
    let a = h.id_do_topo().expect("há um passo");
    h.registrar(renomear(&mut p, "2"));
    let b = h.id_do_topo().expect("há dois passos");
    assert_ne!(a, b, "cada passo tem a sua identidade");
    h.desfazer(&mut p).unwrap();
    assert_eq!(
        h.id_do_topo(),
        Some(a),
        "desfeito o segundo, o topo é o primeiro"
    );
    h.refazer(&mut p).unwrap();
    assert_eq!(
        h.id_do_topo(),
        Some(b),
        "refeito, o topo volta a ter a mesma identidade"
    );
    // Um passo novo depois de desfazer não reaproveita identidade.
    h.desfazer(&mut p).unwrap();
    h.registrar(renomear(&mut p, "3"));
    let c = h.id_do_topo().unwrap();
    assert!(c != a && c != b);
    // Grupo aberto que já mudou algo: ainda não é um passo.
    h.iniciar_grupo("arrasto");
    h.registrar_no_grupo(renomear(&mut p, "4")).unwrap();
    assert_eq!(h.id_do_topo(), None);
    h.encerrar_grupo();
    assert!(h.id_do_topo().is_some_and(|d| d != c));
    h.limpar();
    assert_eq!(h.id_do_topo(), None);
    h.registrar(renomear(&mut p, "5"));
    assert!(
        h.id_do_topo().is_some_and(|d| d != a && d != b && d != c),
        "limpar não recicla"
    );
}
