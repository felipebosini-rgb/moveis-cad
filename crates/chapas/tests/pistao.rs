//! Pistão (articulador) da frente basculante: a regra (2 furos na lateral e 2 na frente, um
//! pistão por lateral), o aéreo basculante de fábrica sem aviso nem pendência, o desvio de
//! colisão e a diferença entre a frente basculante e a porta de abrir no aviso de porta larga
//! (CH013).
//!
//! As medidas do pistão são proposta a conferir com a ficha técnica do fabricante; os testes
//! fixam a proposta de hoje (Ø 3, 10 mm na lateral, 8 mm na frente, 32 mm entre os furos,
//! lateral a 100 mm da frente, frente a 50 mm da borda, lateral e frente a 100 mm do topo da frente).

mod comum;

use std::collections::BTreeMap;

use chapas::motor::{Entrada, Geracao, gerar};
use chapas::pontos_de_partida::{aereo, aereo_basculante};
use chapas::verificacao::{Achado, Codigo};
use chapas::{CatalogoMapa, CodigoPendencia, IdsSequenciais, recalcular_movel, verificar};
use comum::*;
use modelo::*;

/// Um furo de pistão: papel da chapa, posição, diâmetro e profundidade.
#[derive(Debug, Clone)]
struct Furo {
    papel: Papel,
    x: Medida,
    y: Medida,
    diametro: Medida,
    profundidade: Medida,
}

fn basculante() -> Receita {
    aereo_basculante(&materiais_partida(), &ferragens_partida())
}

fn sem_pistao() -> Receita {
    let mut r = basculante();
    r.trechos[0].frentes[0].pistao = None;
    r
}

fn gerar_com_catalogo(receita: &Receita, mudar: impl FnOnce(&mut CatalogoMapa)) -> Geracao {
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

fn do_pistao(g: &Geracao) -> Vec<Id<FerragemAplicada>> {
    g.ferragens
        .iter()
        .filter(|f| {
            f.ferragem
                .chave()
                .is_some_and(|k| k.tipo == TipoFerragem::Pistao)
        })
        .map(|f| f.id)
        .collect()
}

fn furos_do_pistao(g: &Geracao) -> Vec<Furo> {
    let ids = do_pistao(g);
    let mut furos = Vec::new();
    for c in &g.chapas {
        for u in &c.chapa.usinagens {
            if let Usinagem::Furo {
                x,
                y,
                diametro,
                profundidade,
                origem: OrigemUsinagem::Ferragem(f),
                ..
            } = u
                && ids.contains(f)
            {
                furos.push(Furo {
                    papel: c.chapa.papel.clone(),
                    x: *x,
                    y: *y,
                    diametro: *diametro,
                    profundidade: *profundidade,
                });
            }
        }
    }
    furos
}

fn do_papel(furos: &[Furo], papel: Papel) -> Vec<Furo> {
    furos.iter().filter(|f| f.papel == papel).cloned().collect()
}

fn texto(achados: &[Achado]) -> String {
    achados
        .iter()
        .map(|a| format!("{} {:?}: {}\n", a.codigo, a.nivel, a.mensagem))
        .collect()
}

/// Projeto recalculado com a receita (e o catálogo de teste), as pendências e os achados.
fn verificado(r: Receita) -> (Vec<chapas::Pendencia>, Vec<Achado>) {
    let mut p = projeto_com(Some(r));
    let (res, _) = recalcular_movel(&mut p, id(MOVEL), &mut IdsSequenciais::novo(INICIO_IDS))
        .expect("recalcular");
    (res.pendencias, verificar(&p))
}

// ---------- a regra ----------

#[test]
fn a_regra_fura_dois_na_lateral_e_dois_na_frente_de_cada_lado() {
    let g = gerar_simples(&basculante(), &[]);
    assert!(g.pendencias.is_empty(), "{:?}", g.pendencias);
    // Um pistão por lateral.
    assert_eq!(do_pistao(&g).len(), 2);
    let furos = furos_do_pistao(&g);
    assert_eq!(furos.len(), 8, "{furos:?}");
    assert_eq!(do_papel(&furos, Papel::LateralEsquerda).len(), 2);
    assert_eq!(do_papel(&furos, Papel::LateralDireita).len(), 2);
    assert_eq!(do_papel(&furos, Papel::Porta).len(), 4);

    // Lateral: Ø 3, 10 mm de fundo, a 100 mm da frente da caixa, dois furos a 32 mm um do
    // outro. As duas laterais são espelhadas, então a altura de uma é a da outra de ponta
    // cabeça (a lateral tem 350 de altura).
    for papel in [Papel::LateralEsquerda, Papel::LateralDireita] {
        let l = do_papel(&furos, papel);
        for f in &l {
            assert_eq!(f.diametro, mm(3.0));
            assert_eq!(f.profundidade, mm(10.0));
            assert_eq!(f.y, mm(100.0));
        }
        let (a, b) = (l[0].x.min(l[1].x), l[0].x.max(l[1].x));
        assert_eq!(b - a, mm(32.0));
    }
    // (a soma das duas alturas é o dobro do centro)
    let soma = |papel| {
        let l = do_papel(&furos, papel);
        l[0].x + l[1].x
    };
    assert_eq!(
        soma(Papel::LateralEsquerda) + soma(Papel::LateralDireita),
        mm(700.0)
    );

    // Frente (347 de altura útil, 797 de largura): Ø 3, 8 mm de fundo, a 50 mm de cada borda
    // lateral; as duas fixações na mesma altura, a 100 mm da borda de cima (a das dobradiças,
    // em x = 347), furos a 32 mm.
    let p = do_papel(&furos, Papel::Porta);
    for f in &p {
        assert_eq!(f.diametro, mm(3.0));
        assert_eq!(f.profundidade, mm(8.0));
        assert!(f.y == mm(50.0) || f.y == mm(747.0), "{f:?}");
    }
    for y in [mm(50.0), mm(747.0)] {
        let mut xs: Vec<Medida> = p.iter().filter(|f| f.y == y).map(|f| f.x).collect();
        xs.sort();
        assert_eq!(xs, vec![mm(231.0), mm(263.0)]);
    }
}

#[test]
fn as_distancias_do_topo_da_lateral_e_da_frente_sao_independentes() {
    let base = furos_do_pistao(&gerar_simples(&basculante(), &[]));
    // Lateral a 60 mm do topo da frente (40 mm mais alta que a fixação da frente, que fica
    // onde estava, a 100 mm).
    let regra = RegraPistao {
        distancia_topo_lateral: mm(60.0),
        ..RegraPistao::default()
    };
    let g = com_regra(&basculante(), regra);
    assert!(g.pendencias.is_empty(), "{:?}", g.pendencias);
    let novo = furos_do_pistao(&g);
    let xs = |furos: &[Furo], papel| {
        let mut v: Vec<Medida> = do_papel(furos, papel).iter().map(|f| f.x).collect();
        v.sort();
        v
    };
    assert_eq!(
        xs(&novo, Papel::Porta),
        xs(&base, Papel::Porta),
        "a frente não se mexe"
    );
    // As laterais são espelhadas entre si; cada uma anda 40 mm, uma para cada lado do eixo
    // da peça, e a soma das duas continua sendo a do centro.
    for papel in [Papel::LateralEsquerda, Papel::LateralDireita] {
        let (antes, depois) = (xs(&base, papel.clone()), xs(&novo, papel));
        assert_eq!(depois[0].max(antes[0]) - depois[0].min(antes[0]), mm(40.0));
        assert_eq!(depois[1] - depois[0], mm(32.0));
    }
    // E a frente sozinha: a distância do topo da frente move só a frente.
    let regra = RegraPistao {
        distancia_topo_frente: mm(140.0),
        ..RegraPistao::default()
    };
    let g = com_regra(&basculante(), regra);
    assert!(g.pendencias.is_empty(), "{:?}", g.pendencias);
    let furos = furos_do_pistao(&g);
    let altura_da_porta = |furos: &[Furo]| xs(furos, Papel::Porta)[0];
    assert_eq!(altura_da_porta(&base) - altura_da_porta(&furos), mm(40.0));
    // A lateral continua a 100 mm do topo, onde estava.
    for papel in [Papel::LateralEsquerda, Papel::LateralDireita] {
        assert_eq!(xs(&furos, papel.clone()), xs(&base, papel));
    }
}

#[test]
fn o_pistao_nao_encosta_em_outro_furo() {
    let g = gerar_simples(&basculante(), &[]);
    // Nenhum furo de nenhuma chapa se sobrepõe a outro na mesma face.
    for c in &g.chapas {
        let furos: Vec<(Medida, Medida, Medida)> = c
            .chapa
            .usinagens
            .iter()
            .filter_map(|u| match u {
                Usinagem::Furo {
                    face,
                    x,
                    y,
                    diametro,
                    ..
                } if *face == Face::Principal => Some((*x, *y, *diametro)),
                _ => None,
            })
            .collect();
        for (i, a) in furos.iter().enumerate() {
            for b in &furos[i + 1..] {
                let (dx, dy) = ((a.0 - b.0).mm(), (a.1 - b.1).mm());
                let minimo = (a.2 + b.2).mm() / 2.0;
                assert!(
                    dx.hypot(dy) >= minimo,
                    "{:?}: furos sobrepostos {a:?} e {b:?}",
                    c.chapa.papel
                );
            }
        }
    }
}

// ---------- sem aviso, sem pendência ----------

#[test]
fn o_aereo_basculante_de_fabrica_nao_tem_pendencia_nem_achado() {
    let (pendencias, achados) = verificado(basculante());
    assert!(pendencias.is_empty(), "{pendencias:?}");
    // Nem erro, nem aviso, nem informação; a porta larga (CH013) em particular não vale para
    // a basculante de 800 mm.
    assert!(achados.is_empty(), "{}", texto(&achados));
}

#[test]
fn sem_item_de_pistao_o_motor_nao_coloca_e_nao_gera_pendencia() {
    let g = gerar_simples(&sem_pistao(), &[]);
    assert!(g.pendencias.is_empty(), "{:?}", g.pendencias);
    assert!(do_pistao(&g).is_empty());
    assert!(furos_do_pistao(&g).is_empty());
    // As dobradiças continuam lá.
    assert!(g.ferragens.iter().any(|f| {
        f.ferragem
            .chave()
            .is_some_and(|k| k.tipo == TipoFerragem::Dobradica)
    }));
    let (pendencias, achados) = verificado(sem_pistao());
    assert!(pendencias.is_empty(), "{pendencias:?}");
    assert!(achados.is_empty(), "{}", texto(&achados));
}

#[test]
fn item_de_outra_regra_no_lugar_do_pistao_vira_pendencia() {
    let mut r = basculante();
    r.trechos[0].frentes[0].pistao = Some(id(PUXADOR));
    let g = gerar_simples(&r, &[]);
    assert!(do_pistao(&g).is_empty());
    assert!(
        g.pendencias
            .iter()
            .any(|p| p.codigo == CodigoPendencia::RegraErrada),
        "{:?}",
        g.pendencias
    );
}

#[test]
fn pistao_numa_frente_que_nao_e_basculante_nao_fura() {
    let mut r = aereo(&materiais_partida(), &ferragens_partida());
    r.trechos[0].frentes[0].pistao = Some(id(PISTAO));
    let g = gerar_simples(&r, &[]);
    assert!(g.pendencias.is_empty(), "{:?}", g.pendencias);
    assert!(do_pistao(&g).is_empty());
}

// ---------- CH013: porta larga ----------

fn porta_larga(r: &Receita) -> usize {
    let (_, achados) = verificado(r.clone());
    achados
        .iter()
        .filter(|a| a.codigo == Codigo::PortaLarga)
        .count()
}

#[test]
fn aereo_comum_e_porta_de_abrir_larga_continuam_com_porta_larga() {
    // Aéreo de fábrica: duas portas de ~400 mm, nenhuma larga.
    let comum = aereo(&materiais_partida(), &ferragens_partida());
    assert_eq!(porta_larga(&comum), 0);

    // Uma porta só de 1000 mm (limite do padrão: 600).
    let mut larga = comum.clone();
    larga.trechos[0].caixa.largura = mm(1000.0);
    larga.trechos[0].frentes[0].tipo = TipoFrente::Porta {
        lado: LadoPorta::Esquerda,
    };
    assert_eq!(porta_larga(&larga), 1);

    // A mesma frente, basculante, não avisa; nem com pistão nem sem.
    let mut bascula = larga.clone();
    bascula.trechos[0].frentes[0].tipo = TipoFrente::Basculante;
    assert_eq!(porta_larga(&bascula), 0);
    bascula.trechos[0].frentes[0].pistao = Some(id(PISTAO));
    assert_eq!(porta_larga(&bascula), 0);
}

// ---------- desvio de colisão e frente baixa ----------

/// Catálogo em que o pistão é a regra dada.
fn com_regra(r: &Receita, regra: RegraPistao) -> Geracao {
    gerar_com_catalogo(r, |c| {
        c.itens.get_mut(&id(PISTAO)).expect("pistão").regra = RegraFuracao::Pistao(regra);
    })
}

#[test]
fn o_pistao_desvia_da_dobradica_quando_a_regra_manda_para_cima_dela() {
    // Fixação da frente a 100 mm da borda (o caneco da dobradiça fica a 100 mm também) e a
    // 22,5 mm do topo (a altura do caneco): os furos cairiam dentro do caneco de 35 mm.
    let regra = RegraPistao {
        distancia_frente_borda: mm(100.0),
        distancia_topo_lateral: mm(22.5),
        distancia_topo_frente: mm(22.5),
        ..RegraPistao::default()
    };
    let g = com_regra(&basculante(), regra);
    assert!(g.pendencias.is_empty(), "{:?}", g.pendencias);
    let furos = furos_do_pistao(&g);
    assert_eq!(furos.len(), 8, "o pistão foi colocado depois do desvio");
    let porta = chapa(&g, Papel::Porta, 0);
    let canecos: Vec<(Medida, Medida, Medida)> = porta
        .usinagens
        .iter()
        .filter_map(|u| match u {
            Usinagem::Furo {
                x,
                y,
                diametro,
                origem: OrigemUsinagem::Ferragem(f),
                ..
            } if !do_pistao(&g).contains(f) && *diametro >= mm(30.0) => Some((*x, *y, *diametro)),
            _ => None,
        })
        .collect();
    assert_eq!(canecos.len(), 2, "{canecos:?}");
    for f in do_papel(&furos, Papel::Porta) {
        for c in &canecos {
            let d = (f.x - c.0).mm().hypot((f.y - c.1).mm());
            assert!(
                d >= (c.2 + f.diametro).mm() / 2.0,
                "furo do pistão {f:?} dentro do caneco {c:?}"
            );
        }
    }
    // E foi de fato deslocado: o centro das duas fixações não está mais a 22,5 mm do topo
    // (x = 347 − 22,5 = 324,5; a soma dos dois furos seria 649).
    let p = do_papel(&furos, Papel::Porta);
    assert_ne!(p[0].x + p[1].x, mm(649.0));
}

#[test]
fn frente_baixa_desliza_o_pistao_para_dentro_da_frente() {
    // Caixa de 110 mm: a frente tem ~107 e a regra pediria o centro a 100 mm do topo, com os
    // furos fora da peça. O motor desliza o pistão no passo de 32 mm até caber.
    let mut r = basculante();
    r.trechos[0].caixa.altura = mm(110.0);
    let g = gerar_simples(&r, &[]);
    assert!(g.pendencias.is_empty(), "{:?}", g.pendencias);
    let furos = furos_do_pistao(&g);
    assert_eq!(furos.len(), 8, "{furos:?}");
    let comprimento = chapa(&g, Papel::Porta, 0).comprimento;
    for f in do_papel(&furos, Papel::Porta) {
        assert!(
            f.x > Medida::ZERO && f.x < comprimento,
            "{f:?} fora da frente"
        );
    }
    // Nas laterais também, e sem encostar nos furos de junção.
    for papel in [Papel::LateralEsquerda, Papel::LateralDireita] {
        for f in do_papel(&furos, papel) {
            assert!(f.x > Medida::ZERO && f.x < mm(110.0), "{f:?}");
        }
    }
}

#[test]
fn caixa_rasa_demais_para_o_pistao_vira_pendencia_e_nao_fura_fora_da_peca() {
    // Profundidade de 80 mm: a fixação a 100 mm da frente fica fora da lateral em qualquer
    // altura, e o motor diz que não colocou (nunca fura fora da peça).
    let mut r = basculante();
    r.trechos[0].caixa.profundidade = mm(80.0);
    let g = gerar_simples(&r, &[]);
    assert!(do_pistao(&g).is_empty());
    assert!(
        g.pendencias
            .iter()
            .any(|p| p.codigo == CodigoPendencia::ColisaoSemSolucao),
        "{:?}",
        g.pendencias
    );
}

#[test]
fn furo_do_pistao_que_atravessaria_a_peca_nao_e_feito_e_vira_erro() {
    // Lateral de 15 e frente de 18: furos de 15 e de 18 atravessam.
    let mut p = projeto_com(Some(basculante()));
    p.transacao("regra", |tx| {
        tx.alterar(id::<ItemFerragem>(PISTAO), |i| {
            i.regra = RegraFuracao::Pistao(RegraPistao {
                profundidade_furo_lateral: mm(15.0),
                profundidade_furo_frente: mm(18.0),
                ..RegraPistao::default()
            });
        })
        .map(drop)
    })
    .expect("regra");
    recalcular_movel(&mut p, id(MOVEL), &mut IdsSequenciais::novo(INICIO_IDS)).expect("recalcular");
    // O motor não fura de lado a lado: o pistão não é colocado e o erro (CH026) o nomeia.
    assert!(do_pistao_no_projeto(&p).is_empty());
    let achados = verificar(&p);
    assert!(
        achados
            .iter()
            .any(|a| a.codigo == Codigo::ReceitaNaoGerada && a.mensagem.contains("pistão")),
        "{}",
        texto(&achados)
    );
}

fn do_pistao_no_projeto(p: &Projeto) -> Vec<Id<FerragemAplicada>> {
    p.ferragens_do_movel(id(MOVEL))
        .filter(|(_, f)| f.chave().is_some_and(|k| k.tipo == TipoFerragem::Pistao))
        .map(|(i, _)| i)
        .collect()
}
