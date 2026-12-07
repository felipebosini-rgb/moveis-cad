//! Segunda revisão independente: o que a receita pede e o motor não gera vira erro (`CH026`),
//! o contexto padrão sempre traz a previsão do motor, o móvel alterado e não recalculado tem um
//! erro só (`CH027`), o fundo em rasgo manual e o caneco de dobradiça entre móveis.

mod comum;

use chapas::verificacao::{
    Achado, Codigo, Contexto, DestinoDaPendencia, Nivel, RevisoesDoCatalogo, destino_da_pendencia,
    pode_exportar, verificar_com,
};
use chapas::{
    CodigoPendencia, IdsSequenciais, Pendencia, aplicar_ferragem_no_projeto, comparar_movel,
    recalcular_movel, verificar,
};
use comum::*;
use modelo::*;

fn balcao() -> Receita {
    chapas::pontos_de_partida::balcao(&materiais_partida(), &ferragens_partida())
}

/// O projeto de teste com a receita e os ajustes, recalculado; e as pendências do recálculo.
fn gerado(r: Receita, ajustes: Vec<Ajuste>) -> (Projeto, Vec<Pendencia>) {
    let mut p = projeto_com(Some(r));
    p.transacao("ajustes", |tx| {
        tx.alterar(id::<Movel>(MOVEL), |m| m.ajustes = ajustes)
            .map(drop)
    })
    .expect("ajustes");
    let (res, _) = recalcular_movel(&mut p, id(MOVEL), &mut IdsSequenciais::novo(INICIO_IDS))
        .expect("recalcula");
    (p, res.pendencias)
}

fn mudar_receita(p: &mut Projeto, f: impl FnOnce(&mut Receita)) {
    p.transacao("receita", |tx| {
        tx.alterar(id::<Movel>(MOVEL), |m| {
            if let Some(r) = m.receita.as_mut() {
                f(r);
            }
        })
    })
    .expect("muda a receita");
}

fn erros(a: &[Achado]) -> Vec<&Achado> {
    a.iter().filter(|x| x.nivel == Nivel::Erro).collect()
}

fn codigos(a: &[Achado]) -> Vec<Codigo> {
    let mut v: Vec<Codigo> = a.iter().map(|x| x.codigo).collect();
    v.dedup();
    v
}

fn conta(a: &[Achado], codigo: Codigo) -> usize {
    a.iter().filter(|x| x.codigo == codigo).count()
}

fn texto(a: &[Achado]) -> String {
    a.iter()
        .map(|x| format!("{} {:?}: {}\n", x.codigo, x.nivel, x.mensagem))
        .collect()
}

fn tem(p: &[Pendencia], codigo: CodigoPendencia) -> bool {
    p.iter().any(|x| x.codigo == codigo)
}

// ---------- N1: o que a receita pede e não foi gerado ----------

/// Cenário A: exemplo da especificação com profundidade 260. Nenhuma corrediça cabe: o projeto
/// fica com as frentes de gaveta e sem caixas nem corrediças. Antes saía sem nenhum achado.
#[test]
fn n1_corredica_que_nao_cabe_vira_erro() {
    let mut r = exemplo_especificacao();
    r.trechos[0].caixa.profundidade = mm(260.0);
    let (p, pend) = gerado(r, vec![]);
    assert!(tem(&pend, CodigoPendencia::CorredicaNaoCabe), "{pend:?}");
    let a = verificar(&p);
    assert!(!pode_exportar(&a));
    let ch026 = a
        .iter()
        .find(|x| x.codigo == Codigo::ReceitaNaoGerada)
        .unwrap_or_else(|| panic!("sem CH026: {}", texto(&a)));
    assert_eq!(ch026.nivel, Nivel::Erro);
    assert!(
        ch026.mensagem.contains("nenhuma corrediça"),
        "{}",
        ch026.mensagem
    );
    assert!(ch026.mensagem.contains("recalcule"), "{}", ch026.mensagem);
}

/// Cenário B: frentes de 310, 310 e o resto: a de baixo fica com 91 mm, baixa demais para a
/// caixa da gaveta. Antes saía sem nenhum achado.
#[test]
fn n1_frente_baixa_demais_para_a_caixa_vira_erro() {
    let mut r = exemplo_especificacao();
    if let Conteudo::Dividido { partes, .. } = &mut r.trechos[0].interior.conteudo
        && let Conteudo::Livre(itens) = &mut partes[0].vao.conteudo
        && let Item::Gaveteiro { frentes, .. } = &mut itens[0]
    {
        *frentes = vec![
            Tamanho::Fixo(mm(310.0)),
            Tamanho::Fixo(mm(310.0)),
            Tamanho::Proporcao(1),
        ];
    } else {
        panic!("o exemplo mudou: o primeiro item não é o gaveteiro");
    }
    let (p, pend) = gerado(r, vec![]);
    assert!(
        pend.iter()
            .any(|x| x.codigo == CodigoPendencia::MedidaImpossivel
                && x.mensagem.contains("baixa demais")),
        "{pend:?}"
    );
    let a = verificar(&p);
    assert!(!pode_exportar(&a));
    let ch026: Vec<&Achado> = a
        .iter()
        .filter(|x| x.codigo == Codigo::ReceitaNaoGerada)
        .collect();
    assert_eq!(ch026.len(), 1, "{}", texto(&a));
    assert!(ch026[0].mensagem.contains("baixa demais"));
    // O objeto é a frente que ficou sem caixa.
    assert!(
        ch026[0]
            .objetos
            .iter()
            .all(|o| matches!(o, RefObjeto::Chapa(_))),
        "{:?}",
        ch026[0].objetos
    );
}

/// Com `altura_minima` zero, uma frente cuja caixa só cabe o fundo da gaveta (sobra menor ou
/// igual à espessura do fundo) não gera nenhuma peça da caixa: antes o fundo saía sozinho e as
/// laterais, a contrafrente e a traseira eram recusadas.
#[test]
fn caixa_de_gaveta_que_so_cabe_o_fundo_nao_gera_peca_nenhuma() {
    let mut r = exemplo_especificacao();
    r.padrao.gaveta.altura_minima = mm(0.0);
    if let Conteudo::Dividido { partes, .. } = &mut r.trechos[0].interior.conteudo
        && let Conteudo::Livre(itens) = &mut partes[0].vao.conteudo
        && let Item::Gaveteiro { frentes, .. } = &mut itens[0]
    {
        // Frente de 50 mm: com recuos de 20 e 25 mm sobram 5 mm, menos que o fundo.
        *frentes = vec![Tamanho::Fixo(mm(50.0)), Tamanho::Proporcao(1)];
    } else {
        panic!("o exemplo mudou: o primeiro item não é o gaveteiro");
    }
    let ger = gerar_simples(&r, &[]);
    assert!(
        ger.pendencias
            .iter()
            .any(|x| x.codigo == CodigoPendencia::MedidaImpossivel
                && x.mensagem.contains("baixa demais para a caixa da gaveta")),
        "{:?}",
        ger.pendencias
    );
    // Nenhuma peça da caixa da primeira gaveta (índice 0 nas peças por gaveta; 0 e 1 nas
    // laterais); a frente dela existe, e a caixa da segunda gaveta sai normalmente.
    let caixa_da_primeira = |c: &&chapas::motor::ChapaGerada| match c.chapa.papel {
        Papel::FundoGaveta | Papel::ContrafrenteGaveta | Papel::TraseiraGaveta => {
            c.chapa.chave().is_some_and(|k| k.indice == 0)
        }
        Papel::LateralGaveta => c.chapa.chave().is_some_and(|k| k.indice <= 1),
        _ => false,
    };
    let orfas: Vec<_> = ger.chapas.iter().filter(caixa_da_primeira).collect();
    assert!(orfas.is_empty(), "peças da caixa geradas: {}", orfas.len());
    assert!(
        ger.chapas
            .iter()
            .any(|c| c.chapa.papel == Papel::FrenteGaveta),
        "a frente da gaveta devia existir"
    );
    assert!(
        ger.chapas
            .iter()
            .any(|c| c.chapa.papel == Papel::FundoGaveta
                && c.chapa.chave().is_some_and(|k| k.indice == 1)),
        "a caixa da segunda gaveta devia existir"
    );
}

/// Cada código de pendência tem destino, e só as três informativas não viram erro.
#[test]
fn n1_tabela_de_destinos() {
    use CodigoPendencia as P;
    use DestinoDaPendencia as D;
    let todos = [
        P::MedidaImpossivel,
        P::ItemAusente,
        P::RegraErrada,
        P::RegraNaoServe,
        P::SemContato,
        P::ColisaoSemSolucao,
        P::JuncaoCurta,
        P::CorredicaNaoCabe,
        P::FrenteInvalida,
        P::DobradicaSobreposicao,
        P::AjusteIgnorado,
        P::MaiorQueAChapa,
        P::NaoImplementado,
        P::TabelaNaoCobre,
        P::ReceitaEmConflito,
        P::DivisaoInvalida,
        P::FerragemNaoAplicada,
        P::ReceitaAdaptada,
        P::SuprimidaLevouFerragem,
    ];
    let informativas: Vec<P> = todos
        .into_iter()
        .filter(|c| destino_da_pendencia(*c) == D::Informativa)
        .collect();
    assert_eq!(
        informativas,
        vec![
            P::AjusteIgnorado,
            P::ReceitaAdaptada,
            P::SuprimidaLevouFerragem
        ]
    );
    assert_eq!(
        destino_da_pendencia(P::ReceitaEmConflito),
        D::Coberta(Codigo::ReceitaComConflito)
    );
    assert_eq!(
        destino_da_pendencia(P::FerragemNaoAplicada),
        D::Coberta(Codigo::FerragemPrevistaAusente)
    );
    for c in todos {
        if let D::Coberta(codigo) = destino_da_pendencia(c) {
            assert_eq!(codigo.nivel(), Nivel::Erro, "{c:?}");
        }
    }
}

/// A travessa traseira de 20 mm não recebe o rasgo do fundo, que para embaixo dela: a receita
/// foi adaptada, o que só informa (não vira `CH026`; a junção curta da travessa é o `CH020`).
#[test]
fn n1_fundo_embaixo_da_travessa_estreita_so_informa() {
    let mut r = balcao();
    r.trechos[0].caixa.tampo = Tampo::Travessas { largura: mm(20.0) };
    let (p, pend) = gerado(r, vec![]);
    assert!(tem(&pend, CodigoPendencia::ReceitaAdaptada), "{pend:?}");
    let a = verificar(&p);
    assert_eq!(conta(&a, Codigo::ReceitaNaoGerada), 0, "{}", texto(&a));
    assert!(conta(&a, Codigo::JuncaoSemFerragem) > 0, "{}", texto(&a));
}

// ---------- N2: o contexto sempre traz a previsão do motor ----------

struct CatalogoDaEmpresa;

impl RevisoesDoCatalogo for CatalogoDaEmpresa {
    fn revisao_do_material(&self, _codigo: &str) -> Option<u32> {
        None
    }

    fn revisao_da_ferragem(&self, _codigo: &str) -> Option<u32> {
        None
    }
}

/// O balcão com travessa de 25 tem erros de junção. Antes, `Contexto::novo()` (a chamada
/// natural da exportação, com o catálogo da empresa) liberava a exportação.
#[test]
fn n2_contexto_novo_traz_a_previsao_do_motor() {
    let mut r = balcao();
    r.trechos[0].caixa.tampo = Tampo::Travessas { largura: mm(25.0) };
    let (p, _) = gerado(r, vec![]);
    let padrao = verificar(&p);
    assert!(!pode_exportar(&padrao));
    let cat = CatalogoDaEmpresa;
    for ctx in [
        Contexto::novo(),
        Contexto::default(),
        Contexto::novo().com_catalogo(&cat),
    ] {
        let a = verificar_com(&p, &ctx);
        assert!(!pode_exportar(&a), "{ctx:?}");
        assert_eq!(erros(&a), erros(&padrao), "{ctx:?}");
    }
}

// ---------- N3: puxador com colisão sem solução ----------

/// Portas estreitas (balcão de 100 com par de portas): o puxador de cada porta não acha lugar e
/// a receita pede o furo dele. Antes o puxador saía sem achado (só a cavilha da travessa
/// também ficava de fora, sem achado: ver o teste seguinte).
#[test]
fn n3_puxador_sem_lugar_vira_erro() {
    let mut r = balcao();
    r.trechos[0].caixa.largura = mm(PORTA_ESTREITA);
    let (p, pend) = gerado(r, vec![]);
    let colisao = pend.iter().find(|x| {
        x.codigo == CodigoPendencia::ColisaoSemSolucao
            && matches!(&x.alvo, Some(Alvo::Ferragem(k)) if k.tipo == TipoFerragem::Puxador)
    });
    assert!(colisao.is_some(), "{pend:?}");
    let a = verificar(&p);
    assert!(!pode_exportar(&a));
    let ch026: Vec<&Achado> = a
        .iter()
        .filter(|x| x.codigo == Codigo::ReceitaNaoGerada)
        .collect();
    assert!(
        ch026.iter().any(|x| x.mensagem.contains("puxador")),
        "{}",
        texto(&a)
    );
}

const PORTA_ESTREITA: f64 = 100.0;

type Mudar = fn(&mut Receita);

/// Uma cavilha da travessa traseira sem lugar, com as outras ferragens da junção colocadas: o
/// `CH020` não acusa (a junção tem ferragem), e a ferragem que a receita pede e não foi gerada
/// é `CH026` (qualquer ferragem com colisão sem solução).
#[test]
fn n3_cavilha_sem_lugar_numa_juncao_com_ferragem_vira_erro() {
    let mut r = balcao();
    r.trechos[0].caixa.largura = mm(90.0);
    r.trechos[0].frentes[0].tipo = TipoFrente::Porta {
        lado: LadoPorta::Esquerda,
    };
    let (p, pend) = gerado(r, vec![]);
    let cods: Vec<CodigoPendencia> = pend.iter().map(|x| x.codigo).collect();
    assert_eq!(cods, vec![CodigoPendencia::ColisaoSemSolucao], "{pend:?}");
    let a = verificar(&p);
    assert_eq!(conta(&a, Codigo::JuncaoSemFerragem), 0, "{}", texto(&a));
    assert_eq!(conta(&a, Codigo::ReceitaNaoGerada), 1, "{}", texto(&a));
    assert!(!pode_exportar(&a));
}

// ---------- N4: móvel alterado e não recalculado ----------

/// Altura 720 → 2200 e largura → 1600 sem recalcular: um erro só, o `CH027`, sem `CH020`,
/// `CH023` nem `CH026`. Antes a altura dava "dobradiça não está no projeto" e a largura não
/// dava nada.
#[test]
fn n4_receita_editada_sem_recalcular_tem_um_erro_so() {
    let casos: [(&str, Mudar); 4] = [
        ("altura 2200", |r| r.trechos[0].caixa.altura = mm(2200.0)),
        ("largura 1600", |r| r.trechos[0].caixa.largura = mm(1600.0)),
        ("profundidade 250", |r| {
            r.trechos[0].caixa.profundidade = mm(250.0)
        }),
        ("junção de cavilha", |r| {
            r.padrao.juncao = JuncaoCaixa::Cavilha
        }),
    ];
    for (nome, f) in casos {
        let (mut p, _) = gerado(balcao(), vec![]);
        assert!(verificar(&p).is_empty(), "{nome}: antes de mudar");
        mudar_receita(&mut p, f);
        assert!(!comparar_movel(&p, id(MOVEL)).expect("compara").e_vazio());
        let a = verificar(&p);
        let e = erros(&a);
        assert_eq!(e.len(), 1, "{nome}: {}", texto(&a));
        assert_eq!(e[0].codigo, Codigo::MovelNaoRecalculado, "{nome}");
        assert_eq!(e[0].objetos, vec![RefObjeto::Movel(id(MOVEL))]);
        assert!(e[0].mensagem.contains("Recalcule"), "{}", e[0].mensagem);
        for c in [
            Codigo::JuncaoSemFerragem,
            Codigo::FerragemPrevistaAusente,
            Codigo::ReceitaNaoGerada,
        ] {
            assert_eq!(conta(&a, c), 0, "{nome}: {}", texto(&a));
        }
        // Recalculado, o erro sai.
        recalcular_movel(&mut p, id(MOVEL), &mut IdsSequenciais::novo(0x9000)).expect("recalc");
        assert_eq!(
            conta(&verificar(&p), Codigo::MovelNaoRecalculado),
            0,
            "{nome}"
        );
    }
}

/// Ajuste gravado e não recalculado, e peça gerada mexida por fora do motor: `CH027`.
#[test]
fn n4_ajuste_ou_peca_mexida_sem_recalcular() {
    let (mut p, _) = gerado(balcao(), vec![]);
    p.transacao("ajuste", |tx| {
        tx.alterar(id::<Movel>(MOVEL), |m| {
            m.ajustes.push(Ajuste {
                alvo: Alvo::Chapa(Chave::nova(0, Papel::Base, 0)),
                mudanca: Mudanca::Medida {
                    campo: Campo::Largura,
                    valor: Valor::Fixar(mm(380.0)),
                },
            });
        })
    })
    .expect("ajuste");
    assert_eq!(
        codigos(
            &erros(&verificar(&p))
                .into_iter()
                .cloned()
                .collect::<Vec<_>>()
        ),
        vec![Codigo::MovelNaoRecalculado]
    );

    let (mut p, _) = gerado(balcao(), vec![]);
    let base = p
        .chapas_do_movel(id(MOVEL))
        .find(|(_, c)| c.papel == Papel::Base)
        .map(|(i, _)| i)
        .expect("base");
    p.transacao("mexe", |tx| tx.alterar(base, |c| c.largura = mm(500.0)))
        .expect("mexe");
    assert_eq!(conta(&verificar(&p), Codigo::MovelNaoRecalculado), 1);
}

/// Móvel de versão anterior do motor, alterado: a informação `CH019`, sem `CH023`, `CH026`
/// nem `CH027` (que comparam com o motor atual). As peças gravadas continuam conferidas: o
/// balcão de referência, gravado como versão 0, não tem erro nenhum.
#[test]
fn n4_movel_de_motor_antigo_so_tem_a_informacao() {
    let (mut p, _) = gerado(balcao(), vec![]);
    mudar_receita(&mut p, |r| {
        r.motor = 0;
        r.trechos[0].caixa.altura = mm(2200.0);
    });
    let a = verificar_com(&p, &Contexto::novo());
    assert_eq!(
        codigos(&a),
        vec![Codigo::MovelDeMotorAntigo],
        "{}",
        texto(&a)
    );
    assert!(pode_exportar(&a));
}

/// Balcão com travessa de 25 (junções curtas, sem ferragem) gravado como versão 0 do motor:
/// o `CH020` continua acusando as junções gravadas sem ferragem. Antes saía só o `CH019` e
/// `pode_exportar` era verdadeiro.
#[test]
fn movel_de_motor_antigo_com_juncao_sem_ferragem_e_erro() {
    let mut r = balcao();
    r.trechos[0].caixa.tampo = Tampo::Travessas { largura: mm(25.0) };
    let (mut p, _) = gerado(r, vec![]);
    let atual = conta(&verificar(&p), Codigo::JuncaoSemFerragem);
    assert!(atual > 0);
    mudar_receita(&mut p, |r| r.motor = 0);
    let a = verificar(&p);
    assert!(!pode_exportar(&a), "{}", texto(&a));
    assert_eq!(conta(&a, Codigo::JuncaoSemFerragem), atual, "{}", texto(&a));
    assert_eq!(conta(&a, Codigo::MovelDeMotorAntigo), 1);
    for c in [
        Codigo::FerragemPrevistaAusente,
        Codigo::ReceitaNaoGerada,
        Codigo::MovelNaoRecalculado,
    ] {
        assert_eq!(conta(&a, c), 0, "{}", texto(&a));
    }
}

/// Arquivo gravado por um programa mais novo (versão do motor maior que a atual): `CH019` com
/// a mensagem própria, e as peças gravadas conferidas do mesmo jeito.
#[test]
fn movel_de_motor_mais_novo_tem_a_informacao_propria() {
    let mut r = balcao();
    r.trechos[0].caixa.tampo = Tampo::Travessas { largura: mm(25.0) };
    let (mut p, _) = gerado(r, vec![]);
    mudar_receita(&mut p, |r| r.motor = chapas::VERSAO_MOTOR + 1);
    let a = verificar(&p);
    let info: Vec<&Achado> = a
        .iter()
        .filter(|x| x.codigo == Codigo::MovelDeMotorAntigo)
        .collect();
    assert_eq!(info.len(), 1, "{}", texto(&a));
    assert!(
        info[0].mensagem.contains("programa mais novo"),
        "{}",
        info[0].mensagem
    );
    assert!(conta(&a, Codigo::JuncaoSemFerragem) > 0, "{}", texto(&a));
    assert_eq!(conta(&a, Codigo::MovelNaoRecalculado), 0);
}

/// Os quatro armários de referência gravados como versão 0: só a informação `CH019`.
#[test]
fn referencias_de_motor_antigo_so_tem_a_informacao() {
    let (m, f) = (materiais_partida(), ferragens_partida());
    for (nome, r) in [
        ("balcão", chapas::pontos_de_partida::balcao(&m, &f)),
        ("aéreo", chapas::pontos_de_partida::aereo(&m, &f)),
        ("torre", chapas::pontos_de_partida::torre(&m, &f)),
        ("exemplo", exemplo_especificacao()),
    ] {
        let (mut p, _) = gerado(r, vec![]);
        mudar_receita(&mut p, |r| r.motor = 0);
        let a = verificar(&p);
        assert_eq!(
            codigos(&a),
            vec![Codigo::MovelDeMotorAntigo],
            "{nome}: {}",
            texto(&a)
        );
    }
}

/// Ferragem manual entre a lateral e a base, com as geradas suprimidas por ajuste: depois do
/// recálculo não há `CH027` (as usinagens da manual são refeitas igual).
#[test]
fn n4_ferragem_manual_recalculada_nao_da_ch027() {
    let (p0, _) = gerado(balcao(), vec![]);
    let da_juncao: Vec<Ajuste> = p0
        .ferragens_do_movel(id(MOVEL))
        .filter_map(|(_, f)| f.chave().cloned())
        .filter(|k| {
            matches!(k.tipo, TipoFerragem::Minifix | TipoFerragem::Cavilha)
                && k.chapas.primeira.papel == Papel::LateralEsquerda
                && k.chapas
                    .segunda
                    .as_ref()
                    .is_some_and(|c| c.papel == Papel::Base)
        })
        .map(|k| Ajuste {
            alvo: Alvo::Ferragem(k),
            mudanca: Mudanca::Suprimir,
        })
        .collect();
    assert!(!da_juncao.is_empty());
    let (mut p, _) = gerado(balcao(), da_juncao);
    let chapa_de = |p: &Projeto, papel: Papel| {
        p.chapas_do_movel(id(MOVEL))
            .find(|(_, c)| c.papel == papel)
            .map(|(i, _)| i)
            .expect("chapa")
    };
    let (lat, base) = (
        chapa_de(&p, Papel::LateralEsquerda),
        chapa_de(&p, Papel::Base),
    );
    aplicar_ferragem_no_projeto(
        &mut p,
        &[lat, base],
        id(MINIFIX),
        mm(100.0),
        None,
        &mut IdsSequenciais::novo(0x9000),
    )
    .expect("aplica");
    let a = verificar(&p);
    assert!(pode_exportar(&a), "{}", texto(&a));
    recalcular_movel(&mut p, id(MOVEL), &mut IdsSequenciais::novo(0xA000)).expect("recalc");
    assert!(comparar_movel(&p, id(MOVEL)).expect("compara").e_vazio());
    let a = verificar(&p);
    assert!(pode_exportar(&a), "{}", texto(&a));
    assert_eq!(conta(&a, Codigo::MovelNaoRecalculado), 0);
}

// ---------- N7: chapa suprimida que leva a dobradiça ----------

/// Suprimir a lateral leva junto as dobradiças da porta: o `CH021` acusa e o motor explica com
/// uma pendência informativa.
#[test]
fn n7_lateral_suprimida_explica_a_porta_sem_dobradica() {
    let (p0, _) = gerado(balcao(), vec![]);
    let lado = p0
        .ferragens_do_movel(id(MOVEL))
        .filter_map(|(_, f)| f.chave().cloned())
        .find(|k| k.tipo == TipoFerragem::Dobradica)
        .map(|k| {
            let ChapasDaFerragem { primeira, segunda } = k.chapas;
            if primeira.papel == Papel::Porta {
                segunda.expect("dobradiça une duas chapas")
            } else {
                primeira
            }
        })
        .expect("o balcão tem dobradiça");
    let (p, pend) = gerado(
        balcao(),
        vec![Ajuste {
            alvo: Alvo::Chapa(lado),
            mudanca: Mudanca::Suprimir,
        }],
    );
    let explica = pend
        .iter()
        .find(|x| x.codigo == CodigoPendencia::SuprimidaLevouFerragem)
        .unwrap_or_else(|| panic!("{pend:?}"));
    assert!(
        explica.mensagem.contains("dobradiça"),
        "{}",
        explica.mensagem
    );
    assert_eq!(
        destino_da_pendencia(explica.codigo),
        DestinoDaPendencia::Informativa
    );
    let a = verificar(&p);
    assert!(conta(&a, Codigo::PortaSemDobradica) >= 1, "{}", texto(&a));
}

// ---------- Previsão impossível: o motor não gera o móvel ----------

/// Previsão que não sabe prever nenhum móvel.
struct SemPrevisao;

impl chapas::verificacao::PrevisaoDeChaves for SemPrevisao {
    fn prever(
        &self,
        _projeto: &Projeto,
        _id: Id<Movel>,
        _movel: &Movel,
    ) -> Option<chapas::ChavesPrevistas> {
        None
    }
}

/// A espessura do material da caixa, no catálogo do projeto, mudada para 15,05 mm (fora do
/// múltiplo de 0,1 mm) e o móvel não recalculado: o motor não gera o móvel. Antes a previsão
/// dava `None`, nada era conferido e o móvel saía com `pode_exportar = true`; agora é `CH026`
/// no móvel, com o erro do motor.
#[test]
fn motor_que_nao_gera_o_movel_vira_erro() {
    let (mut p, _) = gerado(balcao(), vec![]);
    let material = p
        .obter(id::<Movel>(MOVEL))
        .and_then(|m| m.receita.as_ref())
        .map(|r| r.trechos[0].caixa.material_caixa)
        .expect("receita");
    p.transacao("espessura", |tx| {
        tx.alterar(material, |m| {
            if let TipoMaterial::Chapa { espessura, .. } = &mut m.tipo {
                *espessura = mm(15.05);
            }
        })
    })
    .expect("muda a espessura");
    assert!(comparar_movel(&p, id(MOVEL)).is_err());
    let a = verificar(&p);
    assert!(!pode_exportar(&a), "{}", texto(&a));
    let ch026: Vec<&Achado> = a
        .iter()
        .filter(|x| x.codigo == Codigo::ReceitaNaoGerada)
        .collect();
    assert_eq!(ch026.len(), 1, "{}", texto(&a));
    assert_eq!(ch026[0].objetos, vec![RefObjeto::Movel(id(MOVEL))]);
    assert!(
        ch026[0].mensagem.contains("múltiplo de 0,1 mm"),
        "{}",
        ch026[0].mensagem
    );
    assert!(
        ch026[0].mensagem.contains("recalcule"),
        "{}",
        ch026[0].mensagem
    );
    for c in [
        Codigo::AjusteOrfao,
        Codigo::JuncaoSemFerragem,
        Codigo::FerragemPrevistaAusente,
        Codigo::MovelNaoRecalculado,
    ] {
        assert_eq!(conta(&a, c), 0, "{}", texto(&a));
    }

    // Móvel de versão anterior do motor: só a informação CH019.
    mudar_receita(&mut p, |r| r.motor = 0);
    let a = verificar(&p);
    assert_eq!(conta(&a, Codigo::ReceitaNaoGerada), 0, "{}", texto(&a));
    assert_eq!(conta(&a, Codigo::MovelDeMotorAntigo), 1, "{}", texto(&a));
}

/// Previsão que devolve `None` num móvel da versão atual: `CH026`, não silêncio. Móvel livre
/// continua fora.
#[test]
fn previsao_que_nao_preve_vira_erro() {
    let (mut p, _) = gerado(balcao(), vec![]);
    let ctx = Contexto::novo().com_previsao(&SemPrevisao);
    let a = verificar_com(&p, &ctx);
    assert_eq!(conta(&a, Codigo::ReceitaNaoGerada), 1, "{}", texto(&a));
    assert!(!pode_exportar(&a));
    p = projeto_com(None);
    assert_eq!(conta(&verificar_com(&p, &ctx), Codigo::ReceitaNaoGerada), 0);
}

// ---------- Ordem canônica das usinagens das ferragens manuais ----------

/// Duas cavilhas aplicadas à mão entre a lateral esquerda e a base, a de id maior primeiro:
/// antes o recálculo refazia as usinagens em ordem de identificador e a aplicação as punha na
/// ordem do usuário, e a diferença de ordem dava `CH027` falso. Agora a lista gravada é a
/// mesma nas duas ordens de aplicação, e nem aplicar nem recalcular dão `CH027`.
#[test]
fn ferragens_manuais_em_qualquer_ordem_nao_dao_ch027() {
    let mut gravadas = Vec::new();
    for (primeira, segunda) in [(0x9100u128, 0x9000u128), (0x9000, 0x9100)] {
        let (mut p, _) = gerado(balcao(), vec![]);
        let chapa_de = |p: &Projeto, papel: Papel| {
            p.chapas_do_movel(id(MOVEL))
                .find(|(_, c)| c.papel == papel)
                .map(|(i, _)| i)
                .expect("chapa")
        };
        let (lat, base) = (
            chapa_de(&p, Papel::LateralEsquerda),
            chapa_de(&p, Papel::Base),
        );
        // A cavilha de id 0x9000 fica sempre em 250 e a de 0x9100 em 300.
        for ids in [primeira, segunda] {
            let posicao = if ids == 0x9000 { 250.0 } else { 300.0 };
            aplicar_ferragem_no_projeto(
                &mut p,
                &[lat, base],
                id(CAVILHA),
                mm(posicao),
                None,
                &mut IdsSequenciais::novo(ids),
            )
            .expect("aplica");
        }
        assert!(comparar_movel(&p, id(MOVEL)).expect("compara").e_vazio());
        let a = verificar(&p);
        assert!(pode_exportar(&a), "{}", texto(&a));
        assert_eq!(conta(&a, Codigo::MovelNaoRecalculado), 0, "{}", texto(&a));
        let usinagens = |p: &Projeto| {
            [lat, base].map(|c| p.obter(c).map(|c| c.usinagens.clone()).expect("chapa"))
        };
        let antes = usinagens(&p);
        recalcular_movel(&mut p, id(MOVEL), &mut IdsSequenciais::novo(0xA000)).expect("recalc");
        assert_eq!(usinagens(&p), antes, "o recálculo reordenou as usinagens");
        assert_eq!(conta(&verificar(&p), Codigo::MovelNaoRecalculado), 0);
        gravadas.push(antes);
    }
    assert_eq!(
        gravadas[0], gravadas[1],
        "a ordem de aplicação mudou a lista gravada"
    );
}
