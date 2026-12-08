//! O motor e as verificações juntos.
//!
//! - Um armário padrão recém-gerado (os três pontos de partida e o exemplo da especificação,
//!   com o padrão construtivo de fábrica) sai sem nenhum achado e sem pendência do motor.
//! - Para que "nenhum achado" não seja silêncio por convenção trocada, cada verificação
//!   sensível à convenção entre motor e verificação (frente = −Y, borda da frente, veio das
//!   frentes, fundo no rasgo, ordem das chapas da ferragem, sobreposição de usinagens,
//!   distância da borda, ajuste órfão, dobradiças por porta, comprimento da corrediça) é
//!   provocada com um ajuste e tem de disparar.
//! - Propriedade: receitas aleatórias válidas; sempre que o motor não relata pendência, a
//!   verificação não devolve nenhum erro.

mod comum;

use chapas::geometria::{ChapaNoEspaco, Direcao};
use chapas::pontos_de_partida::{MateriaisPartida, aereo, balcao, torre};
use chapas::verificacao::{Achado, Codigo, Nivel};
use chapas::{IdsSequenciais, Pendencia, recalcular_movel, verificar};
use comum::*;
use modelo::*;

/// Grava os ajustes no móvel, recalcula e devolve o projeto e as pendências do motor.
fn gerar_com(receita: Receita, ajustes: Vec<Ajuste>) -> (Projeto, Vec<Pendencia>) {
    let mut p = projeto_com(Some(receita));
    p.transacao("ajustes", |tx| {
        tx.alterar(id::<Movel>(MOVEL), |m| m.ajustes = ajustes)
            .map(drop)
    })
    .expect("ajustes");
    let mut ids = IdsSequenciais::novo(INICIO_IDS);
    let (resumo, _) = recalcular_movel(&mut p, id(MOVEL), &mut ids).expect("recalcular");
    (p, resumo.pendencias)
}

fn texto(achados: &[Achado]) -> String {
    achados
        .iter()
        .map(|a| format!("{} {:?}: {}\n", a.codigo, a.nivel, a.mensagem))
        .collect()
}

fn do_codigo(achados: &[Achado], codigo: Codigo) -> Vec<&Achado> {
    achados.iter().filter(|a| a.codigo == codigo).collect()
}

fn receitas_padrao() -> Vec<(&'static str, Receita)> {
    let (m, f) = (materiais_partida(), ferragens_partida());
    vec![
        ("balcão", balcao(&m, &f)),
        ("aéreo", aereo(&m, &f)),
        ("torre", torre(&m, &f)),
        ("exemplo", exemplo_especificacao()),
    ]
}

fn conferir_limpo(nome: &str, receita: Receita) {
    let (p, pendencias) = gerar_com(receita, vec![]);
    let achados = verificar(&p);
    assert!(
        pendencias.is_empty() && achados.is_empty(),
        "{nome}: pendências {pendencias:#?}\nachados\n{}",
        texto(&achados)
    );
}

#[test]
fn balcao_sai_limpo() {
    conferir_limpo("balcão", balcao(&materiais_partida(), &ferragens_partida()));
}

#[test]
fn aereo_sai_limpo() {
    conferir_limpo("aéreo", aereo(&materiais_partida(), &ferragens_partida()));
}

#[test]
fn torre_sai_limpa() {
    conferir_limpo("torre", torre(&materiais_partida(), &ferragens_partida()));
}

#[test]
fn exemplo_da_especificacao_sai_limpo() {
    conferir_limpo("exemplo", exemplo_especificacao());
}

// ---------- convenções: o silêncio das verificações tem de ser de verdade ----------

/// A chapa gerada com a chave dada.
fn chapa_de<'a>(p: &'a Projeto, chave: &Chave) -> (Id<Chapa>, &'a Chapa) {
    p.chapas_do_movel(id(MOVEL))
        .find(|(_, c)| c.chave() == Some(chave))
        .unwrap_or_else(|| panic!("sem a chapa {chave}"))
}

fn ch(no: u32, papel: Papel, indice: u16) -> Chave {
    Chave::nova(no, papel, indice)
}

/// A borda da chapa cuja normal aponta para a frente do móvel (−Y).
fn borda_da_frente(c: &Chapa) -> Option<Borda> {
    let g = ChapaNoEspaco::de_chapa(c).expect("chapa a 90°");
    g.face_com_normal(Direcao::MENOS_Y).borda()
}

/// O motor põe a fita na borda que a verificação lê como "da frente" (a de normal −Y), e nas
/// quatro bordas das frentes. Tirar a fita da frente da base faz o `CH015` disparar.
#[test]
fn fita_na_borda_da_frente_e_ch015() {
    for (nome, r) in receitas_padrao() {
        let (p, _) = gerar_com(r, vec![]);
        for (_, c) in p.chapas_do_movel(id(MOVEL)) {
            match c.papel {
                Papel::LateralEsquerda
                | Papel::LateralDireita
                | Papel::Base
                | Papel::Tampo
                | Papel::TravessaFrontal
                | Papel::TravessaTraseira
                | Papel::Divisoria
                | Papel::PrateleiraFixa
                | Papel::PrateleiraRegulavel => {
                    let b = borda_da_frente(c)
                        .unwrap_or_else(|| panic!("{nome}: {:?} sem borda para a frente", c.papel));
                    assert!(
                        c.fitas.obter(b).is_some(),
                        "{nome}: {:?} sem fita em {b:?}",
                        c.papel
                    );
                }
                Papel::Porta | Papel::FrenteGaveta | Papel::FrenteFixa => {
                    assert!(
                        Borda::TODAS.iter().all(|b| c.fitas.obter(*b).is_some()),
                        "{nome}: frente {:?} sem fita em alguma borda",
                        c.papel
                    );
                }
                _ => {}
            }
        }
    }
    let r = balcao(&materiais_partida(), &ferragens_partida());
    let (p, _) = gerar_com(r.clone(), vec![]);
    let base = ch(0, Papel::Base, 0);
    let borda = borda_da_frente(chapa_de(&p, &base).1).expect("borda da frente");
    let (p, pend) = gerar_com(
        r,
        vec![Ajuste {
            alvo: Alvo::Chapa(base.clone()),
            mudanca: Mudanca::Fita { borda, fita: None },
        }],
    );
    assert!(pend.is_empty());
    let achados = verificar(&p);
    let a = do_codigo(&achados, Codigo::BordaAVistaSemFita);
    assert_eq!(a.len(), 1, "{}", texto(&achados));
    assert!(
        a[0].objetos
            .contains(&RefObjeto::Chapa(chapa_de(&p, &base).0))
    );
}

/// As portas do par saem com o veio no mesmo sentido; virar o veio de uma faz o `CH014`
/// disparar.
#[test]
fn veio_das_frentes_e_ch014() {
    let r = balcao(&materiais_partida(), &ferragens_partida());
    let (p, _) = gerar_com(r.clone(), vec![]);
    let porta = ch(2, Papel::Porta, 0);
    let veio = chapa_de(&p, &porta).1.veio;
    let outro = match veio {
        Veio::Comprimento => Veio::Largura,
        _ => Veio::Comprimento,
    };
    let (p, _) = gerar_com(
        r,
        vec![Ajuste {
            alvo: Alvo::Chapa(porta),
            mudanca: Mudanca::Veio(outro),
        }],
    );
    let achados = verificar(&p);
    assert_eq!(
        do_codigo(&achados, Codigo::FrentesComVeioDiferente).len(),
        1,
        "{}",
        texto(&achados)
    );
}

/// O fundo entra no rasgo sem acusar travessia (`CH016`) nem rasgo estreito (`CH006`): é o
/// que os testes de armário limpo conferem. O motor faz o rasgo pela espessura do fundo que
/// gera (um ajuste de material no fundo alarga o rasgo junto), então o `CH006` só aparece
/// quando o fundo gravado muda sem recalcular: um fundo de 15 mm no rasgo de 6,5 dispara.
#[test]
fn fundo_no_rasgo_ch006() {
    let (mut p, _) = gerar_com(balcao(&materiais_partida(), &ferragens_partida()), vec![]);
    let (fundo, _) = chapa_de(&p, &ch(0, Papel::Fundo, 0));
    p.transacao("fundo grosso", |tx| {
        tx.alterar(fundo, |c| {
            c.espessura = mm(15.0);
            c.material = id(MDF15);
        })
        .map(drop)
    })
    .expect("alterar");
    let achados = verificar(&p);
    let a = do_codigo(&achados, Codigo::RasgoMaisEstreitoQueFundo);
    assert!(!a.is_empty(), "{}", texto(&achados));
    assert!(
        a.iter()
            .all(|a| a.objetos.contains(&RefObjeto::Chapa(fundo)))
    );
}

/// Uma prateleira deslocada para dentro da lateral faz o `CH016` disparar.
#[test]
fn chapas_que_se_atravessam_ch016() {
    let (p, _) = gerar_com(
        balcao(&materiais_partida(), &ferragens_partida()),
        vec![Ajuste {
            alvo: Alvo::Chapa(ch(1, Papel::PrateleiraRegulavel, 0)),
            mudanca: Mudanca::Deslocar {
                dx: mm(20.0),
                dy: Medida::ZERO,
                dz: Medida::ZERO,
            },
        }],
    );
    let achados = verificar(&p);
    assert!(
        !do_codigo(&achados, Codigo::ChapasSeAtravessam).is_empty(),
        "{}",
        texto(&achados)
    );
}

/// A ordem das chapas que o motor grava é a que a verificação lê: na junção, a primeira
/// recebe só furos de face (pino, cavilha) e a segunda tem o furo de borda; na dobradiça, a
/// primeira é a lateral (calço) e a segunda a porta (caneco).
#[test]
fn ordem_das_chapas_da_ferragem() {
    for (nome, r) in receitas_padrao() {
        let (p, _) = gerar_com(r, vec![]);
        for (fid, f) in p.ferragens_do_movel(id(MOVEL)) {
            let k = f.chave().expect("gerada");
            let chapas: Vec<&Chapa> = f
                .chapas
                .iter()
                .map(|c| p.obter(*c).expect("chapa"))
                .collect();
            // A chave lista as chapas na mesma ordem.
            assert_eq!(chapas[0].chave(), Some(&k.chapas.primeira), "{nome} {k}");
            assert_eq!(
                chapas.get(1).and_then(|c| c.chave()),
                k.chapas.segunda.as_ref()
            );
            let furos = |c: &Chapa| -> Vec<Face> {
                c.usinagens
                    .iter()
                    .filter(|u| u.origem() == OrigemUsinagem::Ferragem(fid))
                    .filter_map(Usinagem::face)
                    .collect()
            };
            match k.tipo {
                TipoFerragem::Minifix | TipoFerragem::Cavilha => {
                    assert!(
                        furos(chapas[0]).iter().all(|f| f.borda().is_none()),
                        "{nome} {k}"
                    );
                    assert!(
                        furos(chapas[1]).iter().any(|f| f.borda().is_some()),
                        "{nome} {k}"
                    );
                }
                TipoFerragem::Dobradica => {
                    assert!(
                        matches!(
                            chapas[0].papel,
                            Papel::LateralEsquerda | Papel::LateralDireita | Papel::Divisoria
                        ),
                        "{nome} {k}"
                    );
                    assert_eq!(chapas[1].papel, Papel::Porta, "{nome} {k}");
                }
                _ => {}
            }
        }
    }
}

/// Um furo manual em cima do pino de um minifix faz o `CH003` disparar (o motor e a
/// verificação concordam sobre o que é sobrepor).
#[test]
fn usinagem_sobreposta_ch003() {
    let r = balcao(&materiais_partida(), &ferragens_partida());
    let (p, _) = gerar_com(r.clone(), vec![]);
    let lateral = ch(0, Papel::LateralEsquerda, 0);
    let pino = chapa_de(&p, &lateral)
        .1
        .usinagens
        .iter()
        .find(|u| {
            matches!(
                u,
                Usinagem::Furo {
                    face: Face::Principal | Face::Verso,
                    ..
                }
            )
        })
        .expect("furo de face na lateral")
        .clone();
    let Usinagem::Furo { face, x, y, .. } = pino else {
        unreachable!()
    };
    let (p, _) = gerar_com(
        r,
        vec![Ajuste {
            alvo: Alvo::Chapa(lateral),
            mudanca: Mudanca::UsinagemExtra(Usinagem::Furo {
                face,
                x,
                y,
                diametro: mm(5.0),
                profundidade: mm(5.0),
                passante: false,
                escareado: false,
                origem: OrigemUsinagem::Manual,
            }),
        }],
    );
    let achados = verificar(&p);
    assert!(
        !do_codigo(&achados, Codigo::UsinagensSobrepostas).is_empty(),
        "{}",
        texto(&achados)
    );
}

/// O primeiro minifix da base com a lateral esquerda.
fn minifix_base_esquerda() -> ChaveFerragem {
    ChaveFerragem::juncao(
        TipoFerragem::Minifix,
        ch(0, Papel::LateralEsquerda, 0),
        ch(0, Papel::Base, 0),
        0,
    )
}

/// A isenção da borda coberta pela chapa que chega não esconde um minifix levado para perto
/// da frente: o `CH010` dispara. Um ajuste numa ferragem que existe não é órfão; numa que não
/// existe, é (`CH017`, com a previsão de chaves do motor).
#[test]
fn furo_perto_da_borda_ch010_e_ajuste_orfao_ch017() {
    let r = balcao(&materiais_partida(), &ferragens_partida());
    let (p, _) = gerar_com(
        r.clone(),
        vec![Ajuste {
            alvo: Alvo::Ferragem(minifix_base_esquerda()),
            mudanca: Mudanca::Reposicionar(mm(10.0)),
        }],
    );
    let achados = verificar(&p);
    assert!(
        !do_codigo(&achados, Codigo::FuroPertoDaBorda).is_empty(),
        "{}",
        texto(&achados)
    );
    assert!(do_codigo(&achados, Codigo::AjusteOrfao).is_empty());

    let mut inexistente = minifix_base_esquerda();
    inexistente.indice = 9;
    let (p, _) = gerar_com(
        r,
        vec![Ajuste {
            alvo: Alvo::Ferragem(inexistente),
            mudanca: Mudanca::Nota("sumiu".into()),
        }],
    );
    let achados = verificar(&p);
    assert_eq!(
        do_codigo(&achados, Codigo::AjusteOrfao).len(),
        1,
        "{}",
        texto(&achados)
    );
}

/// Suprimir uma dobradiça faz o `CH012` disparar.
#[test]
fn porta_com_poucas_dobradicas_ch012() {
    let (p, _) = gerar_com(
        balcao(&materiais_partida(), &ferragens_partida()),
        vec![Ajuste {
            alvo: Alvo::Ferragem(ChaveFerragem::juncao(
                TipoFerragem::Dobradica,
                ch(0, Papel::LateralEsquerda, 0),
                ch(2, Papel::Porta, 0),
                0,
            )),
            mudanca: Mudanca::Suprimir,
        }],
    );
    let achados = verificar(&p);
    assert_eq!(
        do_codigo(&achados, Codigo::PortaComPoucasDobradicas).len(),
        1,
        "{}",
        texto(&achados)
    );
}

/// O motor grava o comprimento nominal da corrediça e a `CH008` confere esse: 500 mm na
/// profundidade interna de 536 do exemplo. Trocado por um gravado de 550 mm à mão, dispara.
#[test]
fn comprimento_da_corredica_ch008() {
    let (mut p, _) = gerar_com(exemplo_especificacao(), vec![]);
    let corredicas: Vec<Id<FerragemAplicada>> = p
        .ferragens_do_movel(id(MOVEL))
        .filter(|(_, f)| f.chave().is_some_and(|k| k.tipo == TipoFerragem::Corredica))
        .map(|(i, _)| i)
        .collect();
    assert_eq!(corredicas.len(), 6);
    for i in &corredicas {
        assert_eq!(
            p.obter(*i).and_then(|f| f.comprimento_nominal),
            Some(mm(500.0))
        );
    }
    p.transacao("corrediça longa", |tx| {
        tx.alterar(corredicas[0], |f| f.comprimento_nominal = Some(mm(550.0)))
            .map(drop)
    })
    .expect("alterar");
    let achados = verificar(&p);
    let a = do_codigo(&achados, Codigo::CorredicaMaisCompridaQueAProfundidade);
    assert_eq!(a.len(), 1, "{}", texto(&achados));
    assert_eq!(a[0].nivel, Nivel::Erro);
}

// ---------- propriedade do conjunto ----------

mod propriedade {
    use super::*;
    use comum::receitas::{montar, receita_gen};
    use proptest::prelude::*;

    proptest! {
        #![proptest_config(ProptestConfig { cases: 1000, ..ProptestConfig::default() })]

        /// Receita aleatória válida: se o motor não relata pendência, a verificação não acha
        /// nenhum erro (o armário pode ir para o corte).
        #[test]
        fn sem_pendencia_sem_erro(g in receita_gen()) {
            let (p, pendencias) = gerar_com(montar(&g), vec![]);
            if pendencias.is_empty() {
                let achados = verificar(&p);
                let erros: Vec<Achado> = achados
                    .into_iter()
                    .filter(|a| a.nivel == Nivel::Erro)
                    .collect();
                prop_assert!(erros.is_empty(), "{}", texto(&erros));
            }
        }
    }
}

/// A impressão do aviso de um móvel de 1 trecho é a que a `main` (versão 5 do arquivo, receita
/// com `caixa`, `interior` e `frentes` direto, `Frente` com `pistao`) calcula, para que os avisos
/// aceitos continuem aceitos depois da conversão 5 → 6. O valor foi calculado na `main` (PR 48):
/// se este teste quebrar, os "cientes" já dados em projetos existentes voltam todos.
#[test]
fn impressao_do_aviso_do_movel_de_um_trecho_e_a_da_versao_5() {
    let r = balcao(&materiais_partida(), &ferragens_partida());
    let mut inexistente = minifix_base_esquerda();
    inexistente.indice = 9;
    let (p, _) = gerar_com(
        r,
        vec![Ajuste {
            alvo: Alvo::Ferragem(inexistente),
            mudanca: Mudanca::Nota("sumiu".into()),
        }],
    );
    // O número do motor entra na impressão (a receita da versão 5 do arquivo o trazia) e o
    // recálculo grava o de hoje (4): o valor abaixo é o da receita do motor 3, a do PR 48, que
    // é o que os arquivos já gravados trazem. Só o número do motor mudou na conta.
    let mut p = p;
    p.transacao("motor 3", |tx| {
        tx.alterar(id::<Movel>(MOVEL), |m| {
            if let Some(r) = m.receita.as_mut() {
                r.motor = 3;
            }
        })
        .map(drop)
    })
    .expect("motor 3");
    let achados = verificar(&p);
    let orfaos = do_codigo(&achados, Codigo::AjusteOrfao);
    assert_eq!(orfaos.len(), 1, "{}", texto(&achados));
    assert_eq!(orfaos[0].impressao, 5_983_919_171_384_219_616);
}

// ---------- pontos em L e U: a verificação mede no sistema de cada trecho ----------

/// Balcão de fábrica com a caixa de 18 mm, como a da empresa no editor (`tests/movel.rs`). Com
/// 15 mm o limite de vão da prateleira é 900 mm e um trecho de 1000 mm acusaria CH011 à toa.
fn balcao_de_18() -> Receita {
    let m = MateriaisPartida {
        caixa: id(MDF18),
        fundo: id(MDF6),
        frente: id(MDF18),
        fita_caixa: Some(id(FITA)),
        fita_frente: Some(id(FITA)),
    };
    balcao(&m, &ferragens_partida())
}

/// Trecho do balcão com nós próprios (`base`, `base + 1`, `base + 2`) e as medidas dadas, como
/// em `canto.rs`.
fn trecho_de_balcao(base: u32, largura: f64, profundidade: f64) -> Trecho {
    let mut t = balcao_de_18().trechos.remove(0);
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

/// Balcão em L: A (1000) passa, e B (`largura_b`) para à direita dele, com a régua dada.
fn l_de_teste(largura_b: f64, regua: f64) -> Receita {
    let mut r = balcao_de_18();
    r.trechos = vec![
        trecho_de_balcao(0, 1000.0, 560.0),
        trecho_de_balcao(3, largura_b, 560.0),
    ];
    r.cantos = vec![Canto {
        virada: Lado::Direita,
        passa: Passa::Primeiro,
        tipo: TipoDeCanto::Cego,
        regua: mm(regua),
    }];
    r.proximo_no = 6;
    r
}

/// Balcão em U: A (600) para na ponta esquerda de B (1400, que passa), e C (600) na direita.
fn u_de_teste(regua: f64) -> Receita {
    let mut r = balcao_de_18();
    r.trechos = vec![
        trecho_de_balcao(0, 600.0, 560.0),
        trecho_de_balcao(3, 1400.0, 560.0),
        trecho_de_balcao(6, 600.0, 560.0),
    ];
    r.cantos = vec![
        Canto {
            virada: Lado::Esquerda,
            passa: Passa::Segundo,
            tipo: TipoDeCanto::Cego,
            regua: mm(regua),
        },
        Canto {
            virada: Lado::Direita,
            passa: Passa::Primeiro,
            tipo: TipoDeCanto::Cego,
            regua: mm(regua),
        },
    ];
    r.proximo_no = 9;
    r
}

/// A borda da chapa que fica na frente do trecho `indice`: a de normal (no móvel) apontando
/// para a frente do trecho, que é −Y no sistema reto dele levado ao móvel.
fn borda_da_frente_do_trecho(r: &Receita, indice: usize, c: &Chapa) -> Borda {
    let frente = r
        .transformacao_do_trecho(indice)
        .aplicar_vetor([0.0, -1.0, 0.0]);
    Borda::TODAS
        .into_iter()
        .find(|b| {
            let local = match b {
                Borda::C1 => [0.0, -1.0, 0.0],
                Borda::C2 => [0.0, 1.0, 0.0],
                Borda::L1 => [-1.0, 0.0, 0.0],
                Borda::L2 => [1.0, 0.0, 0.0],
            };
            let n = c.posicao.aplicar_vetor(local);
            n[0] * frente[0] + n[1] * frente[1] + n[2] * frente[2] > 0.5
        })
        .expect("borda da frente do trecho")
}

/// Com a fita da caixa só na frente (o molde), o L e o U saem sem CH015: a verificação mede a
/// frente de cada trecho, e não a do móvel.
#[test]
fn pontos_em_l_e_u_com_fita_so_na_frente_nao_acusam_ch015() {
    for (nome, mut r) in [("L", l_de_teste(800.0, 50.0)), ("U", u_de_teste(50.0))] {
        r.padrao.fita.caixa = BordasComFita::SoFrente;
        let (p, pend) = gerar_com(r, vec![]);
        assert!(pend.is_empty(), "{nome}: {pend:#?}");
        let achados = verificar(&p);
        assert!(
            do_codigo(&achados, Codigo::BordaAVistaSemFita).is_empty(),
            "{nome}:\n{}",
            texto(&achados)
        );
    }
}

/// Tirar a fita da frente de uma peça do B (que está girado) acusa CH015 nessa peça, na borda
/// que é a frente do trecho.
#[test]
fn l_com_fita_tirada_da_frente_do_trecho_girado_acusa_ch015() {
    let mut r = l_de_teste(800.0, 50.0);
    r.padrao.fita.caixa = BordasComFita::SoFrente;
    let chave = Chave::no_trecho(1, 3, Papel::Base, 0);
    let (p, _) = gerar_com(r.clone(), vec![]);
    let borda = borda_da_frente_do_trecho(&r, 1, chapa_de(&p, &chave).1);
    let (p, pend) = gerar_com(
        r,
        vec![Ajuste {
            alvo: Alvo::Chapa(chave.clone()),
            mudanca: Mudanca::Fita { borda, fita: None },
        }],
    );
    assert!(pend.is_empty());
    let achados = verificar(&p);
    let a = do_codigo(&achados, Codigo::BordaAVistaSemFita);
    assert_eq!(a.len(), 1, "{}", texto(&achados));
    assert!(
        a[0].objetos
            .contains(&RefObjeto::Chapa(chapa_de(&p, &chave).0))
    );
}

/// Prateleira de B (girado, 1200 de largura): o vão é o do eixo do trecho (1164 mm, acima do
/// limite de 1000 mm), e não a profundidade do móvel. O aviso de CH011 tem de aparecer.
#[test]
fn l_com_trecho_girado_de_1200_acusa_o_vao_da_prateleira_no_eixo_do_trecho() {
    let (p, pend) = gerar_com(l_de_teste(1200.0, 50.0), vec![]);
    assert!(pend.is_empty(), "{pend:#?}");
    let achados = verificar(&p);
    let a = do_codigo(&achados, Codigo::PrateleiraComVaoGrande);
    assert!(!a.is_empty(), "{}", texto(&achados));
    assert!(
        a.iter().all(|x| x.mensagem.contains("trecho B")),
        "{}",
        texto(&achados)
    );
}
