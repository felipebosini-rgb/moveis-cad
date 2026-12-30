//! E3: as folhas de instalação do caderno (luz, força, dados e TV e hidráulica) no lugar de "Pontos":
//! quais saem por nível, a ordem, o nome, a prancha que a pendência de altura cita, e a medida do arco
//! do eletroduto (`caixa_do_arco`).

#[path = "comum/casa_d7.rs"]
mod casa_d7;

use cad2d::prancha::gerar_documentos_da_vista;
use cad2d::vistas::LimitesDaVista;
use modelo::FormatoDaPrancha;
use modelo::{
    Comodo, Eletroduto, EstadoDoEletroduto, Forma2D, IdQualquer, Nivel, PercursoDoEletroduto,
};
use std::collections::{HashMap, HashSet};

use cad2d::caderno::{
    OpcoesDoCaderno, PlanoDoCaderno, aplicar, gerar, marcar_prancha_editada,
    pode_exportar_pdf_final,
};
use cad2d::documento::caixa_do_arco;
use modelo::{
    Ambiente, ApoioDoPonto, Arco, ConteudoDaPlanta, Fase, Id, LadoReferencia, Parede, Ponto,
    PontoPlanta, Prancha, Projeto, TipoDaVista, TipoDePonto, Vetor3D,
};

fn nomes_das_pranchas(p: &Projeto) -> Vec<String> {
    gerar(p, &OpcoesDoCaderno::default())
        .pranchas
        .iter()
        .map(|pr| pr.nome.clone())
        .collect()
}

/// Se o nome é de uma folha de instalação de um nível (luz, força, dados e TV ou hidráulica).
fn e_folha_de_instalacao(nome: &str) -> bool {
    ["Luz - ", "Força - ", "Dados e TV - ", "Hidráulica - "]
        .iter()
        .any(|prefixo| nome.starts_with(prefixo))
}

fn posicao(nomes: &[String], nome: &str) -> usize {
    nomes
        .iter()
        .position(|n| n == nome)
        .unwrap_or_else(|| panic!("falta «{nome}» em {nomes:?}"))
}

/// Tira do projeto os pontos que `sair` marca.
fn tirar_pontos(p: &mut Projeto, sair: impl Fn(&Ponto) -> bool) {
    let ids: Vec<Id<Ponto>> = p
        .pontos()
        .iter()
        .filter(|(_, pt)| sair(pt))
        .map(|(id, _)| id)
        .collect();
    p.transacao("tirar pontos", |tx| {
        for id in &ids {
            tx.remover(*id)?;
        }
        Ok(())
    })
    .expect("remover pontos");
}

// Conta pela casa (comum/casa_d7.rs), antes de rodar: o Térreo tem 10 pontos (2 TB, 1 TM, 1 TA, 1 S,
// 2 LT, AF, ES e G) e o Superior tem 2 (TUE "Chuveiro" e DD "Dados"). Sem a opção de dados e TV em
// folha própria, o DD vai na força.

#[test]
fn luz_forca_e_hidraulica_do_terreo_saem_nessa_ordem_no_lugar_de_pontos() {
    let casa = casa_d7::montar_casa_d7();
    let nomes = nomes_das_pranchas(&casa.projeto);
    assert!(
        posicao(&nomes, "Luz - Térreo") < posicao(&nomes, "Força - Térreo"),
        "{nomes:?}"
    );
    assert!(
        posicao(&nomes, "Força - Térreo") < posicao(&nomes, "Hidráulica - Térreo"),
        "{nomes:?}"
    );
    assert!(
        posicao(&nomes, "Hidráulica - Térreo") < posicao(&nomes, "Força - Superior"),
        "{nomes:?}"
    );
    assert!(!nomes.iter().any(|n| n.starts_with("Pontos")), "{nomes:?}");
}

#[test]
fn so_hidraulica_no_nivel_gera_so_a_folha_de_hidraulica() {
    let mut casa = casa_d7::montar_casa_d7();
    tirar_pontos(&mut casa.projeto, |pt| {
        !matches!(
            pt.tipo,
            TipoDePonto::AguaFria | TipoDePonto::Esgoto | TipoDePonto::Gas
        )
    });
    let nomes = nomes_das_pranchas(&casa.projeto);
    let folhas: Vec<&String> = nomes.iter().filter(|n| e_folha_de_instalacao(n)).collect();
    assert_eq!(folhas, vec!["Hidráulica - Térreo"], "{nomes:?}");
}

#[test]
fn so_quadro_no_nivel_nao_gera_folha_e_a_pendencia_cita_a_planta() {
    let mut casa = casa_d7::montar_casa_d7();
    tirar_pontos(&mut casa.projeto, |_| true);
    // O ponto de piso tem de ficar dentro do contorno: o centroide do cômodo do Térreo.
    let (comodo, centro) = {
        let (id, c) = casa
            .projeto
            .comodos()
            .iter()
            .find(|(_, c)| c.nivel == casa.nivel_terreo)
            .expect("cômodo do Térreo");
        let k = c.contorno.len() as f64;
        let x = c.contorno.iter().map(|q| q.x).sum::<f64>() / k;
        let y = c.contorno.iter().map(|q| q.y).sum::<f64>() / k;
        (id, PontoPlanta::novo(x, y))
    };
    let quadro = casa
        .projeto
        .transacao("quadro no piso", |tx| {
            Ok(tx.inserir(Ponto {
                tipo: TipoDePonto::Quadro,
                apoio: ApoioDoPonto::Piso {
                    comodo,
                    ponto: centro,
                },
                altura: None,
                cano: Vec::new(),
                potencia_w: None,
                comandos: Vec::new(),
                circuito: None,
                observacao: "QD1".into(),
                fase: Fase::Existente,
                etiquetas: vec![],
            }))
        })
        .expect("quadro")
        .0;

    let plano = gerar(&casa.projeto, &OpcoesDoCaderno::default());
    let nomes: Vec<String> = plano.pranchas.iter().map(|p| p.nome.clone()).collect();
    assert!(
        !nomes.iter().any(|n| e_folha_de_instalacao(n)),
        "o quadro sozinho não gera folha: {nomes:?}"
    );
    let altura: Vec<_> = plano
        .pendencias
        .iter()
        .filter(|pd| pd.campo == "altura" && pd.objeto == Some(modelo::IdQualquer::de(quadro)))
        .collect();
    assert_eq!(altura.len(), 1, "{altura:?}");
    assert_eq!(altura[0].prancha, "Planta - Térreo", "{altura:?}");
}

#[test]
fn dados_e_tv_com_a_opcao_ligada_tem_folha_propria_depois_da_forca() {
    let mut casa = casa_d7::montar_casa_d7();
    casa.projeto
        .transacao("folha própria", |tx| {
            tx.alterar_meta(|m| m.dados_e_tv_em_folha_propria = true);
            Ok(())
        })
        .expect("opção");
    let nomes = nomes_das_pranchas(&casa.projeto);
    assert!(
        posicao(&nomes, "Força - Superior") < posicao(&nomes, "Dados e TV - Superior"),
        "{nomes:?}"
    );
}

#[test]
fn dados_e_tv_com_a_opcao_desligada_vao_na_forca_sem_folha_propria() {
    let mut casa = casa_d7::montar_casa_d7();
    tirar_pontos(&mut casa.projeto, |pt| pt.observacao == "Chuveiro");
    let nomes = nomes_das_pranchas(&casa.projeto);
    assert!(nomes.contains(&"Força - Superior".to_owned()), "{nomes:?}");
    assert!(
        !nomes.iter().any(|n| n.starts_with("Dados e TV")),
        "{nomes:?}"
    );
}

#[test]
fn pendencia_de_altura_cita_a_folha_que_mostra_o_ponto() {
    let casa = casa_d7::montar_casa_d7();
    let plano = gerar(&casa.projeto, &OpcoesDoCaderno::default());
    let mut citadas: Vec<String> = plano
        .pendencias
        .iter()
        .filter(|pd| pd.campo == "altura")
        .map(|pd| pd.prancha.clone())
        .collect();
    citadas.sort();
    // Coifa (TA, Térreo), chuveiro (TUE) e dados (DD), estes dois no Superior.
    assert_eq!(
        citadas,
        vec!["Força - Superior", "Força - Superior", "Força - Térreo"]
    );
    let nomes = nomes_das_pranchas(&casa.projeto);
    for citada in &citadas {
        assert!(nomes.contains(citada), "«{citada}» não é prancha do plano");
    }
}

fn arco(inicio: f64, fim: f64) -> Arco {
    Arco {
        centro: Vetor3D::novo(0.0, 0.0, 0.0),
        raio: 1000.0,
        angulo_inicio: inicio,
        angulo_fim: fim,
    }
}

fn perto(obtida: [f64; 4], esperada: [f64; 4]) {
    for (o, e) in obtida.iter().zip(esperada) {
        assert!(
            (o - e).abs() < 1e-6,
            "obtida {obtida:?}, esperada {esperada:?}"
        );
    }
}

#[test]
fn arco_semicirculo_mede_so_a_metade_de_cima() {
    perto(
        caixa_do_arco(&arco(0.0, 180.0)),
        [-1000.0, 0.0, 1000.0, 1000.0],
    );
}

#[test]
fn arco_que_cruza_zero_inclui_o_quadrante_zero() {
    // De 270 a 90 graus, passando por 0: a ponta de 270 é (0, -1000), e o quadrante 0 (1000, 0) entra.
    perto(
        caixa_do_arco(&arco(270.0, 90.0)),
        [0.0, -1000.0, 1000.0, 1000.0],
    );
}

#[test]
fn arco_de_um_quadrante_nao_inclui_quadrante_que_nao_cai_nele() {
    let c = caixa_do_arco(&arco(10.0, 80.0));
    let (x, y) = (
        1000.0 * 10f64.to_radians().cos(),
        1000.0 * 10f64.to_radians().sin(),
    );
    let (x2, y2) = (
        1000.0 * 80f64.to_radians().cos(),
        1000.0 * 80f64.to_radians().sin(),
    );
    perto(c, [x2.min(x), y.min(y2), x.max(x2), y.max(y2)]);
}

#[test]
fn arco_inteiro_mede_o_circulo() {
    perto(
        caixa_do_arco(&arco(0.0, 360.0)),
        [-1000.0, -1000.0, 1000.0, 1000.0],
    );
}

fn id_da_prancha(p: &Projeto, nome: &str) -> Option<Id<Prancha>> {
    p.pranchas()
        .iter()
        .find(|(_, pr)| pr.nome == nome)
        .map(|(id, _)| id)
}

/// O plano de hoje com a folha "Luz - Térreo" trocada por uma "Pontos - Térreo" antiga (nome e conteúdo).
fn plano_com_pontos_antigo(p: &Projeto) -> PlanoDoCaderno {
    let mut plano = gerar(p, &OpcoesDoCaderno::default());
    for v in plano
        .vistas
        .iter_mut()
        .filter(|v| v.definicao.nome == "Luz - Térreo")
    {
        v.definicao.nome = "Pontos - Térreo".to_owned();
        if let TipoDaVista::PlantaDoCaderno { conteudo, .. } = &mut v.definicao.tipo {
            *conteudo = ConteudoDaPlanta::Pontos;
        }
    }
    for pr in plano
        .pranchas
        .iter_mut()
        .filter(|pr| pr.nome == "Luz - Térreo")
    {
        pr.nome = "Pontos - Térreo".to_owned();
    }
    plano
}

fn regerar(p: &mut Projeto) {
    let novo = gerar(p, &OpcoesDoCaderno::default());
    aplicar(p, &novo).expect("regenerar o caderno");
}

#[test]
fn regenerar_tira_a_pontos_que_ninguem_editou() {
    let mut casa = casa_d7::montar_casa_d7();
    let antigo = plano_com_pontos_antigo(&casa.projeto);
    aplicar(&mut casa.projeto, &antigo).expect("aplicar a Pontos antiga");
    assert!(id_da_prancha(&casa.projeto, "Pontos - Térreo").is_some());
    regerar(&mut casa.projeto);
    assert!(
        id_da_prancha(&casa.projeto, "Pontos - Térreo").is_none(),
        "a Pontos automática sai"
    );
    assert!(
        id_da_prancha(&casa.projeto, "Luz - Térreo").is_some(),
        "a folha de luz entra"
    );
}

#[test]
fn regenerar_guarda_a_pontos_editada_junto_com_as_novas() {
    let mut casa = casa_d7::montar_casa_d7();
    let antigo = plano_com_pontos_antigo(&casa.projeto);
    aplicar(&mut casa.projeto, &antigo).expect("aplicar a Pontos antiga");
    let id = id_da_prancha(&casa.projeto, "Pontos - Térreo").expect("Pontos");
    marcar_prancha_editada(&mut casa.projeto, id).expect("marcar editada");
    regerar(&mut casa.projeto);
    assert_eq!(
        id_da_prancha(&casa.projeto, "Pontos - Térreo"),
        Some(id),
        "a editada fica"
    );
    assert!(
        id_da_prancha(&casa.projeto, "Luz - Térreo").is_some(),
        "junto com as novas"
    );
}

#[test]
fn regenerar_guarda_a_pontos_com_carimbo_mexido_a_mao() {
    let mut casa = casa_d7::montar_casa_d7();
    let antigo = plano_com_pontos_antigo(&casa.projeto);
    aplicar(&mut casa.projeto, &antigo).expect("aplicar a Pontos antiga");
    let id = id_da_prancha(&casa.projeto, "Pontos - Térreo").expect("Pontos");
    casa.projeto
        .transacao("mudar carimbo à mão", |tx| {
            tx.alterar(id, |pr: &mut Prancha| {
                pr.carimbo.campos.insert(
                    "ESCRITORIO".to_owned(),
                    "Escritório mudado à mão".to_owned(),
                );
            })
        })
        .expect("editar o carimbo");
    regerar(&mut casa.projeto);
    assert_eq!(
        id_da_prancha(&casa.projeto, "Pontos - Térreo"),
        Some(id),
        "o carimbo mexido fica"
    );
}

/// Com a luz de altura definida, o PDF final não muda de resultado com ou sem ela (sem quadro nas duas).
#[test]
fn luz_com_altura_nao_muda_o_resultado_do_pdf_final() {
    let com = casa_d7::montar_casa_d7();
    let mut sem = casa_d7::montar_casa_d7();
    tirar_pontos(&mut sem.projeto, |pt| pt.tipo == TipoDePonto::LuzDeTeto);
    let resumo = |p: &Projeto| {
        pode_exportar_pdf_final(p).err().map(|v| {
            v.iter()
                .map(|pd| (pd.campo.clone(), pd.prancha.clone()))
                .collect::<Vec<_>>()
        })
    };
    assert_eq!(resumo(&com.projeto), resumo(&sem.projeto));
}

fn parede_do_teste(amb: Id<Ambiente>, a: (f64, f64), b: (f64, f64)) -> Parede {
    Parede {
        ambiente: amb,
        nivel: None,
        inicio: PontoPlanta::novo(a.0, a.1),
        fim: PontoPlanta::novo(b.0, b.1),
        espessura: 150.0,
        altura: 2800.0,
        lado_referencia: LadoReferencia::Centro,
        material_face_esquerda: None,
        material_face_direita: None,
        fase: Fase::Existente,
        etiquetas: vec![],
    }
}

/// Projeto sem nível: a folha de luz sai com o nome dela, sem sufixo.
#[test]
fn projeto_sem_nivel_tem_luz_sem_sufixo() {
    let mut p = Projeto::novo("Sem níveis");
    p.transacao("casa", |tx| {
        let amb = tx.inserir(Ambiente {
            nome: "Cozinha".into(),
            pe_direito: 2800.0,
            ordem: 0,
            nivel: None,
            etiquetas: vec![],
            codigo: 1,
        });
        let parede = tx.inserir(parede_do_teste(amb, (0.0, 0.0), (4000.0, 0.0)));
        tx.inserir(Ponto {
            tipo: TipoDePonto::LuzDeTeto,
            apoio: ApoioDoPonto::Parede {
                parede,
                posicao: 1000.0,
                lado_referencia: true,
            },
            altura: Some(2600.0),
            cano: Vec::new(),
            potencia_w: None,
            comandos: Vec::new(),
            circuito: None,
            observacao: "L1".into(),
            fase: Fase::Existente,
            etiquetas: vec![],
        });
        Ok(())
    })
    .expect("projeto sem nível");
    let nomes = nomes_das_pranchas(&p);
    assert!(nomes.contains(&"Luz".to_owned()), "{nomes:?}");
    assert!(!nomes.iter().any(|n| n.starts_with("Luz - ")), "{nomes:?}");
    assert!(
        pode_exportar_pdf_final(&p).is_ok(),
        "sem pendência, com luz de altura e sem quadro: {:?}",
        pode_exportar_pdf_final(&p).err()
    );
}

// ---- E3 (correção 1) ----

fn ids_do_tipo(p: &Projeto, tipo: TipoDePonto) -> Vec<Id<Ponto>> {
    p.pontos()
        .iter()
        .filter(|(_, pt)| pt.tipo == tipo)
        .map(|(id, _)| id)
        .collect()
}

/// O cômodo do nível e o centroide dele (dentro do contorno).
fn comodo_e_centro(p: &Projeto, nivel: Id<Nivel>) -> (Id<Comodo>, PontoPlanta) {
    let (id, c) = p
        .comodos()
        .iter()
        .find(|(_, c)| c.nivel == nivel)
        .expect("cômodo do nível");
    let k = c.contorno.len() as f64;
    let x = c.contorno.iter().map(|q| q.x).sum::<f64>() / k;
    let y = c.contorno.iter().map(|q| q.y).sum::<f64>() / k;
    (id, PontoPlanta::novo(x, y))
}

fn ponto_no_piso(
    comodo: Id<Comodo>,
    centro: PontoPlanta,
    tipo: TipoDePonto,
    altura: Option<f64>,
) -> Ponto {
    Ponto {
        tipo,
        apoio: ApoioDoPonto::Piso {
            comodo,
            ponto: centro,
        },
        altura,
        cano: Vec::new(),
        potencia_w: None,
        comandos: Vec::new(),
        circuito: None,
        observacao: String::new(),
        fase: Fase::Existente,
        etiquetas: vec![],
    }
}

fn inserir_ponto(p: &mut Projeto, ponto: Ponto) -> Id<Ponto> {
    p.transacao("inserir ponto", |tx| Ok(tx.inserir(ponto)))
        .expect("inserir ponto")
        .0
}

fn tirar_altura(p: &mut Projeto, id: Id<Ponto>) {
    p.transacao("tirar altura", |tx| {
        tx.alterar(id, |pt: &mut Ponto| {
            pt.altura = None;
        })
    })
    .expect("tirar altura");
}

fn opcao_folha_propria(p: &mut Projeto) {
    p.transacao("folha própria", |tx| {
        tx.alterar_meta(|m| m.dados_e_tv_em_folha_propria = true);
        Ok(())
    })
    .expect("opção");
}

/// A prancha que a pendência de altura do objeto cita.
fn altura_citada(p: &Projeto, objeto: IdQualquer) -> Option<String> {
    gerar(p, &OpcoesDoCaderno::default())
        .pendencias
        .into_iter()
        .find(|pd| pd.campo == "altura" && pd.objeto == Some(objeto))
        .map(|pd| pd.prancha)
}

fn nomes_aplicados(p: &Projeto) -> Vec<String> {
    p.pranchas().iter().map(|(_, pr)| pr.nome.clone()).collect()
}

fn numeros_repetidos(p: &Projeto) -> bool {
    let nums: Vec<u32> = p.pranchas().iter().map(|(_, pr)| pr.numero).collect();
    let unicos: HashSet<u32> = nums.iter().copied().collect();
    unicos.len() != nums.len()
}

#[test]
fn pendencia_de_altura_cita_a_folha_do_tipo_e_do_quadro() {
    // LT do Térreo sem altura: "Luz - Térreo".
    let mut casa = casa_d7::montar_casa_d7();
    let lt = ids_do_tipo(&casa.projeto, TipoDePonto::LuzDeTeto)[0];
    tirar_altura(&mut casa.projeto, lt);
    assert_eq!(
        altura_citada(&casa.projeto, IdQualquer::de(lt)).as_deref(),
        Some("Luz - Térreo")
    );

    // AF do Térreo sem altura: "Hidráulica - Térreo".
    let mut casa = casa_d7::montar_casa_d7();
    let af = ids_do_tipo(&casa.projeto, TipoDePonto::AguaFria)[0];
    tirar_altura(&mut casa.projeto, af);
    assert_eq!(
        altura_citada(&casa.projeto, IdQualquer::de(af)).as_deref(),
        Some("Hidráulica - Térreo")
    );

    // DD sem altura no Térreo, com a opção ligada: "Dados e TV - Térreo".
    let mut casa = casa_d7::montar_casa_d7();
    opcao_folha_propria(&mut casa.projeto);
    let (comodo, centro) = comodo_e_centro(&casa.projeto, casa.nivel_terreo);
    let dd = inserir_ponto(
        &mut casa.projeto,
        ponto_no_piso(comodo, centro, TipoDePonto::Dados, None),
    );
    assert_eq!(
        altura_citada(&casa.projeto, IdQualquer::de(dd)).as_deref(),
        Some("Dados e TV - Térreo")
    );

    // QD no Térreo, que tem luz: "Luz - Térreo".
    let mut casa = casa_d7::montar_casa_d7();
    let (comodo, centro) = comodo_e_centro(&casa.projeto, casa.nivel_terreo);
    let qd = inserir_ponto(
        &mut casa.projeto,
        ponto_no_piso(comodo, centro, TipoDePonto::Quadro, None),
    );
    assert_eq!(
        altura_citada(&casa.projeto, IdQualquer::de(qd)).as_deref(),
        Some("Luz - Térreo")
    );

    // QD no Superior, que só tem força: "Força - Superior".
    let mut casa = casa_d7::montar_casa_d7();
    let (comodo, centro) = comodo_e_centro(&casa.projeto, casa.nivel_superior);
    let qd = inserir_ponto(
        &mut casa.projeto,
        ponto_no_piso(comodo, centro, TipoDePonto::Quadro, None),
    );
    assert_eq!(
        altura_citada(&casa.projeto, IdQualquer::de(qd)).as_deref(),
        Some("Força - Superior")
    );

    // QD no Térreo, que só tem hidráulica: a planta do nível.
    let mut casa = casa_d7::montar_casa_d7();
    tirar_pontos(&mut casa.projeto, |pt| {
        !matches!(
            pt.tipo,
            TipoDePonto::AguaFria | TipoDePonto::Esgoto | TipoDePonto::Gas
        )
    });
    let (comodo, centro) = comodo_e_centro(&casa.projeto, casa.nivel_terreo);
    let qd = inserir_ponto(
        &mut casa.projeto,
        ponto_no_piso(comodo, centro, TipoDePonto::Quadro, None),
    );
    assert_eq!(
        altura_citada(&casa.projeto, IdQualquer::de(qd)).as_deref(),
        Some("Planta - Térreo")
    );
}

#[test]
fn opcao_ligada_nivel_so_com_dados_gera_dados_e_nao_forca() {
    let mut casa = casa_d7::montar_casa_d7();
    tirar_pontos(&mut casa.projeto, |_| true);
    opcao_folha_propria(&mut casa.projeto);
    let (comodo, centro) = comodo_e_centro(&casa.projeto, casa.nivel_terreo);
    inserir_ponto(
        &mut casa.projeto,
        ponto_no_piso(comodo, centro, TipoDePonto::Dados, Some(300.0)),
    );
    let nomes = nomes_das_pranchas(&casa.projeto);
    assert!(
        nomes.contains(&"Dados e TV - Térreo".to_owned()),
        "{nomes:?}"
    );
    assert!(!nomes.contains(&"Força - Térreo".to_owned()), "{nomes:?}");
}

#[test]
fn opcao_ligada_a_forca_gerada_pelo_caderno_nao_tem_dd() {
    let mut casa = casa_d7::montar_casa_d7();
    opcao_folha_propria(&mut casa.projeto);
    let plano = gerar(&casa.projeto, &OpcoesDoCaderno::default());
    let res = aplicar(&mut casa.projeto, &plano).expect("aplicar");
    let id = res
        .vistas_criadas
        .iter()
        .copied()
        .find(|id| {
            casa.projeto
                .obter(*id)
                .is_some_and(|d| d.nome == "Força - Superior")
        })
        .expect("Força do Superior");
    let doc = gerar_documentos_da_vista(&casa.projeto, id, LimitesDaVista::default()).gerada;
    let textos: Vec<String> = doc
        .modelo
        .iter()
        .filter_map(|e| match &e.forma {
            Forma2D::Texto(t) => Some(t.valor.clone()),
            _ => None,
        })
        .collect();
    assert!(
        textos.iter().any(|t| t.starts_with("TUE")),
        "a força tem o uso específico: {textos:?}"
    );
    assert!(
        !textos.iter().any(|t| t.starts_with("DD")),
        "a força não tem DD: {textos:?}"
    );
}

/// Projeto com duas luzes de teto a 5000 mm, num cômodo de `largura` x 3000 mm, e um eletroduto de teto
/// entre elas com a flecha dada (ou nenhum, com `None`).
fn projeto_duas_luzes(largura: f64, flecha: Option<f64>) -> Projeto {
    let mut p = Projeto::novo("Duas luzes");
    p.transacao("duas luzes", |tx| {
        let nivel = tx.inserir(Nivel {
            nome: "Térreo".into(),
            elevacao: 0.0,
            pe_direito: 3000.0,
            ordem: 0,
            etiquetas: vec![],
        });
        let amb = tx.inserir(Ambiente {
            nome: "Sala".into(),
            pe_direito: 3000.0,
            ordem: 0,
            nivel: Some(nivel),
            etiquetas: vec![],
            codigo: 1,
        });
        for (a, b) in [
            ((0.0, 0.0), (largura, 0.0)),
            ((largura, 0.0), (largura, 3000.0)),
            ((largura, 3000.0), (0.0, 3000.0)),
            ((0.0, 3000.0), (0.0, 0.0)),
        ] {
            tx.inserir(parede_do_teste(amb, a, b));
        }
        let comodo = tx.inserir(Comodo {
            nome: "Sala".into(),
            nivel,
            ambiente: Some(amb),
            contorno: vec![
                PontoPlanta::novo(0.0, 0.0),
                PontoPlanta::novo(largura, 0.0),
                PontoPlanta::novo(largura, 3000.0),
                PontoPlanta::novo(0.0, 3000.0),
            ],
            pe_direito: None,
            etiquetas: vec![],
            medidas_travadas: Vec::new(),
        });
        let luz = |x: f64| Ponto {
            altura: Some(2600.0),
            ..ponto_no_piso(
                comodo,
                PontoPlanta::novo(x, 1500.0),
                TipoDePonto::LuzDeTeto,
                None,
            )
        };
        let a = tx.inserir(luz(500.0));
        let b = tx.inserir(luz(5500.0));
        if let Some(flecha) = flecha {
            tx.inserir(Eletroduto {
                a,
                b,
                percurso: PercursoDoEletroduto::Teto,
                flecha,
                estado: EstadoDoEletroduto::Manual,
            });
        }
        Ok(())
    })
    .expect("projeto");
    p
}

/// Margem (mm do modelo) entre o retângulo que a janela da folha enxerga e a ponta dos textos alinhados à
/// esquerda da vista (inclusive a frase). A janela guarda o centro da vista no modelo (`centro_vista`), a
/// largura e a altura que cabem em papel; o retângulo do modelo é essa medida vezes a escala. Positiva:
/// cabe. Mede o que é impresso, não a caixa calculada pelo caderno.
fn margem_na_janela(p: &Projeto, folha: &str) -> f64 {
    let vid = p
        .vistas()
        .iter()
        .find(|(_, d)| d.nome == folha)
        .map(|(id, _)| id)
        .expect("vista da folha");
    let escala = f64::from(p.obter(vid).expect("vista").escala.denominador());
    let pid = p
        .pranchas()
        .iter()
        .find(|(_, pr)| pr.nome == folha)
        .map(|(id, _)| id)
        .expect("prancha da folha");
    let (_, des) = p
        .vista()
        .desenho_da_prancha(pid)
        .expect("desenho da prancha");
    let (cx, cy, largura, altura) = des.documento.folhas[0]
        .entidades
        .iter()
        .find_map(|e| match &e.forma {
            Forma2D::Janela(j) if j.vista == Some(vid) => {
                Some((j.centro_vista.x, j.centro_vista.y, j.largura, j.altura))
            }
            _ => None,
        })
        .expect("janela da vista na folha");
    let (x0, x1) = (cx - largura * escala / 2.0, cx + largura * escala / 2.0);
    let (y0, y1) = (cy - altura * escala / 2.0, cy + altura * escala / 2.0);
    let doc = gerar_documentos_da_vista(p, vid, LimitesDaVista::default()).gerada;
    let mut margem = f64::INFINITY;
    for e in &doc.modelo {
        if let Forma2D::Texto(t) = &e.forma
            && t.alinhamento_h == 0
        {
            let ponta = t.posicao.x + t.valor.chars().count() as f64 * t.altura * 0.62;
            let meia = t.altura * 0.625;
            margem = margem
                .min(x1 - ponta)
                .min(t.posicao.x - x0)
                .min(t.posicao.y - meia - y0)
                .min(y1 - (t.posicao.y + meia));
        }
    }
    assert!(
        margem.is_finite(),
        "a vista da folha não tem texto alinhado à esquerda"
    );
    margem
}

/// Varre a largura do cômodo (de 6500 a 29500 mm, passo 1000 mm) com as opções dadas, nas três variantes:
/// sem eletroduto, e com um eletroduto de teto de flecha +600 e −600 mm. Em todas, a margem entre a janela
/// da folha de luz e a ponta dos textos alinhados à esquerda tem de ser positiva. Com `mesma_escala`, a
/// variante com eletroduto também tem de dar as mesmas pranchas e escalas que a sem eletroduto.
fn varre_larguras_com_eletroduto(opcoes: &OpcoesDoCaderno, mesma_escala: bool) {
    let resumo = |p: &Projeto| -> (Vec<String>, Vec<u32>) {
        let plano = gerar(p, opcoes);
        (
            plano.pranchas.iter().map(|pr| pr.nome.clone()).collect(),
            plano
                .vistas
                .iter()
                .map(|v| v.definicao.escala.denominador())
                .collect(),
        )
    };
    for largura in (6500..=29500).step_by(1000).map(f64::from) {
        let base = resumo(&projeto_duas_luzes(largura, None));
        for flecha in [None, Some(600.0), Some(-600.0)] {
            let mut p = projeto_duas_luzes(largura, flecha);
            if mesma_escala && flecha.is_some() {
                assert_eq!(resumo(&p), base, "largura {largura}, flecha {flecha:?}");
            }
            let plano = gerar(&p, opcoes);
            aplicar(&mut p, &plano).expect("aplicar");
            let margem = margem_na_janela(&p, "Luz - Térreo");
            assert!(
                margem >= -1e-6,
                "largura {largura}, flecha {flecha:?}: a ponta de um texto sai da janela ({margem:.2} mm do modelo)"
            );
        }
    }
}

/// Com as folhas padrão (A3, A2, A1 e A0): a janela cabe em todas as variantes, e o eletroduto não muda as
/// pranchas nem as escalas. Medido na varredura de 6500 a 29500 mm, de 1000 em 1000: passa em todas as larguras. Mutação das
/// três chamadas de `caixa_da_vista` trocadas por `caixa_do_documento` (o texto alinhado à esquerda deixa de
/// entrar na caixa): falha em 11500 mm, com a ponta do texto 73,12 mm fora da janela, já na variante sem
/// eletroduto. Ou seja, esta varredura pega a mutação.
#[test]
fn caderno_com_eletroduto_mesmas_folhas_escalas_e_a_luz_cabe_na_folha() {
    varre_larguras_com_eletroduto(&OpcoesDoCaderno::default(), true);
}

/// Só a A3 paisagem: a janela cabe em todas as variantes (margem positiva), de 6500 a 29500 mm. Não confere a
/// escala: medido, com eletroduto a legenda ganha a linha "Eletroduto no teto ou na parede" e a planta fica
/// mais larga; com flecha de 600 mm e largura de 10500 mm, a escala de todas as vistas passa de 50 para 75
/// (sem eletroduto fica em 50). Esse ponto é do programa, em aberto, e está registrado no relatório.
/// Mutação das três chamadas: falha em 11500 mm, com a ponta do texto 73,12 mm fora da janela.
#[test]
fn caderno_com_eletroduto_cabe_na_a3_paisagem() {
    let opcoes = OpcoesDoCaderno {
        folhas_do_escritorio: vec![FormatoDaPrancha::A3_PAISAGEM],
        ..OpcoesDoCaderno::default()
    };
    varre_larguras_com_eletroduto(&opcoes, false);
}

/// O plano do caderno antes da E3: cada nível tem uma "Pontos - <nível>" só, no lugar das folhas de
/// luz, força, dados e TV e hidráulica. A primeira folha do nível vira a "Pontos"; as outras saem.
fn plano_antigo(p: &Projeto) -> PlanoDoCaderno {
    const FOLHAS: [&str; 4] = ["Luz - ", "Força - ", "Hidráulica - ", "Dados e TV - "];
    let mut plano = gerar(p, &OpcoesDoCaderno::default());
    let mut primeira: HashMap<String, usize> = HashMap::new();
    let mut mantem = Vec::new();
    for (i, v) in plano.vistas.iter().enumerate() {
        let nome = v.definicao.nome.as_str();
        let nivel = if FOLHAS.iter().any(|f| nome.starts_with(*f)) {
            nome.split_once(" - ").map(|(_, n)| n.to_owned())
        } else {
            None
        };
        let fica = match nivel {
            Some(n) if primeira.contains_key(&n) => false,
            Some(n) => {
                primeira.insert(n, i);
                true
            }
            None => true,
        };
        mantem.push(fica);
    }
    let renomear: HashMap<usize, String> = primeira
        .iter()
        .map(|(nivel, &i)| (i, format!("Pontos - {nivel}")))
        .collect();
    let mut novo_indice: Vec<Option<usize>> = Vec::new();
    let mut vistas = Vec::new();
    for (i, mut v) in plano.vistas.drain(..).enumerate() {
        if mantem[i] {
            novo_indice.push(Some(vistas.len()));
            if let Some(nome) = renomear.get(&i) {
                v.definicao.nome = nome.clone();
                if let TipoDaVista::PlantaDoCaderno { conteudo, .. } = &mut v.definicao.tipo {
                    *conteudo = ConteudoDaPlanta::Pontos;
                }
            }
            vistas.push(v);
        } else {
            novo_indice.push(None);
        }
    }
    let mut pranchas = Vec::new();
    for mut pr in plano.pranchas.drain(..) {
        let antigos = pr.vistas_indices.clone();
        pr.vistas_indices = antigos.iter().filter_map(|&i| novo_indice[i]).collect();
        if pr.vistas_indices.is_empty() {
            continue;
        }
        if let Some(nome) = antigos.iter().find_map(|i| renomear.get(i)) {
            pr.nome = nome.clone();
        }
        pranchas.push(pr);
    }
    plano.vistas = vistas;
    plano.pranchas = pranchas;
    plano
}

#[test]
fn regenerar_de_verdade_troca_o_plano_antigo_pelas_folhas_novas() {
    let mut casa = casa_d7::montar_casa_d7();
    let antigo = plano_antigo(&casa.projeto);
    aplicar(&mut casa.projeto, &antigo).expect("aplicar o plano antigo");
    let antes = nomes_aplicados(&casa.projeto);
    assert!(antes.contains(&"Pontos - Térreo".to_owned()), "{antes:?}");
    assert!(antes.contains(&"Pontos - Superior".to_owned()), "{antes:?}");
    assert!(!antes.contains(&"Luz - Térreo".to_owned()), "{antes:?}");
    regerar(&mut casa.projeto);
    let depois = nomes_aplicados(&casa.projeto);
    for nome in [
        "Luz - Térreo",
        "Força - Térreo",
        "Hidráulica - Térreo",
        "Força - Superior",
    ] {
        assert!(depois.contains(&nome.to_owned()), "{depois:?}");
    }
    assert!(
        !depois.iter().any(|n| n.starts_with("Pontos")),
        "{depois:?}"
    );
    assert!(!numeros_repetidos(&casa.projeto));
}

#[test]
fn regenerar_guarda_a_pontos_editada_e_nao_repete_numero() {
    let mut casa = casa_d7::montar_casa_d7();
    let antigo = plano_antigo(&casa.projeto);
    aplicar(&mut casa.projeto, &antigo).expect("aplicar o plano antigo");
    let id = id_da_prancha(&casa.projeto, "Pontos - Térreo").expect("Pontos - Térreo");
    marcar_prancha_editada(&mut casa.projeto, id).expect("marcar editada");
    regerar(&mut casa.projeto);
    assert_eq!(
        id_da_prancha(&casa.projeto, "Pontos - Térreo"),
        Some(id),
        "a editada fica"
    );
    assert!(
        id_da_prancha(&casa.projeto, "Pontos - Superior").is_none(),
        "a automática sai"
    );
    assert!(
        id_da_prancha(&casa.projeto, "Luz - Térreo").is_some(),
        "junto com as novas"
    );
    assert!(!numeros_repetidos(&casa.projeto));
}

#[test]
fn regenerar_guarda_a_pontos_com_carimbo_mexido_e_nao_repete_numero() {
    let mut casa = casa_d7::montar_casa_d7();
    let antigo = plano_antigo(&casa.projeto);
    aplicar(&mut casa.projeto, &antigo).expect("aplicar o plano antigo");
    let id = id_da_prancha(&casa.projeto, "Pontos - Superior").expect("Pontos - Superior");
    casa.projeto
        .transacao("carimbo à mão", |tx| {
            tx.alterar(id, |pr: &mut Prancha| {
                pr.carimbo.campos.insert(
                    "ESCRITORIO".to_owned(),
                    "Escritório mudado à mão".to_owned(),
                );
            })
        })
        .expect("editar o carimbo");
    regerar(&mut casa.projeto);
    assert_eq!(
        id_da_prancha(&casa.projeto, "Pontos - Superior"),
        Some(id),
        "o carimbo mexido fica"
    );
    assert!(
        id_da_prancha(&casa.projeto, "Pontos - Térreo").is_none(),
        "a automática sai"
    );
    assert!(!numeros_repetidos(&casa.projeto));
}
