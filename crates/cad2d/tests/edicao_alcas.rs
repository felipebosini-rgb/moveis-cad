//! Alças e mover alça (etapa 3B): o porte de `TTesteEdicao` (alças das cotas linear e alinhada
//! medidas no AutoCAD 2020 pelo cad15, alças das entidades comuns) e os casos de entrada hostil.
//!
//! Sem cota ligada: o que depende dela (mover a ponta da linha refaz a cota, o cad16, o DIMASSOC)
//! é da parte C da etapa 3 e está no rastreio. O desfazer pelo `modelo` está em
//! `edicao_desfazer.rs`.

mod comum;

use cad2d::documento::{
    Arco, Atributo, Bloco, Circulo, Cota, Documento2D, Entidade2D, Forma2D, Hachura, Id, Insercao,
    Linha, Polilinha, PontoCad, Texto, TextoMultilinha, Vetor3D,
};
use cad2d::edicao::{
    Recusa, TipoAlca, achar_alca, alcas_da_entidade, alcas_da_selecao, aplicar_alca,
    esboco_da_alca, mover_alca,
};
use cad2d::exibicao::{Exibicao, FormaPrimitiva, OpcoesExibicao};
use cad2d::indice::IndiceEntidades;
use cad2d::selecao::{Cenario, LIMITE_ENTIDADES_COM_ALCAS, Selecao};
use comum::edicao::*;
use comum::{doc, gravar};

const TOL: f64 = 1e-6;

fn perto(esperado: f64, atual: f64, tol: f64, nome: &str) {
    assert!(
        (esperado - atual).abs() <= tol,
        "{nome}: esperado {esperado}, veio {atual}"
    );
}

// ---------------------------------------------------------------------------------------
// Cota linear e alinhada: cad15
// ---------------------------------------------------------------------------------------

/// Teste.edicao.pas: `AlcasDaCotaLinear`.
// Pascal: TTesteEdicao.AlcasDaCotaLinear
#[test]
fn alcas_da_cota_linear() {
    let d = doc("autocad-2020-cad15-antes-r2018.dxf");
    let a = alcas_da_entidade(entidade(&d, cota_n(&d, 1)));
    assert_eq!(a.len(), 5, "cinco alças");
    assert_eq!(a[0].tipo, TipoAlca::Origem1);
    perto(0.0, a[0].ponto.x, TOL, "13 X");
    perto(0.0, a[0].ponto.y, TOL, "13 Y");
    assert_eq!(a[1].tipo, TipoAlca::Origem2);
    perto(100.0, a[1].ponto.x, TOL, "14");
    assert_eq!(a[2].tipo, TipoAlca::LinhaCota1);
    perto(0.0, a[2].ponto.x, TOL, "ponta 1 X");
    perto(30.0, a[2].ponto.y, TOL, "ponta 1 Y");
    assert_eq!(a[3].tipo, TipoAlca::LinhaCota2);
    perto(100.0, a[3].ponto.x, TOL, "ponta 2 X");
    perto(30.0, a[3].ponto.y, TOL, "ponta 2 Y");
    assert_eq!(a[4].tipo, TipoAlca::Texto);
    perto(50.0, a[4].ponto.x, TOL, "texto X");
    perto(30.0, a[4].ponto.y, TOL, "texto Y");
    // Alinhada (c10): as pontas na linha inclinada.
    let c10 = cota_n(&d, 10);
    let a = alcas_da_entidade(entidade(&d, c10));
    assert_eq!(a.len(), 5, "alinhada: cinco alças");
    let c = cota_do(&d, c10);
    perto(
        c.ponto_definicao.x,
        a[3].ponto.x,
        1e-9,
        "alinhada: ponta 2 = 10 X",
    );
    perto(
        c.ponto_definicao.y,
        a[3].ponto.y,
        1e-9,
        "alinhada: ponta 2 = 10 Y",
    );
}

fn mtexto_do_bloco<'a>(d: &'a Documento2D, c: &Cota) -> &'a TextoMultilinha {
    d.bloco(&c.nome_bloco)
        .expect("bloco da cota")
        .entidades
        .iter()
        .find_map(|e| match &e.forma {
            Forma2D::TextoMultilinha(t) => Some(t),
            _ => None,
        })
        .expect("MTEXT no bloco da cota")
}

/// Cota editada (a nossa, no documento `d`) igual à do AutoCAD (a de `r`): os pontos 10, 11, 13 e
/// 14, a medida, o bit 128, o MTEXT (valor e posição) e as linhas do bloco `*D` (0,001 mm). O
/// original: `ConferirCota`.
fn conferir_cota(
    nome: &str,
    d: &Documento2D,
    nossa: &Cota,
    r: &Documento2D,
    referencia: &Cota,
) -> Result<(), String> {
    let mut falhas: Vec<String> = Vec::new();
    fn p(falhas: &mut Vec<String>, nome: &str, que: &str, a: f64, b: f64, tol: f64) {
        if (a - b).abs() > tol {
            falhas.push(format!("{nome}: {que}: AutoCAD {a}, programa {b}"));
        }
    }
    let pontos = [
        ("10", referencia.ponto_definicao, nossa.ponto_definicao),
        ("11", referencia.ponto_texto, nossa.ponto_texto),
        ("13", referencia.ponto13, nossa.ponto13),
        ("14", referencia.ponto14, nossa.ponto14),
    ];
    for (n, a, b) in pontos {
        p(&mut falhas, nome, &format!("{n} X"), a.x, b.x, 1e-3);
        p(&mut falhas, nome, &format!("{n} Y"), a.y, b.y, 1e-3);
    }
    p(
        &mut falhas,
        nome,
        "medida",
        referencia.medida,
        nossa.medida,
        1e-6,
    );
    if referencia.texto_movido != nossa.texto_movido {
        falhas.push(format!("{nome}: texto movido (bit 128)"));
    }
    let (ta, tb) = (mtexto_do_bloco(r, referencia), mtexto_do_bloco(d, nossa));
    if ta.valor != tb.valor {
        falhas.push(format!(
            "{nome}: texto: AutoCAD {:?}, programa {:?}",
            ta.valor, tb.valor
        ));
    }
    p(
        &mut falhas,
        nome,
        "X do texto",
        ta.posicao.x,
        tb.posicao.x,
        1e-3,
    );
    p(
        &mut falhas,
        nome,
        "Y do texto",
        ta.posicao.y,
        tb.posicao.y,
        1e-3,
    );
    if !falhas.is_empty() {
        return Err(falhas.join("\n"));
    }
    conferir_linhas(
        nome,
        r.bloco(&referencia.nome_bloco).unwrap(),
        d.bloco(&nossa.nome_bloco).unwrap(),
    )
}

/// Linhas do bloco, sem ordem: cada linha de A tem uma igual (nos dois sentidos) em B.
fn conferir_linhas(nome: &str, a: &Bloco, b: &Bloco) -> Result<(), String> {
    let linhas = |bl: &Bloco| -> Vec<Linha> {
        bl.entidades
            .iter()
            .filter_map(|e| match &e.forma {
                Forma2D::Linha(l) => Some(l.clone()),
                _ => None,
            })
            .collect()
    };
    let (la, lb) = (linhas(a), linhas(b));
    let igual = |p: Vetor3D, q: Vetor3D| (p.x - q.x).abs() <= 1e-3 && (p.y - q.y).abs() <= 1e-3;
    for x in &la {
        let achou = lb.iter().any(|y| {
            (igual(x.inicio, y.inicio) && igual(x.fim, y.fim))
                || (igual(x.inicio, y.fim) && igual(x.fim, y.inicio))
        });
        if !achou {
            return Err(format!(
                "{nome}: linha ({:.4},{:.4})-({:.4},{:.4}) do AutoCAD não saiu igual",
                x.inicio.x, x.inicio.y, x.fim.x, x.fim.y
            ));
        }
    }
    if la.len() != lb.len() {
        return Err(format!(
            "{nome}: quantas linhas: AutoCAD {}, programa {}",
            la.len(),
            lb.len()
        ));
    }
    Ok(())
}

/// Teste.edicao.pas: `AlcasComoAutoCadCad15`. As 15 cotas do cad15 depois de as alças serem
/// movidas no programa saem iguais às que o AutoCAD 2020 gravou depois de o mesmo STRETCH e
/// DIMTEDIT.
// Pascal: TTesteEdicao.AlcasComoAutoCadCad15
#[test]
fn alcas_como_autocad_cad15() {
    let mut d = doc("autocad-2020-cad15-antes-r2018.dxf");
    let r = doc("autocad-2020-cad15-depois-r2018.dxf");
    let original = d.clone();
    editar_como_o_cad15(&mut d);
    let mut falhas = Vec::new();
    for k in 1..=15 {
        let nossa = cota_do(&d, cota_n(&d, k));
        let referencia = cota_do(&r, cota_n(&r, k));
        if let Err(e) = conferir_cota(&format!("cad15 cota {k}"), &d, nossa, &r, referencia) {
            falhas.push(e);
        }
    }
    assert!(
        falhas.is_empty(),
        "cotas diferentes do AutoCAD:\n{}",
        falhas.join("\n")
    );
    assert_ne!(d, original, "mudou");
}

/// Teste.edicao.pas: `GravarEReabrirDaAMesmaCota`. O cad15 editado grava, reabre com as mesmas
/// cotas, e gravado de novo sai igual byte a byte.
// Pascal: TTesteEdicao.GravarEReabrirDaAMesmaCota
#[test]
fn gravar_e_reabrir_da_mesma_cota() {
    let mut d = doc("autocad-2020-cad15-antes-r2018.dxf");
    editar_como_o_cad15(&mut d);
    let bytes = gravar(&d);
    let r = cad2d::ler_dxf(&bytes).expect("reabre").documento;
    for k in 1..=15 {
        let nossa = cota_do(&r, cota_n(&r, k));
        let referencia = cota_do(&d, cota_n(&d, k));
        if let Err(e) = conferir_cota(&format!("reaberta cota {k}"), &r, nossa, &d, referencia) {
            panic!("{e}");
        }
    }
    assert_eq!(bytes, gravar(&r), "ida e volta igual byte a byte");
}

/// Teste.edicao.pas: `AlcaQueNaoMudaNadaNaoEmpilha` (a parte do documento; o histórico está em
/// `edicao_desfazer.rs`).
// Pascal: TTesteEdicao.AlcaQueNaoMudaNadaNaoEmpilha
#[test]
fn alca_que_nao_muda_nada_nao_muda_o_documento() {
    let mut d = doc("autocad-2020-cad15-antes-r2018.dxf");
    let antes = d.clone();
    let c1 = cota_n(&d, 1);
    let r = mover(&mut d, c1, TipoAlca::Origem1, 0, pt(0.0, 0.0));
    assert!(!r.mudou);
    assert!(r.recusado_por(&Recusa::NadaMudou), "{:?}", r.recusa);
    assert_eq!(d, antes, "mesmo lugar: o documento é o mesmo");
    // Sem seleção: recusa.
    let vazia = Selecao::nova();
    let r = mover_alca(&mut d, &vazia, 0, pt(1.0, 1.0), &ganchos());
    assert!(r.recusado_por(&Recusa::NadaSelecionado));
    // A seleção que não é nada do documento.
    let fantasma = so(Id::novo());
    let r = mover_alca(&mut d, &fantasma, 0, pt(1.0, 1.0), &ganchos());
    assert!(!r.mudou);
    assert_eq!(d, antes);
}

/// Teste.edicao.pas: `AlcaNoProprioPontoNaoMudaNada`. Clicar na alça sem arrastar entrega o
/// próprio ponto dela: nenhuma alça, de nenhuma cota, muda nada (nem o texto, que antes ligava o
/// bit de texto movido sempre).
// Pascal: TTesteEdicao.AlcaNoProprioPontoNaoMudaNada
#[test]
fn alca_no_proprio_ponto_nao_muda_nada() {
    let mut d = doc("autocad-2020-cad15-antes-r2018.dxf");
    let antes = d.clone();
    let bytes = gravar(&d);
    let mut alcas = 0;
    for k in 1..=15 {
        let id = cota_n(&d, k);
        let s = so(id);
        let todas = alcas_da_selecao(&d, &s);
        for (i, a) in todas.iter().enumerate() {
            let r = mover_alca(&mut d, &s, i, a.alca.ponto, &ganchos());
            assert!(!r.mudou, "cota {k} alça {i} no próprio ponto");
            assert!(r.recusado_por(&Recusa::NadaMudou));
            assert!(r.cotas_a_redesenhar.is_empty());
            alcas += 1;
        }
    }
    assert_eq!(alcas, 75, "as 5 alças de cada uma das 15 cotas");
    assert_eq!(d, antes, "o documento é o mesmo");
    assert_eq!(bytes, gravar(&d), "e o arquivo gravado também, byte a byte");
}

/// Teste.edicao.pas: `MedidaZeroAvisaENaoQuebra`. Origens no mesmo lugar: o programa aceita,
/// avisa e não quebra (grava, reabre).
// Pascal: TTesteEdicao.MedidaZeroAvisaENaoQuebra
#[test]
fn medida_zero_avisa_e_nao_quebra() {
    let mut d = doc("autocad-2020-cad15-antes-r2018.dxf");
    let c1 = cota_n(&d, 1);
    let p13 = cota_do(&d, c1).ponto13;
    // Origem 2 em cima da origem 1: medida 0 em qualquer tipo.
    let r = mover_ok(
        &mut d,
        c1,
        TipoAlca::Origem2,
        0,
        pt(p13.x, p13.y),
        "medida zero",
    );
    perto(0.0, cota_do(&d, c1).medida, 1e-9, "medida 0");
    assert!(r.mensagem().contains("Aviso"), "avisa: {}", r.mensagem());
    let bytes = gravar(&d);
    let reaberto = cad2d::ler_dxf(&bytes).expect("reabre").documento;
    perto(
        0.0,
        cota_do(&reaberto, cota_n(&reaberto, 1)).medida,
        1e-9,
        "reabre a cota",
    );
    // Mudança normal não avisa.
    let p14 = cota_do(&d, c1).ponto14;
    let r = mover_ok(
        &mut d,
        c1,
        TipoAlca::Origem2,
        0,
        pt(p14.x + 10.0, p14.y),
        "normal",
    );
    assert!(
        !r.mensagem().contains("Aviso"),
        "sem aviso: {}",
        r.mensagem()
    );
}

/// Cota alinhada: a direção da linha de cota segue as origens novas.
#[test]
fn cota_alinhada_move_a_origem_e_a_direcao_acompanha() {
    let mut d = doc("autocad-2020-cad15-antes-r2018.dxf");
    let c10 = cota_n(&d, 10);
    assert_eq!(cota_do(&d, c10).tipo, cad2d::documento::TipoCota::Alinhada);
    let antes = cota_do(&d, c10).clone();
    let r = mover_ok(
        &mut d,
        c10,
        TipoAlca::Origem1,
        0,
        pt(antes.ponto13.x + 7.0, antes.ponto13.y - 3.0),
        "alinhada",
    );
    assert_eq!(r.cotas_a_redesenhar, vec![c10]);
    assert_eq!(r.cotas_refeitas, 1);
    let c = cota_do(&d, c10);
    perto(antes.ponto13.x + 7.0, c.ponto13.x, 1e-9, "13 X");
    perto(antes.ponto14.x, c.ponto14.x, 0.0, "14 fica");
    let medida = (c.ponto14.x - c.ponto13.x).hypot(c.ponto14.y - c.ponto13.y);
    perto(
        medida,
        c.medida,
        1e-6,
        "a medida é a distância das origens (alinhada)",
    );
    // O ponto 10 (a linha de cota) continua a mesma distância das origens.
    assert!(r.ids_afetados.contains(&c10));
}

/// O desenho refeito (linhas, setas SOLID e INSERT) das 15 cotas do cad15 é igual ao do AutoCAD,
/// com o conferidor mais estrito das cotas da etapa 2 (o original só conferia ponto, texto e
/// linhas).
#[test]
fn cad15_editado_tem_as_setas_do_autocad() {
    let mut d = doc("autocad-2020-cad15-antes-r2018.dxf");
    let r = doc("autocad-2020-cad15-depois-r2018.dxf");
    editar_como_o_cad15(&mut d);
    let mut falhas = Vec::new();
    for k in 1..=15 {
        let (nossa, referencia) = (cota_do(&d, cota_n(&d, k)), cota_do(&r, cota_n(&r, k)));
        let dir = {
            let (dx, dy) = (
                referencia.ponto14.x - referencia.ponto13.x,
                referencia.ponto14.y - referencia.ponto13.y,
            );
            let l = dx.hypot(dy).max(1e-12);
            if referencia.tipo == cad2d::documento::TipoCota::Linear {
                let a = referencia.rotacao.to_radians();
                (a.cos(), a.sin())
            } else {
                (dx / l, dy / l)
            }
        };
        if let Err(e) = comum::cotas::conferir_desenho(
            &format!("cota {k}"),
            r.bloco(&referencia.nome_bloco).unwrap(),
            d.bloco(&nossa.nome_bloco).unwrap(),
            1e-3,
            dir,
        ) {
            falhas.push(e);
        }
    }
    assert!(falhas.is_empty(), "{}", falhas.join("\n"));
}

/// As mesmas mudanças de linha do `gerar-autocad-cad16.scr`, pelas alças da linha.
fn editar_linhas_como_o_cad16(d: &mut Documento2D) {
    use TipoAlca::*;
    let passos = [
        (1, Ponta, 1, (120.0, 10.0)),
        (2, Mover, 0, (260.0, 20.0)),
        (3, Ponta, 0, (390.0, -10.0)),
        (4, Ponta, 1, (720.0, 10.0)),
        (5, Mover, 0, (840.0, -5.0)),
    ];
    for (k, tipo, indice, (x, y)) in passos {
        let id = linha_n(d, k);
        mover_ok(d, id, tipo, indice, pt(x, y), &format!("l{k}"));
    }
}

/// Teste.edicao.pas: `LinhaCotadaComoAutoCadCad16`, a parte das linhas: as cinco linhas ficam onde
/// o AutoCAD as deixou, e a c4 (não associativa) não é levada junto. As cotas c1, c2, c3 e c5
/// acompanharem a linha é da parte C (a cota ligada).
// Pascal: TTesteEdicao.LinhaCotadaComoAutoCadCad16 (em parte)
#[test]
fn linhas_como_autocad_cad16() {
    let mut d = doc("autocad-2020-cad16-antes-r2018.dxf");
    let r = doc("autocad-2020-cad16-depois-r2018.dxf");
    let c4_antes = cota_do(&d, cota_n(&d, 4)).clone();
    editar_linhas_como_o_cad16(&mut d);
    for k in 1..=5 {
        let (a, b) = match (
            &entidade(&d, linha_n(&d, k)).forma,
            &entidade(&r, linha_n(&r, k)).forma,
        ) {
            (Forma2D::Linha(a), Forma2D::Linha(b)) => (a.clone(), b.clone()),
            _ => unreachable!(),
        };
        perto(b.inicio.x, a.inicio.x, 1e-9, &format!("linha {k} início X"));
        perto(b.inicio.y, a.inicio.y, 1e-9, &format!("linha {k} início Y"));
        perto(b.fim.x, a.fim.x, 1e-9, &format!("linha {k} fim X"));
        perto(b.fim.y, a.fim.y, 1e-9, &format!("linha {k} fim Y"));
    }
    // A c4 o AutoCAD mudou pelo STRETCH (pegou o ponto 14 junto); a alça da linha, como a do
    // AutoCAD, não leva cota que não é associativa: a cota fica como estava.
    perto(
        120.0,
        cota_do(&r, cota_n(&r, 4)).medida,
        1e-6,
        "c4 no AutoCAD (STRETCH)",
    );
    assert_eq!(cota_do(&d, cota_n(&d, 4)), &c4_antes, "a c4 não foi tocada");
}

/// Teste.edicao.pas: `CotasComoAutoCadCad16`. As cotas 6 a 11 pelas alças da própria cota (cota
/// girada, DIMJUST 1 e 2, DIMTAD 2, DIMTEDIT em cota curta) e as nove cotas curtas e0 a e8 com o
/// texto levado a nove pontos: tudo igual ao que o AutoCAD 2020 gravou (pontos, medida, bit 128,
/// MTEXT e linhas do bloco), sem nenhuma diferença conhecida.
// Pascal: TTesteEdicao.CotasComoAutoCadCad16
#[test]
fn cotas_como_autocad_cad16() {
    use TipoAlca::*;
    const PONTOS_E: [f64; 9] = [12.0, 15.0, 20.0, 30.0, 8.0, 2.5, -7.0, -15.0, -30.0];
    let mut d = doc("autocad-2020-cad16-antes-r2018.dxf");
    let r = doc("autocad-2020-cad16-depois-r2018.dxf");
    let mut passos = vec![
        (6, Origem2, (110.0, -280.0)),
        (7, Origem2, (320.0, -300.0)),
        (8, Origem2, (480.0, -300.0)),
        (9, LinhaCota2, (700.0, -255.0)),
        (10, Texto, (812.0, -260.0)),
        (11, Texto, (1002.0, -262.0)),
    ];
    for (k, p) in PONTOS_E.iter().enumerate() {
        passos.push((12 + k, Texto, (2000.0 + 100.0 * k as f64 + p, -260.0)));
    }
    for (k, tipo, (x, y)) in passos {
        let id = cota_n(&d, k);
        mover_ok(&mut d, id, tipo, 0, pt(x, y), &format!("c{k} {tipo:?}"));
    }
    let mut falhas = Vec::new();
    for k in (6..=11).chain(12..=20) {
        let (nossa, referencia) = (cota_do(&d, cota_n(&d, k)), cota_do(&r, cota_n(&r, k)));
        if let Err(e) = conferir_cota(&format!("cad16 cota {k}"), &d, nossa, &r, referencia) {
            falhas.push(e);
        }
    }
    assert!(
        falhas.is_empty(),
        "cotas diferentes do AutoCAD:\n{}",
        falhas.join("\n")
    );
    for k in 10..=11 {
        let (nossa, referencia) = (cota_do(&d, cota_n(&d, k)), cota_do(&r, cota_n(&r, k)));
        perto(
            referencia.medida,
            nossa.medida,
            1e-6,
            &format!("c{k} medida"),
        );
        perto(
            referencia.ponto_definicao.x,
            nossa.ponto_definicao.x,
            1e-6,
            &format!("c{k} 10 X"),
        );
        perto(
            referencia.ponto_definicao.y,
            nossa.ponto_definicao.y,
            1e-6,
            &format!("c{k} 10 Y"),
        );
    }
}

// ---------------------------------------------------------------------------------------
// Entidades comuns
// ---------------------------------------------------------------------------------------

fn v3(x: f64, y: f64) -> Vetor3D {
    Vetor3D::novo(x, y, 0.0)
}

/// Documento com uma entidade de cada tipo comum, na ordem: linha, polilinha, círculo, arco,
/// texto, MTEXT, inserção (com atributo), ponto, hachura, círculo fora do plano XY.
fn doc_comum() -> Documento2D {
    let mut d = Documento2D::novo();
    d.blocos.push(Bloco::novo("B1"));
    d.modelo.push(Entidade2D::nova(Forma2D::Linha(Linha {
        inicio: v3(0.0, 0.0),
        fim: v3(10.0, 0.0),
    })));
    let mut po = Polilinha::default();
    po.acrescentar(0.0, 20.0, 0.0);
    po.acrescentar(10.0, 20.0, 0.0);
    po.acrescentar(10.0, 30.0, 0.0);
    d.modelo.push(Entidade2D::nova(Forma2D::Polilinha(po)));
    d.modelo.push(Entidade2D::nova(Forma2D::Circulo(Circulo {
        centro: v3(50.0, 0.0),
        raio: 10.0,
    })));
    d.modelo.push(Entidade2D::nova(Forma2D::Arco(Arco {
        centro: v3(100.0, 0.0),
        raio: 10.0,
        angulo_inicio: 0.0,
        angulo_fim: 90.0,
    })));
    d.modelo.push(Entidade2D::nova(Forma2D::Texto(Texto {
        posicao: v3(0.0, 50.0),
        altura: 2.5,
        valor: "A".into(),
        ..Texto::default()
    })));
    d.modelo.push(Entidade2D::nova(Forma2D::TextoMultilinha(
        TextoMultilinha {
            posicao: v3(20.0, 50.0),
            altura: 2.5,
            valor: "B".into(),
            ..TextoMultilinha::default()
        },
    )));
    d.modelo.push(Entidade2D::nova(Forma2D::Insercao(Insercao {
        nome_bloco: "B1".into(),
        posicao: v3(40.0, 50.0),
        atributos: vec![Atributo {
            etiqueta: "X".into(),
            texto: Texto {
                posicao: v3(41.0, 51.0),
                altura: 2.5,
                valor: "1".into(),
                ..Texto::default()
            },
            ..Atributo::default()
        }],
        ..Insercao::default()
    })));
    d.modelo.push(Entidade2D::nova(Forma2D::Ponto(PontoCad {
        posicao: v3(60.0, 50.0),
    })));
    d.modelo
        .push(Entidade2D::nova(Forma2D::Hachura(Hachura::default())));
    let mut fora = Entidade2D::nova(Forma2D::Circulo(Circulo {
        centro: v3(80.0, 50.0),
        raio: 5.0,
    }));
    fora.comuns.extrusao = Vetor3D::novo(0.0, 0.0, -1.0);
    d.modelo.push(fora);
    d
}

/// Os `Id` das entidades do modelo, na ordem.
fn ids_do_modelo(d: &Documento2D) -> Vec<Id<Entidade2D>> {
    d.modelo.iter().map(|e| e.id).collect()
}

fn forma(d: &Documento2D, k: usize) -> &Forma2D {
    &d.modelo[k].forma
}

/// Teste.edicao.pas: `AlcasDasEntidadesComuns` (as alças e o que cada uma faz).
// Pascal: TTesteEdicao.AlcasDasEntidadesComuns
#[test]
fn alcas_das_entidades_comuns() {
    use TipoAlca::*;
    let mut d = doc_comum();
    let ids = ids_do_modelo(&d);
    let quantas = [3, 3, 5, 4, 1, 1, 1, 1, 0, 0];
    for (k, q) in quantas.iter().enumerate() {
        let n = alcas_da_selecao(&d, &so(ids[k])).len();
        assert_eq!(n, *q, "alças de {} {k}", d.modelo[k].nome_dxf());
    }
    let original = d.clone();
    let voltar = |d: &mut Documento2D, nome: &str| {
        // O desfazer é do modelo (ver edicao_desfazer.rs); aqui volta-se pela cópia.
        *d = original.clone();
        let _ = nome;
    };

    // Linha: ponta, meio (move), ponta.
    let l = ids[0];
    mover_ok(&mut d, l, Ponta, 1, pt(20.0, 5.0), "linha ponta 1");
    let Forma2D::Linha(li) = forma(&d, 0) else {
        panic!()
    };
    perto(20.0, li.fim.x, TOL, "fim X");
    perto(5.0, li.fim.y, TOL, "fim Y");
    perto(0.0, li.inicio.x, 0.0, "início fica");
    voltar(&mut d, "linha ponta");
    mover_ok(&mut d, l, Mover, 0, pt(5.0, 3.0), "linha meio");
    let Forma2D::Linha(li) = forma(&d, 0) else {
        panic!()
    };
    perto(0.0, li.inicio.x, TOL, "início X");
    perto(3.0, li.inicio.y, TOL, "início Y");
    perto(10.0, li.fim.x, TOL, "fim X");
    perto(3.0, li.fim.y, TOL, "fim Y");
    voltar(&mut d, "linha meio");

    // Polilinha: vértice 1.
    mover_ok(&mut d, ids[1], Vertice, 1, pt(12.0, 18.0), "vértice");
    let Forma2D::Polilinha(po) = forma(&d, 1) else {
        panic!()
    };
    perto(12.0, po.vertices[1].x, TOL, "vértice X");
    perto(18.0, po.vertices[1].y, TOL, "vértice Y");
    perto(30.0, po.vertices[2].y, 0.0, "outro vértice fica");
    voltar(&mut d, "vértice");

    // Círculo: quadrante muda o raio; centro move.
    let c = ids[2];
    mover_ok(&mut d, c, Quadrante, 1, pt(50.0, 15.0), "quadrante");
    let Forma2D::Circulo(ci) = forma(&d, 2) else {
        panic!()
    };
    perto(15.0, ci.raio, TOL, "raio");
    perto(50.0, ci.centro.x, 0.0, "centro fica");
    voltar(&mut d, "quadrante");
    mover_ok(&mut d, c, Mover, 0, pt(55.0, 5.0), "centro");
    let Forma2D::Circulo(ci) = forma(&d, 2) else {
        panic!()
    };
    perto(55.0, ci.centro.x, TOL, "centro X");
    perto(10.0, ci.raio, 0.0, "raio fica");
    voltar(&mut d, "centro");

    // Arco: a ponta do fim (100,10) vai a (90,0): o arco vira meia volta.
    let a = ids[3];
    mover_ok(&mut d, a, Ponta, 1, pt(90.0, 0.0), "arco ponta");
    let Forma2D::Arco(ar) = forma(&d, 3) else {
        panic!()
    };
    perto(100.0, ar.centro.x, 1e-9, "centro X");
    perto(0.0, ar.centro.y, 1e-9, "centro Y");
    perto(10.0, ar.raio, 1e-9, "raio");
    perto(0.0, ar.angulo_inicio, 1e-9, "início");
    perto(180.0, ar.angulo_fim, 1e-9, "fim");
    voltar(&mut d, "arco ponta");
    // Meio do arco a 12 do centro: passa pelas pontas e pelo ponto novo.
    let meio = pt(
        100.0 + 12.0 * (std::f64::consts::PI / 4.0).cos(),
        12.0 * (std::f64::consts::PI / 4.0).sin(),
    );
    mover_ok(&mut d, a, MeioArco, 0, meio, "arco meio");
    let Forma2D::Arco(ar) = forma(&d, 3) else {
        panic!()
    };
    let dist = |p: (f64, f64)| (p.0 - ar.centro.x).hypot(p.1 - ar.centro.y);
    perto(ar.raio, dist((110.0, 0.0)), 1e-9, "passa pela ponta 1");
    perto(ar.raio, dist((100.0, 10.0)), 1e-9, "passa pela ponta 2");
    perto(ar.raio, dist((meio.x, meio.y)), 1e-9, "passa pelo meio");
    voltar(&mut d, "arco meio");
    // Meio alinhado com as pontas: recusa e não muda nada.
    let r = mover(&mut d, a, MeioArco, 0, pt(105.0, 5.0));
    assert!(!r.mudou);
    assert!(
        r.recusado_por(&Recusa::ArcoPorPontosAlinhados),
        "{:?}",
        r.recusa
    );
    assert_eq!(d, original, "arco reto não muda");

    // Texto, MTEXT, inserção (o atributo vai junto) e ponto: movem.
    mover_ok(&mut d, ids[4], Mover, 0, pt(1.0, 52.0), "texto");
    let Forma2D::Texto(t) = forma(&d, 4) else {
        panic!()
    };
    perto(1.0, t.posicao.x, TOL, "texto X");
    perto(52.0, t.posicao.y, TOL, "texto Y");
    voltar(&mut d, "texto");
    mover_ok(&mut d, ids[5], Mover, 0, pt(25.0, 45.0), "mtext");
    let Forma2D::TextoMultilinha(m) = forma(&d, 5) else {
        panic!()
    };
    perto(25.0, m.posicao.x, TOL, "mtext X");
    voltar(&mut d, "mtext");
    mover_ok(&mut d, ids[6], Mover, 0, pt(45.0, 40.0), "inserção");
    let Forma2D::Insercao(i) = forma(&d, 6) else {
        panic!()
    };
    perto(45.0, i.posicao.x, TOL, "inserção X");
    perto(46.0, i.atributos[0].texto.posicao.x, TOL, "atributo X");
    perto(41.0, i.atributos[0].texto.posicao.y, TOL, "atributo Y");
    voltar(&mut d, "inserção");
    mover_ok(&mut d, ids[7], Mover, 0, pt(61.0, 49.0), "ponto");
    let Forma2D::Ponto(p) = forma(&d, 7) else {
        panic!()
    };
    perto(61.0, p.posicao.x, TOL, "ponto X");
    voltar(&mut d, "ponto");

    // Sem alça: hachura e círculo fora do plano.
    for k in [8, 9] {
        let s = so(ids[k]);
        let r = mover_alca(&mut d, &s, 0, pt(1.0, 1.0), &ganchos());
        assert!(!r.mudou);
        assert!(
            r.recusado_por(&Recusa::EntidadeSemAlcas),
            "{k}: {:?}",
            r.recusa
        );
    }
    assert_eq!(d, original, "nada mudou");
}

/// Teste.edicao.pas: `AlcasNovasNoProprioPontoNaoMudamNada`. Clicar em cada alça sem arrastar não
/// muda nada, nas entidades comuns e no cad16 do AutoCAD (linhas cotadas).
// Pascal: TTesteEdicao.AlcasNovasNoProprioPontoNaoMudamNada
#[test]
fn alcas_novas_no_proprio_ponto_nao_mudam_nada() {
    for mut d in [doc_comum(), doc("autocad-2020-cad16-antes-r2018.dxf")] {
        let antes = d.clone();
        let bytes = gravar(&d);
        let ids: Vec<_> = d.modelo.iter().map(|e| e.id).collect();
        let mut total = 0;
        for id in ids {
            let s = so(id);
            for (j, a) in alcas_da_selecao(&d, &s).iter().enumerate() {
                let r = mover_alca(&mut d, &s, j, a.alca.ponto, &ganchos());
                assert!(!r.mudou, "alça {j}");
                total += 1;
            }
        }
        assert!(total > 10);
        assert_eq!(d, antes, "igual");
        assert_eq!(bytes, gravar(&d), "igual byte a byte");
    }
}

/// Teste.edicao.pas: `ArcoAnguloSempreAbaixoDe360EPontasIguais`. A ponta do arco solta em muitos
/// lugares: os ângulos gravados ficam em [0, 360), nunca 360. Soltar uma ponta sobre a outra:
/// recusa com motivo claro e nada muda.
// Pascal: TTesteEdicao.ArcoAnguloSempreAbaixoDe360EPontasIguais
#[test]
fn arco_angulo_sempre_abaixo_de_360_e_pontas_iguais() {
    use TipoAlca::*;
    let mut d = doc_comum();
    let ids = ids_do_modelo(&d);
    let a = ids[3];
    let original = d.clone();
    let mut aceitas = 0;
    for ponta in 0..2 {
        for k in 0..48 {
            let g = (f64::from(k) * 7.5).to_radians();
            let mut e = original.clone();
            let r = mover(
                &mut e,
                a,
                Ponta,
                ponta,
                pt(100.0 + 10.0 * g.cos(), 10.0 * g.sin()),
            );
            if r.mudou {
                aceitas += 1;
                let Forma2D::Arco(ar) = forma(&e, 3) else {
                    panic!()
                };
                for (nome, v) in [("início", ar.angulo_inicio), ("fim", ar.angulo_fim)] {
                    assert!(
                        (0.0..360.0 - 1e-9).contains(&v),
                        "ponta {ponta}, {} graus: {nome} {v:.17}",
                        f64::from(k) * 7.5
                    );
                }
            }
        }
    }
    assert!(aceitas > 80, "a maioria dos 96 destinos vale ({aceitas})");
    let r = mover(&mut d, a, Ponta, 0, pt(100.0, 10.0));
    assert!(
        r.recusado_por(&Recusa::PontasDoArcoCoincidem),
        "{:?}",
        r.recusa
    );
    assert_eq!(r.mensagem(), "As pontas do arco não podem coincidir.");
    let r = mover(&mut d, a, Ponta, 1, pt(110.0, 0.0));
    assert!(r.recusado_por(&Recusa::PontasDoArcoCoincidem));
    assert_eq!(d, original, "nada muda");
}

/// Teste.edicao.pas: `SelecionarEntidadeDeFolhaDoCad14` (a parte das alças): a entidade da folha
/// tem alças, e soltar no próprio ponto não muda nada.
// Pascal: TTesteEdicao.SelecionarEntidadeDeFolhaDoCad14 (parte das alças)
#[test]
fn entidade_de_folha_do_cad14_tem_alcas_e_no_proprio_ponto_nao_muda() {
    let mut d = doc("autocad-2020-cad14-r2018.dxf");
    let antes = d.clone();
    let x = Exibicao::montar_folha(&d, &d.folhas[0], &OpcoesExibicao::default());
    let cenario = Cenario::novo(&d, &x);
    let da_folha = x
        .primitivas
        .iter()
        .find_map(|p| match (&p.forma, p.origem) {
            (FormaPrimitiva::Segmento { a, b }, Some(_)) => {
                Some(pt((a.x + b.x) / 2.0, (a.y + b.y) / 2.0))
            }
            _ => None,
        })
        .expect("um segmento da folha");
    let mut s = Selecao::nova();
    assert!(s.selecionar(&cenario, da_folha, 1.0).is_some());
    drop(cenario);
    let alcas = alcas_da_selecao(&d, &s);
    assert!(!alcas.is_empty(), "a entidade da folha tem alças");
    for (k, a) in alcas.iter().enumerate() {
        let r = mover_alca(&mut d, &s, k, a.alca.ponto, &ganchos());
        assert!(!r.mudou, "alça {k} no próprio ponto não move");
    }
    assert_eq!(d, antes, "não modificado");
}

/// Teste.edicao.pas: `SelecionarNaoMudaOArquivo` (a parte das alças): selecionar em 51 pontos do
/// cad8 e soltar a alça no próprio ponto não muda o arquivo gravado.
// Pascal: TTesteEdicao.SelecionarNaoMudaOArquivo (parte das alças)
#[test]
fn alca_que_nao_sai_do_lugar_no_cad8_nao_muda_o_arquivo() {
    let mut d = doc("autocad-2020-cad8-r2018.dxf");
    let bytes = gravar(&d);
    let x = Exibicao::montar(&d, &OpcoesExibicao::default());
    let n = x.primitivas.len();
    let passo = n / 51;
    let alvos: Vec<_> = (0..=50)
        .filter_map(|k| x.primitivas[k * passo].origem)
        .collect();
    let mut com_alcas = 0;
    for id in alvos {
        let s = so(id);
        let alcas = alcas_da_selecao(&d, &s);
        if let Some(a) = alcas.first() {
            com_alcas += 1;
            let r = mover_alca(&mut d, &s, 0, a.alca.ponto, &ganchos());
            assert!(!r.mudou);
        }
    }
    assert!(com_alcas > 5, "algumas entidades têm alças ({com_alcas})");
    assert_eq!(bytes, gravar(&d), "igual byte a byte");
}

// ---------------------------------------------------------------------------------------
// Cota de raio e entradas hostis
// ---------------------------------------------------------------------------------------

/// Teste.edicao.pas: `CotaDeRaioSoMudaOTexto` (a parte das alças): a cota de raio ou diâmetro não
/// tem alças, e mover alça diz por quê.
// Pascal: TTesteEdicao.CotaDeRaioSoMudaOTexto (parte das alças)
#[test]
fn cota_de_raio_nao_tem_alcas() {
    let mut d = doc("autocad-2020-cad3-r2018.dxf");
    let antes = d.clone();
    let id = d
        .modelo
        .iter()
        .find(|e| matches!(&e.forma, Forma2D::Cota(c) if matches!(c.tipo, cad2d::documento::TipoCota::Raio | cad2d::documento::TipoCota::Diametro)))
        .expect("o cad3 tem cota de raio ou diâmetro")
        .id;
    let s = so(id);
    assert!(alcas_da_selecao(&d, &s).is_empty(), "sem alças");
    let r = mover_alca(&mut d, &s, 0, pt(0.0, 0.0), &ganchos());
    assert!(!r.mudou);
    assert!(r.recusado_por(&Recusa::CotaSemAlcas));
    assert!(r.mensagem().contains("não tem alças"), "{}", r.mensagem());
    let r = cad2d::edicao::texto_no_lugar_padrao(&mut d, &s, &ganchos());
    assert!(r.recusado_por(&Recusa::TipoDeCotaNaoRedesenhado));
    assert_eq!(d, antes);
}

/// Número que não é finito nunca entra: nem como destino, nem como tolerância; nada muda.
#[test]
fn destino_nao_finito_e_recusado() {
    let mut d = doc_comum();
    let ids = ids_do_modelo(&d);
    let cotas = doc("autocad-2020-cad15-antes-r2018.dxf");
    let original = d.clone();
    for k in [0, 1, 2, 3, 4, 5, 6, 7] {
        let s = so(ids[k]);
        for ruim in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
            for para in [pt(ruim, 1.0), pt(1.0, ruim)] {
                let r = mover_alca(&mut d, &s, 0, para, &ganchos());
                assert!(!r.mudou);
                assert!(
                    r.recusado_por(&Recusa::NumeroNaoFinito),
                    "{k}: {:?}",
                    r.recusa
                );
            }
        }
    }
    assert_eq!(d, original);
    let mut c = cotas.clone();
    let id = cota_n(&c, 1);
    let r = mover(&mut c, id, TipoAlca::Texto, 0, pt(f64::NAN, 0.0));
    assert!(r.recusado_por(&Recusa::NumeroNaoFinito));
    assert_eq!(c, cotas);
    // Achar a alça com ponto ou tolerância não finitos não acha nada.
    let alcas = alcas_da_selecao(&d, &so(ids[0]));
    assert_eq!(achar_alca(&alcas, pt(f64::NAN, 0.0), 1.0), None);
    assert_eq!(achar_alca(&alcas, pt(0.0, 0.0), f64::NAN), None);
    assert_eq!(achar_alca(&alcas, pt(0.0, 0.0), 0.5), Some(0));
    assert_eq!(achar_alca(&alcas, pt(5.0, 0.2), 0.5), Some(1));
    assert_eq!(achar_alca(&alcas, pt(50.0, 50.0), 0.5), None);
}

/// Entidade que já vem com número que não é finito: a alça nova não conserta nem quebra, e o
/// resultado que sairia com NaN é recusado.
#[test]
fn resultado_nao_finito_e_recusado_e_a_entidade_fica() {
    let mut d = Documento2D::novo();
    d.modelo.push(Entidade2D::nova(Forma2D::Circulo(Circulo {
        centro: v3(0.0, 0.0),
        raio: 10.0,
    })));
    d.modelo.push(Entidade2D::nova(Forma2D::Linha(Linha {
        inicio: v3(f64::NAN, 0.0),
        fim: v3(1.0, 1.0),
    })));
    let original = d.clone();
    let ids = ids_do_modelo(&d);
    // Círculo com destino enorme: o raio estoura (infinito).
    let c = ids[0];
    let r = mover(&mut d, c, TipoAlca::Quadrante, 0, pt(1.5e308, 1.5e308));
    assert!(!r.mudou);
    assert!(r.recusado_por(&Recusa::NumeroNaoFinito), "{:?}", r.recusa);
    assert_eq!(d.modelo[0], original.modelo[0]);
    // Linha com NaN: as alças saem com NaN e não acham nada; mover não dá pânico.
    let l = ids[1];
    let s = so(l);
    let alcas = alcas_da_selecao(&d, &s);
    assert_eq!(alcas.len(), 3);
    let _ = mover_alca(&mut d, &s, 1, pt(5.0, 5.0), &ganchos());
}

/// Mais de 100 entidades selecionadas: nenhuma alça e mover recusa; com 100, funciona.
#[test]
fn limite_de_alcas_na_selecao() {
    let mut d = Documento2D::novo();
    for k in 0..=LIMITE_ENTIDADES_COM_ALCAS {
        d.modelo.push(Entidade2D::nova(Forma2D::Ponto(PontoCad {
            posicao: v3(k as f64, 0.0),
        })));
    }
    let mut s = Selecao::nova();
    for e in &d.modelo[..LIMITE_ENTIDADES_COM_ALCAS] {
        s.somar(e.id);
    }
    assert_eq!(
        alcas_da_selecao(&d, &s).len(),
        LIMITE_ENTIDADES_COM_ALCAS,
        "100 cabem"
    );
    s.somar(d.modelo[LIMITE_ENTIDADES_COM_ALCAS].id);
    assert!(alcas_da_selecao(&d, &s).is_empty(), "101: nenhuma alça");
    let antes = d.clone();
    let r = mover_alca(&mut d, &s, 0, pt(5.0, 5.0), &ganchos());
    assert!(!r.mudou);
    assert!(matches!(
        r.recusa,
        Some(Recusa::MuitasSelecionadas {
            quantidade: 101,
            limite: 100
        })
    ));
    assert_eq!(d, antes);
    // Alça de número inexistente.
    let um = so(d.modelo[0].id);
    let r = mover_alca(&mut d, &um, 7, pt(5.0, 5.0), &ganchos());
    assert!(r.recusado_por(&Recusa::AlcaInexistente { indice: 7 }));
}

/// Várias entidades selecionadas: as alças saem na ordem da seleção, e a alça N é a da entidade
/// certa.
#[test]
fn alcas_de_varias_selecionadas_na_ordem_da_selecao() {
    let mut d = doc_comum();
    let ids = ids_do_modelo(&d);
    let mut s = Selecao::nova();
    s.somar(ids[3]); // arco: 4
    s.somar(ids[0]); // linha: 3
    s.somar(ids[8]); // hachura: 0
    let a = alcas_da_selecao(&d, &s);
    assert_eq!(a.len(), 7);
    assert!(a[..4].iter().all(|x| x.entidade == ids[3]));
    assert!(a[4..].iter().all(|x| x.entidade == ids[0]));
    // A alça 5 é o meio da linha: move a linha e só ela.
    let antes = d.clone();
    let r = mover_alca(&mut d, &s, 5, pt(5.0, 10.0), &ganchos());
    assert!(r.mudou, "{}", r.mensagem());
    assert_eq!(r.ids_afetados, vec![ids[0]]);
    assert_eq!(d.modelo[3], antes.modelo[3]);
    assert_ne!(d.modelo[0], antes.modelo[0]);
}

/// O esboço da alça (prévia da tela) mostra a entidade como ficaria sem mudar o documento, nas
/// entidades comuns e na cota.
#[test]
fn esboco_da_alca_nao_muda_o_documento() {
    use TipoAlca::*;
    let d = doc_comum();
    let ids = ids_do_modelo(&d);
    let antes = d.clone();
    let indice = IndiceEntidades::novo(&d);
    // Linha: ponta 1 para (20, 5): a guia (alça -> ponteiro) e a linha como ficaria.
    let s = so(ids[0]);
    let alcas = alcas_da_selecao(&d, &s);
    let ponta1 = alcas
        .iter()
        .find(|a| a.alca.tipo == Ponta && a.alca.indice == 1)
        .unwrap();
    let e = esboco_da_alca(&d, &indice, ponta1, pt(20.0, 5.0));
    assert_eq!(e.len(), 2);
    assert_eq!(e[0], (pt(10.0, 0.0), pt(20.0, 5.0)));
    assert_eq!(e[1], (pt(0.0, 0.0), pt(20.0, 5.0)));
    // Círculo: raio novo = 15; o esboço tem os pedaços do círculo de raio 15.
    let s = so(ids[2]);
    let alcas = alcas_da_selecao(&d, &s);
    let q = alcas
        .iter()
        .find(|a| a.alca.tipo == Quadrante && a.alca.indice == 0)
        .unwrap();
    let e = esboco_da_alca(&d, &indice, q, pt(65.0, 0.0));
    assert_eq!(e.len(), 1 + 48);
    for (a, _) in &e[1..] {
        perto(15.0, (a.x - 50.0).hypot(a.y), 1e-9, "no círculo novo");
    }
    // Alça que não vale (arco por pontos alinhados): só a guia.
    let s = so(ids[3]);
    let alcas = alcas_da_selecao(&d, &s);
    let m = alcas.iter().find(|a| a.alca.tipo == MeioArco).unwrap();
    assert_eq!(esboco_da_alca(&d, &indice, m, pt(105.0, 5.0)).len(), 1);
    // Destino não finito: só a guia, sem pânico.
    let _ = esboco_da_alca(&d, &indice, m, pt(f64::NAN, 5.0));
    // Entidade que não existe mais: vazio.
    let fantasma = cad2d::edicao::AlcaDeEntidade {
        entidade: Id::novo(),
        alca: m.alca,
    };
    assert!(esboco_da_alca(&d, &indice, &fantasma, pt(1.0, 1.0)).is_empty());
    assert_eq!(d, antes, "o documento não mudou");

    // Cota: as duas linhas de chamada e a linha de cota, com a origem nova.
    let c = doc("autocad-2020-cad15-antes-r2018.dxf");
    let antes = c.clone();
    let indice = IndiceEntidades::novo(&c);
    let s = so(cota_n(&c, 1));
    let alcas = alcas_da_selecao(&c, &s);
    let o1 = alcas.iter().find(|a| a.alca.tipo == Origem1).unwrap();
    let e = esboco_da_alca(&c, &indice, o1, pt(10.0, 5.0));
    assert_eq!(e.len(), 3);
    assert_eq!(e[0].0, pt(10.0, 5.0), "a origem nova");
    perto(30.0, e[0].1.y, 1e-9, "o pé na linha de cota (y = 30)");
    assert_eq!(c, antes);
}

/// `aplicar_alca` direto: a alça de outra entidade não serve e a entidade não muda.
#[test]
fn aplicar_alca_de_outra_entidade_nao_serve() {
    let d = doc_comum();
    let mut linha = d.modelo[0].clone();
    let antes = linha.clone();
    let quadrante = alcas_da_entidade(&d.modelo[2])[1];
    assert_eq!(quadrante.tipo, TipoAlca::Quadrante);
    let r = aplicar_alca(&mut linha, &quadrante, pt(3.0, 3.0));
    assert_eq!(r, Err(Recusa::AlcaNaoServe));
    assert_eq!(linha, antes);
    // O raio zero é recusado sem mexer.
    let mut circulo = d.modelo[2].clone();
    let antes = circulo.clone();
    assert_eq!(
        aplicar_alca(&mut circulo, &quadrante, pt(50.0, 0.0)),
        Err(Recusa::RaioZero)
    );
    assert_eq!(circulo, antes);
    // Os pontos que andaram (para a parte C): mover a linha leva as duas pontas.
    let mover = alcas_da_entidade(&d.modelo[0])[1];
    let mut l = d.modelo[0].clone();
    let pontos = aplicar_alca(&mut l, &mover, pt(5.0, 3.0)).unwrap();
    assert_eq!(pontos.len(), 2);
    assert_eq!(
        (pontos[0].antes, pontos[0].depois),
        (pt(0.0, 0.0), pt(0.0, 3.0))
    );
}

/// Em todas as entidades dos arquivos de referência (modelo, folhas e blocos): as alças saem sem
/// pânico e, aplicadas a uma cópia, ou valem ou são recusadas sem mexer na entidade. Hachura,
/// guardadas, janela e chamada não têm alça.
#[test]
fn alcas_em_todas_as_entidades_dos_arquivos_de_referencia() {
    let mut com_alcas = 0usize;
    let mut sem_alcas = 0usize;
    for nome in [
        "autocad-2020-cad10-r2018.dxf",
        "autocad-2020-cad14-r2018.dxf",
        "autocad-2020-cad17-r2018.dxf",
        "autocad-2020-cad8-r2018.dxf",
    ] {
        let d = doc(nome);
        for e in d.listas().flat_map(<[Entidade2D]>::iter) {
            let alcas = alcas_da_entidade(e);
            if matches!(
                e.forma,
                Forma2D::Hachura(_)
                    | Forma2D::Guardada { .. }
                    | Forma2D::Janela(_)
                    | Forma2D::Chamada(_)
            ) {
                assert!(alcas.is_empty(), "{nome}: {} não tem alça", e.nome_dxf());
            }
            if alcas.is_empty() {
                sem_alcas += 1;
                continue;
            }
            com_alcas += 1;
            for a in alcas.iter().take(8) {
                let mut copia = e.clone();
                // Para o próprio ponto e para um ponto qualquer perto.
                for para in [a.ponto, pt(a.ponto.x + 3.0, a.ponto.y - 2.0)] {
                    let mut c = copia.clone();
                    let _ = aplicar_alca(&mut c, a, para);
                }
                let _ = aplicar_alca(&mut copia, a, pt(a.ponto.x + 1.0, a.ponto.y + 1.0));
            }
        }
    }
    assert!(
        com_alcas > 100 && sem_alcas > 10,
        "{com_alcas} com, {sem_alcas} sem"
    );
}
