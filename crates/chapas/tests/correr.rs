//! Portas de correr com trilho (PR E, parte 1; a montagem por fora no fim do arquivo): vão das portas, folhas (larguras, sobreposição,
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

/// Sem achado de erro **e sem colisão** (`CH016`, que é só aviso: a colisão das folhas com o
/// tampo e a base avançados, ou das frentes de gaveta com as folhas, passava despercebida quando
/// os testes só olhavam o nível de erro).
fn sem_erro_nem_colisao(achados: &[Achado]) {
    assert!(
        !achados
            .iter()
            .any(|a| a.nivel == Nivel::Erro || a.codigo.to_string() == "CH016"),
        "{}",
        texto(achados)
    );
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
fn versao_do_motor_e_14() {
    assert_eq!(chapas::VERSAO_MOTOR, 14);
    assert_eq!(roupeiro().motor, chapas::VERSAO_MOTOR);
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
    sem_erro_nem_colisao(&achados);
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
            t.largura = mm(62.0);
        });
    });
    assert!(g.pendencias.is_empty(), "{}", texto_das_pendencias(&g));
    // 1766 + 2 · 20 = 1806 → 602 cada; começos: 17, 17 + 602 − 20 = 599, 1181.
    let f: Vec<_> = (0..3).map(|i| folha(&g, i)).collect();
    assert_faixa(f[0][0], (17.0, 619.0), "folha 0");
    assert_faixa(f[1][0], (599.0, 1201.0), "folha 1");
    assert_faixa(f[2][0], (1181.0, 1783.0), "folha 2");
    // Planos a 22 mm, centrados nos 62 mm do trilho (os 3 planos pedem 2 · 22 + 18 = 62: nem um
    // milímetro de sobra): eixos em 31 + 22, 31 e 31 − 22; as folhas ocupam de 0 a 62.
    assert_faixa(f[0][1], (44.0, 62.0), "plano 0 (trás)");
    assert_faixa(f[1][1], (22.0, 40.0), "plano 1");
    assert_faixa(f[2][1], (0.0, 18.0), "plano 2 (frente)");
    // O interior recua 62 + 5 = 67.
    let prat = chapa(&g, 0, 1, Papel::PrateleiraRegulavel, 0);
    assert!(perto(caixa(prat)[1].0, 67.0), "{:?}", caixa(prat));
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
    sem_erro_nem_colisao(&achados);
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
    r.cantos.push(modelo::Canto {
        virada: modelo::Lado::Direita,
        passa: modelo::Passa::Segundo,
        tipo: modelo::TipoDeCanto::Cego,
        regua: modelo::Medida::ZERO,
    });
    r.proximo_no = 20;
    r
}

#[test]
fn trecho_b_com_correr_trilho_so_do_trecho_b() {
    let g = gerar_com_catalogo(&dois_trechos(), |_| {});
    assert!(g.pendencias.is_empty(), "{}", texto_das_pendencias(&g));
    // O trecho A (800 mm) não tem folhas; o B é o trecho que passa e começa na origem.
    assert!(!tem(&g, 0, 2, Papel::PortaCorrer, 0));
    let f0 = caixa(chapa(&g, 1, 12, Papel::PortaCorrer, 0));
    let f1 = caixa(chapa(&g, 1, 12, Papel::PortaCorrer, 1));
    // Vão do trecho B: 15 a 1185; folga 2 → 17 a 1183; sobreposição de 20.
    assert!(perto(f0[0].0, 17.0), "{f0:?}");
    assert!(perto(f1[0].1, 1183.0), "{f1:?}");
    let trilhos = do_tipo(&g, TipoFerragem::Trilho);
    assert_eq!(trilhos.len(), 2);
    for t in trilhos {
        let k = t.ferragem.chave().expect("chave");
        assert_eq!(k.chapas.primeira.trecho, 1, "{k:?}");
        assert_eq!(t.ferragem.comprimento_nominal, Some(mm(1170.0)));
    }
    assert_eq!(do_tipo(&g, TipoFerragem::Roldana).len(), 2);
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
    sem_erro_nem_colisao(&achados);
}

// ---------- montagem por fora (Externa) ----------

fn roupeiro_por_fora() -> Receita {
    let mut r = roupeiro();
    r.trechos[0].frentes[0].correr.as_mut().unwrap().montagem = MontagemCorrer::Externa;
    r
}

/// A geração com os identificadores de `base` onde as chaves existem (para comparar duas
/// gerações sem que o número de peças novas desloque os identificadores).
fn gerar_mantendo_ids(receita: &Receita, base: &Geracao) -> Geracao {
    let chapas: BTreeMap<_, _> = base
        .chapas
        .iter()
        .filter_map(|c| Some((c.chapa.chave()?.clone(), c.id)))
        .collect();
    let ferragens: BTreeMap<_, _> = base
        .ferragens
        .iter()
        .filter_map(|f| Some((f.ferragem.chave()?.clone(), f.id)))
        .collect();
    gerar(
        &Entrada {
            movel: id(MOVEL),
            receita,
            ajustes: &[],
            catalogo: &catalogo(),
            chapas_existentes: &chapas,
            ferragens_existentes: &ferragens,
        },
        &mut IdsSequenciais::novo(INICIO_IDS + 5000),
    )
    .expect("geração")
}

/// Os furos de uma ferragem de um tipo na chapa, como pontos do móvel (x, y, z), em mm.
fn furos_no_movel(g: &Geracao, papel: Papel, tipo: TipoFerragem) -> Vec<[f64; 3]> {
    let ids: Vec<_> = do_tipo(g, tipo).iter().map(|f| f.id).collect();
    let mut v = Vec::new();
    for c in g.chapas.iter().filter(|c| c.chapa.papel == papel) {
        let geo = ChapaNoEspaco::de_chapa(&c.chapa).expect("geometria");
        for u in &c.chapa.usinagens {
            if let Usinagem::Furo {
                face,
                x,
                y,
                origem: OrigemUsinagem::Ferragem(f),
                ..
            } = u
                && ids.contains(f)
            {
                v.push(geo.ponto_da_face(*face, *x, *y).map(Medida::mm));
            }
        }
    }
    v.sort_by(|a, b| a.partial_cmp(b).expect("finito"));
    v
}

#[test]
fn por_fora_duas_folhas_x_y_e_altura() {
    let g = gerar_com_catalogo(&roupeiro_por_fora(), |_| {});
    assert!(g.pendencias.is_empty(), "{}", texto_das_pendencias(&g));
    let (f0, f1) = (folha(&g, 0), folha(&g, 1));
    // De face de fora a face de fora (0 a 1800), menos 2 de folga: 1796 + 20 = 1816, 908 cada.
    assert_faixa(f0[0], (2.0, 910.0), "x da folha 0");
    assert_faixa(f1[0], (890.0, 1798.0), "x da folha 1");
    // Mesma altura da montagem por dentro: 135 a 2465 (115 a 2485 livres, menos 40, centrada).
    assert_faixa(f0[2], (135.0, 2465.0), "z da folha 0");
    assert_faixa(f1[2], (135.0, 2465.0), "z da folha 1");
    // Planos espelhados para a faixa de −45 a 0: a folha 0 (de trás) com o eixo em −11,5, a 1
    // em −33,5; espessura 18.
    assert_faixa(f0[1], (-20.5, -2.5), "y da folha 0");
    assert_faixa(f1[1], (-42.5, -24.5), "y da folha 1");
    // Tudo na frente da caixa: nenhuma folha encosta nas laterais (y de 0 a 560).
    assert!(f0[1].1 <= 0.0 && f1[1].1 <= 0.0);
    // Uma roldana por folha e um puxador por folha, como por dentro.
    assert_eq!(do_tipo(&g, TipoFerragem::Roldana).len(), 2);
    assert_eq!(do_tipo(&g, TipoFerragem::Puxador).len(), 2);
}

#[test]
fn por_fora_tres_folhas_em_tres_planos_e_recuo_frontal() {
    let mut r = roupeiro_por_fora();
    com_folhas(&mut r, vec![Tamanho::Proporcao(1); 3]);
    let g = gerar_com_catalogo(&r, |c| {
        com_trilho(c, |t| {
            t.planos = 3;
            t.distancia_entre_planos = mm(20.0);
            t.largura = mm(60.0);
            t.recuo_frontal = mm(5.0);
        });
    });
    assert!(g.pendencias.is_empty(), "{}", texto_das_pendencias(&g));
    // 1796 + 2 · 20 = 1836 → 612 cada; começos: 2, 594, 1186.
    let f: Vec<_> = (0..3).map(|i| folha(&g, i)).collect();
    assert_faixa(f[0][0], (2.0, 614.0), "x da folha 0");
    assert_faixa(f[1][0], (594.0, 1206.0), "x da folha 1");
    assert_faixa(f[2][0], (1186.0, 1798.0), "x da folha 2");
    // Faixa do trilho: de −65 (5 + 60) a −5. Eixos por dentro: 5 + 30 + 20 = 55, 35, 15;
    // espelho: 55 − (10 + 60) = −15, −35, −55; folhas de 18 centradas neles.
    assert_faixa(f[0][1], (-24.0, -6.0), "plano 0 (trás)");
    assert_faixa(f[1][1], (-44.0, -26.0), "plano 1");
    assert_faixa(f[2][1], (-64.0, -46.0), "plano 2 (frente)");
    // O tampo e a base avançam 65.
    for papel in [Papel::Tampo, Papel::Base] {
        let c = g.chapas.iter().find(|c| c.chapa.papel == papel).unwrap();
        assert_faixa(caixa(&c.chapa)[1], (-65.0, 560.0), "y do tampo/base");
    }
}

#[test]
fn por_fora_o_tampo_e_a_base_avancam_e_o_resto_da_caixa_fica() {
    let sem = {
        let mut r = roupeiro();
        r.trechos[0].frentes.clear();
        gerar_com_catalogo(&r, |_| {})
    };
    let g = gerar_com_catalogo(&roupeiro_por_fora(), |_| {});
    for papel in [Papel::Tampo, Papel::Base] {
        let antes = chapa(&sem, 0, 0, papel.clone(), 0);
        let depois = chapa(&g, 0, 0, papel.clone(), 0);
        assert_faixa(caixa(antes)[1], (0.0, 560.0), "y sem a frente");
        assert_faixa(caixa(depois)[1], (-45.0, 560.0), "y por fora");
        // X e Z não mudam; a profundidade (a largura da chapa) cresce os 45.
        assert_eq!(caixa(antes)[0], caixa(depois)[0]);
        assert_eq!(caixa(antes)[2], caixa(depois)[2]);
        assert_eq!(
            (depois.comprimento.mm() * depois.largura.mm()).round(),
            ((antes.comprimento.mm() + 45.0) * antes.largura.mm())
                .max((antes.largura.mm() + 45.0) * antes.comprimento.mm())
                .round()
        );
        // A fita da borda da frente segue a regra: o mesmo número de bordas com fita.
        let bordas = |c: &Chapa| {
            Borda::TODAS
                .iter()
                .filter(|b| c.fitas.obter(**b).is_some())
                .count()
        };
        assert_eq!(bordas(antes), bordas(depois));
    }
    // O fundo não anda.
    assert_eq!(
        caixa(chapa(&sem, 0, 0, Papel::Fundo, 0)),
        caixa(chapa(&g, 0, 0, Papel::Fundo, 0))
    );
}

#[test]
fn por_fora_o_interior_e_as_juncoes_ficam_iguais_bit_a_bit() {
    let sem = {
        let mut r = roupeiro();
        r.trechos[0].frentes.clear();
        gerar_com_catalogo(&r, |_| {})
    };
    let g = gerar_mantendo_ids(&roupeiro_por_fora(), &sem);
    // Toda chapa que não é tampo, base nem folha é idêntica (inclusive as usinagens).
    for c in &sem.chapas {
        let papel = &c.chapa.papel;
        if matches!(papel, Papel::Tampo | Papel::Base) {
            continue;
        }
        let depois = g
            .chapas
            .iter()
            .find(|d| d.chapa.chave() == c.chapa.chave())
            .unwrap_or_else(|| panic!("sumiu {:?}", c.chapa.chave()));
        assert_eq!(c, depois, "{:?}", c.chapa.chave());
    }
    // Toda ferragem de junção, suporte e corrediça é idêntica (mesma posição ao longo da junção).
    for f in &sem.ferragens {
        let depois = g
            .ferragens
            .iter()
            .find(|d| d.ferragem.chave() == f.ferragem.chave())
            .unwrap_or_else(|| panic!("sumiu {:?}", f.ferragem.chave()));
        assert_eq!(f, depois, "{:?}", f.ferragem.chave());
    }
    // Os furos de junção da base e do tampo caem nos mesmos pontos do móvel (só mudam as
    // coordenadas locais da chapa, que agora começa 45 mm antes).
    for papel in [Papel::Tampo, Papel::Base] {
        for tipo in [TipoFerragem::Minifix, TipoFerragem::Cavilha] {
            let a = furos_no_movel(&sem, papel.clone(), tipo);
            let b = furos_no_movel(&g, papel.clone(), tipo);
            assert!(!a.is_empty(), "{papel:?} {tipo:?}");
            assert_eq!(a, b, "{papel:?} {tipo:?}");
        }
    }
    // A caixa da gaveta não existe aqui, mas o que sobra de novo é só folha, trilho, roldana e
    // puxador.
    for c in &g.chapas {
        if !sem
            .chapas
            .iter()
            .any(|s| s.chapa.chave() == c.chapa.chave())
        {
            assert_eq!(c.chapa.papel, Papel::PortaCorrer);
        }
    }
}

#[test]
fn por_fora_o_trilho_fica_na_face_interna_da_parte_avancada() {
    let g = gerar_com_catalogo(&roupeiro_por_fora(), |_| {});
    let trilhos = do_tipo(&g, TipoFerragem::Trilho);
    assert_eq!(trilhos.len(), 2);
    for t in &trilhos {
        // De uma face de dentro da lateral à outra (o tampo e a base ficam entre as laterais).
        assert_eq!(t.ferragem.comprimento_nominal, Some(mm(1770.0)));
    }
    // Parafusos no meio da faixa (y = −22,5), na face de baixo do tampo (z = 2485) e na de cima
    // da base (z = 115); 6 furos de x = 15 + 50 + k · 334.
    for (papel, z) in [(Papel::Tampo, 2485.0), (Papel::Base, 115.0)] {
        let furos = furos_no_movel(&g, papel.clone(), TipoFerragem::Trilho);
        assert_eq!(furos.len(), 6, "{papel:?}");
        for (k, p) in furos.iter().enumerate() {
            assert!(perto(p[0], 65.0 + 334.0 * k as f64), "{papel:?} {p:?}");
            assert!(perto(p[1], -22.5), "{papel:?} {p:?}");
            assert!(perto(p[2], z), "{papel:?} {p:?}");
        }
    }
}

#[test]
fn por_fora_canal_um_rasgo_por_plano_no_eixo_de_cada_plano() {
    let g = gerar_com_catalogo(&roupeiro_por_fora(), |c| {
        com_trilho(c, |t| t.fixacao = FixacaoTrilho::canal_inicial());
    });
    let ids: Vec<_> = do_tipo(&g, TipoFerragem::Trilho)
        .iter()
        .map(|f| f.id)
        .collect();
    for (papel, z) in [(Papel::Tampo, 2485.0), (Papel::Base, 115.0)] {
        let c = g
            .chapas
            .iter()
            .find(|c| c.chapa.papel == papel)
            .expect("peça");
        let geo = ChapaNoEspaco::de_chapa(&c.chapa).expect("geometria");
        let mut ys = Vec::new();
        for u in &c.chapa.usinagens {
            if let Usinagem::Rasgo {
                face,
                de,
                ate,
                origem: OrigemUsinagem::Ferragem(f),
                ..
            } = u
                && ids.contains(f)
            {
                let (a, b) = (
                    geo.ponto_da_face(*face, de.x, de.y),
                    geo.ponto_da_face(*face, ate.x, ate.y),
                );
                assert!(perto(a[2].mm(), z) && perto(b[2].mm(), z), "{papel:?}");
                assert!(perto(a[1].mm(), b[1].mm()), "ao longo do X");
                let (x0, x1) = (a[0].mm().min(b[0].mm()), a[0].mm().max(b[0].mm()));
                assert!(perto(x0, 15.0) && perto(x1, 1785.0), "{x0} {x1}");
                ys.push(a[1].mm());
            }
        }
        ys.sort_by(f64::total_cmp);
        assert_eq!(ys.len(), 2, "{papel:?}: um por plano");
        assert!(perto(ys[0], -33.5) && perto(ys[1], -11.5), "{ys:?}");
    }
}

#[test]
fn por_fora_vao_que_nao_vai_da_base_ao_tampo_e_pendencia() {
    // Raiz dividida em duas partes empilhadas; a frente cobre só a de cima.
    let mut r = roupeiro_por_fora();
    r.trechos[0].interior.conteudo = Conteudo::Dividido {
        sentido: Sentido::Horizontal,
        partes: vec![
            Parte::nova(
                Tamanho::Proporcao(1),
                Vao {
                    no: 3,
                    conteudo: Conteudo::Livre(vec![]),
                },
            ),
            Parte::nova(
                Tamanho::Proporcao(1),
                Vao {
                    no: 4,
                    conteudo: Conteudo::Livre(vec![]),
                },
            ),
        ],
    };
    r.trechos[0].frentes[0].cobre = vec![3];
    let g = gerar_com_catalogo(&r, |_| {});
    assert!(!tem(&g, 0, 2, Papel::PortaCorrer, 0));
    assert!(do_tipo(&g, TipoFerragem::Trilho).is_empty());
    assert!(codigos(&g).contains(&CodigoPendencia::FrenteInvalida));
    assert!(
        texto_das_pendencias(&g).contains("da base ao tampo"),
        "{}",
        texto_das_pendencias(&g)
    );
    // Nada avança: o tampo e a base ficam como sempre.
    assert_faixa(
        caixa(chapa(&g, 0, 0, Papel::Tampo, 0))[1],
        (0.0, 560.0),
        "tampo",
    );
}

#[test]
fn por_fora_sem_tampo_avanca_so_a_base_e_nao_poe_o_trilho_de_cima() {
    let mut r = roupeiro_por_fora();
    r.trechos[0].caixa.tampo = Tampo::Nenhum;
    let g = gerar_com_catalogo(&r, |_| {});
    assert_eq!(do_tipo(&g, TipoFerragem::Trilho).len(), 1, "só o de baixo");
    assert!(tem(&g, 0, 2, Papel::PortaCorrer, 0), "as folhas saem");
    assert!(texto_das_pendencias(&g).contains("de cima"));
    assert_faixa(
        caixa(chapa(&g, 0, 0, Papel::Base, 0))[1],
        (-45.0, 560.0),
        "base",
    );
}

#[test]
fn por_fora_sem_base_nao_ha_o_que_avancar_mas_travessas_tambem_nao_servem() {
    let mut r = roupeiro_por_fora();
    r.trechos[0].caixa.tampo = Tampo::Travessas { largura: mm(100.0) };
    let g = gerar_com_catalogo(&r, |_| {});
    assert_eq!(do_tipo(&g, TipoFerragem::Trilho).len(), 1);
    assert!(texto_das_pendencias(&g).contains("travessas"));
    // As travessas não avançam (só a base).
    assert_faixa(
        caixa(chapa(&g, 0, 0, Papel::TravessaFrontal, 0))[1],
        (0.0, 100.0),
        "travessa frontal",
    );
}

#[test]
fn por_fora_vao_de_divisorias_usa_a_regra_de_bordas_da_sobreposicao_total() {
    // A frente cobre só a parte esquerda: a borda da esquerda é a lateral (face de fora + folga)
    // e a da direita é o meio da divisória menos metade de `entre_portas` (3 mm → 1,5).
    let mut r = roupeiro_por_fora();
    r.trechos[0].frentes[0].cobre = vec![3];
    let g = gerar_com_catalogo(&r, |_| {});
    assert!(g.pendencias.is_empty(), "{}", texto_das_pendencias(&g));
    let (f0, f1) = (folha(&g, 0), folha(&g, 1));
    // Vão 3: de 15 a 892,5; divisória de 892,5 a 907,5 (meio em 900): termina em 898,5.
    assert!(perto(f0[0].0, 2.0), "{f0:?}");
    assert!(perto(f1[0].1, 898.5), "{f1:?}");
    // O trilho vai de 15 (face de dentro) ao meio da divisória (900), menos nada.
    let trilhos = do_tipo(&g, TipoFerragem::Trilho);
    assert_eq!(trilhos.len(), 2);
    for t in trilhos {
        assert_eq!(t.ferragem.comprimento_nominal, Some(mm(885.0)));
    }
}

#[test]
fn por_fora_o_interior_nao_recua_nem_com_trilho_largo() {
    let g = gerar_com_catalogo(&roupeiro_por_fora(), |c| {
        com_trilho(c, |t| t.largura = mm(200.0));
    });
    let prat = chapa(&g, 0, 1, Papel::PrateleiraRegulavel, 0);
    assert!(perto(caixa(prat)[1].0, 20.0), "{:?}", caixa(prat));
    // E não há aviso de vão raso: o trilho não ocupa o interior.
    assert!(g.pendencias.is_empty(), "{}", texto_das_pendencias(&g));
}

#[test]
fn por_fora_sem_trilho_as_folhas_saem_e_nada_avanca() {
    let mut r = roupeiro_por_fora();
    r.trechos[0].frentes[0].correr.as_mut().unwrap().trilho = None;
    let g = gerar_com_catalogo(&r, |_| {});
    assert!(tem(&g, 0, 2, Papel::PortaCorrer, 0));
    assert!(codigos(&g).contains(&CodigoPendencia::ItemAusente));
    assert_faixa(
        caixa(chapa(&g, 0, 0, Papel::Base, 0))[1],
        (0.0, 560.0),
        "base",
    );
}

#[test]
fn por_fora_passa_na_verificacao_sem_falso_erro() {
    // Folha x tampo avançado, folha x lateral, trilho x furos de junção: nada acusa erro.
    let mut p = projeto_com(Some(roupeiro_por_fora()));
    let (res, _) = recalcular_movel(&mut p, id(MOVEL), &mut IdsSequenciais::novo(INICIO_IDS))
        .expect("recalcular");
    assert!(res.pendencias.is_empty(), "{:?}", res.pendencias);
    let achados = verificar(&p);
    sem_erro_nem_colisao(&achados);
}

#[test]
fn por_fora_no_trecho_b_o_tampo_avanca_so_no_trecho_b() {
    let mut r = dois_trechos();
    r.trechos[1].frentes[0].correr.as_mut().unwrap().montagem = MontagemCorrer::Externa;
    let g = gerar_com_catalogo(&r, |_| {});
    assert!(g.pendencias.is_empty(), "{}", texto_das_pendencias(&g));
    // O B é o trecho que passa (origem do móvel): o A fica na frente dele, e o tampo do B avança 45.
    let base_a = caixa(chapa(&g, 0, 0, Papel::Base, 0))[1];
    assert!(perto(base_a.1, -15.0), "base A: {base_a:?}");
    let tampo_b = chapa(&g, 1, 10, Papel::Tampo, 0);
    assert_faixa(caixa(tampo_b)[1], (-45.0, 560.0), "tampo B");
    // As folhas do B: de 0 a 1200 (faces de fora, o B é a origem do móvel) menos 2 de cada lado.
    let f0 = caixa(chapa(&g, 1, 12, Papel::PortaCorrer, 0));
    let f1 = caixa(chapa(&g, 1, 12, Papel::PortaCorrer, 1));
    assert!(
        perto(f0[0].0, 2.0) && perto(f1[0].1, 1198.0),
        "{f0:?} {f1:?}"
    );
    for t in do_tipo(&g, TipoFerragem::Trilho) {
        assert_eq!(t.ferragem.chave().unwrap().chapas.primeira.trecho, 1);
        assert_eq!(t.ferragem.comprimento_nominal, Some(mm(1170.0)));
    }
}

// ---------- correções da revisão do PR E (B1, I1, I3, N1, N2) ----------

/// Os achados da verificação do móvel recalculado.
fn achados_de(r: Receita) -> Vec<Achado> {
    let mut p = projeto_com(Some(r));
    recalcular_movel(&mut p, id(MOVEL), &mut IdsSequenciais::novo(INICIO_IDS)).expect("recalcular");
    verificar(&p)
}

fn colisoes(achados: &[Achado]) -> Vec<&Achado> {
    achados
        .iter()
        .filter(|a| a.codigo.to_string() == "CH016")
        .collect()
}

fn porta_de_abrir(no: u32, cobre: Vec<u32>, sobreposicao: Sobreposicao) -> Frente {
    Frente {
        ligacao: None,
        no,
        cobre,
        tipo: TipoFrente::Porta {
            lado: LadoPorta::Esquerda,
        },
        sobreposicao,
        dobradica: Some(id(match sobreposicao {
            Sobreposicao::Total => DOBRADICA,
            Sobreposicao::Meia => DOBRADICA_MEIA,
            Sobreposicao::Embutida => DOBRADICA_EMBUTIDA,
        })),
        puxador: Some(id(PUXADOR)),
        pistao: None,
        correr: None,
    }
}

/// O roupeiro por fora com a frente de correr só na parte esquerda (vão 3) e uma porta de abrir
/// na direita (vão 4).
fn por_fora_com_porta_vizinha(sobreposicao: Sobreposicao) -> Receita {
    let mut r = roupeiro_por_fora();
    r.trechos[0].frentes[0].cobre = vec![3];
    r.trechos[0]
        .frentes
        .push(porta_de_abrir(6, vec![4], sobreposicao));
    r.proximo_no = 7;
    r
}

fn nao_avancou(g: &Geracao) {
    for papel in [Papel::Tampo, Papel::Base] {
        assert_faixa(
            caixa(chapa(g, 0, 0, papel.clone(), 0))[1],
            (0.0, 560.0),
            &format!("{papel:?} não avança"),
        );
    }
}

/// B1 (sonda S1): por fora, uma porta de abrir sobreposta num vão vizinho bateria no tampo e na
/// base avançados (13,5 mm, sem pendência nem recusa): agora é pendência que impede a
/// exportação, a frente de correr não é gerada e nada avança.
#[test]
fn por_fora_porta_de_abrir_no_vao_vizinho_e_pendencia_e_nada_avanca() {
    for sobreposicao in [Sobreposicao::Total, Sobreposicao::Meia] {
        let r = por_fora_com_porta_vizinha(sobreposicao);
        let g = gerar_com_catalogo(&r, |_| {});
        let texto_p = texto_das_pendencias(&g);
        assert!(
            codigos(&g).contains(&CodigoPendencia::FrenteInvalida),
            "{texto_p}"
        );
        assert!(
            texto_p.contains("avança o tampo e a base") && texto_p.contains("a frente do nó 6"),
            "{texto_p}"
        );
        assert!(
            !tem(&g, 0, 2, Papel::PortaCorrer, 0),
            "a frente de correr não é gerada"
        );
        assert!(do_tipo(&g, TipoFerragem::Trilho).is_empty());
        nao_avancou(&g);
        // A porta de abrir sai como sempre (de −18 a 0).
        assert_faixa(
            caixa(chapa(&g, 0, 6, Papel::Porta, 0))[1],
            (-18.0, 0.0),
            "porta de abrir",
        );
        // A pendência é erro na verificação (CH026): a exportação fica bloqueada. E, como nada
        // avançou, não há colisão (CH016) escondida atrás de aviso.
        let achados = achados_de(r);
        assert!(
            achados
                .iter()
                .any(|a| a.codigo.to_string() == "CH026" && a.nivel == Nivel::Erro),
            "{}",
            texto(&achados)
        );
        assert!(colisoes(&achados).is_empty(), "{}", texto(&achados));
    }
}

/// B1: a mesma porta, mas embutida (de 0 a +18, dentro da caixa), não bate no tampo nem na
/// base avançados.
#[test]
fn por_fora_porta_embutida_no_vao_vizinho_passa_sem_colisao() {
    let r = por_fora_com_porta_vizinha(Sobreposicao::Embutida);
    let g = gerar_com_catalogo(&r, |_| {});
    assert!(g.pendencias.is_empty(), "{}", texto_das_pendencias(&g));
    assert!(tem(&g, 0, 2, Papel::PortaCorrer, 0));
    assert_faixa(
        caixa(chapa(&g, 0, 0, Papel::Tampo, 0))[1],
        (-45.0, 560.0),
        "o tampo avança",
    );
    sem_erro_nem_colisao(&achados_de(r));
}

/// B1: a porta de abrir num vão vizinho que **não** encosta no tampo nem na base (a parte do
/// meio de uma divisão horizontal) não atrapalha.
#[test]
fn por_fora_porta_de_abrir_no_meio_de_uma_divisao_horizontal_passa() {
    let mut r = roupeiro_por_fora();
    r.trechos[0].frentes[0].cobre = vec![3];
    if let Conteudo::Dividido { partes, .. } = &mut r.trechos[0].interior.conteudo {
        partes[1].vao.conteudo = Conteudo::Dividido {
            sentido: Sentido::Horizontal,
            partes: [7, 8, 9]
                .map(|no| {
                    Parte::nova(
                        Tamanho::Proporcao(1),
                        Vao {
                            no,
                            conteudo: Conteudo::Livre(vec![]),
                        },
                    )
                })
                .to_vec(),
        };
    }
    r.trechos[0]
        .frentes
        .push(porta_de_abrir(10, vec![8], Sobreposicao::Total));
    r.proximo_no = 11;
    let g = gerar_com_catalogo(&r, |_| {});
    assert!(g.pendencias.is_empty(), "{}", texto_das_pendencias(&g));
    assert!(tem(&g, 0, 2, Papel::PortaCorrer, 0));
    // A de cima do mesmo vão encosta no tampo: aí sim.
    r.trechos[0].frentes[1].cobre = vec![7];
    let g = gerar_com_catalogo(&r, |_| {});
    assert!(codigos(&g).contains(&CodigoPendencia::FrenteInvalida));
    assert!(!tem(&g, 0, 2, Papel::PortaCorrer, 0));
}

/// B1: por dentro, a porta de abrir ao lado não tem nada com o trilho.
#[test]
fn por_dentro_porta_de_abrir_no_vao_vizinho_passa_sem_colisao() {
    let mut r = roupeiro();
    r.trechos[0].frentes[0].cobre = vec![3];
    r.trechos[0]
        .frentes
        .push(porta_de_abrir(6, vec![4], Sobreposicao::Total));
    r.proximo_no = 7;
    let g = gerar_com_catalogo(&r, |_| {});
    assert!(g.pendencias.is_empty(), "{}", texto_das_pendencias(&g));
    nao_avancou(&g);
    sem_erro_nem_colisao(&achados_de(r));
}

/// B1 (sondas S10 e S11): por fora, as frentes de gaveta do vão das portas ficam **embutidas**
/// (de 0 a 18, dentro da caixa, atrás da folha), com recuo frontal do trilho de 0 ou de 20 mm: o
/// interior do gaveteiro anda a espessura da frente, nada bate no tampo e na base avançados nem
/// na folha, e a verificação não acusa nem aviso de colisão.
#[test]
fn por_fora_gaveteiro_no_vao_das_portas_fica_embutido_e_nao_bate_em_nada() {
    let mut r = roupeiro_com_gaveteiro();
    r.trechos[0].frentes[0].correr.as_mut().unwrap().montagem = MontagemCorrer::Externa;
    for recuo in [0.0, 20.0] {
        let g = gerar_com_catalogo(&r, |c| com_trilho(c, |t| t.recuo_frontal = mm(recuo)));
        assert!(g.pendencias.is_empty(), "{}", texto_das_pendencias(&g));
        for i in 0..3 {
            assert_faixa(
                caixa(chapa(&g, 0, 5, Papel::FrenteGaveta, i))[1],
                (0.0, 18.0),
                "frente de gaveta embutida",
            );
        }
        // A caixa da gaveta começa atrás da frente embutida; o interior (prateleiras) não recua.
        assert!(perto(
            caixa(chapa(&g, 0, 5, Papel::LateralGaveta, 0))[1].0,
            18.0
        ));
        assert_faixa(
            caixa(chapa(&g, 0, 0, Papel::Tampo, 0))[1],
            (-(recuo + 45.0), 560.0),
            "o tampo avança",
        );
        // Nada do gaveteiro cruza a folha mais próxima (a de trás, em y < 0).
        let folha0 = folha(&g, 0);
        for c in &g.chapas {
            if matches!(c.chapa.papel, Papel::FrenteGaveta | Papel::LateralGaveta) {
                assert!(
                    !sobrepoe(&caixa(&c.chapa), &folha0),
                    "{:?} bate na folha",
                    c.chapa.papel
                );
            }
        }
        let achados = achados_de_com(r.clone(), |c| {
            com_trilho_do_projeto(c, |t| t.recuo_frontal = mm(recuo));
        });
        sem_erro_nem_colisao(&achados);
    }
}

fn sobrepoe(a: &[(f64, f64); 3], b: &[(f64, f64); 3]) -> bool {
    (0..3).all(|i| a[i].0 < b[i].1 - 1e-6 && b[i].0 < a[i].1 - 1e-6)
}

fn com_trilho_do_projeto(p: &mut Projeto, mudar: impl FnOnce(&mut RegraTrilho)) {
    p.transacao("trilho", |tx| {
        tx.alterar(id::<ItemFerragem>(TRILHO), |i| {
            if let RegraFuracao::Trilho(t) = &mut i.regra {
                mudar(t);
            }
        })
        .map(drop)
    })
    .expect("alterar o trilho");
}

fn achados_de_com(r: Receita, mudar: impl FnOnce(&mut Projeto)) -> Vec<Achado> {
    let mut p = projeto_com(Some(r));
    mudar(&mut p);
    recalcular_movel(&mut p, id(MOVEL), &mut IdsSequenciais::novo(INICIO_IDS)).expect("recalcular");
    verificar(&p)
}

/// B1: gaveteiro **fora** do vão das portas, sem frente que o cubra: as frentes de gaveta saem
/// sobrepostas (de −18 a 0) e bateriam no tampo e na base avançados; com uma porta embutida
/// cobrindo exatamente o vão dele (ela empresta a sobreposição), passa.
#[test]
fn por_fora_gaveteiro_fora_do_vao_das_portas_so_passa_com_frente_embutida() {
    let mut r = roupeiro_com_gaveteiro();
    {
        let f = &mut r.trechos[0].frentes[0];
        f.correr.as_mut().unwrap().montagem = MontagemCorrer::Externa;
        f.cobre = vec![3];
    }
    let g = gerar_com_catalogo(&r, |_| {});
    let t = texto_das_pendencias(&g);
    assert!(
        codigos(&g).contains(&CodigoPendencia::FrenteInvalida),
        "{t}"
    );
    assert!(t.contains("as frentes de gaveta do vão do nó 4"), "{t}");
    assert!(!tem(&g, 0, 2, Papel::PortaCorrer, 0));
    nao_avancou(&g);
    let colidiram = colisoes(&achados_de(r.clone())).len();
    assert_eq!(colidiram, 0);

    r.trechos[0]
        .frentes
        .push(porta_de_abrir(6, vec![4], Sobreposicao::Embutida));
    r.proximo_no = 7;
    let g = gerar_com_catalogo(&r, |_| {});
    assert!(g.pendencias.is_empty(), "{}", texto_das_pendencias(&g));
    assert_faixa(
        caixa(chapa(&g, 0, 5, Papel::FrenteGaveta, 0))[1],
        (0.0, 18.0),
        "frente de gaveta embutida (emprestada)",
    );
    sem_erro_nem_colisao(&achados_de(r));
}

/// I1 (sondas S4 e S11): trilho cujos planos não comportam a espessura das folhas (a faixa do
/// trilho menor que `(planos − 1) · distância + espessura`, ou planos mais juntos que a
/// espessura): pendência `MedidaImpossivel`, folhas não geradas e nada muda (sem recuo do
/// interior, sem avanço), por dentro e por fora.
#[test]
fn trilho_que_nao_comporta_a_espessura_das_folhas_nao_gera_nada() {
    type Muda = fn(&mut RegraTrilho);
    let casos: [(&str, Muda, usize); 3] = [
        // O mínimo que a validação do catálogo aceita (largura = (planos − 1) · distância).
        (
            "trilho de 22 mm",
            |t| t.largura = t.distancia_entre_planos,
            2,
        ),
        (
            "3 planos a 22 mm em 60 mm",
            |t| {
                t.planos = 3;
                t.largura = mm(60.0);
            },
            3,
        ),
        (
            "planos a 10 mm com folhas de 18",
            |t| t.distancia_entre_planos = mm(10.0),
            2,
        ),
    ];
    for externa in [false, true] {
        for (nome, muda, folhas) in casos {
            let mut r = if externa {
                roupeiro_por_fora()
            } else {
                roupeiro()
            };
            com_folhas(&mut r, vec![Tamanho::Proporcao(1); folhas]);
            let g = gerar_com_catalogo(&r, |c| com_trilho(c, muda));
            let t = texto_das_pendencias(&g);
            let ctx = format!("{nome}, por fora = {externa}: {t}");
            assert!(
                codigos(&g).contains(&CodigoPendencia::MedidaImpossivel),
                "{ctx}"
            );
            assert!(t.contains("não comporta as folhas"), "{ctx}");
            assert!(!tem(&g, 0, 2, Papel::PortaCorrer, 0), "{ctx}");
            assert!(do_tipo(&g, TipoFerragem::Trilho).is_empty(), "{ctx}");
            nao_avancou(&g);
            // O interior não recua (a prateleira fica no recuo próprio dela, de 20 mm).
            let prat = chapa(&g, 0, 1, Papel::PrateleiraRegulavel, 0);
            assert!(perto(caixa(prat)[1].0, 20.0), "{ctx}: {:?}", caixa(prat));
        }
    }
    // O limite exato passa: 2 planos a 22 mm em 40 mm de trilho (22 + 18), por dentro e por fora.
    for externa in [false, true] {
        let r = if externa {
            roupeiro_por_fora()
        } else {
            roupeiro()
        };
        let g = gerar_com_catalogo(&r, |c| com_trilho(c, |t| t.largura = mm(40.0)));
        assert!(g.pendencias.is_empty(), "{}", texto_das_pendencias(&g));
        assert!(tem(&g, 0, 2, Papel::PortaCorrer, 1));
    }
}

/// I3: nenhuma frase de pendência (nem de achado da verificação) tem espaços repetidos (a quebra
/// de linha do código-fonte virava dezenas de espaços no meio da frase).
#[test]
fn as_frases_das_pendencias_do_correr_nao_tem_espacos_repetidos() {
    type Muda = Option<fn(&mut RegraTrilho)>;
    let mut cenarios: Vec<(&str, Receita, Muda)> = Vec::new();
    cenarios.push((
        "porta de abrir vizinha",
        por_fora_com_porta_vizinha(Sobreposicao::Total),
        None,
    ));
    let mut gav = roupeiro_com_gaveteiro();
    gav.trechos[0].frentes[0].correr.as_mut().unwrap().montagem = MontagemCorrer::Externa;
    gav.trechos[0].frentes[0].cobre = vec![3];
    cenarios.push(("gaveteiro fora do vão", gav, None));
    cenarios.push((
        "trilho estreito",
        roupeiro(),
        Some(|t| t.largura = mm(22.0)),
    ));
    cenarios.push((
        "trilho estreito por fora",
        roupeiro_por_fora(),
        Some(|t| t.distancia_entre_planos = mm(10.0)),
    ));
    let mut raso = roupeiro();
    raso.trechos[0].caixa.profundidade = mm(140.0);
    cenarios.push(("vão raso", raso, None));
    let mut baixo = roupeiro_por_fora();
    baixo.trechos[0].interior.conteudo = Conteudo::Dividido {
        sentido: Sentido::Horizontal,
        partes: vec![
            Parte::nova(
                Tamanho::Proporcao(1),
                Vao {
                    no: 3,
                    conteudo: Conteudo::Livre(vec![]),
                },
            ),
            Parte::nova(
                Tamanho::Proporcao(1),
                Vao {
                    no: 4,
                    conteudo: Conteudo::Livre(vec![]),
                },
            ),
        ],
    };
    baixo.trechos[0].frentes[0].cobre = vec![3];
    cenarios.push(("fora do tampo à base", baixo, None));
    let mut estreita = roupeiro();
    com_folhas(
        &mut estreita,
        vec![Tamanho::Fixo(mm(1750.0)), Tamanho::Proporcao(1)],
    );
    cenarios.push(("folha estreita", estreita, None));
    for (nome, r, muda) in cenarios {
        let g = gerar_com_catalogo(&r, |c| {
            if let Some(m) = muda {
                com_trilho(c, m);
            }
        });
        assert!(!g.pendencias.is_empty(), "{nome}: sem pendência");
        for p in &g.pendencias {
            assert!(!p.mensagem.contains("  "), "{nome}: {:?}", p.mensagem);
        }
        for a in achados_de(r) {
            assert!(
                !a.mensagem.contains("  "),
                "{nome}: {} {}",
                a.codigo,
                a.mensagem
            );
        }
    }
}

/// N1 (sonda S3): o desconto do comprimento em décimos ímpares sai inteiro (metade de cada lado,
/// o resto à direita): o comprimento é sempre `largura − desconto`.
#[test]
fn comprimento_do_trilho_com_desconto_impar_em_decimos() {
    for externa in [false, true] {
        for desconto in [0.1, 0.3, 0.5, 2.0] {
            let r = if externa {
                roupeiro_por_fora()
            } else {
                roupeiro()
            };
            let g = gerar_com_catalogo(&r, |c| {
                com_trilho(c, |t| t.comprimento_desconto = mm(desconto))
            });
            let trilhos = do_tipo(&g, TipoFerragem::Trilho);
            assert_eq!(trilhos.len(), 2);
            for t in trilhos {
                let c = t.ferragem.comprimento_nominal.expect("comprimento").mm();
                assert!(
                    perto(c, 1770.0 - desconto),
                    "externa = {externa}, desconto {desconto}: {c}"
                );
            }
        }
    }
}

/// N2 (sonda S5): sem folhas geradas (largura fixa que deixa a outra folha estreita demais, ou
/// altura que não cobre o desconto do trilho), o resto não muda: por fora o tampo e a base não
/// avançam e, por dentro, o interior não recua; o móvel sai igual ao da mesma receita sem a
/// frente, com a pendência.
#[test]
fn sem_folhas_geradas_o_tampo_a_base_e_o_interior_ficam_como_sem_a_frente() {
    let sem = {
        let mut r = roupeiro();
        r.trechos[0].frentes.clear();
        gerar_com_catalogo(&r, |_| {})
    };
    for externa in [false, true] {
        let mut estreita = if externa {
            roupeiro_por_fora()
        } else {
            roupeiro()
        };
        com_folhas(
            &mut estreita,
            vec![Tamanho::Fixo(mm(1750.0)), Tamanho::Proporcao(1)],
        );
        let baixa = if externa {
            roupeiro_por_fora()
        } else {
            roupeiro()
        };
        for (nome, r, muda) in [
            ("folha estreita", estreita, None),
            (
                "altura que não cabe",
                baixa,
                Some(
                    (|t: &mut RegraTrilho| t.desconto_altura = mm(3000.0)) as fn(&mut RegraTrilho),
                ),
            ),
        ] {
            let g = gerar_mantendo_ids(&r, &sem);
            let g = match muda {
                None => g,
                Some(m) => {
                    let mut cat = catalogo();
                    let item = cat.itens.get_mut(&id(TRILHO)).unwrap();
                    if let RegraFuracao::Trilho(t) = &mut item.regra {
                        m(t);
                    }
                    gerar_com_catalogo(&r, |c| *c = cat)
                }
            };
            let ctx = format!("{nome}, por fora = {externa}");
            assert!(!tem(&g, 0, 2, Papel::PortaCorrer, 0), "{ctx}");
            assert!(
                codigos(&g).contains(&CodigoPendencia::MedidaImpossivel),
                "{ctx}: {}",
                texto_das_pendencias(&g)
            );
            nao_avancou(&g);
            // Toda chapa e toda ferragem são as de uma receita sem a frente (com os mesmos
            // identificadores onde a chave existe, as usinagens incluídas).
            for c in &sem.chapas {
                let depois = g
                    .chapas
                    .iter()
                    .find(|d| d.chapa.chave() == c.chapa.chave())
                    .unwrap_or_else(|| panic!("{ctx}: sumiu {:?}", c.chapa.chave()));
                assert_eq!(c.chapa.usinagens, depois.chapa.usinagens, "{ctx}");
                assert_eq!(caixa(&c.chapa), caixa(&depois.chapa), "{ctx}");
            }
            assert_eq!(sem.chapas.len(), g.chapas.len(), "{ctx}");
            assert_eq!(sem.ferragens.len(), g.ferragens.len(), "{ctx}");
        }
    }
}

/// Sonda S2 da revisão: com largura ímpar em décimos e 3 folhas, as larguras e os começos são
/// múltiplos de 0,1 mm, a sobreposição é exatamente a do padrão e a última folha termina na
/// folga, por dentro e por fora.
#[test]
fn larguras_das_folhas_em_multiplos_de_decimo_e_a_ultima_termina_na_folga() {
    for externa in [false, true] {
        let mut r = if externa {
            roupeiro_por_fora()
        } else {
            roupeiro()
        };
        r.trechos[0].caixa.largura = mm(1801.3);
        com_folhas(&mut r, vec![Tamanho::Proporcao(1); 3]);
        let g = gerar_com_catalogo(&r, |_| {});
        let f: Vec<_> = (0..3).map(|i| folha(&g, i)).collect();
        for c in &f {
            for v in [c[0].1 - c[0].0, c[0].0] {
                assert!(((v * 10.0).round() - v * 10.0).abs() < 1e-6, "{v}");
            }
        }
        for i in 1..3 {
            assert!(perto(f[i - 1][0].1 - f[i][0].0, 20.0), "sobreposição");
        }
        let fim = if externa {
            1801.3 - 2.0
        } else {
            1801.3 - 15.0 - 2.0
        };
        assert!(perto(f[2][0].1, fim), "fim {}", f[2][0].1);
    }
}

// ---------- segunda revisão: várias frentes de correr no mesmo trecho ----------

/// Um gaveteiro de 3 gavetas (o item `no`).
fn gaveteiro_livre(no: u32) -> Conteudo {
    Conteudo::Livre(vec![Item::Gaveteiro {
        no,
        frentes: vec![Tamanho::Proporcao(1); 3],
        corredica: id(CORREDICA),
        puxador: Some(id(PUXADOR)),
        construcao: Default::default(),
    }])
}

/// Põe um gaveteiro no vão da parte `parte` (0: esquerda, vão 3; 1: direita, vão 4) do roupeiro.
fn com_gaveteiro_na_parte(mut r: Receita, parte: usize) -> Receita {
    if let Conteudo::Dividido { partes, .. } = &mut r.trechos[0].interior.conteudo {
        partes[parte].vao.conteudo = gaveteiro_livre(if parte == 0 { 1 } else { 5 });
    }
    r
}

/// O roupeiro com duas frentes de correr lado a lado: a do nó 2 no vão 3 e a do nó 6 no vão 4,
/// cada uma com a montagem pedida.
fn duas_frentes_de_correr(esquerda: MontagemCorrer, direita: MontagemCorrer) -> Receita {
    let mut r = roupeiro();
    let f = &mut r.trechos[0].frentes[0];
    f.cobre = vec![3];
    f.correr.as_mut().unwrap().montagem = esquerda;
    let mut f2 = f.clone();
    f2.no = 6;
    f2.cobre = vec![4];
    f2.correr.as_mut().unwrap().montagem = direita;
    r.trechos[0].frentes.push(f2);
    r.proximo_no = 7;
    r
}

fn folhas_geradas(g: &Geracao, no: u32) -> usize {
    g.chapas
        .iter()
        .filter(|c| {
            c.chapa
                .chave()
                .is_some_and(|k| k.no == no && k.papel == Papel::PortaCorrer)
        })
        .count()
}

/// I1-novo (sonda R2): duas frentes por fora lado a lado e um gaveteiro no vão de uma delas: as
/// frentes de gaveta ficam embutidas pela frente do vão delas (de 0 a 18) e não batem no tampo
/// e na base avançados que a outra frente também pede. Vale para o gaveteiro em qualquer coluna.
#[test]
fn duas_por_fora_com_gaveteiro_no_vao_de_uma_nao_batem() {
    for parte in [0, 1] {
        let r = com_gaveteiro_na_parte(
            duas_frentes_de_correr(MontagemCorrer::Externa, MontagemCorrer::Externa),
            parte,
        );
        let g = gerar_com_catalogo(&r, |_| {});
        let ctx = format!("gaveteiro na parte {parte}");
        assert!(
            g.pendencias.is_empty(),
            "{ctx}: {}",
            texto_das_pendencias(&g)
        );
        assert_eq!(folhas_geradas(&g, 2), 2, "{ctx}");
        assert_eq!(folhas_geradas(&g, 6), 2, "{ctx}");
        let no = if parte == 0 { 1 } else { 5 };
        for i in 0..3 {
            assert_faixa(
                caixa(chapa(&g, 0, no, Papel::FrenteGaveta, i))[1],
                (0.0, 18.0),
                &format!("{ctx}: frente de gaveta embutida"),
            );
        }
        assert_faixa(
            caixa(chapa(&g, 0, 0, Papel::Tampo, 0))[1],
            (-45.0, 560.0),
            "o tampo avança",
        );
        sem_erro_nem_colisao(&achados_de(r));
    }
}

/// I1-novo (sonda R3): uma frente por fora e outra por dentro, com o gaveteiro no vão de cada
/// uma. No vão da que corre por dentro as frentes de gaveta ficam recuadas atrás do trilho (y de
/// 50 a 68); no da que corre por fora, de 0 a 18. Nenhuma das duas combinações é recusada.
#[test]
fn por_fora_e_por_dentro_com_gaveteiro_em_qualquer_vao_nao_batem() {
    use MontagemCorrer::{Externa, Interna};
    for (esquerda, direita) in [(Externa, Interna), (Interna, Externa)] {
        for parte in [0, 1] {
            let r = com_gaveteiro_na_parte(duas_frentes_de_correr(esquerda, direita), parte);
            let g = gerar_com_catalogo(&r, |_| {});
            let ctx = format!("{esquerda:?} e {direita:?}, gaveteiro na parte {parte}");
            assert!(
                g.pendencias.is_empty(),
                "{ctx}: {}",
                texto_das_pendencias(&g)
            );
            assert_eq!(folhas_geradas(&g, 2), 2, "{ctx}");
            assert_eq!(folhas_geradas(&g, 6), 2, "{ctx}");
            let da_frente = if parte == 0 { esquerda } else { direita };
            let no = if parte == 0 { 1 } else { 5 };
            let esperado = if da_frente == Externa {
                (0.0, 18.0)
            } else {
                (50.0, 68.0)
            };
            for i in 0..3 {
                assert_faixa(
                    caixa(chapa(&g, 0, no, Papel::FrenteGaveta, i))[1],
                    esperado,
                    &ctx,
                );
            }
            gaveteiro_nao_cruza_folha(&g, &ctx);
            sem_erro_nem_colisao(&achados_de(r));
        }
    }
}

/// O gaveteiro (qualquer peça dele) não cruza nenhuma folha de correr.
fn gaveteiro_nao_cruza_folha(g: &Geracao, ctx: &str) {
    let folhas: Vec<_> = g
        .chapas
        .iter()
        .filter(|c| c.chapa.papel == Papel::PortaCorrer)
        .map(|c| caixa(&c.chapa))
        .collect();
    for c in &g.chapas {
        if matches!(
            c.chapa.papel,
            Papel::FrenteGaveta | Papel::LateralGaveta | Papel::FundoGaveta
        ) {
            for f in &folhas {
                assert!(
                    !sobrepoe(&caixa(&c.chapa), f),
                    "{ctx}: {:?} bate numa folha",
                    c.chapa.papel
                );
            }
        }
    }
}

/// O roupeiro por fora só no vão 3, com a coluna da direita dividida em cima (vão 7) e embaixo
/// (vão 8) e uma porta de abrir `Total` em cada (nós 6 e 9): o tampo e a base avançados batem
/// nas duas.
fn por_fora_com_duas_portas_vizinhas() -> Receita {
    let mut r = roupeiro_por_fora();
    r.trechos[0].frentes[0].cobre = vec![3];
    if let Conteudo::Dividido { partes, .. } = &mut r.trechos[0].interior.conteudo {
        partes[1].vao.conteudo = Conteudo::Dividido {
            sentido: Sentido::Horizontal,
            partes: vec![
                Parte::nova(
                    Tamanho::Proporcao(1),
                    Vao {
                        no: 7,
                        conteudo: Conteudo::Livre(vec![]),
                    },
                ),
                Parte::nova(
                    Tamanho::Proporcao(1),
                    Vao {
                        no: 8,
                        conteudo: Conteudo::Livre(vec![]),
                    },
                ),
            ],
        };
    }
    r.trechos[0]
        .frentes
        .push(porta_de_abrir(6, vec![7], Sobreposicao::Total));
    r.trechos[0]
        .frentes
        .push(porta_de_abrir(9, vec![8], Sobreposicao::Total));
    r.proximo_no = 10;
    r
}

/// As pendências de colisão (`FrenteInvalida` com "bate") da geração.
fn pendencias_de_colisao(g: &Geracao) -> Vec<String> {
    g.pendencias
        .iter()
        .filter(|p| p.codigo == CodigoPendencia::FrenteInvalida && p.mensagem.contains("bate"))
        .map(|p| p.mensagem.clone())
        .collect()
}

/// I2-novo e N-a (sondas E3 e E6, no motor): duas frentes batem no tampo avançado: uma pendência
/// para cada uma, com a concordância certa. Corrigir uma (embutir) ou tirar uma deixa a outra
/// frase igual, de modo que o editor conte como melhora (ver `crates/editor/tests/correr.rs`).
#[test]
fn uma_pendencia_por_frente_que_bate_no_tampo_avancado() {
    let r = por_fora_com_duas_portas_vizinhas();
    let g = gerar_com_catalogo(&r, |_| {});
    let batem = pendencias_de_colisao(&g);
    assert_eq!(batem.len(), 2, "{}", texto_das_pendencias(&g));
    assert!(
        batem
            .iter()
            .any(|m| m.contains("a frente do nó 6 bate neles")),
        "{batem:?}"
    );
    assert!(
        batem
            .iter()
            .any(|m| m.contains("a frente do nó 9 bate neles")),
        "{batem:?}"
    );
    assert!(
        batem.iter().all(|m| !m.contains("bate neles,")),
        "{batem:?}"
    );
    assert!(!tem(&g, 0, 2, Papel::PortaCorrer, 0));
    nao_avancou(&g);

    // A frase de cada uma não depende da outra (só do nó, que o editor ignora): embutir uma ou
    // tirar uma deixa a outra com a mesma frase e uma ocorrência a menos.
    let mut embutida = r.clone();
    embutida.trechos[0].frentes[2].sobreposicao = Sobreposicao::Embutida;
    embutida.trechos[0].frentes[2].dobradica = Some(id(DOBRADICA_EMBUTIDA));
    let mut tirada = r.clone();
    tirada.trechos[0].frentes.remove(2);
    for (nome, r2) in [("embutida", embutida), ("tirada", tirada)] {
        let g2 = gerar_com_catalogo(&r2, |_| {});
        let b2 = pendencias_de_colisao(&g2);
        assert_eq!(b2.len(), 1, "{nome}: {b2:?}");
        assert!(
            b2[0].contains("a frente do nó 6 bate neles"),
            "{nome}: {b2:?}"
        );
    }
    // Sem nenhuma, a frente de correr sai com as duas folhas e o tampo avança.
    let mut livre = r;
    livre.trechos[0].frentes.truncate(1);
    let g3 = gerar_com_catalogo(&livre, |_| {});
    assert!(g3.pendencias.is_empty(), "{}", texto_das_pendencias(&g3));
    assert!(tem(&g3, 0, 2, Papel::PortaCorrer, 1));
}

/// N2 (sonda R5): duas frentes por dentro, uma que não sai (folha de 23,5 mm) e outra que sai: o
/// recuo da que sai continua (a prateleira do vão dela, em y 50) e o da que não sai volta ao
/// recuo próprio da prateleira (y 20).
#[test]
fn duas_frentes_uma_sem_folhas_so_a_que_sai_recua_o_interior() {
    let mut r = duas_frentes_de_correr(MontagemCorrer::Interna, MontagemCorrer::Interna);
    r.trechos[0].frentes[1].correr.as_mut().unwrap().larguras =
        vec![Tamanho::Fixo(mm(870.0)), Tamanho::Proporcao(1)];
    let g = gerar_com_catalogo(&r, |_| {});
    assert_eq!(folhas_geradas(&g, 2), 2);
    assert_eq!(folhas_geradas(&g, 6), 0);
    assert!(
        codigos(&g).contains(&CodigoPendencia::MedidaImpossivel),
        "{}",
        texto_das_pendencias(&g)
    );
    assert!(
        perto(
            caixa(chapa(&g, 0, 1, Papel::PrateleiraRegulavel, 0))[1].0,
            50.0
        ),
        "a prateleira do vão que saiu continua recuada: {:?}",
        caixa(chapa(&g, 0, 1, Papel::PrateleiraRegulavel, 0))
    );
    assert!(
        perto(
            caixa(chapa(&g, 0, 5, Papel::PrateleiraRegulavel, 0))[1].0,
            20.0
        ),
        "a prateleira do vão que não saiu volta ao recuo próprio: {:?}",
        caixa(chapa(&g, 0, 5, Papel::PrateleiraRegulavel, 0))
    );
}

/// Por fora com gaveteiro no vão e uma folha estreita demais (as folhas não saem): a única
/// pendência é a da folha. A frente desligada não avança nada, então o gaveteiro dela não "bate" em
/// ninguém (era uma recusa a mais, mascarando a pendência da folha).
#[test]
fn por_fora_sem_folhas_e_com_gaveteiro_so_tem_a_pendencia_da_folha() {
    let mut r = com_gaveteiro_na_parte(roupeiro_por_fora(), 1);
    com_folhas(
        &mut r,
        vec![Tamanho::Fixo(mm(1750.0)), Tamanho::Proporcao(1)],
    );
    let g = gerar_com_catalogo(&r, |_| {});
    assert_eq!(g.pendencias.len(), 1, "{}", texto_das_pendencias(&g));
    assert_eq!(g.pendencias[0].codigo, CodigoPendencia::MedidaImpossivel);
    assert!(pendencias_de_colisao(&g).is_empty());
    nao_avancou(&g);
}

/// N-e (sonda R6): por fora sem trilho, com gaveteiro no vão: as folhas saem na faixa dos valores
/// iniciais e as frentes de gaveta ficam embutidas (0 a 18), sem cruzá-las (nada de `CH016`). O
/// único erro é o do trilho ausente, que já bloqueia a exportação.
#[test]
fn por_fora_sem_trilho_com_gaveteiro_embute_as_frentes_de_gaveta() {
    let mut r = com_gaveteiro_na_parte(roupeiro_por_fora(), 1);
    r.trechos[0].frentes[0].correr.as_mut().unwrap().trilho = None;
    let g = gerar_com_catalogo(&r, |_| {});
    assert!(codigos(&g).contains(&CodigoPendencia::ItemAusente));
    assert_eq!(folhas_geradas(&g, 2), 2);
    nao_avancou(&g);
    for i in 0..3 {
        assert_faixa(
            caixa(chapa(&g, 0, 5, Papel::FrenteGaveta, i))[1],
            (0.0, 18.0),
            "frente de gaveta embutida",
        );
    }
    gaveteiro_nao_cruza_folha(&g, "sem trilho");
    let achados = achados_de(r);
    assert!(
        !achados.iter().any(|a| a.codigo.to_string() == "CH016"),
        "{}",
        texto(&achados)
    );
}

// ---------- propriedade: portas de correr sem pendência não dão erro nem colisão (N10) ----------

mod propriedade {
    use super::*;
    use proptest::prelude::*;

    proptest! {
        #![proptest_config(ProptestConfig { cases: 400, ..ProptestConfig::default() })]

        /// O gerador do conjunto (`sem_pendencia_sem_erro`) não gera frentes de correr; este sim,
        /// por dentro e por fora, com 2 a 6 folhas, 2 a 4 planos, medidas de trilho variadas
        /// (inclusive as que não cabem), frente de correr só na esquerda com uma frente vizinha
        /// de cada tipo e sobreposição (a coluna da direita inteira ou dividida na horizontal),
        /// **ou duas frentes de correr lado a lado, cada uma com a montagem e as folhas
        /// próprias**, e um gaveteiro em qualquer coluna. Se o motor não relata pendência, a
        /// verificação não acha **nenhum erro nem colisão** (`CH016`): é o que teria achado a
        /// colisão do tampo avançado, a folha fora da faixa do trilho e o gaveteiro no vão de
        /// outra frente de correr.
        #[test]
        fn correr_sem_pendencia_nao_da_erro_nem_colisao(
            externa in any::<bool>(),
            folhas in 2usize..=6,
            planos in 2u8..=4,
            distancia in 150u32..300,
            extra in 0u32..400,
            recuo in 0u32..300,
            desconto in 0u32..40,
            so_na_esquerda in any::<bool>(),
            vizinha in 0u8..5,
            gaveteiro in 0u8..3,
            duas in any::<bool>(),
            externa2 in any::<bool>(),
            folhas2 in 2usize..=6,
            divide in any::<bool>(),
            alvo in 0u8..3,
        ) {
            let mut r = if externa { roupeiro_por_fora() } else { roupeiro() };
            com_folhas(&mut r, vec![Tamanho::Proporcao(1); folhas]);
            // A coluna da direita dividida em cima (vão 7) e embaixo (vão 8).
            let dividida = so_na_esquerda && !duas && divide;
            if dividida
                && let Conteudo::Dividido { partes, .. } = &mut r.trechos[0].interior.conteudo
            {
                partes[1].vao.conteudo = Conteudo::Dividido {
                    sentido: Sentido::Horizontal,
                    partes: vec![
                        Parte::nova(
                            Tamanho::Proporcao(1),
                            Vao { no: 7, conteudo: Conteudo::Livre(vec![]) },
                        ),
                        Parte::nova(
                            Tamanho::Proporcao(1),
                            Vao { no: 8, conteudo: Conteudo::Livre(vec![]) },
                        ),
                    ],
                };
                r.proximo_no = 9;
            }
            // O gaveteiro: 1 na coluna da esquerda (item 1), 2 na da direita (item 5, e no vão
            // de baixo se ela estiver dividida).
            if gaveteiro > 0
                && let Conteudo::Dividido { partes, .. } = &mut r.trechos[0].interior.conteudo
            {
                let vao = &mut partes[usize::from(gaveteiro) - 1].vao;
                let item = gaveteiro_livre(if gaveteiro == 1 { 1 } else { 5 });
                match &mut vao.conteudo {
                    Conteudo::Dividido { partes: p2, .. } => p2[1].vao.conteudo = item,
                    c => *c = item,
                }
            }
            if so_na_esquerda {
                r.trechos[0].frentes[0].cobre = vec![3];
                if duas {
                    let mut f2 = r.trechos[0].frentes[0].clone();
                    f2.no = 6;
                    f2.cobre = vec![4];
                    let c2 = f2.correr.as_mut().unwrap();
                    c2.larguras = vec![Tamanho::Proporcao(1); folhas2];
                    c2.montagem = if externa2 {
                        MontagemCorrer::Externa
                    } else {
                        MontagemCorrer::Interna
                    };
                    r.trechos[0].frentes.push(f2);
                    r.proximo_no = r.proximo_no.max(7);
                } else {
                    let sob = [Sobreposicao::Total, Sobreposicao::Meia, Sobreposicao::Embutida];
                    let cobre = if dividida {
                        vec![[4, 7, 8][usize::from(alvo)]]
                    } else {
                        vec![4]
                    };
                    let vizinha = match vizinha {
                        0 => None,
                        1..=3 => Some(porta_de_abrir(6, cobre, sob[usize::from(vizinha) - 1])),
                        _ => Some(Frente {
                            tipo: TipoFrente::Fixa,
                            dobradica: None,
                            ..porta_de_abrir(6, cobre, Sobreposicao::Total)
                        }),
                    };
                    if let Some(f) = vizinha {
                        r.trechos[0].frentes.push(f);
                        r.proximo_no = r.proximo_no.max(10);
                    }
                }
            }
            let mut p = projeto_com(Some(r));
            com_trilho_do_projeto(&mut p, |t| {
                t.planos = planos;
                t.distancia_entre_planos = Medida::de_decimos(i32::try_from(distancia).unwrap());
                t.largura = Medida::de_decimos(
                    i32::try_from(distancia * (u32::from(planos) - 1) + extra).unwrap(),
                );
                t.recuo_frontal = Medida::de_decimos(i32::try_from(recuo).unwrap());
                t.comprimento_desconto = Medida::de_decimos(i32::try_from(desconto).unwrap());
            });
            let (res, _) =
                recalcular_movel(&mut p, id(MOVEL), &mut IdsSequenciais::novo(INICIO_IDS))
                    .expect("recalcular");
            // Só frentes de correr e um gaveteiro (as frentes de gaveta ficam sempre embutidas
            // pela frente do vão delas): uma recusa só por colisão seria recusa indevida (I1-novo).
            if so_na_esquerda && duas {
                prop_assert!(
                    res.pendencias.is_empty()
                        || res.pendencias.iter().any(|p| !p.mensagem.contains("bate")),
                    "recusa indevida por colisão: {:?}",
                    res.pendencias
                );
            }
            if res.pendencias.is_empty() {
                let achados = verificar(&p);
                prop_assert!(
                    !achados
                        .iter()
                        .any(|a| a.nivel == Nivel::Erro || a.codigo.to_string() == "CH016"),
                    "{}",
                    texto(&achados)
                );
            }
        }
    }
}
