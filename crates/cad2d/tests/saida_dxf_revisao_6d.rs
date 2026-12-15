//! Correções da revisão do PR 6D (saída do DXF da prancha): cota dentro de bloco (I1), janela de
//! vista vazia (M1) e o nome reservado do carimbo padrão (M2). Cada teste falhava antes da correção.

mod comum_dxf;
mod comum_prancha;
mod comum_vistas;

use cad2d::GanchosCotas;
use cad2d::comandos::Contexto;
use cad2d::comandos::desenho::{PontoDaCota, cota_linear};
use cad2d::dxf::ler_dxf;
use cad2d::prancha::{
    NOME_DO_BLOCO_PADRAO, bloco_do_carimbo_padrao, importar_carimbo_dxf, incorporar_carimbo,
};
use cad2d::saida::dxf::*;
use comum_dxf::projeto_a3;
use comum_prancha::*;
use comum_vistas::*;
use modelo::{
    Bloco, Desenho2D, Documento2D, Entidade2D, EscopoDaVista, Forma2D, Insercao, LadoReferencia,
    ModeloDoCarimbo, Ponto2D, Prancha, Projeto, TipoDaVista, Vetor3D,
};

fn opcoes() -> OpcoesDoDxf {
    OpcoesDoDxf {
        hoje: "2026-12-07".into(),
        ..OpcoesDoDxf::default()
    }
}

fn caixa_do_bloco(d: &Documento2D, nome: &str) -> Option<(f64, f64, f64, f64)> {
    let b = d.bloco(nome)?;
    let mut c: Option<(f64, f64, f64, f64)> = None;
    for e in &b.entidades {
        if let Forma2D::Linha(l) = &e.forma {
            for p in [l.inicio, l.fim] {
                c = Some(match c {
                    None => (p.x, p.y, p.x, p.y),
                    Some((a, b2, cc, dd)) => (a.min(p.x), b2.min(p.y), cc.max(p.x), dd.max(p.y)),
                });
            }
        }
    }
    c
}

/// I1: uma cota dentro de um bloco do desenho livre da vista. O `*D` dela é renomeado na fusão; a
/// cota que está dentro do bloco tem de apontar para o nome novo (e não para o `*D` de outra cota).
#[test]
fn cota_dentro_de_bloco_aponta_para_o_proprio_desenho() {
    let (mut p, prancha) = projeto_a3();
    let planta = p
        .vistas()
        .iter()
        .find(|(_, v)| v.nome == "Planta baixa")
        .map(|(id, _)| id)
        .expect("vista");
    let g = GanchosCotas::novo();
    let mut livre = Documento2D::novo();
    let ctx = Contexto::novo(&g).na_escala_da_vista(50);
    // Duas cotas soltas, de larguras diferentes: a primeira vai para dentro do bloco DETALHE.
    assert!(
        cota_linear(
            &mut livre,
            PontoDaCota::solto(Ponto2D::novo(0.0, 5000.0)),
            PontoDaCota::solto(Ponto2D::novo(777.0, 5000.0)),
            Ponto2D::novo(0.0, 5600.0),
            0.0,
            "Standard",
            &ctx
        )
        .mudou
    );
    assert!(
        cota_linear(
            &mut livre,
            PontoDaCota::solto(Ponto2D::novo(0.0, -900.0)),
            PontoDaCota::solto(Ponto2D::novo(3000.0, -900.0)),
            Ponto2D::novo(0.0, -1500.0),
            0.0,
            "Standard",
            &ctx
        )
        .mudou
    );
    let cota = livre.modelo.remove(0);
    let Forma2D::Cota(c) = &cota.forma else {
        panic!("não é cota")
    };
    let esperado = caixa_do_bloco(&livre, &c.nome_bloco).expect("*D da cota");
    let mut detalhe = Bloco::novo("DETALHE");
    detalhe.entidades.push(cota);
    livre.blocos.push(detalhe);
    livre
        .modelo
        .push(Entidade2D::nova(Forma2D::Insercao(Insercao {
            nome_bloco: "DETALHE".into(),
            posicao: Vetor3D::default(),
            ..Insercao::default()
        })));
    p.transacao("desenho", |tx| {
        let d = tx.garantir_desenho_da_vista(planta)?;
        tx.alterar(d, |x: &mut Desenho2D| x.documento = livre)
    })
    .unwrap();
    let s = gerar_dxf_das_pranchas(&p, &[prancha], &opcoes()).unwrap();
    let d = ler_dxf(&s.bytes).unwrap().documento;
    let det = d
        .blocos
        .iter()
        .find(|b| b.nome.starts_with("DETALHE"))
        .expect("DETALHE no composto");
    let Some(Forma2D::Cota(c2)) = det
        .entidades
        .iter()
        .map(|e| &e.forma)
        .find(|f| matches!(f, Forma2D::Cota(_)))
    else {
        panic!("sem cota no DETALHE")
    };
    let (ex0, _, ex1, _) = esperado;
    let (ax0, _, ax1, _) =
        caixa_do_bloco(&d, &c2.nome_bloco).expect("o bloco da cota não existe no composto");
    assert!(
        ((ax1 - ax0) - (ex1 - ex0)).abs() < 1e-6,
        "a cota dentro do bloco desenha o *D de OUTRA cota"
    );
}

/// M1: uma vista vazia (planta de um nível sem nada) numa janela grande, ao lado de uma planta com
/// paredes: a janela da vista vazia não pode enxergar a parede da vista vizinha.
#[test]
fn janela_de_vista_vazia_nao_enxerga_a_vizinha() {
    let mut p = Projeto::novo("Vista vazia");
    let amb = ambiente(&mut p, "Sala", None);
    parede(
        &mut p,
        amb,
        (0.0, 0.0),
        (5000.0, 0.0),
        150.0,
        LadoReferencia::Centro,
    );
    // S3: sem nível é do nível mais baixo. Com um Térreo abaixo, a parede da Sala é do Térreo e o
    // Superior (a vista vazia) continua sem nada.
    let _terreo = nivel(&mut p, "Térreo", 0.0);
    let outro = nivel(&mut p, "Superior", 3000.0);
    let cheia = vista_nova(
        &mut p,
        "Planta",
        50,
        TipoDaVista::Planta {
            escopo: EscopoDaVista::Nivel { nivel: None },
        },
    );
    let vazia = vista_nova(
        &mut p,
        "Vazia",
        50,
        TipoDaVista::Planta {
            escopo: EscopoDaVista::Nivel { nivel: Some(outro) },
        },
    );
    let (prancha, d) = criar_prancha(&mut p, "Vazia", 1);
    // A vista vazia primeiro (vaga 0), a cheia depois (vaga 1); 400 mm de papel a 1:50 = 20 m.
    pr_na_folha(
        &mut p,
        d,
        janela_de_vista(2, Some(vazia), (210.0, 150.0), (400.0, 280.0), (0.0, 0.0)),
    );
    pr_na_folha(
        &mut p,
        d,
        janela_de_vista(3, Some(cheia), (50.0, 30.0), (60.0, 40.0), (2500.0, 0.0)),
    );
    let m = montar_documento_das_pranchas(&p, &[prancha], &opcoes()).expect("montar");
    let doc = &m.documento;
    let janela = comum_dxf::janelas(doc, 0)
        .into_iter()
        .find(|j| j.numero == 2)
        .expect("janela 2");
    // O que a janela enxerga no modelo (sem giro): o centro da vista e meia largura em mm do modelo.
    let metade = janela.altura_vista * janela.largura / janela.altura / 2.0;
    let (x0, x1) = (
        janela.alvo.x + janela.centro_vista.x - metade,
        janela.alvo.x + janela.centro_vista.x + metade,
    );
    for e in doc.modelo.iter().filter(|e| e.comuns.camada == "AX-PAREDE") {
        let mut so = Documento2D::novo();
        so.modelo.push(e.clone());
        let c = cad2d::documento::limites(&so).expect("caixa da parede");
        assert!(
            c.max.x < x0 || c.min.x > x1,
            "a janela da vista vazia ({x0:.0} a {x1:.0}) enxerga uma parede de {:.0} a {:.0}",
            c.min.x,
            c.max.x
        );
    }
}

/// M2: o escritório editou o `AX-CARIMBO-PADRAO` exportado e o importou de volta. Com "voltar ao
/// carimbo padrão" o DXF tem de sair com o padrão Axiordos, não com o bloco do escritório. Aqui o
/// bloco com o nome reservado já está no desenho (um projeto gravado antes da correção).
#[test]
fn voltar_ao_padrao_com_bloco_de_nome_reservado_no_desenho_sai_com_o_padrao() {
    let (mut p, prancha) = projeto_a3();
    let desenho = p.vista().desenho_da_prancha(prancha).expect("desenho").0;
    let mut do_escritorio = bloco_do_carimbo_padrao();
    do_escritorio
        .entidades
        .push(Entidade2D::nova(Forma2D::Circulo(modelo::Circulo {
            centro: Vetor3D::novo(20.0, 30.0, 0.0),
            raio: 15.0,
        })));
    p.transacao("bloco do escritório", |tx| {
        tx.alterar(desenho, |d: &mut Desenho2D| {
            d.documento.blocos.push(do_escritorio)
        })?;
        tx.alterar(prancha, |pr: &mut Prancha| {
            pr.carimbo.modelo = ModeloDoCarimbo::AxiordosPadrao
        })
    })
    .unwrap();
    let s = gerar_dxf_das_pranchas(&p, &[prancha], &opcoes()).unwrap();
    let d = ler_dxf(&s.bytes).unwrap().documento;
    let mut inseridos = 0;
    for f in &d.folhas {
        for e in &f.entidades {
            if let Forma2D::Insercao(i) = &e.forma {
                inseridos += 1;
                let b = d.bloco(&i.nome_bloco).expect("bloco");
                assert!(
                    !b.entidades
                        .iter()
                        .any(|x| matches!(x.forma, Forma2D::Circulo(_))),
                    "o DXF saiu com o carimbo do escritório depois de voltar ao padrão"
                );
            }
        }
    }
    assert_eq!(inseridos, 1);
}

/// M2, importação: um bloco chamado `AX-CARIMBO-PADRAO` (em qualquer caixa) entra no desenho com
/// outro nome e aviso, e o padrão continua sendo o padrão.
#[test]
fn importar_bloco_com_o_nome_reservado_renomeia_e_avisa() {
    let mut a = String::new();
    // Um DXF mínimo com um bloco de nome reservado e um ATTDEF.
    let par = |c: i32, v: &str| format!("{c}\r\n{v}\r\n");
    for (c, v) in [
        (0, "SECTION"),
        (2, "BLOCKS"),
        (0, "BLOCK"),
        (8, "0"),
        (2, "ax-carimbo-padrao"),
        (70, "0"),
        (10, "0"),
        (20, "0"),
        (30, "0"),
        (0, "LINE"),
        (8, "0"),
        (10, "0"),
        (20, "0"),
        (11, "175"),
        (21, "0"),
        (0, "ATTDEF"),
        (8, "0"),
        (10, "5"),
        (20, "5"),
        (40, "4"),
        (1, ""),
        (3, "PROJETO"),
        (2, "PROJETO"),
        (70, "0"),
        (0, "ENDBLK"),
        (8, "0"),
        (0, "ENDSEC"),
        (0, "EOF"),
    ] {
        a += &par(c, v);
    }
    let r = importar_carimbo_dxf(a.as_bytes(), &Default::default()).expect("importar");
    let c = &r.candidatos[0];
    assert!(
        !c.nome.eq_ignore_ascii_case(NOME_DO_BLOCO_PADRAO),
        "o bloco importado ficou com o nome reservado: {}",
        c.nome
    );
    assert!(
        c.avisos.iter().any(|x| x.contains("reservado")),
        "{:?}",
        c.avisos
    );
    // Aplicado a um desenho, não cria bloco de nome reservado.
    let mut doc = Documento2D::novo();
    let inc = incorporar_carimbo(&mut doc, &c.pacote);
    assert!(doc.bloco(NOME_DO_BLOCO_PADRAO).is_none());
    assert_eq!(inc.nome_do_bloco, c.nome);
}
