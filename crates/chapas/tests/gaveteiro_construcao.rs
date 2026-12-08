//! Medidas de construção próprias do gaveteiro (`Item::Gaveteiro::construcao`): sem sobrescrita o
//! resultado é o de sempre (bit a bit), e cada campo muda a peça certa. As contas partem do
//! balcão gaveteiro dos pontos de partida (600 × 720 × 560, três gavetas 1 : 1 : 2).

mod comum;

use chapas::geometria::{Aabb, Eixo, caixa_envolvente};
use chapas::pontos_de_partida::gaveteiro;
use chapas::{CodigoPendencia, Geracao};
use comum::*;
use modelo::{Chapa, ConstrucaoDoGaveteiro, Conteudo, Item, Medida, Papel, Receita, TipoFerragem};

fn base() -> Receita {
    gaveteiro(&materiais_partida(), &ferragens_partida(), id(CORREDICA))
}

fn com(c: ConstrucaoDoGaveteiro) -> Receita {
    let mut r = base();
    let Conteudo::Livre(itens) = &mut r.trechos[0].interior.conteudo else {
        panic!("o interior do gaveteiro é um vão livre")
    };
    let Some(Item::Gaveteiro { construcao, .. }) = itens.first_mut() else {
        panic!("o primeiro item é o gaveteiro")
    };
    *construcao = c;
    r
}

fn gerar_com(c: ConstrucaoDoGaveteiro) -> Geracao {
    gerar_simples(&com(c), &[])
}

fn caixa(g: &Geracao, papel: Papel, i: u16) -> Aabb {
    caixa_envolvente(chapa(g, papel, i)).expect("caixa")
}

fn tem_chapa(g: &Geracao, papel: Papel) -> bool {
    g.chapas.iter().any(|c| c.chapa.papel == papel)
}

fn pendencias(g: &Geracao, codigo: CodigoPendencia) -> Vec<String> {
    g.pendencias
        .iter()
        .filter(|p| p.codigo == codigo)
        .map(|p| p.mensagem.clone())
        .collect()
}

/// O comprimento nominal das corrediças geradas (todas iguais).
fn nominal_das_corredicas(g: &Geracao) -> Option<Medida> {
    let nominais: Vec<_> = g
        .ferragens
        .iter()
        .filter(|f| {
            f.ferragem
                .chave()
                .is_some_and(|k| k.tipo == TipoFerragem::Corredica)
        })
        .map(|f| f.ferragem.comprimento_nominal)
        .collect();
    assert!(nominais.windows(2).all(|w| w[0] == w[1]), "{nominais:?}");
    nominais.first().copied().flatten()
}

fn chapas_de(g: &Geracao, papel: Papel) -> Vec<&Chapa> {
    g.chapas
        .iter()
        .map(|c| &c.chapa)
        .filter(|c| c.papel == papel)
        .collect()
}

#[test]
fn sem_sobrescrita_e_igual_ao_padrao_dito_por_extenso() {
    let sem = gerar_simples(&base(), &[]);
    assert!(sem.pendencias.is_empty(), "{:?}", sem.pendencias);
    // Sobrescrever com o mesmo valor do padrão e dos materiais do trecho não muda nada, nem os
    // identificadores nem os bytes do resultado.
    let r = base();
    let p = &r.padrao;
    let explicita = gerar_com(ConstrucaoDoGaveteiro {
        material_caixa: Some(r.trechos[0].caixa.material_caixa),
        material_fundo: Some(r.trechos[0].caixa.material_fundo),
        recuo_baixo: Some(p.gaveta.recuo_baixo),
        recuo_cima: Some(p.gaveta.recuo_cima),
        folga_vao: Some(p.gaveta.folga_vao),
        altura_minima: Some(p.gaveta.altura_minima),
        folga_entre_frentes: Some(p.folgas.entre_gavetas),
        recuo_frontal: Some(Medida::ZERO),
    });
    assert_eq!(
        serde_json::to_string(&explicita).unwrap(),
        serde_json::to_string(&sem).unwrap()
    );
    assert_eq!(explicita, sem);
}

#[test]
fn material_da_caixa_da_gaveta_muda_laterais_contrafrente_e_traseira() {
    let antes = gerar_simples(&base(), &[]);
    // MDF 25 no lugar do MDF 15 do trecho: as três peças e as laterais passam a 25.
    let depois = gerar_com(ConstrucaoDoGaveteiro {
        material_caixa: Some(id(MDF25)),
        ..Default::default()
    });
    assert!(depois.pendencias.is_empty(), "{:?}", depois.pendencias);
    for papel in [
        Papel::LateralGaveta,
        Papel::ContrafrenteGaveta,
        Papel::TraseiraGaveta,
    ] {
        let novas = chapas_de(&depois, papel.clone());
        assert!(!novas.is_empty());
        for c in &novas {
            assert_eq!(c.material, id(MDF25), "{papel:?}");
            assert_eq!(c.espessura, mm(25.0), "{papel:?}");
        }
        for c in chapas_de(&antes, papel.clone()) {
            assert_eq!(c.espessura, mm(15.0));
        }
    }
    // A contrafrente fica entre as laterais: encurta 2 × (25 − 15).
    let c0 = chapa(&antes, Papel::ContrafrenteGaveta, 0).comprimento;
    let c1 = chapa(&depois, Papel::ContrafrenteGaveta, 0).comprimento;
    assert_eq!(c0 - c1, mm(20.0));
    // O fundo e a largura externa da gaveta não mudam, nem as frentes.
    assert_eq!(
        chapa(&antes, Papel::FundoGaveta, 0),
        chapa(&depois, Papel::FundoGaveta, 0)
    );
    assert_eq!(
        chapa(&antes, Papel::FrenteGaveta, 1),
        chapa(&depois, Papel::FrenteGaveta, 1)
    );
    // O resto do móvel (caixa) não muda.
    assert_eq!(
        chapa(&antes, Papel::LateralEsquerda, 0),
        chapa(&depois, Papel::LateralEsquerda, 0)
    );
}

#[test]
fn material_do_fundo_da_gaveta_muda_a_espessura_do_fundo_e_a_altura_das_laterais() {
    let antes = gerar_simples(&base(), &[]);
    // MDF 25 (em vez do 6 do trecho) no fundo da gaveta.
    let depois = gerar_com(ConstrucaoDoGaveteiro {
        material_fundo: Some(id(MDF25)),
        ..Default::default()
    });
    assert!(depois.pendencias.is_empty(), "{:?}", depois.pendencias);
    for c in chapas_de(&depois, Papel::FundoGaveta) {
        assert_eq!(c.material, id(MDF25));
        assert_eq!(c.espessura, mm(25.0));
    }
    // O topo da caixa da gaveta não muda; as laterais começam sobre o fundo, 19 mm mais alto.
    let (a, d) = (
        caixa(&antes, Papel::LateralGaveta, 0),
        caixa(&depois, Papel::LateralGaveta, 0),
    );
    assert_eq!(a.max_em(Eixo::Z), d.max_em(Eixo::Z));
    assert_eq!(d.min_em(Eixo::Z) - a.min_em(Eixo::Z), mm(19.0));
    // As laterais seguem no material da caixa do trecho.
    assert!(
        chapas_de(&depois, Papel::LateralGaveta)
            .iter()
            .all(|c| c.espessura == mm(15.0))
    );
}

#[test]
fn recuos_e_folga_do_vao_movem_a_caixa_da_gaveta() {
    let antes = gerar_simples(&base(), &[]);
    let a0 = caixa(&antes, Papel::FundoGaveta, 0);
    let (lat_a, _) = (caixa(&antes, Papel::LateralGaveta, 0), 0);

    // recuo_baixo: a gaveta de cima (índice 0) começa mais alto; o topo não muda.
    let r = gerar_com(ConstrucaoDoGaveteiro {
        recuo_baixo: Some(mm(30.0)),
        ..Default::default()
    });
    assert_eq!(
        caixa(&r, Papel::FundoGaveta, 0).min_em(Eixo::Z) - a0.min_em(Eixo::Z),
        mm(10.0)
    );
    assert_eq!(
        caixa(&r, Papel::LateralGaveta, 0).max_em(Eixo::Z),
        lat_a.max_em(Eixo::Z)
    );

    // recuo_cima: o topo da gaveta desce; o fundo não muda.
    let r = gerar_com(ConstrucaoDoGaveteiro {
        recuo_cima: Some(mm(35.0)),
        ..Default::default()
    });
    assert_eq!(
        lat_a.max_em(Eixo::Z) - caixa(&r, Papel::LateralGaveta, 0).max_em(Eixo::Z),
        mm(10.0)
    );
    assert_eq!(
        caixa(&r, Papel::FundoGaveta, 0).min_em(Eixo::Z),
        a0.min_em(Eixo::Z)
    );

    // folga_vao: maior que o recuo de baixo (20), a gaveta de baixo (índice 2) fica a 30 do
    // piso do vão em vez de a 20 da borda da frente.
    let a2 = caixa(&antes, Papel::FundoGaveta, 2);
    let r = gerar_com(ConstrucaoDoGaveteiro {
        folga_vao: Some(mm(30.0)),
        ..Default::default()
    });
    let d2 = caixa(&r, Papel::FundoGaveta, 2);
    assert!(d2.min_em(Eixo::Z) > a2.min_em(Eixo::Z));
    // As outras gavetas não encostam no vão e ficam como estavam.
    assert_eq!(
        caixa(&r, Papel::FundoGaveta, 1),
        caixa(&antes, Papel::FundoGaveta, 1)
    );
}

#[test]
fn folga_entre_frentes_muda_so_a_distancia_entre_as_frentes() {
    let antes = gerar_simples(&base(), &[]);
    let r = gerar_com(ConstrucaoDoGaveteiro {
        folga_entre_frentes: Some(mm(5.0)),
        ..Default::default()
    });
    assert!(r.pendencias.is_empty(), "{:?}", r.pendencias);
    let f = |g: &Geracao, i| caixa(g, Papel::FrenteGaveta, i);
    // Padrão: 3 mm entre as frentes; agora 5 mm.
    assert_eq!(
        f(&antes, 0).min_em(Eixo::Z) - f(&antes, 1).max_em(Eixo::Z),
        mm(3.0)
    );
    assert_eq!(f(&r, 0).min_em(Eixo::Z) - f(&r, 1).max_em(Eixo::Z), mm(5.0));
    assert_eq!(f(&r, 1).min_em(Eixo::Z) - f(&r, 2).max_em(Eixo::Z), mm(5.0));
    // O conjunto das frentes continua do mesmo tamanho: a sobra é repartida de novo.
    assert_eq!(f(&r, 0).max_em(Eixo::Z), f(&antes, 0).max_em(Eixo::Z));
    assert_eq!(f(&r, 2).min_em(Eixo::Z), f(&antes, 2).min_em(Eixo::Z));
}

#[test]
fn altura_minima_maior_que_a_gaveta_da_pendencia_e_nao_gera_a_caixa() {
    let r = gerar_com(ConstrucaoDoGaveteiro {
        altura_minima: Some(mm(150.0)),
        ..Default::default()
    });
    // As frentes de 140 (e a de 143) não comportam 150 de caixa; a de baixo, grande, sim.
    let impossiveis = pendencias(&r, CodigoPendencia::MedidaImpossivel);
    assert!(!impossiveis.is_empty(), "{:?}", r.pendencias);
    assert!(
        impossiveis.iter().any(|m| m.contains("baixa demais")),
        "{impossiveis:?}"
    );
    // Só sobra a caixa da gaveta grande (a de baixo); as frentes saem todas.
    assert_eq!(chapas_de(&r, Papel::FrenteGaveta).len(), 3);
    assert_eq!(chapas_de(&r, Papel::FundoGaveta).len(), 1);
}

#[test]
fn recuo_frontal_muda_o_y_da_caixa_e_o_comprimento_da_corredica() {
    let antes = gerar_simples(&base(), &[]);
    assert_eq!(nominal_das_corredicas(&antes), Some(mm(500.0)));
    let a = caixa(&antes, Papel::LateralGaveta, 0);

    // 40 mm atrás: a caixa começa 40 mm adiante em Y e a corrediça (de 50 em 50) vai a 450.
    let r = gerar_com(ConstrucaoDoGaveteiro {
        recuo_frontal: Some(mm(40.0)),
        ..Default::default()
    });
    assert!(r.pendencias.is_empty(), "{:?}", r.pendencias);
    let d = caixa(&r, Papel::LateralGaveta, 0);
    assert_eq!(d.min_em(Eixo::Y) - a.min_em(Eixo::Y), mm(40.0));
    assert_eq!(chapa(&r, Papel::LateralGaveta, 0).comprimento, mm(450.0));
    assert_eq!(d.max_em(Eixo::Y) - d.min_em(Eixo::Y), mm(450.0));
    assert_eq!(nominal_das_corredicas(&r), Some(mm(450.0)));
    // A frente não se mexe.
    assert_eq!(
        caixa(&r, Papel::FrenteGaveta, 0),
        caixa(&antes, Papel::FrenteGaveta, 0)
    );
    // A traseira da gaveta fica atrás da posição de fábrica, o que cabe na corrediça escolhida.
    assert!(d.max_em(Eixo::Y) <= a.max_em(Eixo::Y));

    // Recuo pequeno que não muda o comprimento escolhido: só a caixa anda.
    let r = gerar_com(ConstrucaoDoGaveteiro {
        recuo_frontal: Some(mm(5.0)),
        ..Default::default()
    });
    assert_eq!(nominal_das_corredicas(&r), Some(mm(500.0)));
    let d = caixa(&r, Papel::LateralGaveta, 0);
    assert_eq!(d.min_em(Eixo::Y) - a.min_em(Eixo::Y), mm(5.0));
    assert_eq!(d.max_em(Eixo::Y) - a.max_em(Eixo::Y), mm(5.0));
}

#[test]
fn recuo_frontal_grande_demais_da_pendencia_de_corredica_e_gera_so_as_frentes() {
    let r = gerar_com(ConstrucaoDoGaveteiro {
        recuo_frontal: Some(mm(400.0)),
        ..Default::default()
    });
    let nao_cabe = pendencias(&r, CodigoPendencia::CorredicaNaoCabe);
    assert_eq!(nao_cabe.len(), 1, "{:?}", r.pendencias);
    assert!(
        nao_cabe[0].contains("cabe na profundidade interna"),
        "{nao_cabe:?}"
    );
    assert_eq!(chapas_de(&r, Papel::FrenteGaveta).len(), 3);
    assert!(!tem_chapa(&r, Papel::LateralGaveta));
    assert!(!tem_chapa(&r, Papel::FundoGaveta));
    assert_eq!(nominal_das_corredicas(&r), None);
}

#[test]
fn material_de_gaveta_que_o_catalogo_nao_tem_ou_nao_e_chapa_da_pendencia() {
    // Material que o catálogo não tem.
    let r = gerar_com(ConstrucaoDoGaveteiro {
        material_caixa: Some(id(0xdead)),
        ..Default::default()
    });
    let ausentes = pendencias(&r, CodigoPendencia::ItemAusente);
    assert_eq!(ausentes.len(), 1, "{:?}", r.pendencias);
    assert!(ausentes[0].contains("material_caixa"), "{ausentes:?}");
    assert_eq!(chapas_de(&r, Papel::FrenteGaveta).len(), 3);
    assert!(!tem_chapa(&r, Papel::LateralGaveta));
    assert!(!tem_chapa(&r, Papel::FundoGaveta));

    // Fita no lugar de chapa.
    let r = gerar_com(ConstrucaoDoGaveteiro {
        material_fundo: Some(id(FITA)),
        ..Default::default()
    });
    let erradas = pendencias(&r, CodigoPendencia::RegraErrada);
    assert_eq!(erradas.len(), 1, "{:?}", r.pendencias);
    assert!(erradas[0].contains("material_fundo"), "{erradas:?}");
    assert!(!tem_chapa(&r, Papel::LateralGaveta));
}

#[test]
fn sobrescrita_vale_so_no_gaveteiro_dela() {
    // O balcão misto tem um gaveteiro só; num móvel com dois (um por trecho), a sobrescrita de
    // um não vaza para o outro. Aqui, dois trechos iguais, com sobrescrita só no segundo.
    let mut r = base();
    let mut b = r.trechos[0].clone();
    b.interior.no = r.proximo_no;
    r.proximo_no += 1;
    if let Conteudo::Livre(itens) = &mut b.interior.conteudo {
        for item in itens.iter_mut() {
            if let Item::Gaveteiro { no, construcao, .. } = item {
                *no = r.proximo_no;
                r.proximo_no += 1;
                construcao.recuo_frontal = Some(mm(40.0));
            }
        }
    }
    r.trechos.push(b);
    r.cantos.push(modelo::Canto {
        virada: modelo::Lado::Direita,
        passa: modelo::Passa::Primeiro,
        tipo: modelo::TipoDeCanto::Cego,
        regua: modelo::Medida::ZERO,
    });
    let g = gerar_simples(&r, &[]);
    let laterais: Vec<_> = g
        .chapas
        .iter()
        .filter(|c| c.chapa.papel == Papel::LateralGaveta)
        .filter_map(|c| c.chapa.chave().map(|k| (k.trecho, c.chapa.comprimento)))
        .collect();
    assert!(
        laterais.iter().any(|(t, c)| *t == 0 && *c == mm(500.0)),
        "{laterais:?}"
    );
    assert!(
        laterais.iter().any(|(t, c)| *t == 1 && *c == mm(450.0)),
        "{laterais:?}"
    );
    assert!(
        laterais.iter().all(|(t, c)| (*t == 0) == (*c == mm(500.0))),
        "{laterais:?}"
    );
}
