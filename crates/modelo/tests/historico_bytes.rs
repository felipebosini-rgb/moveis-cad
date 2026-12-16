//! Limite do histórico em **bytes** (M6 da revisão do PR 36, etapa 5A): estimativa do peso de um
//! registro, corte dos passos mais antigos, passo gigante, grupo aberto, refazer e um teste de
//! propriedade que compara o histórico com um modelo escrito à parte.

mod comum;

use std::collections::VecDeque;

use comum::*;
use modelo::*;
use proptest::prelude::*;

/// Renomeia o projeto para `nome` (o registro pesa mais ou menos conforme o tamanho do nome: o
/// registro de `Meta` guarda os dados gerais antes e depois).
fn renomear(p: &mut Projeto, nome: &str) -> Registro {
    p.transacao("renomear", |tx| {
        tx.alterar_meta(|m| m.nome = nome.into());
        Ok(())
    })
    .unwrap()
    .1
}

/// Nome de `n` letras, diferente do anterior (o prefixo é o número do passo).
fn nome_de(passo: usize, n: usize) -> String {
    let mut s = format!("{passo}:");
    s.extend(std::iter::repeat_n('x', n));
    s
}

#[test]
fn padrao_de_256_mib_e_configuravel() {
    assert_eq!(LIMITE_BYTES_PADRAO, 256 * 1024 * 1024);
    assert_eq!(Historico::default().limite_bytes(), LIMITE_BYTES_PADRAO);
    assert_eq!(Historico::novo(7).limite_bytes(), LIMITE_BYTES_PADRAO);
    let mut h = Historico::com_limites(7, 1000);
    assert_eq!((h.limite(), h.limite_bytes()), (7, 1000));
    h.definir_limite_bytes(5);
    assert_eq!(h.limite_bytes(), 5);
}

#[test]
fn a_estimativa_cresce_com_o_registro() {
    let mut p = Projeto::novo("0");
    let pequeno = renomear(&mut p, "a");
    let grande = renomear(&mut p, &"b".repeat(10_000));
    assert!(pequeno.bytes_estimados() > 0);
    // O registro do nome grande guarda o nome nos dois lados (o "antes" é o nome de 1 letra, o
    // "depois" o de 10 mil): quase 10 mil bytes a mais.
    assert!(grande.bytes_estimados() >= pequeno.bytes_estimados() + 9_000);
    assert_eq!(Registro::vazio("x").alteracoes.len(), 0);
    assert!(Registro::vazio("x").bytes_estimados() < 200);
}

#[test]
fn passando_do_limite_descarta_os_mais_antigos() {
    let mut p = Projeto::novo("0");
    let mut h = Historico::com_limites(1000, usize::MAX);
    let mut pesos = Vec::new();
    for i in 1..=6 {
        let r = renomear(&mut p, &nome_de(i, 1000));
        pesos.push(r.bytes_estimados());
        h.registrar(r);
    }
    assert_eq!(h.passos_desfazer(), 6);
    assert_eq!(h.bytes_desfazer(), pesos.iter().sum::<usize>());
    assert_eq!(h.passos_descartados_por_memoria(), 0);

    // Cabem os 3 últimos (e não 4).
    let tres: usize = pesos[3..].iter().sum();
    h.definir_limite_bytes(tres);
    assert_eq!(h.passos_desfazer(), 3);
    assert_eq!(h.bytes_desfazer(), tres);
    assert_eq!(h.passos_descartados_por_memoria(), 3);

    for _ in 0..3 {
        assert!(h.desfazer(&mut p).unwrap().is_some());
    }
    assert!(h.desfazer(&mut p).unwrap().is_none());
    // O passo 4 (o mais antigo guardado) voltou ao nome do passo 3.
    assert_eq!(p.meta().nome, nome_de(3, 1000));
}

#[test]
fn registrar_corta_os_antigos_na_hora() {
    let mut p = Projeto::novo("0");
    let mut h = Historico::com_limites(1000, usize::MAX);
    h.registrar(renomear(&mut p, &nome_de(1, 1000)));
    let r2 = renomear(&mut p, &nome_de(2, 1000));
    let peso = r2.bytes_estimados();
    h.registrar(r2);
    // Cabem dois passos desse tamanho (cada um guarda o nome de antes e o de depois), e não três.
    h.definir_limite_bytes(peso * 5 / 2);
    assert_eq!(h.passos_desfazer(), 2);
    let descartados = h.passos_descartados_por_memoria();
    for i in 3..=6 {
        h.registrar(renomear(&mut p, &nome_de(i, 1000)));
        assert!(h.passos_desfazer() <= 2);
        assert!(h.bytes_desfazer() <= h.limite_bytes());
    }
    assert_eq!(h.passos_desfazer(), 2);
    assert_eq!(h.passos_descartados_por_memoria(), descartados + 4);
}

#[test]
fn passo_maior_que_o_limite_e_aceito_e_leva_todos_os_anteriores() {
    let mut p = Projeto::novo("0");
    let mut h = Historico::com_limites(1000, 20_000);
    for i in 1..=3 {
        h.registrar(renomear(&mut p, &nome_de(i, 100)));
    }
    assert_eq!(h.passos_desfazer(), 3);

    let gigante = renomear(&mut p, &"g".repeat(100_000));
    assert!(gigante.bytes_estimados() > h.limite_bytes());
    h.registrar(gigante);
    // Só ele, acima do limite; os 3 anteriores se foram.
    assert_eq!(h.passos_desfazer(), 1);
    assert_eq!(h.passos_descartados_por_memoria(), 3);
    assert!(h.bytes_desfazer() > h.limite_bytes());
    assert_eq!(h.proximo_desfazer(), Some("renomear"));

    // O passo gigante desfaz (volta ao nome do passo 3) e refaz.
    assert!(h.desfazer(&mut p).unwrap().is_some());
    assert_eq!(p.meta().nome, nome_de(3, 100));
    assert!(!h.pode_desfazer());
    assert_eq!(h.bytes_desfazer(), 0);
    assert!(h.bytes_refazer() > 0);
    assert!(h.refazer(&mut p).unwrap().is_some());
    assert_eq!(p.meta().nome.len(), 100_000);
    assert_eq!(h.passos_desfazer(), 1);

    // Outro passo (que também guarda o nome gigante, o "antes" dele) não cabe junto com o
    // gigante: o gigante sai e o novo, também acima do limite, fica sozinho.
    h.registrar(renomear(&mut p, "pequeno"));
    assert_eq!(h.passos_desfazer(), 1);
    assert_eq!(h.passos_descartados_por_memoria(), 4);
    // Um passo pequeno de verdade cabe: o anterior (acima do limite) sai, e só ele fica.
    h.registrar(renomear(&mut p, "outro"));
    assert_eq!(h.passos_desfazer(), 1);
    assert_eq!(h.passos_descartados_por_memoria(), 5);
    assert!(h.bytes_desfazer() <= h.limite_bytes());
    h.registrar(renomear(&mut p, "mais um"));
    assert_eq!(h.passos_desfazer(), 2, "agora os dois pequenos cabem");
}

#[test]
fn limite_zero_guarda_so_o_passo_mais_novo() {
    let mut p = Projeto::novo("0");
    let mut h = Historico::com_limites(1000, 0);
    for i in 1..=4 {
        h.registrar(renomear(&mut p, &nome_de(i, 10)));
        assert_eq!(
            h.passos_desfazer(),
            1,
            "o passo corrente nunca é descartado"
        );
    }
    assert!(h.desfazer(&mut p).unwrap().is_some());
    assert_eq!(p.meta().nome, nome_de(3, 10));
}

#[test]
fn limite_de_passos_zero_continua_nao_guardando_nada() {
    let mut p = Projeto::novo("0");
    let mut h = Historico::com_limites(0, usize::MAX);
    h.registrar(renomear(&mut p, "x"));
    assert!(!h.pode_desfazer());
    assert_eq!(h.bytes_desfazer(), 0);
    // O corte por passos não conta como descarte por memória.
    assert_eq!(h.passos_descartados_por_memoria(), 0);
}

#[test]
fn o_limite_de_passos_vale_junto_com_o_de_bytes() {
    let mut p = Projeto::novo("0");
    let mut h = Historico::com_limites(2, usize::MAX);
    for i in 1..=5 {
        h.registrar(renomear(&mut p, &nome_de(i, 10)));
    }
    assert_eq!(h.passos_desfazer(), 2);
    // Mas os bytes só contam os dois que ficaram.
    let dois = h.bytes_desfazer();
    h.definir_limite_bytes(dois - 1);
    assert_eq!(h.passos_desfazer(), 1);
}

#[test]
fn grupo_aberto_nao_conta_e_nao_e_descartado() {
    let mut p = Projeto::novo("0");
    let mut h = Historico::com_limites(1000, 5_000);
    h.registrar(renomear(&mut p, &nome_de(1, 100)));
    let antes = h.bytes_desfazer();

    // Um grupo muito maior que o limite: continua aberto, intacto, e não mexe na pilha.
    h.iniciar_grupo("arrastar");
    h.registrar_no_grupo(renomear(&mut p, &"a".repeat(50_000)))
        .unwrap();
    h.registrar_no_grupo(renomear(&mut p, &"b".repeat(50_000)))
        .unwrap();
    assert_eq!(h.grupo_aberto(), Some("arrastar"));
    assert_eq!(
        h.bytes_desfazer(),
        antes,
        "o grupo aberto não entra na conta"
    );
    assert!(h.bytes_do_grupo() > 5_000);
    assert_eq!(h.passos_desfazer(), 2, "o grupo conta como o próximo passo");
    assert_eq!(h.passos_descartados_por_memoria(), 0);

    // Ao encerrar vira passo e só então leva o passo anterior (passo único acima do limite).
    h.encerrar_grupo();
    assert_eq!(h.passos_desfazer(), 1);
    assert_eq!(h.passos_descartados_por_memoria(), 1);
    assert_eq!(h.proximo_desfazer(), Some("arrastar"));
    assert_eq!(h.bytes_do_grupo(), 0);
    // O grupo foi fundido em um passo só: desfaz de uma vez ao nome de antes do arrasto.
    assert!(h.desfazer(&mut p).unwrap().is_some());
    assert_eq!(p.meta().nome, nome_de(1, 100));
}

#[test]
fn refazer_nao_perde_passos_e_a_soma_se_conserva() {
    let mut p = Projeto::novo("0");
    let mut h = Historico::com_limites(1000, usize::MAX);
    for i in 1..=4 {
        h.registrar(renomear(&mut p, &nome_de(i, 500)));
    }
    let total = h.bytes_desfazer();
    h.desfazer(&mut p).unwrap();
    h.desfazer(&mut p).unwrap();
    assert_eq!(h.bytes_desfazer() + h.bytes_refazer(), total);
    h.refazer(&mut p).unwrap();
    h.refazer(&mut p).unwrap();
    assert_eq!(h.bytes_desfazer(), total);
    assert_eq!(h.bytes_refazer(), 0);
    // Registrar algo novo esvazia o refazer e os bytes dele.
    h.desfazer(&mut p).unwrap();
    assert!(h.bytes_refazer() > 0);
    h.registrar(renomear(&mut p, "novo"));
    assert_eq!(h.bytes_refazer(), 0);
    assert_eq!(h.passos_refazer(), 0);
}

#[test]
fn limpar_zera_a_contabilidade() {
    let mut p = Projeto::novo("0");
    let mut h = Historico::com_limites(1000, 0);
    h.registrar(renomear(&mut p, "a"));
    h.registrar(renomear(&mut p, "b"));
    assert_eq!(h.passos_descartados_por_memoria(), 1);
    h.desfazer(&mut p).unwrap();
    h.limpar();
    assert_eq!(
        (
            h.bytes_desfazer(),
            h.bytes_refazer(),
            h.passos_descartados_por_memoria(),
            h.passos_desfazer(),
            h.passos_refazer()
        ),
        (0, 0, 0, 0, 0)
    );
}

#[test]
fn registro_vazio_nao_pesa_nada_no_historico() {
    let mut h = Historico::com_limites(10, 100);
    h.registrar(Registro::vazio("nada"));
    assert_eq!(h.bytes_desfazer(), 0);
    assert!(!h.pode_desfazer());
}

#[test]
fn desenho_grande_pesa_na_ordem_do_desenho() {
    // Inserir um desenho inteiro guarda o desenho inteiro no registro: o peso acompanha.
    let mut p = Projeto::novo("0");
    let pequeno = documento_2d();
    let mut grande = documento_2d();
    let base = grande.modelo.clone();
    for _ in 0..200 {
        grande.modelo.extend(base.iter().cloned().map(|mut e| {
            e.id = Id::novo();
            e
        }));
    }
    let mut peso = |doc: Documento2D| {
        p.transacao("inserir", |tx| {
            tx.inserir(Desenho2D {
                dono: DonoDesenho::Projeto,
                nome: "d".into(),
                documento: doc,
                origem: modelo::OrigemDesenho::Livre,
            });
            Ok(())
        })
        .unwrap()
        .1
        .bytes_estimados()
    };
    let (a, b) = (peso(pequeno), peso(grande));
    assert!(b > a * 20, "{b} deveria ser bem maior que {a}");
}

// ---------------------------------------------------------------------------------------
// Propriedade: o histórico real bate com um modelo escrito à parte
// ---------------------------------------------------------------------------------------

#[derive(Clone, Debug)]
enum Op {
    /// Registra um passo de `n` letras.
    Registrar(usize),
    /// Arrasto com `k` movimentos de `n` letras cada, seguido de encerrar.
    Arrastar(usize, usize),
    Desfazer,
    Refazer,
    LimiteBytes(usize),
    LimitePassos(usize),
}

fn op() -> impl Strategy<Value = Op> {
    prop_oneof![
        5 => (0..3000usize).prop_map(Op::Registrar),
        2 => (1..4usize, 0..3000usize).prop_map(|(k, n)| Op::Arrastar(k, n)),
        3 => Just(Op::Desfazer),
        3 => Just(Op::Refazer),
        1 => prop_oneof![Just(0usize), 0..20_000usize, Just(usize::MAX)].prop_map(Op::LimiteBytes),
        1 => (0..8usize).prop_map(Op::LimitePassos),
    ]
}

/// Um passo do modelo: nomes antes e depois e o peso.
#[derive(Clone, Debug)]
struct PassoModelo {
    antes: String,
    depois: String,
    bytes: usize,
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(300))]

    #[test]
    fn historico_com_limite_em_bytes_bate_com_o_modelo(
        ops in prop::collection::vec(op(), 1..40),
        limite_inicial in prop_oneof![Just(0usize), 0..20_000usize, Just(usize::MAX)],
    ) {
        let mut p = Projeto::novo("inicio");
        let mut h = Historico::com_limites(6, limite_inicial);
        let mut limite_passos = 6usize;
        let mut limite_bytes = limite_inicial;
        let mut desfazer: VecDeque<PassoModelo> = VecDeque::new();
        let mut refazer: Vec<PassoModelo> = Vec::new();
        let mut contador = 0usize;

        let cortar = |d: &mut VecDeque<PassoModelo>, lp: usize, lb: usize| {
            while d.len() > lp {
                d.pop_front();
            }
            while d.iter().map(|x| x.bytes).sum::<usize>() > lb && d.len() > 1 {
                d.pop_front();
            }
        };

        for o in &ops {
            match o {
                Op::Registrar(n) => {
                    contador += 1;
                    let antes = p.meta().nome.clone();
                    let r = renomear(&mut p, &nome_de(contador, *n));
                    let passo = PassoModelo {
                        antes,
                        depois: p.meta().nome.clone(),
                        bytes: r.bytes_estimados(),
                    };
                    h.registrar(r);
                    refazer.clear();
                    desfazer.push_back(passo);
                    cortar(&mut desfazer, limite_passos, limite_bytes);
                }
                Op::Arrastar(k, n) => {
                    let antes = p.meta().nome.clone();
                    h.iniciar_grupo("arrastar");
                    let mut soma = Registro::vazio("arrastar");
                    for _ in 0..*k {
                        contador += 1;
                        let r = renomear(&mut p, &nome_de(contador, *n));
                        soma.fundir(r.clone()).unwrap();
                        h.registrar_no_grupo(r).unwrap();
                    }
                    h.encerrar_grupo();
                    refazer.clear();
                    desfazer.push_back(PassoModelo {
                        antes,
                        depois: p.meta().nome.clone(),
                        bytes: soma.bytes_estimados(),
                    });
                    cortar(&mut desfazer, limite_passos, limite_bytes);
                }
                Op::Desfazer => {
                    let esperado = desfazer.pop_back();
                    let feito = h.desfazer(&mut p).unwrap();
                    prop_assert_eq!(feito.is_some(), esperado.is_some());
                    if let Some(passo) = esperado {
                        prop_assert_eq!(&p.meta().nome, &passo.antes);
                        refazer.push(passo);
                    }
                }
                Op::Refazer => {
                    let esperado = refazer.pop();
                    let feito = h.refazer(&mut p).unwrap();
                    prop_assert_eq!(feito.is_some(), esperado.is_some());
                    if let Some(passo) = esperado {
                        prop_assert_eq!(&p.meta().nome, &passo.depois);
                        desfazer.push_back(passo);
                        cortar(&mut desfazer, limite_passos, limite_bytes);
                    }
                }
                Op::LimiteBytes(b) => {
                    limite_bytes = *b;
                    h.definir_limite_bytes(*b);
                    cortar(&mut desfazer, limite_passos, limite_bytes);
                }
                Op::LimitePassos(n) => {
                    limite_passos = *n;
                    h.definir_limite(*n);
                    cortar(&mut desfazer, limite_passos, limite_bytes);
                }
            }
            // O histórico e o modelo concordam em tudo o que se vê.
            prop_assert_eq!(h.passos_desfazer(), desfazer.len());
            prop_assert_eq!(h.passos_refazer(), refazer.len());
            prop_assert_eq!(
                h.bytes_desfazer(),
                desfazer.iter().map(|x| x.bytes).sum::<usize>()
            );
            prop_assert_eq!(
                h.bytes_refazer(),
                refazer.iter().map(|x| x.bytes).sum::<usize>()
            );
            // O limite: ou cabe, ou é um passo só (o corrente).
            prop_assert!(h.bytes_desfazer() <= h.limite_bytes() || h.passos_desfazer() <= 1);
            prop_assert!(h.passos_desfazer() <= h.limite());
            // O passo corrente nunca some por causa dos bytes: se havia passo e o limite de
            // passos não é zero, ainda há.
            if limite_passos > 0 {
                prop_assert_eq!(h.pode_desfazer(), !desfazer.is_empty());
            }
        }
        // Desfaz tudo o que sobrou: o projeto chega ao "antes" do passo mais antigo guardado.
        while h.desfazer(&mut p).unwrap().is_some() {}
        if let Some(primeiro) = desfazer.front() {
            prop_assert_eq!(&p.meta().nome, &primeiro.antes);
        }
        p.validar().unwrap();
    }
}
