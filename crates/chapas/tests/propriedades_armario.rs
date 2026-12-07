//! Propriedades do armário gerado com o gerador rico (achado 15 da revisão): invariantes de
//! medida e de furação que valem para qualquer receita, e a proporção de casos que o teste
//! "sem pendência, sem erro" de fato exercita.

mod comum;

use std::collections::{BTreeMap, BTreeSet};

use chapas::geometria::{Aabb, ChapaNoEspaco, Eixo, caixa_envolvente};
use chapas::regras::colisao::dentro_da_peca;
use chapas::verificacao::{Achado, Nivel};
use chapas::{
    CatalogoMapa, Entrada, Geracao, IdsSequenciais, chaves_previstas, gerar, recalcular_movel,
    verificar,
};
use comum::rica::{ReceitaRica, aplicar_tabela, montar_rica, receita_rica, resolver_ajustes};
use comum::*;
use modelo::*;
use proptest::prelude::*;
use proptest::test_runner::{Config, TestRunner};

const DECIMO: i32 = 100;

fn arredondar(m: Medida) -> Medida {
    chapas::medidas::arredondar(m)
}

fn catalogo_da(g: &ReceitaRica) -> CatalogoMapa {
    let mut cat = catalogo();
    for item in [DOBRADICA, DOBRADICA_EMBUTIDA] {
        if let Some(it) = cat.itens.get_mut(&id(item)) {
            aplicar_tabela(it, g.tabela);
        }
    }
    cat
}

fn gerar_com(r: &Receita, ajustes: &[Ajuste], cat: &CatalogoMapa) -> Geracao {
    let (vazio_c, vazio_f) = (BTreeMap::new(), BTreeMap::new());
    gerar(
        &Entrada {
            movel: id(MOVEL),
            receita: r,
            ajustes,
            catalogo: cat,
            chapas_existentes: &vazio_c,
            ferragens_existentes: &vazio_f,
        },
        &mut IdsSequenciais::novo(INICIO_IDS),
    )
    .expect("geração")
}

/// A receita, os ajustes do gerador e a geração.
fn montar_e_gerar(g: &ReceitaRica) -> (Receita, Vec<Ajuste>, CatalogoMapa, Geracao) {
    let r = montar_rica(g);
    let cat = catalogo_da(g);
    let sem = gerar_com(&r, &[], &cat);
    let chapas: Vec<Chave> = sem
        .chapas
        .iter()
        .filter_map(|c| c.chapa.chave().cloned())
        .collect();
    let ferragens: Vec<(ChaveFerragem, Medida)> = sem
        .ferragens
        .iter()
        .filter_map(|f| f.ferragem.chave().map(|k| (k.clone(), f.ferragem.posicao)))
        .collect();
    let ajustes = resolver_ajustes(g, &chapas, &ferragens);
    let ger = gerar_com(&r, &ajustes, &cat);
    (r, ajustes, cat, ger)
}

/// Os furos de uma ferragem numa chapa: face, centro no móvel e diâmetro.
fn furos_no_movel(
    ger: &Geracao,
    ferragem: Id<FerragemAplicada>,
    chapa: Id<Chapa>,
) -> Vec<(Face, [Medida; 3], Medida)> {
    let Some(c) = ger.chapas.iter().find(|c| c.id == chapa) else {
        return vec![];
    };
    let Ok(geo) = ChapaNoEspaco::de_chapa(&c.chapa) else {
        return vec![];
    };
    c.chapa
        .usinagens
        .iter()
        .filter_map(|u| match u {
            Usinagem::Furo {
                face,
                x,
                y,
                diametro,
                origem,
                ..
            } if *origem == OrigemUsinagem::Ferragem(ferragem) => {
                Some((*face, geo.ponto_da_face(*face, *x, *y), *diametro))
            }
            _ => None,
        })
        .collect()
}

const fn e_borda(f: Face) -> bool {
    matches!(f, Face::L1 | Face::L2 | Face::C1 | Face::C2)
}

fn caixa_da(ger: &Geracao, k: &Chave) -> Option<Aabb> {
    ger.chapas
        .iter()
        .find(|c| c.chapa.chave() == Some(k))
        .and_then(|c| caixa_envolvente(&c.chapa).ok())
}

fn caixas_do_papel(ger: &Geracao, no: u32, papel: &Papel) -> Vec<(u16, Aabb)> {
    let mut v: Vec<(u16, Aabb)> = ger
        .chapas
        .iter()
        .filter_map(|c| {
            let k = c.chapa.chave()?;
            (k.no == no && k.papel == *papel)
                .then(|| caixa_envolvente(&c.chapa).ok().map(|b| (k.indice, b)))
                .flatten()
        })
        .collect();
    v.sort_by_key(|(i, _)| *i);
    v
}

fn gaveteiros(v: &Vao, saida: &mut Vec<u32>) {
    match &v.conteudo {
        Conteudo::Livre(itens) => saida.extend(itens.iter().filter_map(|i| match i {
            Item::Gaveteiro { no, .. } => Some(*no),
            _ => None,
        })),
        Conteudo::Dividido { partes, .. } => {
            for p in partes {
                gaveteiros(&p.vao, saida);
            }
        }
    }
}

/// Confere as invariantes; `Err` com a explicação na primeira que falha.
fn conferir_invariantes(
    r: &Receita,
    ajustes: &[Ajuste],
    cat: &CatalogoMapa,
    ger: &Geracao,
) -> Result<(), TestCaseError> {
    // Determinismo.
    prop_assert_eq!(&gerar_com(r, ajustes, cat), ger);

    // Chaves únicas e previstas (com os ajustes do móvel).
    let prev = chaves_previstas(r, ajustes, cat).expect("previsão");
    let mut vistas = BTreeSet::new();
    for c in &ger.chapas {
        let k = c.chapa.chave().cloned().expect("chave");
        prop_assert!(prev.chapas.contains(&k), "chave não prevista {}", k);
        prop_assert!(vistas.insert(k.clone()), "chave repetida {}", k);
    }
    let mut vistas = BTreeSet::new();
    for f in &ger.ferragens {
        let k = f.ferragem.chave().cloned().expect("chave");
        prop_assert!(prev.ferragens.contains(&k), "ferragem não prevista {}", k);
        prop_assert!(vistas.insert(k.clone()), "ferragem repetida {}", k);
    }

    // Medidas positivas e em décimos; usinagens dentro da peça.
    for c in &ger.chapas {
        let ch = &c.chapa;
        for m in [ch.comprimento, ch.largura, ch.espessura] {
            prop_assert!(m > Medida::ZERO, "{:?} {}", ch.papel, m);
            prop_assert_eq!(m.um() % DECIMO, 0, "{:?} {}", ch.papel, m);
        }
        let b = caixa_envolvente(ch).expect("caixa");
        for e in Eixo::TODOS {
            prop_assert_eq!(b.min_em(e).um() % DECIMO, 0, "{:?} {:?}", ch.papel, b);
        }
        for u in &ch.usinagens {
            prop_assert!(
                dentro_da_peca(u, ch.dimensoes()),
                "{:?} fora: {:?}",
                ch.papel,
                u
            );
        }
    }

    // Nenhum par de chapas se atravessa (fora o fundo, que entra no rasgo).
    let caixas: Vec<(Papel, Aabb)> = ger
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
            prop_assert!(
                !a.se_atravessam(b),
                "{:?} atravessa {:?}: {:?} {:?}",
                pa,
                pb,
                a,
                b
            );
        }
    }

    let folgas = r.padrao.folgas;
    // Par de portas: a folga entre as duas é a do padrão, e as duas larguras diferem no
    // máximo um décimo.
    for f in &r.trechos[0].frentes {
        if f.tipo != TipoFrente::ParDePortas {
            continue;
        }
        let portas = caixas_do_papel(ger, f.no, &Papel::Porta);
        if let [(_, a), (_, b)] = portas.as_slice() {
            prop_assert_eq!(
                b.min_em(Eixo::X) - a.max_em(Eixo::X),
                arredondar(folgas.entre_portas),
                "folga do par de portas do nó {}",
                f.no
            );
            let d = (a.extensao(Eixo::X) - b.extensao(Eixo::X)).um().abs();
            prop_assert!(d <= DECIMO, "portas desiguais {:?} {:?}", a, b);
        }
    }

    // Frentes de gaveta: entre duas seguidas, a folga entre gavetas do padrão.
    let mut gavs = Vec::new();
    gaveteiros(&r.trechos[0].interior, &mut gavs);
    for no in gavs {
        let frentes = caixas_do_papel(ger, no, &Papel::FrenteGaveta);
        for par in frentes.windows(2) {
            let (cima, baixo) = (&par[0].1, &par[1].1);
            prop_assert_eq!(
                cima.min_em(Eixo::Z) - baixo.max_em(Eixo::Z),
                arredondar(folgas.entre_gavetas),
                "folga entre as frentes de gaveta do nó {}",
                no
            );
        }
    }

    // Divisão vertical da raiz: cada parte fixa tem a medida pedida, e as proporcionais de
    // mesmo peso diferem no máximo um décimo (só sem pendência: com ela a divisão pode ter
    // sido recusada).
    if ger.pendencias.is_empty()
        && let Conteudo::Dividido {
            sentido: Sentido::Vertical,
            partes,
        } = &r.trechos[0].interior.conteudo
        && let (Some(le), Some(ld)) = (
            caixa_da(ger, &Chave::nova(0, Papel::LateralEsquerda, 0)),
            caixa_da(ger, &Chave::nova(0, Papel::LateralDireita, 0)),
        )
    {
        let mut inicio = le.max_em(Eixo::X);
        let mut proporcionais: BTreeMap<u16, Vec<Medida>> = BTreeMap::new();
        for (i, p) in partes.iter().enumerate() {
            let fim = if i + 1 == partes.len() {
                ld.min_em(Eixo::X)
            } else {
                match caixa_da(ger, &Chave::nova(p.vao.no, Papel::Divisoria, 0)) {
                    Some(d) => d.min_em(Eixo::X),
                    None => break,
                }
            };
            let largura = fim - inicio;
            match p.tamanho {
                Tamanho::Fixo(m) if i + 1 < partes.len() => {
                    prop_assert_eq!(largura, arredondar(m), "parte {} da raiz", i);
                }
                Tamanho::Proporcao(w) if i + 1 < partes.len() => {
                    proporcionais.entry(w).or_default().push(largura);
                }
                _ => {}
            }
            if let Some(d) = caixa_da(ger, &Chave::nova(p.vao.no, Papel::Divisoria, 0)) {
                inicio = d.max_em(Eixo::X);
            }
        }
        for (w, larguras) in proporcionais {
            if let (Some(min), Some(max)) = (larguras.iter().min(), larguras.iter().max()) {
                prop_assert!(
                    (*max - *min).um() <= DECIMO,
                    "partes de peso {} desiguais: {:?}",
                    w,
                    larguras
                );
            }
        }
    }

    for f in &ger.ferragens {
        let Some(k) = f.ferragem.chave() else {
            continue;
        };
        let chapas = &f.ferragem.chapas;
        match k.tipo {
            // Minifix e cavilha: o furo de face de uma chapa e o de borda da outra no mesmo
            // eixo.
            TipoFerragem::Minifix | TipoFerragem::Cavilha if chapas.len() == 2 => {
                let a = furos_no_movel(ger, f.id, chapas[0]);
                let b = furos_no_movel(ger, f.id, chapas[1]);
                let (face_a, borda_b): (Vec<_>, Vec<_>) = (
                    a.iter().filter(|(fc, _, _)| !e_borda(*fc)).collect(),
                    b.iter().filter(|(fc, _, _)| e_borda(*fc)).collect(),
                );
                prop_assert!(!face_a.is_empty() && !borda_b.is_empty(), "{} sem furo", k);
                let c0 = ger
                    .chapas
                    .iter()
                    .find(|c| c.id == chapas[0])
                    .expect("chapa");
                let geo = ChapaNoEspaco::de_chapa(&c0.chapa).expect("geometria");
                let eixo = geo.normal_principal().eixo;
                let projetar = |p: &[Medida; 3]| -> Vec<Medida> {
                    Eixo::TODOS
                        .iter()
                        .filter(|e| **e != eixo)
                        .map(|e| p[e.indice()])
                        .collect()
                };
                let pa: BTreeSet<_> = face_a.iter().map(|(_, p, _)| projetar(p)).collect();
                let pb: BTreeSet<_> = borda_b.iter().map(|(_, p, _)| projetar(p)).collect();
                prop_assert_eq!(pa, pb, "{}: furo de face e de borda desalinhados", k);
            }
            // Dobradiça: o meio dos furos do calço na altura do caneco.
            TipoFerragem::Dobradica if chapas.len() == 2 => {
                let calco = furos_no_movel(ger, f.id, chapas[0]);
                let porta = furos_no_movel(ger, f.id, chapas[1]);
                let caneco = porta.iter().max_by_key(|(_, _, d)| *d);
                if let ([(_, p1, _), (_, p2, _)], Some((_, c, _))) = (calco.as_slice(), caneco) {
                    let corre = Eixo::TODOS
                        .into_iter()
                        .find(|e| p1[e.indice()] != p2[e.indice()])
                        .expect("calço com dois furos");
                    let i = corre.indice();
                    let meio_duplo = i64::from(p1[i].um()) + i64::from(p2[i].um());
                    prop_assert_eq!(
                        meio_duplo,
                        2 * i64::from(c[i].um()),
                        "{}: calço fora do caneco",
                        k
                    );
                } else {
                    prop_assert!(
                        false,
                        "{}: calço com {} furos, porta com {}",
                        k,
                        calco.len(),
                        porta.len()
                    );
                }
            }
            _ => {}
        }
    }

    // Suportes de prateleira nivelados: cada suporte fura uma coluna de alturas na lateral;
    // as colunas de todos os suportes de uma prateleira têm as mesmas alturas.
    let mut por_prateleira: BTreeMap<Id<Chapa>, BTreeSet<Vec<Medida>>> = BTreeMap::new();
    for f in &ger.ferragens {
        if f.ferragem
            .chave()
            .is_some_and(|k| k.tipo == TipoFerragem::Suporte)
            && let [lado, prateleira] = f.ferragem.chapas.as_slice()
        {
            let mut alturas: Vec<Medida> = furos_no_movel(ger, f.id, *lado)
                .iter()
                .map(|(_, p, _)| p[Eixo::Z.indice()])
                .collect();
            alturas.sort();
            alturas.dedup();
            por_prateleira
                .entry(*prateleira)
                .or_default()
                .insert(alturas);
        }
    }
    for (prateleira, colunas) in por_prateleira {
        prop_assert_eq!(
            colunas.len(),
            1,
            "suportes desnivelados na prateleira {:?}: {:?}",
            prateleira,
            colunas
        );
    }
    Ok(())
}

proptest! {
    #![proptest_config(ProptestConfig { cases: 600, ..ProptestConfig::default() })]

    /// Invariantes do armário gerado, com o gerador rico.
    #[test]
    fn invariantes_do_armario(g in receita_rica()) {
        let (r, ajustes, cat, ger) = montar_e_gerar(&g);
        conferir_invariantes(&r, &ajustes, &cat, &ger)?;
    }
}

/// Projeto com o móvel recalculado (catálogo com a tabela da variante, ajustes do gerador).
fn projeto_gerado(g: &ReceitaRica) -> (Projeto, Vec<chapas::Pendencia>) {
    let (r, ajustes, _, _) = montar_e_gerar(g);
    let mut p = projeto_com(Some(r));
    p.transacao("catálogo e ajustes", |tx| {
        for item in [DOBRADICA, DOBRADICA_EMBUTIDA] {
            tx.alterar(id::<ItemFerragem>(item), |it| aplicar_tabela(it, g.tabela))?;
        }
        tx.alterar(id::<Movel>(MOVEL), |m| m.ajustes = ajustes)
            .map(drop)
    })
    .expect("projeto");
    let (res, _) = recalcular_movel(&mut p, id(MOVEL), &mut IdsSequenciais::novo(INICIO_IDS))
        .expect("recalcular");
    (p, res.pendencias)
}

fn texto(achados: &[Achado]) -> String {
    achados
        .iter()
        .map(|a| format!("{} {:?}: {}\n", a.codigo, a.nivel, a.mensagem))
        .collect()
}

/// "Sem pendência, sem erro" com o gerador rico, medindo quantos casos de fato chegam à
/// verificação (os com pendência só confirmam que a pendência existe). A proporção é
/// impressa (`--nocapture`) e precisa passar de um terço, para que o teste não vire
/// "passa porque quase tudo foi descartado".
#[test]
fn sem_pendencia_sem_erro_exercita_casos() {
    let casos = 400;
    let mut runner = TestRunner::new(Config {
        cases: casos,
        failure_persistence: None,
        ..Config::default()
    });
    let exercitados = std::cell::Cell::new(0u32);
    let resultado = runner.run(&receita_rica(), |g| {
        let (p, pendencias) = projeto_gerado(&g);
        if pendencias.is_empty() {
            exercitados.set(exercitados.get() + 1);
            let erros: Vec<Achado> = verificar(&p)
                .into_iter()
                .filter(|a| a.nivel == Nivel::Erro)
                .collect();
            prop_assert!(erros.is_empty(), "{}", texto(&erros));
        }
        Ok(())
    });
    if let Err(e) = resultado {
        panic!("{e}");
    }
    let n = exercitados.get();
    println!(
        "sem_pendencia_sem_erro: {n} de {casos} casos sem pendência ({:.0}%)",
        f64::from(n) * 100.0 / f64::from(casos)
    );
    assert!(
        n * 3 >= casos,
        "só {n} de {casos} casos chegaram à verificação"
    );
}
