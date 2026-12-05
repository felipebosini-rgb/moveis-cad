//! Espaço do papel na exibição (etapa 2, parte B): a folha mostra o modelo na escala da janela,
//! camada congelada só na janela, recorte por contorno, vista girada e o contorno que muda.
//! Portado de `TTesteExibicao` do original em Pascal (base 4bdf0eb).
//!
//! Os testes do original que usavam a edição (`TEdicao`: alças, apagar, desfazer) usam aqui a edição
//! de verdade (etapa 3C): a alça do contorno (`cad2d::edicao::mover_alca`) leva o retângulo e a vista
//! da janela no mesmo passo (`ajustar_janelas_do_contorno`), apagar o contorno devolve a janela ao
//! retângulo e o desfazer volta tudo (ver `docs/cad2d-rastreio.md`).

mod comum;

use cad2d::documento::{Documento2D, Entidade2D, Folha, Forma2D, Janela, Ponto2D, Vetor3D};
use cad2d::edicao::{TipoAlca, apagar_entidades};
use cad2d::exibicao::{
    Exibicao, FormaPrimitiva, Primitiva, caixa_do_contorno, dentro_do_recorte, poligono_do_contorno,
};
use comum::edicao::{Cena, igual, mover, pt, so};
use comum::vista::*;
use comum::*;

fn montar_folha(d: &Documento2D, n: usize) -> Exibicao {
    Exibicao::montar_folha(d, &d.folhas[n], &opcoes())
}

fn janela_n(f: &Folha, n: i32) -> &Janela {
    f.entidades
        .iter()
        .find_map(|e| match &e.forma {
            Forma2D::Janela(j) if j.numero == n => Some(j),
            _ => None,
        })
        .unwrap_or_else(|| panic!("janela {n}"))
}

fn janela_n_mut(f: &mut Folha, n: i32) -> &mut Janela {
    f.entidades
        .iter_mut()
        .find_map(|e| match &mut e.forma {
            Forma2D::Janela(j) if j.numero == n => Some(j),
            _ => None,
        })
        .unwrap_or_else(|| panic!("janela {n}"))
}

fn perto_p(a: f64, b: f64, tol: f64) -> bool {
    (a - b).abs() <= tol
}

/// Primitiva do conteúdo da janela `j`: o recorte dela cai dentro do retângulo da janela.
fn da_janela(p: &Primitiva, j: &Janela) -> bool {
    p.recorte.as_ref().is_some_and(|r| {
        r.min.x >= j.centro.x - j.largura / 2.0 - 1e-6
            && r.max.x <= j.centro.x + j.largura / 2.0 + 1e-6
            && r.min.y >= j.centro.y - j.altura / 2.0 - 1e-6
            && r.max.y <= j.centro.y + j.altura / 2.0 + 1e-6
    })
}

fn na_camada(x: &Exibicao, j: &Janela, camada: &str) -> usize {
    x.primitivas
        .iter()
        .filter(|p| da_janela(p, j) && p.camada.eq_ignore_ascii_case(camada))
        .count()
}

fn perto_de2(p: Ponto2D, x: f64, y: f64) -> bool {
    (p.x - x).abs() <= 2e-3 && (p.y - y).abs() <= 2e-3
}

// Pascal: TTesteExibicao.FolhaMostraModeloNaEscalaDaJanela
// cad14, Layout1: a janela 2 (1/20, centro 75;90, vista em 1000;500) mostra o retângulo
// 0;0-2000;1000 do modelo como 25;65-125;115 na folha, recortado pela janela.
#[test]
fn folha_mostra_modelo_na_escala_da_janela() {
    let d = doc("autocad-2020-cad14-r2018.dxf");
    let x = montar_folha(&d, 0);
    let (mut achou, mut recortados) = (0, 0);
    for p in &x.primitivas {
        let Some(r) = &p.recorte else { continue };
        recortados += 1;
        if let FormaPrimitiva::Segmento { a, b } = &p.forma
            && perto_p(a.y, 65.0, 1e-6)
            && perto_p(b.y, 65.0, 1e-6)
            && perto_p(a.x.min(b.x), 25.0, 1e-6)
            && perto_p(a.x.max(b.x), 125.0, 1e-6)
            && perto_p(r.min.x, 10.0, 1e-6)
            && perto_p(r.max.x, 140.0, 1e-6)
        {
            achou += 1;
        }
        // Na janela 3 (1/5, vista em 1500;750) o círculo de raio 300 tem raio 60.
        if let FormaPrimitiva::Arco { centro, raio, .. } = &p.forma
            && perto_p(r.min.x, 150.0, 1e-6)
        {
            perto(60.0, *raio, 1e-6); // raio a 1/5
            perto(215.0 + (1000.0 - 1500.0) / 5.0, centro.x, 1e-6);
            perto(90.0 + (500.0 - 750.0) / 5.0, centro.y, 1e-6);
        }
    }
    assert_eq!(achou, 1, "base do retângulo na janela 1/20");
    assert_eq!(
        recortados,
        2 * 7,
        "modelo nas duas janelas (7 primitivas cada)"
    );
    let (mn, mx) = x.limites().expect("limites");
    perto(0.0, mn.x, 1e-6);
    perto(287.0, mx.x, 1e-6);
    perto(200.0, mx.y, 1e-6);
    let x = montar_folha(&d, 1);
    assert!(
        x.primitivas.iter().all(|p| p.recorte.is_none()),
        "Layout2 sem janela de modelo"
    );
    let x = montar(&d);
    assert!(
        x.primitivas.iter().all(|p| p.recorte.is_none()),
        "modelo sem recorte"
    );
}

// Pascal: TTesteExibicao.CamadaCongeladaSoNaJanelaCad17
// CONGELA congelada só na janela 2 (VPLAYER): some dela, inclusive dentro dos blocos (B1 na
// camada CONGELA dentro de inserção em MODELO; B2 na camada 0 inserido em CONGELA), e fica na 3.
#[test]
fn camada_congelada_so_na_janela_cad17() {
    for arq in [
        "autocad-2020-cad17-r2018.dxf",
        "autocad-2020-cad17-r2000.dxf",
    ] {
        let d = doc(arq);
        let x = montar_folha(&d, 0);
        let f = &d.folhas[0];
        assert_eq!(
            na_camada(&x, janela_n(f, 2), "CONGELA"),
            0,
            "CONGELA some da janela 2 {arq}"
        );
        assert!(
            na_camada(&x, janela_n(f, 2), "MODELO") > 0,
            "MODELO fica na janela 2"
        );
        // Linha, círculo, a linha de B1 e a linha de B2 (camada 0 -> CONGELA da inserção).
        assert_eq!(
            na_camada(&x, janela_n(f, 3), "CONGELA"),
            4,
            "CONGELA na janela 3 {arq}"
        );
        assert_eq!(
            na_camada(&x, janela_n(f, 3), "MODELO"),
            na_camada(&x, janela_n(f, 2), "MODELO"),
            "MODELO igual nas janelas 2 e 3"
        );
        let m = montar(&d);
        assert!(
            m.primitivas
                .iter()
                .any(|p| p.camada.eq_ignore_ascii_case("CONGELA")),
            "no modelo a CONGELA aparece"
        );
    }
}

// Pascal: TTesteExibicao.RecortePorContornoCad17
// Janela 4 recortada pela polilinha 10;10-140;10, arco até 140;140, 10;140; janela 5 pelo
// círculo 290;75 r65. Ponto fora do contorno (e dentro do retângulo) não aparece; dentro
// aparece. A borda retangular dessas janelas não é desenhada (o contorno é a borda).
#[test]
fn recorte_por_contorno_cad17() {
    let d = doc("autocad-2020-cad17-r2018.dxf");
    let x = montar_folha(&d, 0);
    let f = &d.folhas[0];
    let (j3, j4, j5) = (janela_n(f, 3), janela_n(f, 4), janela_n(f, 5));
    let (mut n4, mut n5) = (0, 0);
    for p in &x.primitivas {
        let r = p.recorte.as_ref();
        if da_janela(p, j5) {
            n5 += 1;
            let r = r.expect("recorte");
            assert!(r.poligono.is_some(), "polígono na janela 5");
            assert!(230.0 >= r.min.x && 20.0 >= r.min.y, "230;20 no retângulo");
            assert!(
                !dentro_do_recorte(p, Ponto2D::novo(230.0, 20.0)),
                "230;20 fora do círculo"
            );
            assert!(
                dentro_do_recorte(p, Ponto2D::novo(290.0, 75.0)),
                "centro dentro"
            );
            assert!(
                dentro_do_recorte(p, Ponto2D::novo(290.0, 139.0)),
                "perto da borda, dentro"
            );
        } else if da_janela(p, j4) {
            n4 += 1;
            assert!(
                r.expect("recorte").poligono.is_some(),
                "polígono na janela 4"
            );
            assert!(
                dentro_do_recorte(p, Ponto2D::novo(200.0, 75.0)),
                "200;75 dentro do arco"
            );
            assert!(
                !dentro_do_recorte(p, Ponto2D::novo(200.0, 20.0)),
                "200;20 fora do arco"
            );
            assert!(
                dentro_do_recorte(p, Ponto2D::novo(20.0, 20.0)),
                "20;20 dentro"
            );
        } else if da_janela(p, j3) {
            assert!(
                r.expect("recorte").poligono.is_none(),
                "janela 3 só com retângulo"
            );
        } else if r.is_none()
            && let FormaPrimitiva::Segmento { a, b } = &p.forma
        {
            assert!(
                !(perto_p(a.x, 205.0, 1e-6) && perto_p(b.x, 205.0, 1e-6)),
                "sem borda reta em x=205"
            );
            assert!(
                !(perto_p(a.x, 225.0, 1e-6) && perto_p(b.x, 225.0, 1e-6)),
                "sem borda reta em x=225"
            );
        }
    }
    assert!(n4 > 0, "conteúdo na janela 4");
    assert!(n5 > 0, "conteúdo na janela 5");
    assert!(
        !texto_dos_avisos(&x.avisos).contains("contorno"),
        "sem aviso de contorno: {:?}",
        x.avisos
    );
}

// Pascal: TTesteExibicao.VistaGiradaCad17
// Janela 6: giro 30, 1/20, vista no meio (1000;500). Janela 7: giro 315 e vista deslocada
// (centro 1300;700). Círculo, texto (gira junto) e canto 0;0 onde o AutoCAD põe.
#[test]
fn vista_girada_cad17() {
    let d = doc("autocad-2020-cad17-r2018.dxf");
    let x = montar_folha(&d, 0);
    let f = &d.folhas[0];
    let (j6, j7) = (janela_n(f, 6), janela_n(f, 7));
    let (mut c6, mut c7, mut t6, mut t7, mut o6, mut o7) = (0, 0, 0, 0, 0, 0);
    for p in &x.primitivas {
        if da_janela(p, j6) {
            match &p.forma {
                FormaPrimitiva::Arco { centro, raio, .. }
                    if perto_p(*raio, 15.0, 1e-6) && perto_de2(*centro, 355.0, 215.0) =>
                {
                    c6 += 1;
                }
                FormaPrimitiva::Texto(t) if perto_de2(t.base, 356.830, 221.830) => {
                    t6 += 1;
                    perto(30.0, t.rotacao, 1e-6); // texto gira 30
                }
                FormaPrimitiva::Segmento { a, b }
                    if perto_de2(*a, 324.199, 168.349) || perto_de2(*b, 324.199, 168.349) =>
                {
                    o6 += 1;
                }
                _ => {}
            }
        } else if da_janela(p, j7) {
            match &p.forma {
                FormaPrimitiva::Arco { centro, raio, .. }
                    if perto_p(*raio, 7.5, 1e-6) && perto_de2(*centro, 381.161, 76.7678) =>
                {
                    c7 += 1;
                }
                FormaPrimitiva::Texto(t) if perto_de2(t.base, 384.697, 76.7678) => {
                    t7 += 1;
                    perto(315.0, t.rotacao, 1e-6); // texto gira 315
                }
                FormaPrimitiva::Segmento { a, b }
                    if perto_de2(*a, 354.645, 85.6066) || perto_de2(*b, 354.645, 85.6066) =>
                {
                    o7 += 1;
                }
                _ => {}
            }
        }
    }
    assert_eq!(c6, 1, "círculo na janela 6");
    assert_eq!(t6, 1, "texto na janela 6");
    assert!(o6 > 0, "canto 0;0 na janela 6");
    assert_eq!(c7, 1, "círculo na janela 7");
    assert_eq!(t7, 1, "texto na janela 7");
    assert!(o7 > 0, "canto 0;0 na janela 7");
    assert!(
        !texto_dos_avisos(&x.avisos).contains("girada"),
        "sem aviso de giro: {:?}",
        x.avisos
    );
}

fn contorno_da(d: &Documento2D, n: i32) -> Entidade2D {
    let j = janela_n(&d.folhas[0], n);
    let id = j.contorno.expect("a janela tem contorno");
    d.folhas[0]
        .entidades
        .iter()
        .find(|e| e.id == id)
        .expect("contorno na folha")
        .clone()
}

// Pascal: TTesteExibicao.ContornoApagadoVoltaAoRetangulo
// Apagar o círculo que recorta a janela 5 (a edição de verdade): ela volta ao retângulo (sem
// ponteiro solto), o arquivo gravado não leva o 340, e o desfazer devolve o círculo e o recorte
// (o DXF de antes e o de depois do desfazer são iguais, byte a byte).
#[test]
fn contorno_apagado_volta_ao_retangulo() {
    let original = doc("autocad-2020-cad17-r2018.dxf");
    let bytes_antes = gravar(&original);
    let id = contorno_da(&original, 5).id;
    let mut c = Cena::nova(original.clone());
    let r = c.editar("Apagar", |d| apagar_entidades(d, &so(id)));
    assert!(r.mudou, "{}", r.mensagem());
    let d = c.doc().clone();
    assert!(
        janela_n(&d.folhas[0], 5).contorno.is_none(),
        "a janela soltou o contorno"
    );
    assert!(!d.folhas[0].entidades.iter().any(|e| e.id == id));
    let x = montar_folha(&d, 0);
    let j5 = janela_n(&d.folhas[0], 5);
    let mut n = 0;
    for p in &x.primitivas {
        if da_janela(p, j5) {
            n += 1;
            assert!(
                p.recorte.as_ref().expect("recorte").poligono.is_none(),
                "sem polígono"
            );
            assert!(
                dentro_do_recorte(p, Ponto2D::novo(230.0, 20.0)),
                "230;20 aparece pelo retângulo"
            );
        }
    }
    assert!(n > 0, "conteúdo na janela 5");
    assert!(
        !texto_dos_avisos(&x.avisos).contains("contorno"),
        "janela solta, sem aviso: {:?}",
        x.avisos
    );
    // O arquivo sem o contorno: relido, a janela 5 é um retângulo.
    let v = volta(&d).documento;
    assert!(janela_n(&v.folhas[0], 5).contorno.is_none());
    // Desfazer devolve o círculo e o recorte, byte a byte.
    assert!(c.desfazer());
    igual("contorno apagado", c.doc(), &original);
    assert!(janela_n(&c.doc().folhas[0], 5).contorno == Some(id));
    assert_eq!(gravar(c.doc()), bytes_antes, "DXF igual ao de antes");
    let x = montar_folha(c.doc(), 0);
    let j5 = janela_n(&c.doc().folhas[0], 5);
    assert!(
        x.primitivas
            .iter()
            .any(|p| da_janela(p, j5) && p.recorte.as_ref().is_some_and(|r| r.poligono.is_some())),
        "o recorte por polígono voltou"
    );
}

#[test]
fn contorno_que_sumiu_da_folha_recorta_pelo_retangulo_e_avisa() {
    // A janela ainda aponta para um contorno que não está mais na folha (arquivo estragado ou
    // edição incompleta): vale o retângulo e o aviso diz isso.
    let mut d = doc("autocad-2020-cad17-r2018.dxf");
    let id = contorno_da(&d, 5).id;
    d.folhas[0].entidades.retain(|e| e.id != id);
    let x = montar_folha(&d, 0);
    let j5 = janela_n(&d.folhas[0], 5);
    assert!(x.primitivas.iter().any(|p| da_janela(p, j5)));
    assert!(
        texto_dos_avisos(&x.avisos).contains("recortada pelo retângulo"),
        "{:?}",
        x.avisos
    );
    // O retângulo volta a ser desenhado como borda.
    assert!(x.primitivas.iter().any(|p| p.recorte.is_none()));
}

// Pascal: TTesteExibicao.ContornoEditadoAcompanhaAJanela
// Mover o centro do círculo que recorta a janela 5 (290;75 para 320;75) pela alça de verdade: o
// retângulo da janela segue o contorno (centro 320;75, 130x130), o recorte novo acompanha, o
// conteúdo do modelo fica parado na folha (o centro da vista compensa), a escala não muda, e a
// janela entra nos `ids_afetados`. Um desfazer devolve o círculo, o retângulo e a vista de antes.
// [CONFERIR] no AutoCAD.
#[test]
fn contorno_editado_acompanha_a_janela() {
    let original = doc("autocad-2020-cad17-r2018.dxf");
    let id = contorno_da(&original, 5).id;
    let (escala, cvx, cvy, centro_antes, avista_antes) = {
        let j = janela_n(&original.folhas[0], 5);
        perto(290.0, j.centro.x, 1e-9); // centro antes
        (
            j.escala(),
            j.centro_vista.x,
            j.centro_vista.y,
            j.centro,
            j.altura_vista,
        )
    };
    let id_janela = original.folhas[0]
        .entidades
        .iter()
        .find(|e| matches!(&e.forma, Forma2D::Janela(j) if j.numero == 5))
        .map(|e| e.id)
        .expect("janela 5");
    let mut c = Cena::nova(original.clone());
    // O círculo anda de 290;75 para 320;75, pela alça do centro.
    let r = c.editar("Mover contorno", |d| {
        match &d.folhas[0]
            .entidades
            .iter()
            .find(|e| e.id == id)
            .unwrap()
            .forma
        {
            Forma2D::Circulo(c) => perto(290.0, c.centro.x, 1e-9),
            _ => panic!("o contorno da janela 5 é um círculo"),
        }
        mover(d, id, TipoAlca::Mover, 0, pt(320.0, 75.0))
    });
    assert!(r.mudou, "{}", r.mensagem());
    assert!(r.ids_afetados.contains(&id_janela), "a janela mudou");
    let d = c.doc().clone();
    {
        let j5 = janela_n(&d.folhas[0], 5);
        perto(320.0, j5.centro.x, 1e-9);
        perto(75.0, j5.centro.y, 1e-9);
        perto(130.0, j5.largura, 1e-9);
        perto(130.0, j5.altura, 1e-9);
        perto(escala, j5.escala(), 1e-12); // escala igual
        perto(cvx + 30.0 / escala, j5.centro_vista.x, 1e-9); // centro da vista compensa X
        perto(cvy, j5.centro_vista.y, 1e-9);
    }
    // Recorte novo: 240;75 saiu (era dentro), 380;75 entrou (era fora).
    let x = montar_folha(&d, 0);
    let j5 = janela_n(&d.folhas[0], 5);
    let mut n = 0;
    for p in &x.primitivas {
        if da_janela(p, j5) {
            n += 1;
            assert!(p.recorte.as_ref().expect("recorte").poligono.is_some());
            assert!(
                !dentro_do_recorte(p, Ponto2D::novo(240.0, 75.0)),
                "240;75 fora"
            );
            assert!(
                dentro_do_recorte(p, Ponto2D::novo(380.0, 75.0)),
                "380;75 dentro"
            );
            assert!(
                dentro_do_recorte(p, Ponto2D::novo(320.0, 75.0)),
                "320;75 dentro"
            );
        }
    }
    assert!(n > 0, "conteúdo na janela 5");
    // O DXF gravado leva 10/20/40/41 novos (lidos de volta).
    let v = volta(&d).documento;
    let v5 = janela_n(&v.folhas[0], 5);
    perto(320.0, v5.centro.x, 1e-9);
    perto(75.0, v5.centro.y, 1e-9);
    perto(130.0, v5.largura, 1e-9);
    perto(130.0, v5.altura, 1e-9);
    assert!(v5.contorno.is_some(), "DXF com contorno");
    // Um desfazer devolve o círculo, o retângulo e a vista de antes.
    assert!(c.desfazer());
    assert!(!c.historico.pode_desfazer());
    igual("contorno editado", c.doc(), &original);
    let j5 = janela_n(&c.doc().folhas[0], 5);
    assert_eq!(j5.centro, centro_antes, "janela volta");
    assert_eq!(j5.centro_vista.x, cvx, "vista volta");
    assert_eq!(j5.altura_vista, avista_antes, "altura da vista volta");
}

// Pascal: TTesteExibicao.ContornoAchatadoNaoMudaAJanela
// Revisão da etapa 13: achatar o contorno da janela 4 (cad17) até altura 0, arrastando as alças dos
// vértices, não pode zerar a altura da janela (o DXF dava 4 erros no AUDIT e a escala virava
// 0,038462 em vez de 0,1). A janela fica como estava; o DXF grava altura maior que zero; ao reabrir
// o contorno a escala continua 0,1 e o conteúdo fica parado na folha. Cada arrasto é um passo do
// desfazer, e desfazer o que achata devolve o contorno **sem** mexer na janela.
#[test]
fn contorno_achatado_nao_muda_a_janela() {
    let original = doc("autocad-2020-cad17-r2018.dxf");
    let id = contorno_da(&original, 4).id;
    let j4 = janela_n(&original.folhas[0], 4).clone();
    perto(0.1, j4.escala(), 1e-9); // escala original
    let vertices = |d: &Documento2D| match &contorno_da(d, 4).forma {
        Forma2D::Polilinha(p) => p.vertices.clone(),
        _ => Vec::new(),
    };
    assert_eq!(vertices(&original).len(), 4, "quatro vértices");
    let (cx, cy) = (j4.alvo.x, j4.alvo.y);
    let na_folha = |d: &Documento2D, q: (f64, f64)| {
        let j = janela_n(&d.folhas[0], 4);
        (
            j.centro.x + j.escala() * (q.0 - j.alvo.x - j.centro_vista.x),
            j.centro.y + j.escala() * (q.1 - j.alvo.y - j.centro_vista.y),
        )
    };
    let m = [(cx, cy), (cx + 100.0, cy + 37.0), (cx - 250.0, cy + 11.0)];
    let folha_antes: Vec<(f64, f64)> = m.iter().map(|q| na_folha(&original, *q)).collect();
    let v0 = vertices(&original);
    let (y0, y2, y3) = (v0[0].y, v0[2].y, v0[3].y);
    let mut c = Cena::nova(original.clone());
    // Arrastar a alça do vértice `i` para a altura `y` (o x fica).
    let arrastar = |c: &mut Cena, i: usize, y: f64| {
        let v = vertices(c.doc())[i];
        let r = c.editar("Arrastar vértice", |d| {
            mover(d, id, TipoAlca::Vertice, i, pt(v.x, y))
        });
        // O vértice 1 já está na altura do 0: soltar a alça onde ela está não muda nada (e não
        // empilha passo).
        assert_eq!(
            r.mudou,
            (v.y - y).abs() > 1e-9,
            "vértice {i}: {}",
            r.mensagem()
        );
    };
    // O contorno da janela 4 tem um arco (a caixa dele inclui a barriga). Os dois primeiros passos
    // já mudam a caixa e a janela os acompanha; o estado de antes do passo que achata é o que tem
    // de ficar.
    for i in 1..=2 {
        arrastar(&mut c, i, y0);
    }
    let antes = janela_n(&c.doc().folhas[0], 4).clone();
    assert!(antes.altura > 1.0, "ainda tem altura antes do último passo");
    perto(0.1, antes.escala(), 1e-9); // escala 0,1 antes do último passo
    let documento_antes = c.doc().clone();
    // O último passo leva o vértice 3 para a altura do 0: o contorno fica com altura 0.
    arrastar(&mut c, 3, y0);
    let d = c.doc().clone();
    let achatado = (1..4)
        .map(|i| (vertices(&d)[i].y - y0).abs())
        .fold(0.0_f64, f64::max);
    perto(0.0, achatado, 1e-12); // contorno achatado
    let j = janela_n(&d.folhas[0], 4);
    assert_eq!(j.centro, antes.centro, "centro como estava");
    assert_eq!(j.largura, antes.largura, "largura como estava");
    assert_eq!(j.altura, antes.altura, "altura como estava (não zera)");
    assert_eq!(
        j.altura_vista, antes.altura_vista,
        "altura da vista como estava"
    );
    assert_eq!(
        j.centro_vista, antes.centro_vista,
        "centro da vista como estava"
    );
    perto(0.1, j.escala(), 1e-9); // escala ainda 0,1
    // O DXF gravado leva altura maior que zero.
    let v = volta(&d).documento;
    perto(antes.altura, janela_n(&v.folhas[0], 4).altura, 1e-9);
    perto(0.1, janela_n(&v.folhas[0], 4).escala(), 1e-9);
    // Desfazer o passo que achata devolve só o vértice: a janela é a mesma.
    assert!(c.desfazer());
    igual("sem o passo que achata", c.doc(), &documento_antes);
    arrastar(&mut c, 3, y0);
    // Reabre o contorno: volta à altura de antes; a escala continua a original e o conteúdo
    // fica parado.
    arrastar(&mut c, 3, y3);
    arrastar(&mut c, 2, y2);
    let d = c.doc();
    let j = janela_n(&d.folhas[0], 4);
    perto(0.1, j.escala(), 1e-9); // reaberto: escala 0,1
    perto(antes.altura, j.altura, 1e-9); // reaberto: altura
    let desvio = m
        .iter()
        .zip(&folha_antes)
        .map(|(q, a)| {
            let b = na_folha(d, *q);
            (b.0 - a.0).hypot(b.1 - a.1)
        })
        .fold(0.0_f64, f64::max);
    perto(0.0, desvio, 1e-9); // conteúdo parado na folha
    // Ficam quatro passos (o vértice 1 não andou; o que achata foi desfeito e refeito); desfazer
    // todos volta ao arquivo de antes.
    let mut passos = 0;
    while c.desfazer() {
        passos += 1;
    }
    assert_eq!(passos, 4, "vértice 2, o que achata, e os dois que reabrem");
    igual("tudo desfeito", c.doc(), &original);
}

// Pascal: TTesteExibicao.ContornoComExtrusaoNaoRecorta
// Contorno com extrusão (0,0,-1) recortaria espelhado: não recorta (retângulo) e avisa; o
// arquivo grava como estava (ainda com o contorno).
#[test]
fn contorno_com_extrusao_nao_recorta() {
    let mut d = doc("autocad-2020-cad17-r2018.dxf");
    let id = contorno_da(&d, 5).id;
    if let Some(e) = d.folhas[0].entidades.iter_mut().find(|e| e.id == id) {
        e.comuns.extrusao = Vetor3D::novo(0.0, 0.0, -1.0);
    }
    let x = montar_folha(&d, 0);
    assert!(
        texto_dos_avisos(&x.avisos).contains("extrusão"),
        "avisa: {:?}",
        x.avisos
    );
    let j5 = janela_n(&d.folhas[0], 5);
    let mut n = 0;
    for p in &x.primitivas {
        if da_janela(p, j5) {
            n += 1;
            assert!(
                p.recorte.as_ref().expect("recorte").poligono.is_none(),
                "sem polígono"
            );
            assert!(
                dentro_do_recorte(p, Ponto2D::novo(230.0, 20.0)),
                "230;20 pelo retângulo"
            );
        }
    }
    assert!(n > 0, "conteúdo na janela 5");
    assert!(
        poligono_do_contorno(&contorno_da(&d, 5), 0.01).is_empty(),
        "poligono_do_contorno vazio"
    );
    assert!(caixa_do_contorno(&contorno_da(&d, 5), 0.01).is_none());
}

#[test]
fn janela_desligada_ou_sem_vista_so_tem_a_borda() {
    let mut d = doc("autocad-2020-cad14-r2018.dxf");
    let f = &mut d.folhas[0];
    janela_n_mut(f, 2).estado = 0;
    let x = montar_folha(&d, 0);
    // Só a janela 3 mostra o modelo.
    let recortados = x.primitivas.iter().filter(|p| p.recorte.is_some()).count();
    assert_eq!(recortados, 7);
    // Vista que não é de cima: aviso e nada do modelo nela.
    janela_n_mut(&mut d.folhas[0], 3).direcao = Vetor3D::novo(0.0, 0.0, -1.0);
    let x = montar_folha(&d, 0);
    assert_eq!(
        x.primitivas.iter().filter(|p| p.recorte.is_some()).count(),
        0
    );
    assert!(texto_dos_avisos(&x.avisos).contains("vista que não é de cima"));
}
