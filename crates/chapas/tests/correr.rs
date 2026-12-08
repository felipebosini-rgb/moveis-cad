//! Portas de correr com trilho (PR E, parte 1): vão das portas, folhas (larguras, sobreposição,
//! planos, alturas e Y), recuo do interior, trilho (parafusos e canal, comprimento), roldanas,
//! pendências, trecho B e a versão do motor.
//!
//! As medidas do trilho (catálogo) e as folgas (padrão) são **proposta a conferir com a ficha
//! técnica do trilho**: os testes fixam a proposta de hoje (2 planos a 22 mm, largura de 45 mm,
//! desconto de altura de 40 mm, parafusos de Ø3 a 50 mm das pontas e no máximo a cada 400 mm;
//! sobreposição de 20 mm, folga lateral de 2 mm, folga do interior de 5 mm).

mod comum;

use std::collections::BTreeMap;

use chapas::geometria::ChapaNoEspaco;
use chapas::motor::{Entrada, FerragemGerada, Geracao, gerar};
use chapas::pontos_de_partida::{balcao, roupeiro_de_correr};
use chapas::verificacao::{Achado, Nivel};
use chapas::{CatalogoMapa, CodigoPendencia, IdsSequenciais, recalcular_movel, verificar};
use comum::*;
use modelo::*;

fn roupeiro() -> Receita {
    roupeiro_de_correr(&materiais_partida(), &ferragens_partida())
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

/// O item de trilho do catálogo de teste com a regra trocada.
fn com_trilho(cat: &mut CatalogoMapa, mudar: impl FnOnce(&mut RegraTrilho)) {
    let item = cat.itens.get_mut(&id(TRILHO)).expect("trilho de teste");
    let RegraFuracao::Trilho(r) = &mut item.regra else {
        panic!("o item de teste não é trilho");
    };
    mudar(r);
}

fn chapa(g: &Geracao, trecho: u8, no: u32, papel: Papel, indice: u16) -> &Chapa {
    let k = Chave::no_trecho(trecho, no, papel, indice);
    g.chapas
        .iter()
        .find(|c| c.chapa.chave() == Some(&k))
        .map(|c| &c.chapa)
        .unwrap_or_else(|| panic!("sem chapa {k}"))
}

fn tem(g: &Geracao, trecho: u8, no: u32, papel: Papel, indice: u16) -> bool {
    let k = Chave::no_trecho(trecho, no, papel, indice);
    g.chapas.iter().any(|c| c.chapa.chave() == Some(&k))
}

/// A caixa da chapa no móvel, em milímetros: (x, y, z), cada um (de, até).
fn caixa(c: &Chapa) -> [(f64, f64); 3] {
    let b = ChapaNoEspaco::de_chapa(c).expect("geometria").caixa();
    [0, 1, 2].map(|i| (b.min[i].mm(), b.max[i].mm()))
}

fn folha(g: &Geracao, i: u16) -> [(f64, f64); 3] {
    caixa(chapa(g, 0, 2, Papel::PortaCorrer, i))
}

fn do_tipo(g: &Geracao, tipo: TipoFerragem) -> Vec<&FerragemGerada> {
    g.ferragens
        .iter()
        .filter(|f| f.ferragem.chave().is_some_and(|k| k.tipo == tipo))
        .collect()
}

fn codigos(g: &Geracao) -> Vec<CodigoPendencia> {
    g.pendencias.iter().map(|p| p.codigo).collect()
}

fn texto_das_pendencias(g: &Geracao) -> String {
    g.pendencias
        .iter()
        .map(|p| format!("{:?}: {}\n", p.codigo, p.mensagem))
        .collect()
}

fn texto(achados: &[Achado]) -> String {
    achados
        .iter()
        .map(|a| format!("{} {:?}: {}\n", a.codigo, a.nivel, a.mensagem))
        .collect()
}

fn perto(a: f64, b: f64) -> bool {
    (a - b).abs() < 0.0001
}

fn assert_faixa(obtida: (f64, f64), esperada: (f64, f64), oque: &str) {
    assert!(
        perto(obtida.0, esperada.0) && perto(obtida.1, esperada.1),
        "{oque}: {obtida:?} em vez de {esperada:?}"
    );
}

/// Os furos (x, y) de uma chapa que vêm da ferragem de chave dada.
fn furos_da_ferragem(g: &Geracao, papel: Papel, tipo: TipoFerragem) -> Vec<(f64, f64, f64, f64)> {
    let ids: Vec<_> = do_tipo(g, tipo).iter().map(|f| f.id).collect();
    let mut v = Vec::new();
    for c in g.chapas.iter().filter(|c| c.chapa.papel == papel) {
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
                v.push((x.mm(), y.mm(), diametro.mm(), profundidade.mm()));
            }
        }
    }
    v
}

// ---------- versão e receitas sem correr ----------

#[test]
fn versao_do_motor_e_4() {
    assert_eq!(chapas::VERSAO_MOTOR, 4);
    assert_eq!(roupeiro().motor, 4);
}

#[test]
fn receita_sem_correr_nao_gera_nada_de_correr() {
    let r = balcao(&materiais_partida(), &ferragens_partida());
    let g = gerar_com_catalogo(&r, |_| {});
    assert!(g.chapas.iter().all(|c| c.chapa.papel != Papel::PortaCorrer));
    assert!(do_tipo(&g, TipoFerragem::Trilho).is_empty());
    assert!(do_tipo(&g, TipoFerragem::Roldana).is_empty());
    assert!(g.pendencias.is_empty(), "{}", texto_das_pendencias(&g));
}

// ---------- o roupeiro de fábrica ----------

#[test]
fn roupeiro_de_fabrica_gera_sem_pendencia_nem_achado() {
    let mut p = projeto_com(Some(roupeiro()));
    let (res, _) = recalcular_movel(&mut p, id(MOVEL), &mut IdsSequenciais::novo(INICIO_IDS))
        .expect("recalcular");
    assert!(res.pendencias.is_empty(), "{:?}", res.pendencias);
    let achados = verificar(&p);
    assert!(
        !achados.iter().any(|a| a.nivel == Nivel::Erro),
        "{}",
        texto(&achados)
    );
}

#[test]
fn duas_folhas_larguras_sobreposicao_planos_alturas_e_y() {
    let g = gerar_com_catalogo(&roupeiro(), |_| {});
    // Vão: 15 a 1785 (1770 mm); folga lateral 2 → 17 a 1783 (1766); com a sobreposição de 20,
    // as duas folhas somam 1786, de 893 cada.
    let (f0, f1) = (folha(&g, 0), folha(&g, 1));
    assert_faixa(f0[0], (17.0, 910.0), "x da folha 0");
    assert_faixa(f1[0], (890.0, 1783.0), "x da folha 1");
    // A sobreposição é de 20 mm.
    assert!(perto(f0[0].1 - f1[0].0, 20.0));
    // Altura livre 115 a 2485 (2370); menos 40 de desconto, centrada: 135 a 2465.
    assert_faixa(f0[2], (135.0, 2465.0), "z da folha 0");
    assert_faixa(f1[2], (135.0, 2465.0), "z da folha 1");
    // Planos: a folha 0 atrás (eixo a 33,5 = 22,5 + 11), a folha 1 na frente (a 11,5); a
    // espessura é a do material das frentes (18).
    assert_faixa(f0[1], (24.5, 42.5), "y da folha 0");
    assert_faixa(f1[1], (2.5, 20.5), "y da folha 1");
    // Espessura de frente e o papel.
    let c = chapa(&g, 0, 2, Papel::PortaCorrer, 0);
    assert_eq!(c.papel, Papel::PortaCorrer);
    assert_eq!(c.espessura, mm(18.0));
    assert_eq!(c.material, id(MDF18));
}

#[test]
fn folhas_levam_fita_e_veio_como_as_portas() {
    let g = gerar_com_catalogo(&roupeiro(), |_| {});
    let correr = chapa(&g, 0, 2, Papel::PortaCorrer, 0);
    let ref_porta = {
        let r = balcao(&materiais_partida(), &ferragens_partida());
        gerar_com_catalogo(&r, |_| {})
    };
    let porta = chapa(&ref_porta, 0, 2, Papel::Porta, 0);
    assert_eq!(correr.veio, porta.veio, "veio vertical, como a porta");
    // A mesma regra de fita das frentes: o mesmo número de bordas com fita.
    let bordas = |c: &Chapa| {
        Borda::TODAS
            .iter()
            .filter(|b| c.fitas.obter(**b).is_some())
            .count()
    };
    assert_eq!(bordas(correr), bordas(porta));
}

#[test]
fn trilho_do_roupeiro_tem_duas_metades_com_o_comprimento_do_vao() {
    let g = gerar_com_catalogo(&roupeiro(), |_| {});
    let trilhos = do_tipo(&g, TipoFerragem::Trilho);
    assert_eq!(trilhos.len(), 2, "superior e inferior");
    for t in &trilhos {
        assert_eq!(t.ferragem.item, id(TRILHO));
        assert_eq!(t.ferragem.comprimento_nominal, Some(mm(1770.0)));
        assert_eq!(t.ferragem.chapas.len(), 2);
    }
    // Uma no tampo e outra na base, ambas com a folha 0.
    let papeis: Vec<Papel> = trilhos
        .iter()
        .map(|t| {
            let recebe = t.ferragem.chapas[0];
            g.chapas
                .iter()
                .find(|c| c.id == recebe)
                .expect("peça")
                .chapa
                .papel
                .clone()
        })
        .collect();
    assert!(
        papeis.contains(&Papel::Tampo) && papeis.contains(&Papel::Base),
        "{papeis:?}"
    );
    let folha0 = chapa_id(&g, 0, 2, Papel::PortaCorrer, 0);
    assert!(trilhos.iter().all(|t| t.ferragem.chapas[1] == folha0));
}

fn chapa_id(g: &Geracao, trecho: u8, no: u32, papel: Papel, indice: u16) -> Id<Chapa> {
    let k = Chave::no_trecho(trecho, no, papel, indice);
    g.chapas
        .iter()
        .find(|c| c.chapa.chave() == Some(&k))
        .map(|c| c.id)
        .unwrap_or_else(|| panic!("sem chapa {k}"))
}

#[test]
fn uma_roldana_por_folha_sem_usinagem() {
    let g = gerar_com_catalogo(&roupeiro(), |_| {});
    let roldanas = do_tipo(&g, TipoFerragem::Roldana);
    assert_eq!(roldanas.len(), 2);
    for (i, r) in roldanas.iter().enumerate() {
        assert_eq!(r.ferragem.item, id(ROLDANAS));
        assert_eq!(r.ferragem.chapas.len(), 1);
        let k = r.ferragem.chave().expect("chave");
        assert_eq!(
            k.chapas.primeira,
            Chave::no_trecho(0, 2, Papel::PortaCorrer, i as u16)
        );
    }
    // Nenhuma usinagem sai das roldanas.
    let ids: Vec<_> = roldanas.iter().map(|r| r.id).collect();
    for c in &g.chapas {
        assert!(c.chapa.usinagens.iter().all(|u| match u.origem() {
            OrigemUsinagem::Ferragem(f) => !ids.contains(&f),
            _ => true,
        }));
    }
}

#[test]
fn puxador_de_cada_folha_no_canto_de_fora() {
    let g = gerar_com_catalogo(&roupeiro(), |_| {});
    let puxadores = do_tipo(&g, TipoFerragem::Puxador);
    assert_eq!(puxadores.len(), 2, "um por folha");
    // Folha 0 (a da esquerda): furos na metade esquerda da folha; folha 1: na direita.
    for (i, esquerda) in [(0_u16, true), (1, false)] {
        let c = chapa(&g, 0, 2, Papel::PortaCorrer, i);
        let [(x0, x1), ..] = caixa(c);
        let meio = (x0 + x1) / 2.0;
        let g_c = ChapaNoEspaco::de_chapa(c).expect("geometria");
        let furos: Vec<_> = c
            .usinagens
            .iter()
            .filter_map(|u| match u {
                Usinagem::Furo { face, x, y, .. } => Some(g_c.ponto_da_face(*face, *x, *y)),
                _ => None,
            })
            .collect();
        assert!(!furos.is_empty(), "folha {i} sem puxador");
        for p in furos {
            let px = p[0].mm();
            assert_eq!(px < meio, esquerda, "folha {i}: furo em x = {px}");
        }
    }
}

// ---------- 3 folhas, planos e largura fixa ----------

fn com_folhas(r: &mut Receita, larguras: Vec<Tamanho>) {
    r.trechos[0].frentes[0]
        .correr
        .as_mut()
        .expect("correr")
        .larguras = larguras;
}

#[test]
fn tres_folhas_com_tres_planos() {
    let mut r = roupeiro();
    com_folhas(&mut r, vec![Tamanho::Proporcao(1); 3]);
    let g = gerar_com_catalogo(&r, |c| {
        com_trilho(c, |t| {
            t.planos = 3;
            t.largura = mm(60.0);
        });
    });
    assert!(g.pendencias.is_empty(), "{}", texto_das_pendencias(&g));
    // 1766 + 2 · 20 = 1806 → 602 cada; começos: 17, 17 + 602 − 20 = 599, 1181.
    let f: Vec<_> = (0..3).map(|i| folha(&g, i)).collect();
    assert_faixa(f[0][0], (17.0, 619.0), "folha 0");
    assert_faixa(f[1][0], (599.0, 1201.0), "folha 1");
    assert_faixa(f[2][0], (1181.0, 1783.0), "folha 2");
    // Planos a 22 mm, centrados nos 60 mm do trilho: eixos em 30 + 22, 30 e 30 − 22.
    assert_faixa(f[0][1], (43.0, 61.0), "plano 0 (trás)");
    assert_faixa(f[1][1], (21.0, 39.0), "plano 1");
    assert_faixa(f[2][1], (-1.0, 17.0), "plano 2 (frente)");
    // O interior recua 60 + 5 = 65.
    let prat = chapa(&g, 0, 1, Papel::PrateleiraRegulavel, 0);
    assert!(perto(caixa(prat)[1].0, 65.0), "{:?}", caixa(prat));
}

#[test]
fn quatro_folhas_em_dois_planos_alternam() {
    let mut r = roupeiro();
    com_folhas(&mut r, vec![Tamanho::Proporcao(1); 4]);
    let g = gerar_com_catalogo(&r, |_| {});
    let y: Vec<_> = (0..4).map(|i| folha(&g, i)[1].0).collect();
    assert!(perto(y[0], 24.5) && perto(y[2], 24.5), "{y:?}");
    assert!(perto(y[1], 2.5) && perto(y[3], 2.5), "{y:?}");
}

#[test]
fn largura_fixa_numa_folha_e_a_outra_divide_o_resto() {
    let mut r = roupeiro();
    com_folhas(
        &mut r,
        vec![Tamanho::Fixo(mm(600.0)), Tamanho::Proporcao(1)],
    );
    let g = gerar_com_catalogo(&r, |_| {});
    assert!(g.pendencias.is_empty(), "{}", texto_das_pendencias(&g));
    let (f0, f1) = (folha(&g, 0), folha(&g, 1));
    assert_faixa(f0[0], (17.0, 617.0), "folha fixa");
    // O resto: 1786 − 600 = 1186, que começa em 617 − 20.
    assert_faixa(f1[0], (597.0, 1783.0), "folha proporcional");
}

#[test]
fn tres_folhas_com_uma_fixa_redistribuem_nas_outras() {
    let mut r = roupeiro();
    com_folhas(
        &mut r,
        vec![
            Tamanho::Proporcao(1),
            Tamanho::Fixo(mm(700.0)),
            Tamanho::Proporcao(1),
        ],
    );
    let g = gerar_com_catalogo(&r, |_| {});
    // 1766 + 40 = 1806; sobram 1106 para duas proporcionais: 553 cada.
    let larguras: Vec<f64> = (0..3)
        .map(|i| {
            let [(a, b), ..] = folha(&g, i);
            b - a
        })
        .collect();
    assert!(
        perto(larguras[0], 553.0) && perto(larguras[1], 700.0) && perto(larguras[2], 553.0),
        "{larguras:?}"
    );
}

#[test]
fn largura_fixa_que_nao_cabe_nao_gera_folhas() {
    let mut r = roupeiro();
    com_folhas(
        &mut r,
        vec![Tamanho::Fixo(mm(2000.0)), Tamanho::Proporcao(1)],
    );
    let g = gerar_com_catalogo(&r, |_| {});
    assert!(!tem(&g, 0, 2, Papel::PortaCorrer, 0));
    assert!(
        codigos(&g).contains(&CodigoPendencia::MedidaImpossivel),
        "{}",
        texto_das_pendencias(&g)
    );
}

#[test]
fn folha_estreita_demais_nao_gera_folhas() {
    let mut r = roupeiro();
    com_folhas(&mut r, vec![Tamanho::Fixo(mm(80.0)), Tamanho::Proporcao(1)]);
    let g = gerar_com_catalogo(&r, |_| {});
    assert!(!tem(&g, 0, 2, Papel::PortaCorrer, 0));
    let t = texto_das_pendencias(&g);
    assert!(t.contains("menos que o mínimo"), "{t}");
}

// ---------- recuo do interior ----------

#[test]
fn interior_recua_para_o_trilho() {
    // Trilho de 80 mm de largura, recuo frontal de 10 e folga do interior de 5: o interior
    // começa em 95; a prateleira e a divisória recuam juntas (a de recuo próprio de 20 perde).
    let g = gerar_com_catalogo(&roupeiro(), |c| {
        com_trilho(c, |t| {
            t.largura = mm(80.0);
            t.recuo_frontal = mm(10.0);
        });
    });
    let prat = chapa(&g, 0, 1, Papel::PrateleiraRegulavel, 0);
    let div = chapa(&g, 0, 3, Papel::Divisoria, 0);
    assert!(perto(caixa(prat)[1].0, 95.0), "{:?}", caixa(prat));
    assert!(perto(caixa(div)[1].0, 95.0), "{:?}", caixa(div));
}

#[test]
fn prateleira_com_recuo_proprio_maior_mantem_o_dela() {
    let mut r = roupeiro();
    if let Conteudo::Dividido { partes, .. } = &mut r.trechos[0].interior.conteudo
        && let Conteudo::Livre(itens) = &mut partes[0].vao.conteudo
        && let Item::PrateleirasRegulaveis { recuo, .. } = &mut itens[0]
    {
        *recuo = mm(120.0);
    }
    let g = gerar_com_catalogo(&r, |_| {});
    assert!(perto(
        caixa(chapa(&g, 0, 1, Papel::PrateleiraRegulavel, 0))[1].0,
        120.0
    ));
    // A outra parte segue com o recuo do trilho (45 + 5 = 50).
    assert!(perto(
        caixa(chapa(&g, 0, 5, Papel::PrateleiraRegulavel, 0))[1].0,
        50.0
    ));
}

#[test]
fn prateleira_fixa_tambem_recua() {
    let mut r = roupeiro();
    if let Conteudo::Dividido { partes, .. } = &mut r.trechos[0].interior.conteudo {
        partes[1].vao.conteudo = Conteudo::Livre(vec![Item::PrateleiraFixa {
            no: 7,
            altura: Tamanho::Fixo(mm(900.0)),
        }]);
    }
    r.proximo_no = 8;
    let g = gerar_com_catalogo(&r, |c| com_trilho(c, |t| t.largura = mm(70.0)));
    let fixa = chapa(&g, 0, 7, Papel::PrateleiraFixa, 0);
    assert!(perto(caixa(fixa)[1].0, 75.0), "{:?}", caixa(fixa));
}

#[test]
fn sem_a_frente_de_correr_o_interior_nao_recua() {
    let mut r = roupeiro();
    r.trechos[0].frentes.clear();
    let g = gerar_com_catalogo(&r, |c| com_trilho(c, |t| t.largura = mm(200.0)));
    let prat = chapa(&g, 0, 1, Papel::PrateleiraRegulavel, 0);
    // O recuo da própria prateleira (20 de fábrica), não o do trilho.
    assert!(perto(caixa(prat)[1].0, 20.0), "{:?}", caixa(prat));
}

/// O roupeiro com a parte direita trocada por um gaveteiro de 3 gavetas.
fn roupeiro_com_gaveteiro() -> Receita {
    let mut r = roupeiro();
    if let Conteudo::Dividido { partes, .. } = &mut r.trechos[0].interior.conteudo {
        partes[1].vao.conteudo = Conteudo::Livre(vec![Item::Gaveteiro {
            no: 5,
            frentes: vec![Tamanho::Proporcao(1); 3],
            corredica: id(CORREDICA),
            puxador: Some(id(PUXADOR)),
            construcao: Default::default(),
        }]);
    }
    r
}

#[test]
fn gaveteiro_dentro_do_vao_recua_atras_do_trilho_e_mantem_as_frentes() {
    let g = gerar_com_catalogo(&roupeiro_com_gaveteiro(), |_| {});
    assert!(g.pendencias.is_empty(), "{}", texto_das_pendencias(&g));
    // As frentes de gaveta ficam atrás do trilho (y de 50 a 68) e não na frente da caixa.
    for i in 0..3 {
        let f = chapa(&g, 0, 5, Papel::FrenteGaveta, i);
        let y = caixa(f)[1];
        assert_faixa(y, (50.0, 68.0), "frente de gaveta recuada");
    }
    // A caixa da gaveta começa atrás da frente recuada.
    let lateral = chapa(&g, 0, 5, Papel::LateralGaveta, 0);
    assert!(perto(caixa(lateral)[1].0, 68.0), "{:?}", caixa(lateral));
    // Nenhuma peça de gaveta toca a folha mais próxima: a folha da frente vai de 2,5 a 20,5 e
    // a de trás de 24,5 a 42,5, e tudo o que é do gaveteiro começa em 50.
    for c in &g.chapas {
        if matches!(
            c.chapa.papel,
            Papel::FrenteGaveta
                | Papel::LateralGaveta
                | Papel::ContrafrenteGaveta
                | Papel::FundoGaveta
                | Papel::TraseiraGaveta
        ) {
            assert!(
                caixa(&c.chapa)[1].0 >= 50.0 - 0.0001,
                "{:?} {:?}",
                c.chapa.papel,
                caixa(&c.chapa)
            );
        }
    }
}

#[test]
fn gaveteiro_dentro_do_correr_nao_da_conflito_nem_achado_de_erro() {
    let mut p = projeto_com(Some(roupeiro_com_gaveteiro()));
    let (res, _) = recalcular_movel(&mut p, id(MOVEL), &mut IdsSequenciais::novo(INICIO_IDS))
        .expect("recalcular");
    assert!(res.pendencias.is_empty(), "{:?}", res.pendencias);
    let achados = verificar(&p);
    assert!(
        !achados.iter().any(|a| a.nivel == Nivel::Erro),
        "{}",
        texto(&achados)
    );
}

#[test]
fn gaveteiro_fora_do_correr_segue_com_as_frentes_na_frente_da_caixa() {
    // A frente de correr cobre só a parte esquerda; o gaveteiro da direita fica como sempre.
    let mut r = roupeiro_com_gaveteiro();
    r.trechos[0].frentes[0].cobre = vec![3];
    let g = gerar_com_catalogo(&r, |_| {});
    let f = chapa(&g, 0, 5, Papel::FrenteGaveta, 0);
    assert_faixa(caixa(f)[1], (-18.0, 0.0), "frente de gaveta sobreposta");
}

// ---------- trilho: parafusos e canal ----------

#[test]
fn parafusos_do_trilho_quantidade_e_posicao() {
    let g = gerar_com_catalogo(&roupeiro(), |_| {});
    // 1770 mm: pontas a 50, no máximo a cada 400 → 5 intervalos, 6 furos de Ø3 e 10 mm, a 22,5
    // da frente (o meio dos 45 mm do trilho), em x = 50 + k · 334.
    for papel in [Papel::Tampo, Papel::Base] {
        let mut furos = furos_da_ferragem(&g, papel.clone(), TipoFerragem::Trilho);
        furos.sort_by(|a, b| a.0.total_cmp(&b.0));
        assert_eq!(furos.len(), 6, "{papel:?}");
        for (k, (x, y, d, p)) in furos.iter().enumerate() {
            assert!(perto(*x, 50.0 + 334.0 * k as f64), "x{k} = {x}");
            assert!(perto(*y, 22.5), "y = {y}");
            assert!(perto(*d, 3.0) && perto(*p, 10.0));
        }
    }
}

#[test]
fn parafusos_seguem_a_regra_do_catalogo() {
    let g = gerar_com_catalogo(&roupeiro(), |c| {
        com_trilho(c, |t| {
            t.fixacao = FixacaoTrilho::Parafusos {
                diametro: mm(4.0),
                profundidade: mm(9.0),
                distancia_pontas: mm(100.0),
                espacamento_maximo: mm(1000.0),
            };
        });
    });
    let mut furos = furos_da_ferragem(&g, Papel::Tampo, TipoFerragem::Trilho);
    furos.sort_by(|a, b| a.0.total_cmp(&b.0));
    // 1570 de útil, passo máximo de 1000 → 2 intervalos, 3 furos: 100, 885, 1670.
    assert_eq!(furos.len(), 3);
    assert!(
        perto(furos[0].0, 100.0) && perto(furos[1].0, 885.0) && perto(furos[2].0, 1670.0),
        "{furos:?}"
    );
    assert!(perto(furos[0].2, 4.0) && perto(furos[0].3, 9.0));
}

#[test]
fn canal_do_trilho_um_rasgo_por_plano_na_face_interna() {
    let g = gerar_com_catalogo(&roupeiro(), |c| {
        com_trilho(c, |t| t.fixacao = FixacaoTrilho::canal_inicial());
    });
    let ids: Vec<_> = do_tipo(&g, TipoFerragem::Trilho)
        .iter()
        .map(|f| f.id)
        .collect();
    for papel in [Papel::Tampo, Papel::Base] {
        let c = g
            .chapas
            .iter()
            .find(|c| c.chapa.papel == papel)
            .expect("peça");
        let rasgos: Vec<_> = c
            .chapa
            .usinagens
            .iter()
            .filter(|u| matches!(u, Usinagem::Rasgo { origem: OrigemUsinagem::Ferragem(f), .. } if ids.contains(f)))
            .collect();
        assert_eq!(rasgos.len(), 2, "{papel:?}: um por plano");
        let mut ys = Vec::new();
        for u in rasgos {
            let Usinagem::Rasgo {
                de,
                ate,
                largura,
                profundidade,
                ..
            } = u
            else {
                unreachable!()
            };
            assert!(perto(largura.mm(), 6.0) && perto(profundidade.mm(), 8.0));
            // Ao longo do trilho inteiro (1770 mm), no eixo de cada plano.
            assert!(
                perto(
                    (ate.x - de.x).mm().abs() + (ate.y - de.y).mm().abs(),
                    1770.0
                ),
                "{de:?} {ate:?}"
            );
            ys.push(if de.y == ate.y { de.y.mm() } else { de.x.mm() });
        }
        ys.sort_by(f64::total_cmp);
        assert!(perto(ys[0], 11.5) && perto(ys[1], 33.5), "{ys:?}");
    }
    // Sem furos de parafuso.
    assert!(furos_da_ferragem(&g, Papel::Tampo, TipoFerragem::Trilho).is_empty());
}

#[test]
fn comprimento_do_trilho_desconta_dos_dois_lados() {
    let g = gerar_com_catalogo(&roupeiro(), |c| {
        com_trilho(c, |t| t.comprimento_desconto = mm(10.0));
    });
    for t in do_tipo(&g, TipoFerragem::Trilho) {
        assert_eq!(t.ferragem.comprimento_nominal, Some(mm(1760.0)));
    }
    // Primeiro furo: pontas a 50 a partir de 15 + 5 = 20 (x do móvel) → 50 na peça.
    let mut furos = furos_da_ferragem(&g, Papel::Tampo, TipoFerragem::Trilho);
    furos.sort_by(|a, b| a.0.total_cmp(&b.0));
    assert!(perto(furos[0].0, 55.0), "{furos:?}");
}

// ---------- pendências ----------

#[test]
fn sem_tampo_o_trilho_de_cima_nao_e_colocado() {
    let mut r = roupeiro();
    r.trechos[0].caixa.tampo = Tampo::Nenhum;
    let g = gerar_com_catalogo(&r, |_| {});
    assert_eq!(do_tipo(&g, TipoFerragem::Trilho).len(), 1, "só o de baixo");
    assert!(tem(&g, 0, 2, Papel::PortaCorrer, 0), "as folhas saem");
    assert!(
        codigos(&g).contains(&CodigoPendencia::FrenteInvalida),
        "{}",
        texto_das_pendencias(&g)
    );
    assert!(texto_das_pendencias(&g).contains("de cima"));
}

#[test]
fn com_travessas_no_lugar_do_tampo_o_trilho_de_cima_nao_e_colocado() {
    let mut r = roupeiro();
    r.trechos[0].caixa.tampo = Tampo::Travessas { largura: mm(100.0) };
    let g = gerar_com_catalogo(&r, |_| {});
    assert_eq!(do_tipo(&g, TipoFerragem::Trilho).len(), 1);
    assert!(
        texto_das_pendencias(&g).contains("travessas"),
        "{}",
        texto_das_pendencias(&g)
    );
}

#[test]
fn sem_trilho_as_folhas_saem_o_interior_nao_recua_e_ha_pendencia() {
    let mut r = roupeiro();
    r.trechos[0].frentes[0].correr.as_mut().unwrap().trilho = None;
    let g = gerar_com_catalogo(&r, |c| com_trilho(c, |t| t.largura = mm(200.0)));
    assert!(tem(&g, 0, 2, Papel::PortaCorrer, 0) && tem(&g, 0, 2, Papel::PortaCorrer, 1));
    assert!(do_tipo(&g, TipoFerragem::Trilho).is_empty());
    assert!(codigos(&g).contains(&CodigoPendencia::ItemAusente));
    assert!(texto_das_pendencias(&g).contains("sem trilho"));
    // O interior não recuou: a prateleira fica no recuo próprio (20 de fábrica).
    assert!(perto(
        caixa(chapa(&g, 0, 1, Papel::PrateleiraRegulavel, 0))[1].0,
        20.0
    ));
}

#[test]
fn trilho_com_regra_de_outro_tipo_e_pendencia_de_regra_errada() {
    let mut r = roupeiro();
    r.trechos[0].frentes[0].correr.as_mut().unwrap().trilho = Some(id(PUXADOR));
    let g = gerar_com_catalogo(&r, |_| {});
    assert!(
        codigos(&g).contains(&CodigoPendencia::RegraErrada),
        "{}",
        texto_das_pendencias(&g)
    );
    assert!(do_tipo(&g, TipoFerragem::Trilho).is_empty());
    assert!(tem(&g, 0, 2, Papel::PortaCorrer, 0));
}

#[test]
fn trilho_fora_do_catalogo_e_pendencia_de_item_ausente() {
    let mut r = roupeiro();
    r.trechos[0].frentes[0].correr.as_mut().unwrap().trilho = Some(id(999));
    let g = gerar_com_catalogo(&r, |_| {});
    assert!(codigos(&g).contains(&CodigoPendencia::ItemAusente));
    assert!(do_tipo(&g, TipoFerragem::Trilho).is_empty());
}

#[test]
fn roldanas_com_regra_de_outro_tipo_nao_sao_colocadas() {
    let mut r = roupeiro();
    r.trechos[0].frentes[0].correr.as_mut().unwrap().roldanas = Some(id(PUXADOR));
    let g = gerar_com_catalogo(&r, |_| {});
    assert!(codigos(&g).contains(&CodigoPendencia::RegraErrada));
    assert!(do_tipo(&g, TipoFerragem::Roldana).is_empty());
}

#[test]
fn sem_roldanas_so_o_trilho() {
    let mut r = roupeiro();
    r.trechos[0].frentes[0].correr.as_mut().unwrap().roldanas = None;
    let g = gerar_com_catalogo(&r, |_| {});
    assert!(do_tipo(&g, TipoFerragem::Roldana).is_empty());
    assert_eq!(do_tipo(&g, TipoFerragem::Trilho).len(), 2);
    assert!(g.pendencias.is_empty(), "{}", texto_das_pendencias(&g));
}

#[test]
fn montagem_externa_e_recusada_com_pendencia_clara() {
    let mut r = roupeiro();
    r.trechos[0].frentes[0].correr.as_mut().unwrap().montagem = MontagemCorrer::Externa;
    let g = gerar_com_catalogo(&r, |_| {});
    assert!(!tem(&g, 0, 2, Papel::PortaCorrer, 0));
    assert!(do_tipo(&g, TipoFerragem::Trilho).is_empty());
    assert!(codigos(&g).contains(&CodigoPendencia::NaoImplementado));
    assert!(texto_das_pendencias(&g).contains("ainda não está disponível"));
    // E o interior não recua.
    assert!(perto(
        caixa(chapa(&g, 0, 1, Papel::PrateleiraRegulavel, 0))[1].0,
        20.0
    ));
}

#[test]
fn frente_que_nao_cobre_todos_os_vaos_do_vao_das_portas_e_invalida() {
    // Três partes (3, 4 e 6): a frente cobre só a 3 e a 4, que não são o vão inteiro.
    let mut r = roupeiro();
    if let Conteudo::Dividido { partes, .. } = &mut r.trechos[0].interior.conteudo {
        partes.push(Parte::nova(
            Tamanho::Proporcao(1),
            Vao {
                no: 6,
                conteudo: Conteudo::Livre(vec![]),
            },
        ));
    }
    r.trechos[0].frentes[0].cobre = vec![3, 4];
    r.proximo_no = 7;
    let g = gerar_com_catalogo(&r, |_| {});
    assert!(!tem(&g, 0, 2, Papel::PortaCorrer, 0));
    assert!(do_tipo(&g, TipoFerragem::Trilho).is_empty());
    assert!(codigos(&g).contains(&CodigoPendencia::FrenteInvalida));
    let t = texto_das_pendencias(&g);
    assert!(t.contains("vão das portas") && t.contains('6'), "{t}");
}

#[test]
fn frente_que_cobre_so_uma_parte_inteira_e_o_proprio_vao_das_portas() {
    // Cobrir só o nó 3 (um vão-folha inteiro) é válido: o vão das portas é o 3.
    let mut r = roupeiro();
    r.trechos[0].frentes[0].cobre = vec![3];
    let g = gerar_com_catalogo(&r, |_| {});
    assert!(g.pendencias.is_empty(), "{}", texto_das_pendencias(&g));
    // Folhas só no vão da esquerda: de 17 (15 + 2) até a divisória menos 2.
    let [x, ..] = folha(&g, 1);
    assert!(x.1 < 900.0, "{x:?}");
    // O interior da outra parte não recua.
    assert!(perto(
        caixa(chapa(&g, 0, 5, Papel::PrateleiraRegulavel, 0))[1].0,
        20.0
    ));
    // E o trilho vai nas peças de cima e de baixo desse vão (tampo e base), com o comprimento dele.
    let trilhos = do_tipo(&g, TipoFerragem::Trilho);
    assert_eq!(trilhos.len(), 2);
    assert!(
        trilhos[0]
            .ferragem
            .comprimento_nominal
            .expect("comprimento")
            < mm(900.0)
    );
}

#[test]
fn duas_frentes_de_correr_sobre_o_mesmo_vao_a_segunda_e_conflito() {
    let mut r = roupeiro();
    let mut outra = r.trechos[0].frentes[0].clone();
    outra.no = 9;
    r.trechos[0].frentes.push(outra);
    r.proximo_no = 10;
    let g = gerar_com_catalogo(&r, |_| {});
    assert!(codigos(&g).contains(&CodigoPendencia::ReceitaEmConflito));
    assert!(!tem(&g, 0, 9, Papel::PortaCorrer, 0));
    assert!(tem(&g, 0, 2, Papel::PortaCorrer, 0));
}

#[test]
fn vao_raso_depois_do_trilho_avisa() {
    let mut r = roupeiro();
    r.trechos[0].caixa.profundidade = mm(120.0);
    let g = gerar_com_catalogo(&r, |_| {});
    assert!(
        texto_das_pendencias(&g).contains("raso"),
        "{}",
        texto_das_pendencias(&g)
    );
}

#[test]
fn trilho_alto_demais_para_o_vao_nao_gera_folhas() {
    let g = gerar_com_catalogo(&roupeiro(), |c| {
        com_trilho(c, |t| t.desconto_altura = mm(3000.0));
    });
    assert!(!tem(&g, 0, 2, Papel::PortaCorrer, 0));
    assert!(codigos(&g).contains(&CodigoPendencia::MedidaImpossivel));
}

// ---------- ajustes ----------

#[test]
fn suprimir_a_folha_zero_leva_o_trilho_junto_com_pendencia() {
    let r = roupeiro();
    let cat = catalogo();
    let (vazio_c, vazio_f) = (BTreeMap::new(), BTreeMap::new());
    let ajustes = [Ajuste {
        alvo: Alvo::Chapa(Chave::no_trecho(0, 2, Papel::PortaCorrer, 0)),
        mudanca: Mudanca::Suprimir,
    }];
    let g = gerar(
        &Entrada {
            movel: id(MOVEL),
            receita: &r,
            ajustes: &ajustes,
            catalogo: &cat,
            chapas_existentes: &vazio_c,
            ferragens_existentes: &vazio_f,
        },
        &mut IdsSequenciais::novo(INICIO_IDS),
    )
    .expect("geração");
    assert!(!tem(&g, 0, 2, Papel::PortaCorrer, 0));
    assert!(tem(&g, 0, 2, Papel::PortaCorrer, 1));
    assert!(do_tipo(&g, TipoFerragem::Trilho).is_empty());
    assert!(
        codigos(&g).contains(&CodigoPendencia::SuprimidaLevouFerragem),
        "{}",
        texto_das_pendencias(&g)
    );
}

// ---------- determinismo e chaves ----------

#[test]
fn a_geracao_e_deterministica_e_as_chaves_sao_estaveis() {
    let a = gerar_com_catalogo(&roupeiro(), |_| {});
    let b = gerar_com_catalogo(&roupeiro(), |_| {});
    assert_eq!(a, b);
    // Trocar o número de folhas não muda a chave das que já existem.
    let mut r = roupeiro();
    com_folhas(&mut r, vec![Tamanho::Proporcao(1); 3]);
    let tres = gerar_com_catalogo(&r, |_| {});
    for i in 0..2 {
        assert!(tem(&tres, 0, 2, Papel::PortaCorrer, i));
    }
    assert!(tem(&tres, 0, 2, Papel::PortaCorrer, 2));
    assert_eq!(do_tipo(&tres, TipoFerragem::Roldana).len(), 3);
}

// ---------- móvel com dois trechos: o trilho só no trecho B ----------

/// O trecho B é o roupeiro (nós a partir de 10); o A é o balcão comum.
fn dois_trechos() -> Receita {
    let mut r = balcao(&materiais_partida(), &ferragens_partida());
    let mut b = roupeiro().trechos.remove(0);
    b.caixa.largura = mm(1200.0);
    fn renumerar(v: &mut Vao) {
        v.no += 10;
        match &mut v.conteudo {
            Conteudo::Livre(itens) => {
                for i in itens {
                    if let Item::PrateleirasRegulaveis { no, .. } = i {
                        *no += 10;
                    }
                }
            }
            Conteudo::Dividido { partes, .. } => {
                partes.iter_mut().for_each(|p| renumerar(&mut p.vao))
            }
        }
    }
    renumerar(&mut b.interior);
    b.frentes[0].no += 10;
    b.frentes[0].cobre = vec![10];
    r.trechos.push(b);
    r.proximo_no = 20;
    r
}

#[test]
fn trecho_b_com_correr_trilho_so_do_trecho_b() {
    let g = gerar_com_catalogo(&dois_trechos(), |_| {});
    assert!(g.pendencias.is_empty(), "{}", texto_das_pendencias(&g));
    // O trecho A (800 mm) não tem folhas; o B começa em x = 800.
    assert!(!tem(&g, 0, 2, Papel::PortaCorrer, 0));
    let f0 = caixa(chapa(&g, 1, 12, Papel::PortaCorrer, 0));
    let f1 = caixa(chapa(&g, 1, 12, Papel::PortaCorrer, 1));
    // Vão do trecho B: 800 + 15 a 800 + 1185; folga 2 → 817 a 1983; sobreposição de 20.
    assert!(perto(f0[0].0, 817.0), "{f0:?}");
    assert!(perto(f1[0].1, 1983.0), "{f1:?}");
    let trilhos = do_tipo(&g, TipoFerragem::Trilho);
    assert_eq!(trilhos.len(), 2);
    for t in trilhos {
        let k = t.ferragem.chave().expect("chave");
        assert_eq!(k.chapas.primeira.trecho, 1, "{k:?}");
        assert_eq!(t.ferragem.comprimento_nominal, Some(mm(1170.0)));
    }
    assert_eq!(do_tipo(&g, TipoFerragem::Roldana).len(), 2);
    // O interior do trecho A não recuou: a prateleira do balcão fica no recuo próprio.
    assert!(perto(
        caixa(chapa(&g, 0, 1, Papel::PrateleiraRegulavel, 0))[1].0,
        20.0
    ));
    // O furo do trilho no tampo do trecho B está dentro dele (x local do tampo, não do móvel).
    let furos = furos_da_ferragem(&g, Papel::Tampo, TipoFerragem::Trilho);
    assert_eq!(furos.len(), 4, "1170 mm: 3 intervalos, 4 furos");
    assert!(
        furos.iter().all(|f| f.0 >= 0.0 && f.0 <= 1170.0),
        "{furos:?}"
    );
}

#[test]
fn trecho_b_com_correr_passa_na_verificacao() {
    let mut p = projeto_com(Some(dois_trechos()));
    recalcular_movel(&mut p, id(MOVEL), &mut IdsSequenciais::novo(INICIO_IDS)).expect("recalcular");
    let achados = verificar(&p);
    assert!(
        !achados.iter().any(|a| a.nivel == Nivel::Erro),
        "{}",
        texto(&achados)
    );
}
