//! Regressões dos achados da revisão do pacote `chapas` que passam pelo motor (e, quando o
//! achado é de verificação, pelo projeto recalculado e verificado). Cada teste falhava antes
//! da correção.

mod comum;

use std::collections::BTreeMap;

use chapas::geometria::{Eixo, caixa_envolvente};
use chapas::motor::{Entrada, Geracao, gerar};
use chapas::verificacao::{Achado, Codigo, Nivel};
use chapas::{CodigoPendencia, IdsSequenciais, Pendencia, recalcular_movel, verificar};
use comum::*;
use modelo::*;

fn balcao() -> Receita {
    chapas::pontos_de_partida::balcao(&materiais_partida(), &ferragens_partida())
}

fn torre() -> Receita {
    chapas::pontos_de_partida::torre(&materiais_partida(), &ferragens_partida())
}

/// Projeto com o móvel recalculado: o projeto, as pendências e os ajustes órfãos.
fn gerar_proj(r: Receita, ajustes: Vec<Ajuste>) -> (Projeto, Vec<Pendencia>, Vec<usize>) {
    gerar_proj_com(r, ajustes, |_| Ok(()))
}

/// Como [`gerar_proj`], mudando o catálogo do projeto antes de recalcular.
fn gerar_proj_com(
    r: Receita,
    ajustes: Vec<Ajuste>,
    catalogo: impl FnOnce(&mut Tx<'_>) -> Result<(), Erro>,
) -> (Projeto, Vec<Pendencia>, Vec<usize>) {
    let mut p = projeto_com(Some(r));
    p.transacao("catálogo", catalogo).expect("catálogo");
    p.transacao("ajustes", |tx| {
        tx.alterar(id::<Movel>(MOVEL), |m| m.ajustes = ajustes)
            .map(drop)
    })
    .expect("ajustes");
    let (res, _) = recalcular_movel(&mut p, id(MOVEL), &mut IdsSequenciais::novo(INICIO_IDS))
        .expect("recalcular");
    (p, res.pendencias, res.ajustes_orfaos)
}

/// Gera com um catálogo de teste modificado (sem validação do modelo: é o caso em que a tabela
/// de quantidade pode não ter faixa aberta).
fn gerar_com_catalogo(receita: &Receita, mudar: impl FnOnce(&mut chapas::CatalogoMapa)) -> Geracao {
    let mut cat = catalogo();
    mudar(&mut cat);
    let (vazio_c, vazio_f) = (BTreeMap::new(), BTreeMap::new());
    gerar(
        &Entrada {
            movel: id(MOVEL),
            receita,
            ajustes: &[],
            catalogo: &cat,
            chapas_existentes: &vazio_c,
            ferragens_existentes: &vazio_f,
        },
        &mut IdsSequenciais::novo(INICIO_IDS),
    )
    .expect("geração")
}

fn texto(achados: &[Achado]) -> String {
    achados
        .iter()
        .map(|a| format!("{} {:?}: {}\n", a.codigo, a.nivel, a.mensagem))
        .collect()
}

fn conta(achados: &[Achado], codigo: Codigo) -> usize {
    achados.iter().filter(|a| a.codigo == codigo).count()
}

fn tem_pendencia(p: &[Pendencia], codigo: CodigoPendencia) -> bool {
    p.iter().any(|x| x.codigo == codigo)
}

fn chaves_do_tipo(p: &Projeto, tipo: TipoFerragem) -> Vec<ChaveFerragem> {
    p.ferragens_do_movel(id(MOVEL))
        .filter_map(|(_, f)| f.chave().filter(|k| k.tipo == tipo).cloned())
        .collect()
}

fn suprimir(chaves: impl IntoIterator<Item = ChaveFerragem>) -> Vec<Ajuste> {
    chaves
        .into_iter()
        .map(|k| Ajuste {
            alvo: Alvo::Ferragem(k),
            mudanca: Mudanca::Suprimir,
        })
        .collect()
}

fn chapa_do_papel(p: &Projeto, papel: Papel) -> (Id<Chapa>, &Chapa) {
    p.chapas_do_movel(id(MOVEL))
        .find(|(_, c)| c.papel == papel)
        .unwrap_or_else(|| panic!("sem {papel:?}"))
}

// ---------- achado 1: ferragem que não foi colocada vira erro ----------

/// Travessa de 25 mm: a junção é curta demais para minifix e cavilha. O motor relata a
/// pendência e a verificação acusa CH020 (antes: nenhum erro, e o armário ia para o corte).
#[test]
fn ch020_juncao_da_travessa_curta_sem_ferragem() {
    let mut r = balcao();
    r.trechos[0].caixa.tampo = Tampo::Travessas { largura: mm(25.0) };
    let (p, pend, _) = gerar_proj(r, vec![]);
    assert!(!pend.is_empty());
    let achados = verificar(&p);
    assert!(
        conta(&achados, Codigo::JuncaoSemFerragem) >= 1,
        "{}",
        texto(&achados)
    );
    assert!(achados.iter().any(|a| a.nivel == Nivel::Erro));
}

/// Suprimir à mão todas as ferragens de uma junção também é CH020.
#[test]
fn ch020_juncao_com_todas_as_ferragens_suprimidas() {
    let (p0, _, _) = gerar_proj(balcao(), vec![]);
    let da_juncao: Vec<ChaveFerragem> = p0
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
        .collect();
    assert_eq!(da_juncao.len(), 6);
    let (p, _, _) = gerar_proj(balcao(), suprimir(da_juncao));
    let achados = verificar(&p);
    assert_eq!(
        conta(&achados, Codigo::JuncaoSemFerragem),
        1,
        "{}",
        texto(&achados)
    );
    // Suprimida por ajuste não é "prevista ausente".
    assert_eq!(conta(&achados, Codigo::FerragemPrevistaAusente), 0);
}

/// Tabela de quantidade sem faixa para a medida nunca vale zero: o motor relata
/// `TabelaNaoCobre` (antes: `unwrap_or(0)`, nenhuma dobradiça e nenhuma pendência).
#[test]
fn tabela_sem_faixa_vira_pendencia() {
    let g = gerar_com_catalogo(&torre(), |cat| {
        if let Some(item) = cat.itens.get_mut(&id(DOBRADICA))
            && let RegraFuracao::DobradicaCaneco(r) = &mut item.regra
        {
            r.quantidade.0.retain(|f| f.ate.is_some());
        }
    });
    assert!(
        tem_pendencia(&g.pendencias, CodigoPendencia::TabelaNaoCobre),
        "{:?}",
        g.pendencias
    );
    assert!(!g.ferragens.iter().any(|f| {
        f.ferragem
            .chave()
            .is_some_and(|k| k.tipo == TipoFerragem::Dobradica)
    }));
}

/// O mesmo para o minifix (tabela pela profundidade da junção).
#[test]
fn tabela_do_minifix_sem_faixa_vira_pendencia() {
    let g = gerar_com_catalogo(&balcao(), |cat| {
        if let Some(item) = cat.itens.get_mut(&id(MINIFIX))
            && let RegraFuracao::Minifix(r) = &mut item.regra
        {
            r.quantidade.0 = vec![FaixaQuantidade {
                ate: Some(mm(100.0)),
                quantidade: 1,
            }];
        }
    });
    assert!(
        tem_pendencia(&g.pendencias, CodigoPendencia::TabelaNaoCobre),
        "{:?}",
        g.pendencias
    );
}

/// Porta de receita com todas as dobradiças suprimidas: CH021 (erro), não o aviso CH012.
#[test]
fn ch021_porta_com_todas_as_dobradicas_suprimidas() {
    let (p0, _, _) = gerar_proj(balcao(), vec![]);
    let da_porta: Vec<ChaveFerragem> = chaves_do_tipo(&p0, TipoFerragem::Dobradica)
        .into_iter()
        .filter(|k| k.chapas.segunda.as_ref().is_some_and(|c| c.indice == 0))
        .collect();
    assert_eq!(da_porta.len(), 2);
    let (p, _, _) = gerar_proj(balcao(), suprimir(da_porta));
    let achados = verificar(&p);
    assert_eq!(
        conta(&achados, Codigo::PortaSemDobradica),
        1,
        "{}",
        texto(&achados)
    );
    assert_eq!(conta(&achados, Codigo::PortaComPoucasDobradicas), 0);
}

/// Gaveta com a corrediça suprimida: CH022.
#[test]
fn ch022_gaveta_sem_corredica() {
    let (p0, _, _) = gerar_proj(exemplo_especificacao(), vec![]);
    let uma = chaves_do_tipo(&p0, TipoFerragem::Corredica)
        .into_iter()
        .next()
        .expect("corrediça");
    let (p, _, _) = gerar_proj(exemplo_especificacao(), suprimir([uma]));
    let achados = verificar(&p);
    assert_eq!(
        conta(&achados, Codigo::GavetaSemCorredica),
        1,
        "{}",
        texto(&achados)
    );
}

// ---------- achado 3: suporte de prateleira ----------

/// Prateleira regulável com recuo de 60: a coluna da frente dos suportes fica sob a
/// prateleira, a `distancia_minima_furo_borda` (8) da frente dela (antes: a 37 da frente da
/// caixa, fora da prateleira). Todos os furos de suporte ficam sob a prateleira.
#[test]
fn suporte_acompanha_a_prateleira_recuada() {
    let mut r = balcao();
    r.trechos[0].interior.conteudo = Conteudo::Livre(vec![Item::PrateleirasRegulaveis {
        no: 1,
        quantidade: 1,
        recuo: mm(60.0),
    }]);
    let (p, pend, _) = gerar_proj(r, vec![]);
    assert!(pend.is_empty(), "{pend:?}");
    let (_, pr) = chapa_do_papel(&p, Papel::PrateleiraRegulavel);
    let b = caixa_envolvente(pr).expect("caixa");
    assert_eq!(b.min_em(Eixo::Y), mm(60.0));
    let posicoes: Vec<Medida> = p
        .ferragens_do_movel(id(MOVEL))
        .filter(|(_, f)| f.chave().is_some_and(|k| k.tipo == TipoFerragem::Suporte))
        .map(|(_, f)| f.posicao)
        .collect();
    assert_eq!(posicoes.len(), 4);
    for y in &posicoes {
        assert!(
            *y >= mm(68.0) && *y <= b.max_em(Eixo::Y),
            "suporte em {y}, prateleira {b:?}"
        );
    }
    let achados = verificar(&p);
    assert_eq!(
        conta(&achados, Codigo::SuporteForaDaPrateleira),
        0,
        "{}",
        texto(&achados)
    );
}

/// Suporte reposicionado fora da prateleira: CH025.
#[test]
fn ch025_suporte_fora_da_prateleira() {
    let (p0, _, _) = gerar_proj(balcao(), vec![]);
    let k = chaves_do_tipo(&p0, TipoFerragem::Suporte)
        .into_iter()
        .next()
        .expect("suporte");
    // A prateleira começa em y = 20; o suporte a 5 da frente da caixa fica fora dela.
    let (p, _, _) = gerar_proj(
        balcao(),
        vec![Ajuste {
            alvo: Alvo::Ferragem(k),
            mudanca: Mudanca::Reposicionar(mm(5.0)),
        }],
    );
    let achados = verificar(&p);
    assert_eq!(
        conta(&achados, Codigo::SuporteForaDaPrateleira),
        1,
        "{}",
        texto(&achados)
    );
}

/// A folga da prateleira até o fundo (`FolgasPrateleira::fundo`) vale (achado 14).
#[test]
fn folga_da_prateleira_ate_o_fundo_vale() {
    let base = gerar_simples(&balcao(), &[]);
    let mut r = balcao();
    r.padrao.prateleira.fundo = mm(10.0);
    let g = gerar_simples(&r, &[]);
    assert_eq!(
        chapa(&base, Papel::PrateleiraRegulavel, 0).largura - mm(10.0),
        chapa(&g, Papel::PrateleiraRegulavel, 0).largura
    );
}

// ---------- achado 7: haste do minifix no meio da chapa que chega ----------

/// A base deslocada 5 mm para baixo (ajuste de chapa) fica com só 10 mm da espessura dentro
/// da altura das laterais; a haste do minifix continua no meio da espessura da base, a 7,5 de
/// cada face (antes: no meio da faixa comum às duas chapas, a 5 mm).
#[test]
fn haste_do_minifix_no_meio_da_chapa_que_chega() {
    let base_chave = Chave::nova(0, Papel::Base, 0);
    let ajuste = Ajuste {
        alvo: Alvo::Chapa(base_chave),
        mudanca: Mudanca::Deslocar {
            dx: Medida::ZERO,
            dy: Medida::ZERO,
            dz: mm(-5.0),
        },
    };
    let g = gerar_simples(&balcao(), &[ajuste]);
    let base = chapa(&g, Papel::Base, 0);
    let hastes: Vec<Medida> = base
        .usinagens
        .iter()
        .filter_map(|u| match u {
            Usinagem::Furo {
                face, y, diametro, ..
            } if matches!(face, Face::L1 | Face::L2) && *diametro == mm(8.0) => Some(*y),
            _ => None,
        })
        .collect();
    assert!(!hastes.is_empty());
    for y in hastes {
        assert_eq!(y, mm(7.5));
    }
}

// ---------- achado 8: medidas em décimos de milímetro ----------

/// Folga entre portas de 2,5 no padrão: todas as medidas continuam múltiplas de 0,1 mm, e as
/// frentes mais as folgas fecham a medida.
#[test]
fn folga_impar_entre_portas_mantem_o_decimo() {
    let mut r = exemplo_especificacao();
    r.padrao.folgas.entre_portas = mm(2.5);
    let g = gerar_simples(&r, &[]);
    for c in &g.chapas {
        let ch = &c.chapa;
        for m in [ch.comprimento, ch.largura, ch.espessura] {
            assert_eq!(m.um() % 100, 0, "{} {m}", ch.chave().expect("chave"));
        }
        let b = caixa_envolvente(ch).expect("caixa");
        for e in Eixo::TODOS {
            assert_eq!(
                b.min_em(e).um() % 100,
                0,
                "{} {b:?}",
                ch.chave().expect("chave")
            );
        }
    }
    // Duas folgas entre as frentes de gaveta, uma entre as portas: as frentes não se tocam.
    let p0 = caixa_envolvente(chapa(&g, Papel::Porta, 0)).expect("caixa");
    let p1 = caixa_envolvente(chapa(&g, Papel::Porta, 1)).expect("caixa");
    let folga = p1.min_em(Eixo::X) - p0.max_em(Eixo::X);
    assert!(folga >= mm(2.4) && folga <= mm(2.6), "{folga}");
    let f: Vec<_> = (0..3)
        .map(|i| caixa_envolvente(chapa(&g, Papel::FrenteGaveta, i)).expect("caixa"))
        .collect();
    let soma = f.iter().fold(Medida::ZERO, |a, b| a + b.extensao(Eixo::Z))
        + (f[0].min_em(Eixo::Z) - f[1].max_em(Eixo::Z))
        + (f[1].min_em(Eixo::Z) - f[2].max_em(Eixo::Z));
    assert_eq!(soma, f[0].max_em(Eixo::Z) - f[2].min_em(Eixo::Z));
}

// ---------- achado 9: receitas em conflito ----------

/// Frente que cobre a raiz enquanto um filho tem gaveteiro: a porta não é gerada (pendência)
/// e a verificação acusa CH024.
#[test]
fn frente_da_raiz_sobre_gaveteiro_do_filho() {
    let mut r = exemplo_especificacao();
    r.trechos[0].frentes[0].cobre = vec![0];
    let (p, pend, _) = gerar_proj(r, vec![]);
    assert!(
        tem_pendencia(&pend, CodigoPendencia::ReceitaEmConflito),
        "{pend:?}"
    );
    assert!(
        !p.chapas_do_movel(id(MOVEL))
            .any(|(_, c)| c.papel == Papel::Porta)
    );
    let frentes: Vec<_> = p
        .chapas_do_movel(id(MOVEL))
        .filter(|(_, c)| matches!(c.papel, Papel::Porta | Papel::FrenteGaveta))
        .map(|(_, c)| caixa_envolvente(c).expect("caixa"))
        .collect();
    for (i, a) in frentes.iter().enumerate() {
        for b in &frentes[i + 1..] {
            assert!(!a.se_atravessam(b));
        }
    }
    let achados = verificar(&p);
    assert_eq!(
        conta(&achados, Codigo::ReceitaComConflito),
        1,
        "{}",
        texto(&achados)
    );
}

/// Gaveteiro e prateleira regulável no mesmo vão livre: a prateleira não é gerada.
#[test]
fn gaveteiro_e_prateleira_no_mesmo_vao() {
    let mut r = balcao();
    r.trechos[0].interior.conteudo = Conteudo::Livre(vec![
        Item::Gaveteiro {
            no: 3,
            frentes: vec![Tamanho::Proporcao(1), Tamanho::Proporcao(1)],
            corredica: id(CORREDICA),
            puxador: None,
            construcao: Default::default(),
        },
        Item::PrateleirasRegulaveis {
            no: 1,
            quantidade: 2,
            recuo: mm(20.0),
        },
    ]);
    r.trechos[0].frentes.clear();
    r.proximo_no = 4;
    let (p, pend, _) = gerar_proj(r, vec![]);
    assert!(
        tem_pendencia(&pend, CodigoPendencia::ReceitaEmConflito),
        "{pend:?}"
    );
    assert!(
        !p.chapas_do_movel(id(MOVEL))
            .any(|(_, c)| c.papel == Papel::PrateleiraRegulavel)
    );
    let achados = verificar(&p);
    assert_eq!(
        conta(&achados, Codigo::ReceitaComConflito),
        1,
        "{}",
        texto(&achados)
    );
    assert_eq!(
        conta(&achados, Codigo::ChapasSeAtravessam),
        0,
        "{}",
        texto(&achados)
    );
}

/// Duas frentes sobre o mesmo vão: a segunda não é gerada.
#[test]
fn duas_frentes_sobre_o_mesmo_vao() {
    let mut r = balcao();
    let mut outra = r.trechos[0].frentes[0].clone();
    outra.no = r.proximo_no;
    r.proximo_no += 1;
    r.trechos[0].frentes.push(outra);
    let (p, pend, _) = gerar_proj(r, vec![]);
    assert!(
        tem_pendencia(&pend, CodigoPendencia::ReceitaEmConflito),
        "{pend:?}"
    );
    let portas = p
        .chapas_do_movel(id(MOVEL))
        .filter(|(_, c)| c.papel == Papel::Porta)
        .count();
    assert_eq!(portas, 2);
    let achados = verificar(&p);
    assert_eq!(
        conta(&achados, Codigo::ReceitaComConflito),
        1,
        "{}",
        texto(&achados)
    );
}

/// Frente de uma receita sobre o vão 1 (o do gaveteiro do exemplo da especificação).
fn frente_sobre_o_gaveteiro(
    r: &mut Receita,
    tipo: TipoFrente,
    sobreposicao: Sobreposicao,
    puxador: bool,
) {
    r.trechos[0].frentes.push(Frente {
        ligacao: None,
        no: r.proximo_no,
        cobre: vec![1],
        tipo,
        sobreposicao,
        dobradica: match sobreposicao {
            Sobreposicao::Total => Some(id(DOBRADICA)),
            Sobreposicao::Meia => Some(id(DOBRADICA_MEIA)),
            Sobreposicao::Embutida => Some(id(DOBRADICA_EMBUTIDA)),
        },
        puxador: puxador.then(|| id(PUXADOR)),
        pistao: None,
        correr: None,
    });
    r.proximo_no += 1;
}

/// Caixas das frentes de gaveta e das portas do móvel.
fn caixas_de_frente(p: &Projeto) -> Vec<(Papel, chapas::geometria::Aabb)> {
    p.chapas_do_movel(id(MOVEL))
        .filter(|(_, c)| matches!(c.papel, Papel::Porta | Papel::FrenteGaveta))
        .map(|(_, c)| (c.papel.clone(), caixa_envolvente(c).expect("caixa")))
        .collect()
}

/// Vão aberto (`Aberto`, sem peça) e porta sobre o mesmo gaveteiro. O vão aberto não é frente
/// (conflitos.rs: não entra nas contas), então quem cobre exatamente o vão do gaveteiro é a
/// porta: ela não vira peça, empresta a sobreposição às frentes de gaveta, e nada se
/// atravessa. Antes, o motor deixava o vão aberto ficar com o empréstimo e gerava a porta por
/// cima das frentes de gaveta (a mesma caixa, `FrenteGaveta atravessa Porta`).
#[test]
fn vao_aberto_e_porta_sobre_o_mesmo_gaveteiro() {
    let mut r = exemplo_especificacao();
    frente_sobre_o_gaveteiro(&mut r, TipoFrente::Aberto, Sobreposicao::Total, false);
    frente_sobre_o_gaveteiro(
        &mut r,
        TipoFrente::Porta {
            lado: LadoPorta::Esquerda,
        },
        Sobreposicao::Meia,
        false,
    );
    let (p, pend, _) = gerar_proj(r.clone(), vec![]);
    assert!(pend.is_empty(), "{pend:?}");
    let frentes = caixas_de_frente(&p);
    // Só as duas portas do par do vão 2 (nó 5); nenhuma porta sobre o gaveteiro.
    assert_eq!(
        frentes.iter().filter(|(k, _)| *k == Papel::Porta).count(),
        2,
        "{frentes:?}"
    );
    assert_eq!(
        frentes
            .iter()
            .filter(|(k, _)| *k == Papel::FrenteGaveta)
            .count(),
        3
    );
    for (i, (_, a)) in frentes.iter().enumerate() {
        for (_, b) in &frentes[i + 1..] {
            assert!(!a.se_atravessam(b), "{a:?} {b:?}");
        }
    }
    // A sobreposição emprestada é a da porta (meia), não a do vão aberto (total): as frentes
    // de gaveta saem como se só a porta existisse.
    let mut so_a_porta = exemplo_especificacao();
    frente_sobre_o_gaveteiro(
        &mut so_a_porta,
        TipoFrente::Porta {
            lado: LadoPorta::Esquerda,
        },
        Sobreposicao::Meia,
        false,
    );
    let (p2, pend2, _) = gerar_proj(so_a_porta, vec![]);
    assert!(pend2.is_empty(), "{pend2:?}");
    assert_eq!(caixas_de_frente(&p2), caixas_de_frente(&p));
    let achados = verificar(&p);
    assert_eq!(
        conta(&achados, Codigo::ChapasSeAtravessam),
        0,
        "{}",
        texto(&achados)
    );
    assert_eq!(
        conta(&achados, Codigo::ReceitaComConflito),
        0,
        "{}",
        texto(&achados)
    );
}

/// Duas portas sobre o mesmo gaveteiro: a primeira empresta a sobreposição, a segunda é o
/// conflito de "duas frentes sobre o mesmo vão" (pendência e CH024) e não vira peça.
#[test]
fn duas_portas_sobre_o_mesmo_gaveteiro() {
    let mut r = exemplo_especificacao();
    for _ in 0..2 {
        frente_sobre_o_gaveteiro(
            &mut r,
            TipoFrente::Porta {
                lado: LadoPorta::Esquerda,
            },
            Sobreposicao::Total,
            false,
        );
    }
    let (p, pend, _) = gerar_proj(r, vec![]);
    assert!(
        tem_pendencia(&pend, CodigoPendencia::ReceitaEmConflito),
        "{pend:?}"
    );
    let frentes = caixas_de_frente(&p);
    // Só as duas portas do par do vão 2 (nó 5); nenhuma porta sobre o gaveteiro.
    assert_eq!(
        frentes.iter().filter(|(k, _)| *k == Papel::Porta).count(),
        2,
        "{frentes:?}"
    );
    let achados = verificar(&p);
    assert_eq!(
        conta(&achados, Codigo::ReceitaComConflito),
        1,
        "{}",
        texto(&achados)
    );
    assert_eq!(
        conta(&achados, Codigo::ChapasSeAtravessam),
        0,
        "{}",
        texto(&achados)
    );
}

// ---------- achado 10: puxador do gaveteiro ----------

/// Gaveteiro com puxador: cada frente de gaveta tem os furos dele (antes: o gaveteiro não
/// tinha onde indicar o puxador, e as frentes saíam sem furo).
#[test]
fn gaveteiro_com_puxador_fura_as_frentes() {
    let mut r = exemplo_especificacao();
    if let Conteudo::Dividido { partes, .. } = &mut r.trechos[0].interior.conteudo
        && let Conteudo::Livre(itens) = &mut partes[0].vao.conteudo
        && let Some(Item::Gaveteiro { puxador, .. }) = itens.first_mut()
    {
        *puxador = Some(id(PUXADOR));
    }
    let g = gerar_simples(&r, &[]);
    for i in 0..3 {
        let f = chapa(&g, Papel::FrenteGaveta, i);
        let furos = f
            .usinagens
            .iter()
            .filter(|u| matches!(u, Usinagem::Furo { diametro, .. } if *diametro == mm(5.0)))
            .count();
        assert_eq!(furos, 2, "frente de gaveta {i}");
    }
}

// ---------- achado 11: altura máxima do puxador ----------

/// Torre: o centro do puxador da porta fica a 1000 mm do chão (antes: perto do topo, a
/// quase 2 m).
#[test]
fn puxador_da_torre_na_altura_maxima() {
    let g = gerar_simples(&torre(), &[]);
    let porta = chapa(&g, Papel::Porta, 0);
    let base_da_porta = caixa_envolvente(porta).expect("caixa").min_em(Eixo::Z);
    let puxador = g
        .ferragens
        .iter()
        .find(|f| {
            f.ferragem
                .chave()
                .is_some_and(|k| k.tipo == TipoFerragem::Puxador)
        })
        .expect("puxador");
    assert_eq!(base_da_porta + puxador.ferragem.posicao, mm(1000.0));
    // Sem limite no padrão, volta para perto do topo.
    let mut r = torre();
    r.padrao.puxador.altura_maxima_porta = None;
    let g = gerar_simples(&r, &[]);
    let puxador = g
        .ferragens
        .iter()
        .find(|f| {
            f.ferragem
                .chave()
                .is_some_and(|k| k.tipo == TipoFerragem::Puxador)
        })
        .expect("puxador");
    assert!(base_da_porta + puxador.ferragem.posicao > mm(1900.0));
}

// ---------- achado 12: troca de item e regra que falha ----------

fn minifix_base_esq(indice: u16) -> ChaveFerragem {
    ChaveFerragem::juncao(
        TipoFerragem::Minifix,
        Chave::nova(0, Papel::LateralEsquerda, 0),
        Chave::nova(0, Papel::Base, 0),
        indice,
    )
}

/// Trocar o minifix por um suporte de prateleira (outro modelo de regra) é recusado: a
/// ferragem fica com o item de antes e com os furos dele.
#[test]
fn trocar_item_para_outro_modelo_e_recusado() {
    let (p, pend, _) = gerar_proj(
        balcao(),
        vec![Ajuste {
            alvo: Alvo::Ferragem(minifix_base_esq(0)),
            mudanca: Mudanca::TrocarItem(id(SUPORTE)),
        }],
    );
    assert!(
        tem_pendencia(&pend, CodigoPendencia::AjusteIgnorado),
        "{pend:?}"
    );
    let (fid, f) = p
        .ferragens_do_movel(id(MOVEL))
        .find(|(_, f)| f.chave() == Some(&minifix_base_esq(0)))
        .expect("minifix");
    assert_eq!(f.item, id(MINIFIX));
    let furos = p
        .chapas_do_movel(id(MOVEL))
        .flat_map(|(_, c)| c.usinagens.iter())
        .filter(|u| u.origem() == OrigemUsinagem::Ferragem(fid))
        .count();
    assert_eq!(furos, 3);
    assert!(!verificar(&p).iter().any(|a| a.nivel == Nivel::Erro));
}

/// Item de minifix cuja regra não serve à espessura da caixa: a ferragem não é gravada (não
/// sai ferragem sem furo), o motor relata e a verificação acusa CH023.
#[test]
fn regra_que_falha_nao_grava_a_ferragem() {
    let (p, pend, _) = gerar_proj_com(balcao(), vec![], |tx| {
        tx.alterar(id::<ItemFerragem>(MINIFIX), |it| {
            if let RegraFuracao::Minifix(r) = &mut it.regra {
                // Todas as linhas pedem 20 mm a mais de espessura: nenhuma serve à caixa de 15.
                for linha in &mut r.profundidade_tambor {
                    linha.espessura_minima += mm(20.0);
                }
            }
        })
        .map(drop)
    });
    assert!(
        tem_pendencia(&pend, CodigoPendencia::FerragemNaoAplicada)
            || tem_pendencia(&pend, CodigoPendencia::RegraErrada),
        "{pend:?}"
    );
    assert!(chaves_do_tipo(&p, TipoFerragem::Minifix).is_empty());
    let achados = verificar(&p);
    assert!(
        conta(&achados, Codigo::FerragemPrevistaAusente) >= 1,
        "{}",
        texto(&achados)
    );
}

// ---------- achado 13: órfãos depois dos ajustes de chapa ----------

fn base_rasa() -> Ajuste {
    Ajuste {
        alvo: Alvo::Chapa(Chave::nova(0, Papel::Base, 0)),
        mudanca: Mudanca::Medida {
            campo: Campo::Largura,
            valor: Valor::Fixar(mm(380.0)),
        },
    }
}

/// A base mais rasa (380) fica com 2 minifix em vez de 3 na junção: o ajuste no terceiro não
/// tem alvo e é órfão, no motor e no CH017 (antes: nem aplicado, nem órfão).
#[test]
fn ajuste_de_ferragem_sem_alvo_depois_do_ajuste_de_chapa_e_orfao() {
    let ajustes = vec![
        base_rasa(),
        Ajuste {
            alvo: Alvo::Ferragem(minifix_base_esq(2)),
            mudanca: Mudanca::Reposicionar(mm(300.0)),
        },
    ];
    let (p, _, orfaos) = gerar_proj(balcao(), ajustes);
    assert!(
        !chaves_do_tipo(&p, TipoFerragem::Minifix).contains(&minifix_base_esq(2)),
        "o terceiro minifix não existe mais"
    );
    assert_eq!(orfaos, vec![1]);
    let achados = verificar(&p);
    assert_eq!(
        conta(&achados, Codigo::AjusteOrfao),
        1,
        "{}",
        texto(&achados)
    );
}

/// O caso inverso: ajuste numa ferragem de uma chapa suprimida não é órfão (o alvo some por
/// outro ajuste do móvel e volta se a chapa voltar).
#[test]
fn ajuste_de_ferragem_de_chapa_suprimida_nao_e_orfao() {
    let ajustes = vec![
        Ajuste {
            alvo: Alvo::Chapa(Chave::nova(0, Papel::Base, 0)),
            mudanca: Mudanca::Suprimir,
        },
        Ajuste {
            alvo: Alvo::Ferragem(minifix_base_esq(0)),
            mudanca: Mudanca::Reposicionar(mm(60.0)),
        },
    ];
    let (p, _, orfaos) = gerar_proj(balcao(), ajustes);
    assert!(orfaos.is_empty(), "{orfaos:?}");
    assert_eq!(conta(&verificar(&p), Codigo::AjusteOrfao), 0);
}

// ---------- achado 14: regras de fita do padrão ----------

/// `RegraFita.rodape` e `RegraFita.pecas_gaveta` valem (antes: constantes no código).
#[test]
fn fita_do_rodape_e_das_pecas_de_gaveta_vem_do_padrao() {
    let conta_fitas = |c: &Chapa| {
        [c.fitas.c1, c.fitas.c2, c.fitas.l1, c.fitas.l2]
            .iter()
            .filter(|f| f.is_some())
            .count()
    };
    let g = gerar_simples(&exemplo_especificacao(), &[]);
    assert_eq!(conta_fitas(chapa(&g, Papel::Rodape, 0)), 3);
    assert_eq!(conta_fitas(chapa(&g, Papel::LateralGaveta, 0)), 1);

    let mut r = exemplo_especificacao();
    r.padrao.fita.rodape = BordasDePainel::Nenhuma;
    r.padrao.fita.pecas_gaveta = BordasDePainel::Todas;
    let g = gerar_simples(&r, &[]);
    assert_eq!(conta_fitas(chapa(&g, Papel::Rodape, 0)), 0);
    for papel in [
        Papel::LateralGaveta,
        Papel::ContrafrenteGaveta,
        Papel::TraseiraGaveta,
    ] {
        assert_eq!(conta_fitas(chapa(&g, papel.clone(), 0)), 4, "{papel:?}");
    }
}

// ---------- achado 16: CH008 ----------

/// Gaveteiro atrás de frente embutida: a profundidade interna desconta a espessura da frente.
/// O motor escolhe a corrediça que cabe; a corrediça gravada mais longa é CH008.
#[test]
fn ch008_desconta_a_frente_embutida() {
    let mut r = exemplo_especificacao();
    r.trechos[0].caixa.profundidade = mm(550.0);
    // Frente embutida que cobre exatamente o vão do gaveteiro (empresta a sobreposição).
    r.trechos[0].frentes.push(Frente {
        ligacao: None,
        no: r.proximo_no,
        cobre: vec![1],
        tipo: TipoFrente::Fixa,
        sobreposicao: Sobreposicao::Embutida,
        dobradica: None,
        puxador: None,
        pistao: None,
        correr: None,
    });
    r.proximo_no += 1;
    let (mut p, pend, _) = gerar_proj(r, vec![]);
    assert!(pend.is_empty(), "{pend:?}");
    // Interna: 550 − (recuo do fundo + 6) − 18; com 500 não cabe mais folga, o motor escolhe
    // 500 se couber, senão menos. Força 500 e confere a conta.
    let ids: Vec<Id<FerragemAplicada>> = p
        .ferragens_do_movel(id(MOVEL))
        .filter(|(_, f)| f.chave().is_some_and(|k| k.tipo == TipoFerragem::Corredica))
        .map(|(i, _)| i)
        .collect();
    assert!(
        !verificar(&p)
            .iter()
            .any(|a| a.codigo == Codigo::CorredicaMaisCompridaQueAProfundidade)
    );
    p.transacao("longa", |tx| {
        tx.alterar(ids[0], |f| f.comprimento_nominal = Some(mm(550.0)))
            .map(drop)
    })
    .expect("alterar");
    let achados = verificar(&p);
    let a: Vec<_> = achados
        .iter()
        .filter(|a| a.codigo == Codigo::CorredicaMaisCompridaQueAProfundidade)
        .collect();
    assert_eq!(a.len(), 1, "{}", texto(&achados));
    assert!(
        a[0].mensagem.contains("frente embutida"),
        "{}",
        a[0].mensagem
    );
}

/// Profundidade em que a corrediça de 500 só não cabe por causa da frente embutida: sem a
/// frente, 500; com ela, 450; e o CH008 concorda com o motor nos dois casos.
#[test]
fn ch008_frente_embutida_muda_a_corredica() {
    let nominal = |embutida: bool| {
        let mut r = exemplo_especificacao();
        // Interna sem frente: 545 − 24,2 (fundo) = 520,8, menos a folga traseira de 10 da
        // regra: cabe 500. Com a frente de 18: 502,8 − 10 = 492,8: cabe 450.
        r.trechos[0].caixa.profundidade = mm(545.0);
        if embutida {
            r.trechos[0].frentes.push(Frente {
                ligacao: None,
                no: r.proximo_no,
                cobre: vec![1],
                tipo: TipoFrente::Fixa,
                sobreposicao: Sobreposicao::Embutida,
                dobradica: None,
                puxador: None,
                pistao: None,
                correr: None,
            });
            r.proximo_no += 1;
        }
        let (p, _, _) = gerar_proj(r, vec![]);
        let n = p
            .ferragens_do_movel(id(MOVEL))
            .find(|(_, f)| f.chave().is_some_and(|k| k.tipo == TipoFerragem::Corredica))
            .and_then(|(_, f)| f.comprimento_nominal);
        let achados = verificar(&p);
        assert_eq!(
            conta(&achados, Codigo::CorredicaMaisCompridaQueAProfundidade),
            0,
            "{}",
            texto(&achados)
        );
        n
    };
    assert_eq!(nominal(false), Some(mm(500.0)));
    assert_eq!(nominal(true), Some(mm(450.0)));
}

/// Nominal gravado que a regra não oferece (fora do passo): CH008.
#[test]
fn ch008_nominal_que_a_regra_nao_oferece() {
    let (mut p, _, _) = gerar_proj(exemplo_especificacao(), vec![]);
    let i = p
        .ferragens_do_movel(id(MOVEL))
        .find(|(_, f)| f.chave().is_some_and(|k| k.tipo == TipoFerragem::Corredica))
        .map(|(i, _)| i)
        .expect("corrediça");
    p.transacao("fora do passo", |tx| {
        tx.alterar(i, |f| f.comprimento_nominal = Some(mm(437.0)))
            .map(drop)
    })
    .expect("alterar");
    let achados = verificar(&p);
    assert_eq!(
        conta(&achados, Codigo::CorredicaMaisCompridaQueAProfundidade),
        1,
        "{}",
        texto(&achados)
    );
}

/// Trocar a corrediça por outra de outra faixa recalcula o nominal pela regra nova (antes:
/// ficava o nominal do item velho).
#[test]
fn trocar_corredica_recalcula_o_nominal() {
    let (p0, _, _) = gerar_proj(exemplo_especificacao(), vec![]);
    let k = chaves_do_tipo(&p0, TipoFerragem::Corredica)
        .into_iter()
        .next()
        .expect("corrediça");
    const CURTA: u128 = 0x500;
    let (p, pend, _) = gerar_proj_com(
        exemplo_especificacao(),
        vec![Ajuste {
            alvo: Alvo::Ferragem(k.clone()),
            mudanca: Mudanca::TrocarItem(id(CURTA)),
        }],
        |tx| {
            let mut curta = item("corrediça curta", RegraFuracao::corredica_telescopica());
            if let RegraFuracao::CorredicaTelescopica(r) = &mut curta.regra {
                r.comprimento_maximo = mm(400.0);
            }
            tx.inserir_com_id(id::<ItemFerragem>(CURTA), curta)
                .map(drop)
        },
    );
    let f = p
        .ferragens_do_movel(id(MOVEL))
        .find(|(_, f)| f.chave() == Some(&k))
        .map(|(_, f)| f)
        .expect("corrediça");
    assert_eq!(f.item, id(CURTA));
    assert_eq!(f.comprimento_nominal, Some(mm(400.0)));
    assert!(
        tem_pendencia(&pend, CodigoPendencia::CorredicaNaoCabe),
        "{pend:?}"
    );
    let achados = verificar(&p);
    assert_eq!(
        conta(&achados, Codigo::CorredicaMaisCompridaQueAProfundidade),
        0,
        "{}",
        texto(&achados)
    );
}

// ---------- achado 17: móveis afetados ----------
// (Em `verificacao_afetados.rs`: `item_de_ferragem_alterado_afeta_os_moveis_que_o_usam`.)

// ---------- achado 20: divisões inválidas ----------

/// Vão dividido em zero partes: pendência (antes: nada, e o vão sumia em silêncio).
#[test]
fn dividido_sem_partes_e_pendencia() {
    let mut r = balcao();
    r.trechos[0].interior.conteudo = Conteudo::Dividido {
        sentido: Sentido::Vertical,
        partes: vec![],
    };
    r.trechos[0].frentes.clear();
    let g = gerar_simples(&r, &[]);
    assert!(
        tem_pendencia(&g.pendencias, CodigoPendencia::DivisaoInvalida),
        "{:?}",
        g.pendencias
    );
}

/// Partes todas fixas que não somam o vão: pendência.
#[test]
fn partes_fixas_que_nao_somam_o_vao_sao_pendencia() {
    let mut r = balcao();
    r.trechos[0].interior.conteudo = Conteudo::Dividido {
        sentido: Sentido::Vertical,
        partes: vec![
            Parte::nova(
                Tamanho::Fixo(mm(200.0)),
                Vao {
                    no: 3,
                    conteudo: Conteudo::Livre(vec![]),
                },
            ),
            Parte::nova(
                Tamanho::Fixo(mm(200.0)),
                Vao {
                    no: 4,
                    conteudo: Conteudo::Livre(vec![]),
                },
            ),
        ],
    };
    r.trechos[0].frentes.clear();
    r.proximo_no = 5;
    let g = gerar_simples(&r, &[]);
    assert!(
        tem_pendencia(&g.pendencias, CodigoPendencia::DivisaoInvalida),
        "{:?}",
        g.pendencias
    );
}

// ---------- achado 21: comprimento nominal direto ----------

/// Incremento de 1 µm numa faixa de quase 2 km (medidas que o cadastro aceita): a conta
/// direta responde na hora e certo (antes: um laço passo a passo, até 2 bilhões de voltas).
#[test]
fn comprimento_nominal_com_incremento_minimo() {
    let mut r = match RegraFuracao::corredica_telescopica() {
        RegraFuracao::CorredicaTelescopica(r) => r,
        _ => unreachable!(),
    };
    r.comprimento_minimo = mm(250.0);
    r.comprimento_maximo = Medida::de_um(2_000_000_000);
    r.incremento = Medida::de_um(1);
    let inicio = std::time::Instant::now();
    // Cabe 1 500 000 mm − 10 (folga traseira).
    assert_eq!(
        chapas::regras::comprimento_nominal(&r, Medida::de_um(1_500_000_000)),
        Some(Medida::de_um(1_500_000_000 - 10_000))
    );
    assert!(inicio.elapsed() < std::time::Duration::from_millis(500));
    // Cabe 546,37 − 10 = 536,37; com passo de 0,1 a partir de 250: 536,3.
    r.incremento = mm(0.1);
    assert_eq!(
        chapas::regras::comprimento_nominal(&r, mm(546.37)),
        Some(mm(536.3))
    );
    assert_eq!(chapas::regras::comprimento_nominal(&r, mm(259.9)), None);
}

// ---------- achado novo (gerador rico): prateleiras fixas que se cruzam ----------

/// Duas prateleiras fixas no mesmo vão com alturas a menos de uma espessura uma da outra: a
/// segunda vira pendência em vez de sair dentro da primeira (achado pelo gerador rico).
#[test]
fn prateleiras_fixas_que_se_cruzam_sao_pendencia() {
    let mut r = balcao();
    r.trechos[0].interior.conteudo = Conteudo::Livre(vec![
        Item::PrateleiraFixa {
            no: 1,
            altura: Tamanho::Fixo(mm(300.0)),
        },
        Item::PrateleiraFixa {
            no: 3,
            altura: Tamanho::Fixo(mm(310.0)),
        },
    ]);
    r.proximo_no = r.proximo_no.max(4);
    let g = gerar_simples(&r, &[]);
    assert!(
        tem_pendencia(&g.pendencias, CodigoPendencia::MedidaImpossivel),
        "{:?}",
        g.pendencias
    );
    let fixas = g
        .chapas
        .iter()
        .filter(|c| c.chapa.papel == Papel::PrateleiraFixa)
        .count();
    assert_eq!(fixas, 1);
}

/// As mensagens da prateleira fixa falam do número que a pessoa digita: o vão livre embaixo
/// (face de cima menos a espessura da própria prateleira menos o piso do vão), e não a face
/// de cima.
#[test]
fn mensagens_da_prateleira_fixa_falam_do_vao_livre_embaixo() {
    let mensagens = |altura_a: f64, altura_b: f64| {
        let mut r = balcao();
        r.trechos[0].interior.conteudo = Conteudo::Livre(vec![
            Item::PrateleiraFixa {
                no: 1,
                altura: Tamanho::Fixo(mm(altura_a)),
            },
            Item::PrateleiraFixa {
                no: 3,
                altura: Tamanho::Fixo(mm(altura_b)),
            },
        ]);
        r.proximo_no = r.proximo_no.max(4);
        let g = gerar_simples(&r, &[]);
        g.pendencias
            .iter()
            .map(|p| p.mensagem.clone())
            .collect::<Vec<_>>()
    };
    // Faces de cima a 300 e a 310 do piso: com a espessura de 15 mm, os vãos livres embaixo
    // são 285 e 295; a segunda cruza a primeira.
    let cruza = mensagens(300.0, 310.0);
    assert_eq!(cruza.len(), 1, "{cruza:?}");
    assert!(
        cruza[0].contains("vão livre de 295 mm embaixo"),
        "{}",
        cruza[0]
    );
    // Acima do topo do vão: o número também é o vão livre embaixo.
    let longe = mensagens(300.0, 100_000.0);
    assert_eq!(longe.len(), 1, "{longe:?}");
    assert!(
        longe[0].contains("vão livre de 99985 mm embaixo"),
        "{}",
        longe[0]
    );
}

/// Semente `451087a2…` de `propriedades.proptest-regressions`: largura de 440,1 mm com caixa
/// de 15 mm e divisão vertical `[Proporcao(1), Fixo(374,4), Proporcao(3)]` deixam o primeiro
/// vão com 1,4 mm. Ali há um gaveteiro de 1 gaveta, e a porta esquerda embutida sobre o vão
/// empresta a sobreposição embutida ao gaveteiro. As bordas da frente da gaveta saíam
/// invertidas (x 16,5 a 14,9), a faixa era posta em ordem em silêncio e a lateral esquerda
/// atravessava a frente da gaveta.
#[test]
fn gaveteiro_em_vao_estreito_com_frente_embutida_e_pendencia() {
    use comum::receitas::{ItemGen, ReceitaGen, montar};

    let g = ReceitaGen {
        largura: 4401,
        altura: 3000,
        profundidade: 2800,
        caixa18: false,
        tampo: 0,
        base: 0,
        divisao: Some((
            true,
            vec![
                Tamanho::Proporcao(1),
                Tamanho::Fixo(mm(374.4)),
                Tamanho::Proporcao(3),
            ],
        )),
        itens: vec![ItemGen::Gaveteiro(1), ItemGen::Nada, ItemGen::Nada],
        frente: 0,
        sobreposicao: 0,
        por_parte: Some(vec![(1, 2), (0, 0), (0, 0)]),
    };
    let r = montar(&g);
    // O nó do gaveteiro, lido da receita (a numeração é do gerador).
    let no_gaveteiro = match &r.trechos[0].interior.conteudo {
        Conteudo::Dividido { partes, .. } => match &partes[0].vao.conteudo {
            Conteudo::Livre(itens) => match itens.as_slice() {
                [Item::Gaveteiro { no, .. }] => *no,
                outros => panic!("esperava um gaveteiro: {outros:?}"),
            },
            outro => panic!("esperava vão livre: {outro:?}"),
        },
        outro => panic!("esperava vão dividido: {outro:?}"),
    };
    let ger = gerar_simples(&r, &[]);

    // Exatamente uma pendência MedidaImpossivel na chave da frente da gaveta, e é a da
    // conferência do gaveteiro (não a da frente fora do lugar, nem a da caixa).
    let chave = Chave::nova(no_gaveteiro, Papel::FrenteGaveta, 0);
    let da_chave: Vec<_> = ger
        .pendencias
        .iter()
        .filter(|p| {
            p.codigo == CodigoPendencia::MedidaImpossivel
                && p.alvo == Some(Alvo::Chapa(chave.clone()))
        })
        .collect();
    assert_eq!(da_chave.len(), 1, "{:?}", ger.pendencias);
    assert!(
        da_chave[0].mensagem.contains("frentes do gaveteiro"),
        "{}",
        da_chave[0].mensagem
    );

    // No projeto, a peça que não saiu vira erro `CH026` e o móvel não exporta.
    let mut p = projeto_com(Some(r.clone()));
    recalcular_movel(&mut p, id(MOVEL), &mut IdsSequenciais::novo(INICIO_IDS)).expect("recalcula");
    let achados = verificar(&p);
    let ch026 = achados
        .iter()
        .find(|a| a.codigo == Codigo::ReceitaNaoGerada)
        .unwrap_or_else(|| panic!("sem CH026: {achados:?}"));
    assert_eq!(ch026.nivel, Nivel::Erro);

    // Nada do gaveteiro: nem frente, nem caixa, nem corrediça, nem puxador.
    let papeis_de_gaveta = [
        Papel::FrenteGaveta,
        Papel::FundoGaveta,
        Papel::LateralGaveta,
        Papel::ContrafrenteGaveta,
        Papel::TraseiraGaveta,
    ];
    let de_gaveta: Vec<_> = ger
        .chapas
        .iter()
        .filter(|c| papeis_de_gaveta.contains(&c.chapa.papel))
        .map(|c| c.chapa.papel.clone())
        .collect();
    assert!(
        de_gaveta.is_empty(),
        "peças de gaveta geradas: {de_gaveta:?}"
    );
    let ferragens: Vec<_> = ger
        .ferragens
        .iter()
        .filter_map(|f| f.ferragem.chave().map(|k| k.tipo))
        .filter(|t| matches!(t, TipoFerragem::Corredica | TipoFerragem::Puxador))
        .collect();
    assert!(ferragens.is_empty(), "ferragens geradas: {ferragens:?}");

    // Nenhum par de chapas se atravessa, exceto o fundo dentro do rasgo.
    let caixas: Vec<_> = ger
        .chapas
        .iter()
        .map(|c| {
            (
                c.chapa.papel.clone(),
                caixa_envolvente(&c.chapa).expect("caixa"),
            )
        })
        .collect();
    for (i, (pa, a)) in caixas.iter().enumerate() {
        for (pb, b) in &caixas[i + 1..] {
            if *pa == Papel::Fundo || *pb == Papel::Fundo {
                continue;
            }
            assert!(!a.se_atravessam(b), "{pa:?} atravessa {pb:?}: {a:?} {b:?}");
        }
    }
}
