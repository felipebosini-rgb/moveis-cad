//! As cotas automáticas das vistas: números exatos, ligação aos objetos do projeto, mudar o modelo
//! e regerar (ou religar), objeto que some, e ausência de sobreposição.

mod comum_vistas;

use std::collections::BTreeMap;

use cad2d::vistas::{
    CodigoDeAviso, Escopo, Olhar, ParametrosVista, ProjecaoDaVista, Vista, camadas,
    gerar_detalhe_do_movel, gerar_elevacao, gerar_planta, religar_cotas,
};
use comum_vistas::*;
use modelo::{
    Cota, Entidade2D, Forma2D, Id, LadoPorta, LadoReferencia, Movel, NomeTabela, Parede, Projeto,
    ReferenciaObjeto, TipoAbertura, TipoCota,
};

fn planta(p: &Projeto, amb: Id<modelo::Ambiente>) -> Vista {
    gerar_planta(p, Escopo::Ambiente(amb), &ParametrosVista::default())
}

fn cotas(v: &Vista) -> Vec<(&Entidade2D, &Cota)> {
    v.documento
        .modelo
        .iter()
        .filter_map(|e| match &e.forma {
            Forma2D::Cota(c) => Some((e, c)),
            _ => None,
        })
        .collect()
}

/// As medidas das cotas, ordenadas (números inteiros em mm).
fn medidas(v: &Vista) -> Vec<i64> {
    let mut m: Vec<i64> = cotas(v)
        .iter()
        .map(|(_, c)| c.medida.round() as i64)
        .collect();
    m.sort_unstable();
    m
}

fn sala_simples() -> (Projeto, Id<modelo::Ambiente>, [Id<Parede>; 4]) {
    let mut p = Projeto::novo("t");
    let amb = ambiente(&mut p, "A", None);
    let ps = sala(&mut p, amb, 4000.0, 3000.0, 150.0);
    (p, amb, ps)
}

#[test]
fn sala_retangular_tem_as_cotas_externa_interna_e_de_espessura_exatas() {
    let (p, amb, _) = sala_simples();
    let v = planta(&p, amb);
    assert!(v.avisos.is_empty(), "{:?}", v.avisos);
    // Cada parede: externa (esq. x dir. do eixo, de canto a canto fora), interna e espessura.
    // Eixo 4000 e 3000, espessura 150: externo 4150 e 3150, interno 3850 e 2850.
    let mut esperado = vec![
        4150, 4150, 3150, 3150, 3850, 3850, 2850, 2850, 150, 150, 150, 150,
    ];
    esperado.sort_unstable();
    assert_eq!(medidas(&v), esperado);
    assert_eq!(v.cotas, 12);
    // Todas na camada AX-COTA, com bloco desenhado e ligadas a objetos (nenhuma a entidade).
    for (e, c) in cotas(&v) {
        assert_eq!(e.comuns.camada, camadas::COTA);
        assert!(!c.nome_bloco.is_empty());
        assert!(!c.ligada(), "ligada a objeto, não a entidade (DIMASSOC)");
        assert!(c.ligacoes[0].objeto.is_some() && c.ligacoes[1].objeto.is_some());
        assert!(!c.desatualizada);
    }
}

#[test]
fn cada_cota_aponta_para_o_canto_certo_da_parede() {
    let (p, amb, ps) = sala_simples();
    let v = planta(&p, amb);
    // A cota do comprimento externo da parede sul: do canto externo (-75,-75) ao (4075,-75).
    let sul = ps[0];
    let (_, c) = cotas(&v)
        .into_iter()
        .find(|(_, c)| {
            (c.medida - 4150.0).abs() < 1e-6
                && c.ligacoes[0]
                    .objeto
                    .is_some_and(|l| l.objeto.id == sul.uuid())
                && matches!(
                    c.ligacoes[0].objeto.unwrap().referencia,
                    ReferenciaObjeto::Parede { .. }
                )
        })
        .expect("a cota externa da parede sul");
    assert_eq!(c.tipo, TipoCota::Alinhada);
    let l0 = c.ligacoes[0].objeto.unwrap();
    let l1 = c.ligacoes[1].objeto.unwrap();
    assert_eq!(l0.objeto.tabela, NomeTabela::Paredes);
    assert_eq!(
        l0.referencia,
        ReferenciaObjeto::Parede {
            fim: false,
            face: 0,
            topo: false
        }
    );
    assert_eq!(
        l1.referencia,
        ReferenciaObjeto::Parede {
            fim: true,
            face: 0,
            topo: false
        }
    );
    assert_eq!((c.ponto13.x, c.ponto13.y), (-75.0, -75.0));
    assert_eq!((c.ponto14.x, c.ponto14.y), (4075.0, -75.0));
    // A linha de cota fica do lado de fora (abaixo, y < -75). Planta de arquitetura (D7): detalhe a
    // 8 mm, intermediário a 16 mm e total a 24 mm de papel (400 mm por mm de papel a 1:50). Esta
    // parede não tem cota de detalhe, mas a faixa dela fica reservada: o total é a terceira faixa.
    assert_eq!(c.ponto_definicao.y, -75.0 - 3.0 * 400.0);
}

#[test]
fn vaos_viram_cadeia_de_detalhe_com_posicao_e_largura() {
    let (mut p, amb, ps) = sala_simples();
    abertura(
        &mut p,
        ps[0],
        TipoAbertura::Porta,
        500.0,
        900.0,
        sentido(LadoPorta::Esquerda, true),
    );
    abertura(&mut p, ps[0], TipoAbertura::Janela, 2000.0, 1500.0, None);
    let v = planta(&p, amb);
    let m = medidas(&v);
    // Parede sul, de x = -75 a 4075, eixo de 0 a 4000. Vão 1: 500..1400; vão 2: 2000..3500.
    // Cadeia: -75..500 = 575, 900, 1400..2000 = 600, 1500, 3500..4075 = 575.
    for esperado in [575, 900, 600, 1500, 575] {
        assert!(m.contains(&esperado), "{esperado} em {m:?}");
    }
    assert_eq!(m.iter().filter(|&&x| x == 575).count(), 2);
    // Total (4150), interno (3850) e a espessura da sul não caem num vão: 2075 está livre.
    assert_eq!(m.iter().filter(|&&x| x == 4150).count(), 2);
}

#[test]
fn movel_tem_largura_e_profundidade_ligadas_ao_canto_do_movel() {
    let (mut p, amb, _) = sala_simples();
    let m = movel_em(&mut p, amb, "M", 1000.0, 1000.0, (900.0, 600.0, 800.0));
    let v = planta(&p, amb);
    let do_movel: Vec<&Cota> = cotas(&v)
        .into_iter()
        .map(|(_, c)| c)
        .filter(|c| {
            c.ligacoes[0]
                .objeto
                .is_some_and(|l| l.objeto.tabela == NomeTabela::Moveis)
        })
        .collect();
    assert_eq!(do_movel.len(), 2);
    let mut medidas: Vec<i64> = do_movel.iter().map(|c| c.medida.round() as i64).collect();
    medidas.sort_unstable();
    // Largura 900 e profundidade 618 (a porta de 18 mm sai da frente).
    assert_eq!(medidas, vec![618, 900]);
    for c in &do_movel {
        for ligacao in c.ligacoes.iter().take(2) {
            assert_eq!(ligacao.objeto.unwrap().objeto.id, m.uuid());
        }
    }
    // Largura: do canto (1000, 982) ao (1900, 982), e a linha de cota fica na frente (y menor).
    let largura = do_movel
        .iter()
        .find(|c| c.medida.round() as i64 == 900)
        .unwrap();
    assert_eq!((largura.ponto13.x, largura.ponto13.y), (1000.0, 982.0));
    assert_eq!((largura.ponto14.x, largura.ponto14.y), (1900.0, 982.0));
    assert_eq!(largura.ponto_definicao.y, 982.0 - 350.0);
}

#[test]
fn mudar_parede_ou_movel_no_modelo_muda_planta_e_cotas() {
    let (mut p, amb, ps) = sala_simples();
    let m = movel_em(&mut p, amb, "M", 1000.0, 1000.0, (900.0, 600.0, 800.0));
    let antes = planta(&p, amb);
    // Alonga a sala: a parede sul e a norte passam a 4500 e a leste anda 500.
    alterar_parede(&mut p, ps[0], |x| x.fim.x = 4500.0);
    alterar_parede(&mut p, ps[1], |x| {
        x.inicio.x = 4500.0;
        x.fim.x = 4500.0;
    });
    alterar_parede(&mut p, ps[2], |x| x.inicio.x = 4500.0);
    let depois = planta(&p, amb);
    let (ma, md) = (medidas(&antes), medidas(&depois));
    assert_ne!(ma, md, "os números mudam");
    // Sul e norte: 4650 e 4350 (eram 4150 e 3850); leste e oeste não mudam (3150 e 2850).
    assert_eq!(md.iter().filter(|&&x| x == 4650).count(), 2);
    assert_eq!(md.iter().filter(|&&x| x == 4350).count(), 2);
    assert_eq!(md.iter().filter(|&&x| x == 3150).count(), 2);
    assert_eq!(md.iter().filter(|&&x| x == 4150).count(), 0);
    // Mudar o móvel de lugar move as cotas dele (e só elas) e não muda a medida.
    mover_movel(&mut p, m, 300.0, 100.0);
    let movido = planta(&p, amb);
    assert_eq!(medidas(&movido), md);
    let pos = |v: &Vista| -> BTreeMap<modelo::Uuid, (f64, f64)> {
        cotas(v)
            .into_iter()
            .map(|(e, c)| (e.id.uuid(), (c.ponto13.x, c.ponto13.y)))
            .collect()
    };
    let (a, b) = (pos(&depois), pos(&movido));
    assert_eq!(a.keys().collect::<Vec<_>>(), b.keys().collect::<Vec<_>>());
    let mut moveram = 0;
    for (id, pa) in &a {
        let pb = b[id];
        if pa != &pb {
            moveram += 1;
            assert_eq!(
                (pb.0 - pa.0, pb.1 - pa.1),
                (300.0, 100.0),
                "anda junto com o móvel"
            );
        }
    }
    assert_eq!(moveram, 2, "largura e profundidade do móvel");
}

#[test]
fn regerar_da_as_mesmas_cotas_com_os_mesmos_ids_e_o_mesmo_json() {
    let (mut p, amb, ps) = sala_simples();
    abertura(
        &mut p,
        ps[2],
        TipoAbertura::Porta,
        300.0,
        800.0,
        sentido(LadoPorta::Direita, false),
    );
    movel_em(&mut p, amb, "M", 500.0, 500.0, (700.0, 500.0, 900.0));
    let a = planta(&p, amb);
    let b = planta(&p, amb);
    assert_eq!(a, b);
    assert_eq!(
        serde_json::to_string(&a.documento).unwrap(),
        serde_json::to_string(&b.documento).unwrap()
    );
    // Os desenhos dos blocos das cotas também têm Id derivados (e únicos).
    let mut ids: Vec<_> = a
        .documento
        .blocos
        .iter()
        .flat_map(|bl| bl.entidades.iter().map(|e| e.id))
        .chain(a.documento.modelo.iter().map(|e| e.id))
        .collect();
    let n = ids.len();
    ids.sort();
    ids.dedup();
    assert_eq!(ids.len(), n);
}

/// Religar o desenho gerado do modelo antigo dá o mesmo que gerar do modelo novo: mesmas
/// medidas e mesmas posições, cota por cota.
#[test]
fn religar_o_desenho_antigo_equivale_a_gerar_do_modelo_novo() {
    let (mut p, amb, ps) = sala_simples();
    abertura(&mut p, ps[0], TipoAbertura::Janela, 1500.0, 1200.0, None);
    let m = movel_em(&mut p, amb, "M", 800.0, 600.0, (900.0, 600.0, 800.0));
    let par = ParametrosVista::default();
    let mut antigo = planta(&p, amb);
    // Mudanças no modelo: leste e norte andam, o móvel anda.
    alterar_parede(&mut p, ps[1], |x| {
        x.inicio.x = 4600.0;
        x.fim.x = 4600.0;
    });
    alterar_parede(&mut p, ps[0], |x| x.fim.x = 4600.0);
    alterar_parede(&mut p, ps[2], |x| x.inicio.x = 4600.0);
    mover_movel(&mut p, m, 250.0, -100.0);
    let novo = planta(&p, amb);
    let avisos = religar_cotas(&p, &mut antigo.documento, &ProjecaoDaVista::Planta, &par);
    assert!(avisos.is_empty(), "{avisos:?}");
    let por_id = |v: &Vista| -> BTreeMap<modelo::Uuid, Cota> {
        cotas(v)
            .into_iter()
            .map(|(e, c)| (e.id.uuid(), c.clone()))
            .collect()
    };
    let (a, b) = (por_id(&antigo), por_id(&novo));
    assert_eq!(a.keys().collect::<Vec<_>>(), b.keys().collect::<Vec<_>>());
    for (id, ca) in &a {
        let cb = &b[id];
        assert_eq!(ca.medida, cb.medida, "medida da cota {id}");
        assert_eq!(
            (ca.ponto13, ca.ponto14),
            (cb.ponto13, cb.ponto14),
            "pontas da cota {id}"
        );
        assert!(!ca.desatualizada);
    }
    // As medidas de verdade mudaram (não é comparação de coisa parada).
    assert!(a.values().any(|c| (c.medida - 4750.0).abs() < 1e-6));
}

#[test]
fn objeto_que_sumiu_solta_a_ligacao_com_aviso_e_a_cota_fica() {
    let (mut p, amb, _) = sala_simples();
    let m = movel_em(&mut p, amb, "M", 1000.0, 1000.0, (900.0, 600.0, 800.0));
    let par = ParametrosVista::default();
    let mut v = planta(&p, amb);
    let antes = cotas(&v).len();
    let medida_da_largura = cotas(&v)
        .iter()
        .find(|(_, c)| c.medida.round() as i64 == 900)
        .map(|(_, c)| (c.ponto13, c.ponto14, c.medida))
        .unwrap();
    remover_movel(&mut p, m);
    let avisos = religar_cotas(&p, &mut v.documento, &ProjecaoDaVista::Planta, &par);
    // Duas cotas do móvel, duas pontas cada: quatro ligações soltas.
    assert_eq!(avisos.len(), 4, "{avisos:?}");
    assert!(
        avisos
            .iter()
            .all(|a| a.codigo == CodigoDeAviso::LigacaoSolta)
    );
    assert!(avisos.iter().all(|a| a.objeto.unwrap().id == m.uuid()));
    let depois = cotas(&v);
    assert_eq!(depois.len(), antes, "a cota fica, solta, onde estava");
    let largura = depois
        .iter()
        .find(|(_, c)| c.medida.round() as i64 == 900)
        .map(|(_, c)| (c.ponto13, c.ponto14, c.medida))
        .unwrap();
    assert_eq!(largura, medida_da_largura);
    // Nenhuma ligação a esse móvel sobra; religar de novo não avisa mais nada.
    assert!(depois.iter().all(|(_, c)| {
        c.ligacoes
            .iter()
            .all(|l| l.objeto.is_none_or(|o| o.objeto.id != m.uuid()))
    }));
    assert!(religar_cotas(&p, &mut v.documento, &ProjecaoDaVista::Planta, &par).is_empty());
    // Gerar de novo do modelo sem o móvel não tem as cotas dele.
    assert_eq!(cotas(&planta(&p, amb)).len(), antes - 2);
}

/// Revisão do PR 36, M4: quando o problema é a **projeção** (a parede da elevação não existe, o
/// desenho é de outro tipo de vista) e não o objeto, religar não solta as ligações para sempre:
/// avisa que não pôde avaliar e deixa o documento como está; com a projeção certa, religa.
#[test]
fn religar_com_projecao_que_nao_vale_mantem_as_ligacoes_e_avisa() {
    let (mut p, amb, ps) = sala_simples();
    abertura(&mut p, ps[0], TipoAbertura::Janela, 1500.0, 1200.0, None);
    let par = ParametrosVista::default();
    let v = planta(&p, amb);
    let ligadas = |d: &modelo::Documento2D| -> usize {
        d.modelo
            .iter()
            .filter_map(|e| match &e.forma {
                Forma2D::Cota(c) => Some(c),
                _ => None,
            })
            .flat_map(|c| c.ligacoes.iter())
            .filter(|l| l.objeto.is_some())
            .count()
    };
    let total = ligadas(&v.documento);
    assert!(total >= 20, "{total}");

    let fantasma: Id<Parede> = Id::de_uuid(modelo::Uuid::from_u128(5));
    let projecoes = [
        ProjecaoDaVista::Elevacao {
            parede: fantasma,
            olhar: Olhar::ParaEsquerda,
        },
        // A planta religada como detalhe de móvel: o objeto é parede, não há caixa de móvel.
        ProjecaoDaVista::Detalhe,
        // Corte de comprimento zero.
        ProjecaoDaVista::Corte {
            de: modelo::PontoPlanta::novo(100.0, 100.0),
            ate: modelo::PontoPlanta::novo(100.0, 100.0),
            olhar: Olhar::ParaEsquerda,
            predio: false,
        },
    ];
    for projecao in &projecoes {
        let mut doc = v.documento.clone();
        let avisos = religar_cotas(&p, &mut doc, projecao, &par);
        assert_eq!(doc, v.documento, "{projecao:?}: o documento não muda");
        assert_eq!(ligadas(&doc), total, "{projecao:?}: nenhuma ligação solta");
        assert_eq!(avisos.len(), total, "{projecao:?}: um aviso por ponta");
        assert!(
            avisos
                .iter()
                .all(|a| a.codigo == CodigoDeAviso::LigacaoNaoAvaliavel),
            "{projecao:?}: {:?}",
            avisos.first()
        );
        assert!(avisos.iter().all(|a| a.objeto.is_some()));
    }

    // Com a projeção certa as ligações seguem valendo (e continuam seguindo o modelo).
    let mut doc = v.documento.clone();
    alterar_parede(&mut p, ps[1], |x| {
        x.inicio.x = 4600.0;
        x.fim.x = 4600.0;
    });
    alterar_parede(&mut p, ps[0], |x| x.fim.x = 4600.0);
    alterar_parede(&mut p, ps[2], |x| x.inicio.x = 4600.0);
    let avisos = religar_cotas(&p, &mut doc, &ProjecaoDaVista::Planta, &par);
    assert!(avisos.is_empty(), "{avisos:?}");
    assert_eq!(ligadas(&doc), total);

    // Objeto que sumiu continua soltando (é outra situação): a janela some.
    let janela = p.aberturas().iter().next().map(|(id, _)| id).unwrap();
    remover_abertura(&mut p, janela);
    let avisos = religar_cotas(&p, &mut doc, &ProjecaoDaVista::Planta, &par);
    assert!(!avisos.is_empty());
    assert!(
        avisos
            .iter()
            .all(|a| a.codigo == CodigoDeAviso::LigacaoSolta)
    );
    assert_eq!(ligadas(&doc), total - avisos.len());
}

#[test]
fn ligacao_inconsistente_com_a_tabela_e_solta_sem_panico() {
    let (mut p, amb, ps) = sala_simples();
    let par = ParametrosVista::default();
    let mut v = planta(&p, amb);
    // Uma ponta passa a apontar o `Id` de uma parede como se fosse móvel: não resolve.
    let mut mexeu = false;
    for e in &mut v.documento.modelo {
        if let Forma2D::Cota(c) = &mut e.forma
            && !mexeu
            && let Some(l) = &mut c.ligacoes[0].objeto
        {
            l.objeto.tabela = NomeTabela::Moveis;
            l.objeto.id = ps[0].uuid();
            mexeu = true;
        }
    }
    assert!(mexeu);
    alterar_parede(&mut p, ps[3], |x| x.fim.y = 0.0 + 10.0);
    let avisos = religar_cotas(&p, &mut v.documento, &ProjecaoDaVista::Planta, &par);
    assert!(
        avisos
            .iter()
            .any(|a| a.codigo == CodigoDeAviso::LigacaoSolta)
    );
}

// ---------------------------------------------------------------------------------------
// Sem sobreposição
// ---------------------------------------------------------------------------------------

/// A linha de cota como `(chave da reta, intervalo ao longo dela)`; só cotas lineares (horizontal
/// e vertical) e alinhadas.
fn linha_da_cota(c: &Cota) -> ((i64, i64, i64), (f64, f64)) {
    let (dx, dy) = match c.tipo {
        TipoCota::Linear if c.rotacao.abs() < 1e-9 => (1.0, 0.0),
        TipoCota::Linear => (0.0, 1.0),
        _ => {
            let (x, y) = (c.ponto14.x - c.ponto13.x, c.ponto14.y - c.ponto13.y);
            let n = x.hypot(y);
            (x / n, y / n)
        }
    };
    // Normaliza o sentido da direção.
    let (dx, dy) = if dx < -1e-12 || (dx.abs() <= 1e-12 && dy < 0.0) {
        (-dx, -dy)
    } else {
        (dx, dy)
    };
    let desloc = c.ponto_definicao.x * -dy + c.ponto_definicao.y * dx;
    let (t1, t2) = (
        c.ponto13.x * dx + c.ponto13.y * dy,
        c.ponto14.x * dx + c.ponto14.y * dy,
    );
    (
        (
            (dx * 1e6).round() as i64,
            (dy * 1e6).round() as i64,
            (desloc * 1e3).round() as i64,
        ),
        (t1.min(t2), t1.max(t2)),
    )
}

fn sem_sobreposicao(v: &Vista) {
    let mut por_reta: BTreeMap<(i64, i64, i64), Vec<(f64, f64)>> = BTreeMap::new();
    for (_, c) in cotas(v) {
        let (k, i) = linha_da_cota(c);
        por_reta.entry(k).or_default().push(i);
    }
    for (k, mut v) in por_reta {
        v.sort_by(|a, b| a.0.total_cmp(&b.0));
        for par in v.windows(2) {
            assert!(
                par[1].0 >= par[0].1 - 1e-6,
                "cotas sobrepostas na reta {k:?}: {par:?}"
            );
        }
    }
}

#[test]
fn nenhuma_linha_de_cota_se_sobrepoe_a_outra() {
    let mut p = Projeto::novo("t");
    let amb = ambiente(&mut p, "A", None);
    let ps = sala(&mut p, amb, 5000.0, 4000.0, 150.0);
    abertura(
        &mut p,
        ps[0],
        TipoAbertura::Porta,
        400.0,
        900.0,
        sentido(LadoPorta::Esquerda, true),
    );
    abertura(&mut p, ps[0], TipoAbertura::Janela, 2000.0, 1500.0, None);
    abertura(&mut p, ps[0], TipoAbertura::Vao, 3800.0, 600.0, None);
    abertura(&mut p, ps[1], TipoAbertura::Janela, 800.0, 1000.0, None);
    // Divisória em T e uma fachada de duas paredes alinhadas.
    parede(
        &mut p,
        amb,
        (2500.0, 0.0),
        (2500.0, 2000.0),
        100.0,
        LadoReferencia::Centro,
    );
    let v = planta(&p, amb);
    assert!(v.cotas > 20, "{}", v.cotas);
    sem_sobreposicao(&v);
    // A elevação e o detalhe também.
    let par = ParametrosVista::default();
    let e = gerar_elevacao(&p, ps[0], Olhar::ParaEsquerda, &par);
    assert!(e.cotas > 5);
    sem_sobreposicao(&e);
    let m = movel_em(&mut p, amb, "M", 3000.0, 2500.0, (900.0, 600.0, 800.0));
    let d = gerar_detalhe_do_movel(&p, m, &par);
    assert_eq!(d.cotas, 5);
    sem_sobreposicao(&d);
}

#[test]
fn fachada_de_duas_paredes_alinhadas_tem_total_e_parcial_em_camadas_diferentes() {
    let mut p = Projeto::novo("t");
    let amb = ambiente(&mut p, "A", None);
    let c = LadoReferencia::Centro;
    parede(&mut p, amb, (0.0, 0.0), (3000.0, 0.0), 150.0, c);
    parede(&mut p, amb, (3000.0, 0.0), (5000.0, 0.0), 150.0, c);
    let v = planta(&p, amb);
    let m = medidas(&v);
    // Total da fachada: 5000 (de ponta a ponta, sem esquadria nas pontas livres). Parciais 3000
    // e 2000 (o corte entre elas é reto, sem junção).
    assert!(m.contains(&5000), "{m:?}");
    assert!(m.contains(&3000) && m.contains(&2000), "{m:?}");
    sem_sobreposicao(&v);
    // O total da fachada fica numa camada mais longe da parede que a de qualquer parcial.
    let desloc = |medida: i64| -> Vec<i64> {
        cotas(&v)
            .iter()
            .filter(|(_, c)| c.medida.round() as i64 == medida)
            .map(|(_, c)| linha_da_cota(c).0.2.abs())
            .collect()
    };
    let total = desloc(5000);
    assert_eq!(total.len(), 1);
    for parcial in [3000, 2000] {
        assert!(
            desloc(parcial).iter().all(|&d| d < total[0]),
            "o parcial de {parcial} fica antes do total"
        );
    }
}

#[test]
fn sem_cotas_quando_o_parametro_manda() {
    let (p, amb, _) = sala_simples();
    let par = ParametrosVista {
        cotas: false,
        ..ParametrosVista::default()
    };
    let v = gerar_planta(&p, Escopo::Ambiente(amb), &par);
    assert_eq!(v.cotas, 0);
    assert!(cotas(&v).is_empty());
    assert!(v.documento.blocos.is_empty());
}

#[test]
fn teto_de_cotas_corta_com_aviso() {
    let (mut p, amb, _) = sala_simples();
    for k in 0..10 {
        movel_em(
            &mut p,
            amb,
            "M",
            300.0 * f64::from(k),
            1000.0,
            (200.0, 200.0, 800.0),
        );
    }
    let mut par = ParametrosVista::default();
    par.limites.max_cotas = 5;
    let v = gerar_planta(&p, Escopo::Ambiente(amb), &par);
    assert_eq!(v.cotas, 5);
    assert!(
        v.avisos
            .iter()
            .any(|a| a.codigo == CodigoDeAviso::LimiteDeObjetos && a.mensagem.contains("cotas"))
    );
}

#[test]
fn movel_inclinado_ou_com_numero_ruim_nao_ganha_cota_nem_quebra() {
    let (mut p, amb, _) = sala_simples();
    let m = movel_em(&mut p, amb, "M", 1000.0, 1000.0, (900.0, 600.0, 800.0));
    p.transacao("inclinar", |tx| {
        tx.alterar(m, |x: &mut Movel| {
            let (c, n) = (30f64.to_radians().cos(), 30f64.to_radians().sin());
            x.posicao = modelo::Transformacao::identidade().com_translacao(1000.0, 1000.0, 0.0);
            x.posicao.rotacao = [[1.0, 0.0, 0.0], [0.0, c, -n], [0.0, n, c]];
        })
    })
    .unwrap();
    let v = planta(&p, amb);
    // As 12 da sala; o móvel inclinado fica sem cota (a caixa dele na planta não é a dele).
    assert_eq!(v.cotas, 12);
    assert!(
        v.avisos
            .iter()
            .any(|a| a.codigo == CodigoDeAviso::MovelInclinado)
    );
}

// ---------------------------------------------------------------------------------------
// Elevação e detalhe
// ---------------------------------------------------------------------------------------

fn parede_com_vaos() -> (Projeto, Id<modelo::Ambiente>, Id<Parede>) {
    let mut p = Projeto::novo("t");
    let amb = ambiente(&mut p, "A", None);
    let sul = parede(
        &mut p,
        amb,
        (0.0, 0.0),
        (4000.0, 0.0),
        150.0,
        LadoReferencia::Centro,
    );
    abertura(
        &mut p,
        sul,
        TipoAbertura::Porta,
        100.0,
        900.0,
        sentido(LadoPorta::Esquerda, true),
    );
    abertura(&mut p, sul, TipoAbertura::Janela, 2000.0, 1500.0, None);
    (p, amb, sul)
}

#[test]
fn elevacao_cota_comprimento_vaos_e_alturas_com_numeros_exatos() {
    let (mut p, amb, sul) = parede_com_vaos();
    let m = movel_em(&mut p, amb, "Balcão", 1000.0, 75.0, (1200.0, 600.0, 900.0));
    encostar(&mut p, m, sul);
    let par = ParametrosVista::default();
    // O balcão está dentro (y > 0, o lado +n): o observador que o vê olha para o lado -n.
    let v = gerar_elevacao(&p, sul, Olhar::ParaDireita, &par);
    assert!(v.avisos.is_empty(), "{:?}", v.avisos);
    let mut esperado = vec![
        // Em cima: 0..100, porta, 1000..2000, janela, 3500..4000 e o total.
        100, 900, 1000, 1500, 500, 4000,
        // À esquerda: porta (altura, verga), janela (soleira, altura, verga) e a parede.
        2100, 600, 900, 1200, 600, 2700, // O móvel: largura e altura.
        1200, 900,
    ];
    esperado.sort_unstable();
    assert_eq!(medidas(&v), esperado);
    assert_eq!(v.cotas, 14);
    // O móvel: as cotas dele ligadas a cantos dele.
    let do_movel = cotas(&v)
        .into_iter()
        .filter(|(_, c)| {
            c.ligacoes[0]
                .objeto
                .is_some_and(|l| l.objeto.tabela == NomeTabela::Moveis)
        })
        .count();
    assert_eq!(do_movel, 2);
}

#[test]
fn elevacao_espelhada_mede_o_mesmo_e_poe_as_cotas_do_outro_lado() {
    let (p, _, sul) = parede_com_vaos();
    let par = ParametrosVista::default();
    let a = gerar_elevacao(&p, sul, Olhar::ParaEsquerda, &par);
    let b = gerar_elevacao(&p, sul, Olhar::ParaDireita, &par);
    assert_eq!(medidas(&a), medidas(&b));
    // A porta (0..100 ... ) fica à esquerda numa e à direita na outra: a cota da altura da porta
    // (2100) fica com a ponta em h = 100 (esquerda) ou 3900 (espelhada, borda da esquerda do vão).
    let altura_porta = |v: &Vista| {
        cotas(v)
            .into_iter()
            .find(|(_, c)| c.medida.round() as i64 == 2100)
            .map(|(_, c)| c.ponto13.x)
            .unwrap()
    };
    assert_eq!(altura_porta(&a), 100.0);
    assert_eq!(
        altura_porta(&b),
        3000.0,
        "a borda esquerda do vão espelhado: 4000 - 1000"
    );
    sem_sobreposicao(&a);
    sem_sobreposicao(&b);
}

#[test]
fn religar_a_elevacao_equivale_a_gerar_do_modelo_novo() {
    let (mut p, amb, sul) = parede_com_vaos();
    let m = movel_em(&mut p, amb, "Balcão", 1000.0, 75.0, (1200.0, 600.0, 900.0));
    encostar(&mut p, m, sul);
    let par = ParametrosVista::default();
    for olhar in [Olhar::ParaEsquerda, Olhar::ParaDireita] {
        let mut q = p.clone();
        let mut antiga = gerar_elevacao(&q, sul, olhar, &par);
        // A parede cresce 500 mm, a janela anda e o balcão engorda... e anda.
        alterar_parede(&mut q, sul, |x| x.fim.x = 4500.0);
        alterar_parede(&mut q, sul, |x| x.altura = 2800.0);
        mover_movel(&mut q, m, 400.0, 0.0);
        let nova = gerar_elevacao(&q, sul, olhar, &par);
        let avisos = religar_cotas(
            &q,
            &mut antiga.documento,
            &ProjecaoDaVista::Elevacao { parede: sul, olhar },
            &par,
        );
        assert!(avisos.is_empty(), "{avisos:?}");
        let (a, b) = (cotas(&antiga), cotas(&nova));
        assert_eq!(a.len(), b.len());
        for ((ea, ca), (eb, cb)) in a.iter().zip(&b) {
            assert_eq!(ea.id, eb.id);
            // A linha de cota refeita por `completar_cota_ligada` pode diferir 1e-13 da gerada
            // (rotação de 90 graus em ponto flutuante): vale o número mostrado (inteiro).
            assert!((ca.medida - cb.medida).abs() < 1e-6, "{olhar:?}");
            assert_eq!(ca.medida.round(), cb.medida.round());
            assert_eq!(
                (ca.ponto13, ca.ponto14),
                (cb.ponto13, cb.ponto14),
                "{olhar:?}"
            );
        }
        assert!(a.iter().any(|(_, c)| c.medida == 4500.0));
        assert!(a.iter().any(|(_, c)| c.medida == 2800.0));
    }
}

#[test]
fn detalhe_do_movel_tem_cinco_cotas_ligadas_aos_cantos_do_movel() {
    let mut p = Projeto::novo("t");
    let amb = ambiente(&mut p, "A", None);
    let m = movel_em(
        &mut p,
        amb,
        "Armário",
        5000.0,
        700.0,
        (1000.0, 500.0, 800.0),
    );
    let par = ParametrosVista::default();
    let v = gerar_detalhe_do_movel(&p, m, &par);
    assert!(v.avisos.is_empty(), "{:?}", v.avisos);
    // Frontal: largura 1000 e altura 800; superior: profundidade 518; lateral: 518 e 800.
    assert_eq!(medidas(&v), vec![518, 518, 800, 800, 1000]);
    let vistas: Vec<u8> = cotas(&v)
        .iter()
        .map(|(_, c)| c.ligacoes[0].objeto.unwrap().vista)
        .collect();
    assert_eq!(vistas, vec![0, 0, 1, 2, 2]);
    // Mover o móvel não muda o detalhe (é no sistema do próprio móvel): religar não mexe.
    let mut antigo = v.clone();
    mover_movel(&mut p, m, 300.0, 300.0);
    let avisos = religar_cotas(&p, &mut antigo.documento, &ProjecaoDaVista::Detalhe, &par);
    assert!(avisos.is_empty());
    assert_eq!(antigo, v);
    // Sem o móvel as cinco ligações se soltam (duas pontas cada).
    remover_movel(&mut p, m);
    let avisos = religar_cotas(&p, &mut antigo.documento, &ProjecaoDaVista::Detalhe, &par);
    assert_eq!(avisos.len(), 10);
    assert!(
        avisos
            .iter()
            .all(|a| a.codigo == CodigoDeAviso::LigacaoSolta)
    );
}

#[test]
fn cotas_do_corte_nao_sao_ligadas_e_medem_paredes_vao_total_e_pe_direito() {
    let (p, amb, _) = sala_simples();
    let par = ParametrosVista::default();
    let v = cad2d::vistas::gerar_corte(
        &p,
        Escopo::Ambiente(amb),
        modelo::PontoPlanta::novo(-500.0, 1500.0),
        modelo::PontoPlanta::novo(4500.0, 1500.0),
        Olhar::ParaEsquerda,
        &par,
    );
    // Duas paredes cortadas de 150, o vão livre entre elas (75 a 3925 = 3850), o total de fora a fora
    // (-75 a 4075 = 4150) e o pé-direito de 2700. A linha de corte (5000, de -500 a 4500) não entra:
    // ela só sobra.
    assert_eq!(medidas(&v), vec![150, 150, 2700, 3850, 4150]);
    assert!(
        cotas(&v)
            .iter()
            .all(|(_, c)| c.ligacoes.iter().all(|l| l.objeto.is_none()))
    );
    sem_sobreposicao(&v);
}

// ---------------------------------------------------------------------------------------
// Propriedades (aleatórias)
// ---------------------------------------------------------------------------------------

mod propriedades {
    use super::*;
    use proptest::prelude::*;

    /// Uma sala com `n` vãos em faixas separadas da parede sul e `m` móveis soltos.
    fn monta(
        w: f64,
        d: f64,
        e: f64,
        vaos: &[(f64, f64)],
        moveis: &[(f64, f64)],
    ) -> (Projeto, Id<modelo::Ambiente>, Vec<Id<Movel>>) {
        let mut p = Projeto::novo("t");
        let amb = ambiente(&mut p, "A", None);
        let ps = sala(&mut p, amb, w, d, e);
        let faixa = w / (vaos.len().max(1) as f64);
        for (k, &(pos, larg)) in vaos.iter().enumerate() {
            let inicio = k as f64 * faixa + pos * (faixa - 100.0).max(0.0) * 0.4;
            let largura = (larg * (faixa - 100.0).max(100.0) * 0.5).max(100.0);
            abertura(&mut p, ps[0], TipoAbertura::Janela, inicio, largura, None);
        }
        let ids = moveis
            .iter()
            .enumerate()
            .map(|(k, &(x, y))| {
                movel_em(
                    &mut p,
                    amb,
                    &format!("M{k}"),
                    200.0 + x * (w - 1200.0).max(0.0),
                    200.0 + y * (d - 1000.0).max(0.0),
                    (500.0, 400.0, 800.0),
                )
            })
            .collect();
        (p, amb, ids)
    }

    proptest! {
        #![proptest_config(ProptestConfig { cases: 60, failure_persistence: None, ..ProptestConfig::default() })]

        #[test]
        fn cotas_deterministicas_sem_sobreposicao_e_o_movel_leva_so_as_dele(
            w in 3000.0f64..9000.0,
            d in 2500.0f64..6000.0,
            e in 60.0f64..300.0,
            vaos in proptest::collection::vec((0.0f64..1.0, 0.0f64..1.0), 0..4),
            moveis in proptest::collection::vec((0.0f64..1.0, 0.0f64..1.0), 1..5),
            dx in -300.0f64..300.0,
        ) {
            let (mut p, amb, ids) = monta(w, d, e, &vaos, &moveis);
            let a = planta(&p, amb);
            let b = planta(&p, amb);
            prop_assert_eq!(&a, &b);
            sem_sobreposicao(&a);
            // Mover os móveis em +X só mexe nas cotas ligadas a eles, e por exatamente `dx`.
            for &m in &ids {
                mover_movel(&mut p, m, dx, 0.0);
            }
            let c = planta(&p, amb);
            // As etiquetas (textos e linhas de chamada) desviam das cotas, então mudam de lugar
            // quando uma cota anda; a propriedade vale para as cotas.
            let so_cotas = |v: &Vista| -> Vec<(modelo::Id<modelo::Entidade2D>, Forma2D)> {
                v.documento
                    .modelo
                    .iter()
                    .filter(|e| matches!(e.forma, Forma2D::Cota(_)))
                    .map(|e| (e.id, e.forma.clone()))
                    .collect()
            };
            let (ca, cc) = (so_cotas(&a), so_cotas(&c));
            prop_assert_eq!(ca.len(), cc.len());
            for (x, y) in ca.iter().zip(&cc) {
                prop_assert_eq!(x.0, y.0);
                if let (Forma2D::Cota(cx), Forma2D::Cota(cy)) = (&x.1, &y.1) {
                    let do_movel = cx.ligacoes[0]
                        .objeto
                        .is_some_and(|l| l.objeto.tabela == NomeTabela::Moveis);
                    if do_movel {
                        prop_assert!((cy.ponto13.x - cx.ponto13.x - dx).abs() < 1e-6);
                        prop_assert!((cy.ponto13.y - cx.ponto13.y).abs() < 1e-6);
                        prop_assert!((cy.medida - cx.medida).abs() < 1e-6);
                    } else {
                        prop_assert_eq!(cx, cy, "cota de parede não anda com o móvel");
                    }
                }
            }
        }
    }
}
