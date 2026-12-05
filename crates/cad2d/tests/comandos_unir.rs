//! Unir (etapa 5B): casos E4 a E8, cadeias, ramificações, camadas, desfazer.

mod comum;

use cad2d::comandos::MotivoDeComando;
use cad2d::comandos::unir::unir;
use cad2d::documento::{Camada, Documento2D, Forma2D};
use cad2d::edicao::Recusa;
use comum::comandos::*;
use comum::edicao::igual;

#[test]
fn caso_e4_unir_duas_linhas_que_se_tocam() {
    let mut d = Documento2D::novo();
    let a = faz_linha(&mut d, 0.0, 0.0, 50.0, 0.0);
    let b = faz_linha(&mut d, 50.0, 0.0, 100.0, 0.0);
    let ctx = ctx();
    let r = unir(&mut d, &[a, b], &ctx);
    assert!(r.mudou, "{}", r.mensagem());
    assert_eq!(d.modelo.len(), 1);
    assert_eq!(d.modelo[0].id, a, "o primeiro da seleção guarda o Id");
    let (p0, p1) = pontas(&d, a);
    assert!(
        ponto_perto(p0, (0.0, 0.0)) && ponto_perto(p1, (100.0, 0.0)),
        "{p0:?} {p1:?}"
    );
}

#[test]
fn caso_e5_unir_colineares_com_folga() {
    let mut d = Documento2D::novo();
    let a = faz_linha(&mut d, 0.0, 0.0, 50.0, 0.0);
    let b = faz_linha(&mut d, 60.0, 0.0, 100.0, 0.0);
    let c = faz_linha(&mut d, 150.0, 0.0, 120.0, 0.0);
    let ctx = ctx();
    let r = unir(&mut d, &[a, b, c], &ctx);
    assert!(r.mudou, "{}", r.mensagem());
    assert_eq!(d.modelo.len(), 1);
    let (p0, p1) = pontas(&d, a);
    assert!(
        ponto_perto(p0, (0.0, 0.0)) && ponto_perto(p1, (150.0, 0.0)),
        "{p0:?} {p1:?}"
    );
}

#[test]
fn caso_e6_unir_linha_e_arco_da_polilinha_com_um_segmento_reto_e_um_em_arco() {
    let mut d = Documento2D::novo();
    let l = faz_linha(&mut d, 0.0, 0.0, 50.0, 0.0);
    // Arco de centro (50, 10), raio 10, de -90 a 0 graus: começa em (50,0) e termina em (60,10).
    let a = faz_arco(&mut d, 50.0, 10.0, 10.0, 270.0, 360.0);
    let ctx = ctx();
    let r = unir(&mut d, &[l, a], &ctx);
    assert!(r.mudou, "{}", r.mensagem());
    assert_eq!(d.modelo.len(), 1);
    match &d.modelo[0].forma {
        Forma2D::Polilinha(pl) => {
            assert!(!pl.fechada);
            assert_eq!(pl.vertices.len(), 3, "{:?}", pl.vertices);
            assert_eq!(pl.vertices[0].bojo, 0.0);
            // 90 graus: bojo = tan(90/4) = tan(22,5).
            assert!(
                (pl.vertices[1].bojo - (22.5f64).to_radians().tan()).abs() < 1e-9,
                "{:?}",
                pl.vertices
            );
            assert!(perto(pl.vertices[2].x, 60.0) && perto(pl.vertices[2].y, 10.0));
        }
        o => panic!("{o:?}"),
    }
}

#[test]
fn caso_e7_dois_arcos_do_mesmo_circulo_que_fecham_360_viram_circulo() {
    let mut d = Documento2D::novo();
    let a = faz_arco(&mut d, 5.0, 5.0, 10.0, 0.0, 180.0);
    let b = faz_arco(&mut d, 5.0, 5.0, 10.0, 180.0, 360.0);
    let ctx = ctx();
    let r = unir(&mut d, &[a, b], &ctx);
    assert!(r.mudou, "{}", r.mensagem());
    assert_eq!(d.modelo.len(), 1);
    match &d.modelo[0].forma {
        Forma2D::Circulo(c) => assert!(perto(c.raio, 10.0) && perto(c.centro.x, 5.0)),
        o => panic!("{o:?}"),
    }
    // Dois arcos seguidos que não fecham dão um arco só.
    let mut e = Documento2D::novo();
    let a = faz_arco(&mut e, 0.0, 0.0, 10.0, 0.0, 60.0);
    let b = faz_arco(&mut e, 0.0, 0.0, 10.0, 60.0, 120.0);
    let r = unir(&mut e, &[a, b], &ctx);
    assert!(r.mudou, "{}", r.mensagem());
    match &e.modelo[0].forma {
        Forma2D::Arco(x) => assert!(
            perto(x.angulo_inicio, 0.0) && perto(x.angulo_fim, 120.0),
            "{x:?}"
        ),
        o => panic!("{o:?}"),
    }
}

#[test]
fn caso_e8_linhas_que_nao_se_tocam_e_nao_sao_colineares_nada_muda() {
    let mut d = Documento2D::novo();
    let a = faz_linha(&mut d, 0.0, 0.0, 50.0, 0.0);
    let b = faz_linha(&mut d, 0.0, 10.0, 50.0, 30.0);
    let original = d.clone();
    let ctx = ctx();
    let r = unir(&mut d, &[a, b], &ctx);
    assert!(!r.mudou);
    assert!(d == original);
    match &r.recusa {
        Some(Recusa::Comando(MotivoDeComando::NadaSeUne { motivo })) => {
            assert!(motivo.contains("não se tocam"), "{motivo}");
        }
        o => panic!("{o:?}"),
    }
    assert!(r.mensagem().contains("não se tocam"), "{}", r.mensagem());
}

#[test]
fn quatro_linhas_viram_uma_polilinha_fechada() {
    let mut d = Documento2D::novo();
    let a = faz_linha(&mut d, 0.0, 0.0, 100.0, 0.0);
    let b = faz_linha(&mut d, 100.0, 50.0, 100.0, 0.0);
    let c = faz_linha(&mut d, 100.0, 50.0, 0.0, 50.0);
    let e = faz_linha(&mut d, 0.0, 0.0, 0.0, 50.0);
    let ctx = ctx();
    let r = unir(&mut d, &[c, a, e, b], &ctx);
    assert!(r.mudou, "{}", r.mensagem());
    assert_eq!(d.modelo.len(), 1, "{}", r.mensagem());
    match &d.modelo[0].forma {
        Forma2D::Polilinha(pl) => {
            assert!(pl.fechada);
            assert_eq!(pl.vertices.len(), 4);
        }
        o => panic!("{o:?}"),
    }
    assert_eq!(d.modelo[0].id, c);
}

#[test]
fn ramificacao_nao_junta_e_o_resto_une() {
    let mut d = Documento2D::novo();
    let a = faz_linha(&mut d, 0.0, 0.0, 10.0, 0.0);
    let b = faz_linha(&mut d, 10.0, 0.0, 20.0, 10.0);
    let c = faz_linha(&mut d, 10.0, 0.0, 20.0, -10.0);
    let original = d.clone();
    let ctx = ctx();
    let r = unir(&mut d, &[a, b, c], &ctx);
    assert!(!r.mudou);
    assert!(d == original);
    assert!(r.mensagem().contains("ramific"), "{}", r.mensagem());
    // Um quarto objeto que se liga a `b` une só esse par; `a` e `c` ficam.
    let dd = faz_linha(&mut d, 20.0, 10.0, 30.0, 25.0);
    let r = unir(&mut d, &[a, b, c, dd], &ctx);
    assert!(r.mudou, "{}", r.mensagem());
    assert_eq!(d.modelo.len(), 3);
    assert!(d.modelo.iter().any(|e| e.id == a) && d.modelo.iter().any(|e| e.id == c));
}

#[test]
fn camada_travada_e_um_objeto_so_e_tipos_nao_suportados() {
    let mut d = Documento2D::novo();
    d.camadas.push(Camada::nova("T"));
    d.camada_mut("T").unwrap().travada = true;
    let a = faz_linha(&mut d, 0.0, 0.0, 10.0, 0.0);
    let b = faz_linha(&mut d, 10.0, 0.0, 20.0, 0.0);
    let c = faz_circulo(&mut d, 0.0, 50.0, 5.0);
    d.modelo[1].comuns.camada = "T".into();
    let original = d.clone();
    let ctx = ctx();
    let r = unir(&mut d, &[a, b], &ctx);
    assert!(!r.mudou, "travada fica de fora e sobra um objeto só");
    assert!(d == original);
    let r = unir(&mut d, &[a, c], &ctx);
    assert!(!r.mudou && d == original);
    assert!(!unir(&mut d, &[], &ctx).mudou);
}

#[test]
fn unir_desfaz_em_um_passo_e_hostil() {
    let mut d = Documento2D::novo();
    let a = faz_linha(&mut d, 0.0, 0.0, 50.0, 0.0);
    let b = faz_linha(&mut d, 50.0, 0.0, 100.0, 0.0);
    let original = d.clone();
    let ctx = ctx();
    let mut cena = Cena::nova(d);
    let r = cena.editar("Unir", |dd| unir(dd, &[a, b], &ctx));
    assert!(r.mudou);
    assert!(cena.desfazer());
    igual("unir+desfazer", cena.doc(), &original);
    assert!(!cena.desfazer());
    // Hostis: degeneradas, NaN, muito grandes.
    let mut h = Documento2D::novo();
    let z = faz_linha(&mut h, 1.0, 1.0, 1.0, 1.0);
    let n = faz_linha(&mut h, f64::NAN, 0.0, 1.0, 1.0);
    let g1 = faz_linha(&mut h, 0.0, 0.0, 1e300, 0.0);
    let g2 = faz_linha(&mut h, 1e300, 0.0, 2e300, 0.0);
    let ar = faz_arco(&mut h, 0.0, 0.0, 1e300, 0.0, 360.0);
    let _ = unir(&mut h, &[z, n, g1, g2, ar], &ctx);
}

// ---------------------------------------------------------------------------------------
// Revisão do PR 38, B1: a reta de linhas colineares não pode depender de onde o desenho está.
// ---------------------------------------------------------------------------------------

/// E4 (se tocam) e E5 (com folga) numa reta horizontal em `y`, com a origem em `x0`.
fn une_horizontal(
    x0: f64,
    y: f64,
    tocam: bool,
) -> (
    Documento2D,
    cad2d::documento::Id<cad2d::documento::Entidade2D>,
    bool,
) {
    let mut d = Documento2D::novo();
    let a = faz_linha(&mut d, x0, y, x0 + 50.0, y);
    let seg_ini = if tocam { 50.0 } else { 60.0 };
    let b = faz_linha(&mut d, x0 + seg_ini, y, x0 + 100.0, y);
    let ctx = ctx();
    let r = unir(&mut d, &[a, b], &ctx);
    (d, a, r.mudou)
}

#[test]
fn b1_e4_e_e5_em_qualquer_y_e_escala_viram_uma_linha() {
    for &(x0, y) in &[
        (0.0, 3.0),
        (0.0, -3.0),
        (0.0, 1200.0),
        (1.0e5, 3.0),
        (1.0e5, 1.0e5),
        (-7.5e4, 4.2e4),
        (0.3, 0.7),
        (0.0, 1e-3),
    ] {
        for tocam in [true, false] {
            let (d, a, mudou) = une_horizontal(x0, y, tocam);
            assert!(mudou, "x0={x0} y={y} tocam={tocam}");
            assert_eq!(d.modelo.len(), 1, "x0={x0} y={y} tocam={tocam}");
            let (p0, p1) = pontas(&d, a);
            assert!(
                matches!(d.modelo[0].forma, Forma2D::Linha(_)),
                "tem de continuar LINE: {:?}",
                d.modelo[0].forma
            );
            assert!(
                (p0.0 - x0).abs() < 1e-6 && (p1.0 - (x0 + 100.0)).abs() < 1e-6,
                "{p0:?} {p1:?}"
            );
        }
    }
}

#[test]
fn b1_colineares_inclinadas_longe_da_origem_unem() {
    // Reta a 30 graus passando por (1000, 2000), com pedaços de magnitudes bem diferentes.
    let (c, s) = (30f64.to_radians().cos(), 30f64.to_radians().sin());
    let ponto = |t: f64| (1000.0 + t * c, 2000.0 + t * s);
    let mut d = Documento2D::novo();
    let (a0, a1) = (ponto(-3000.0), ponto(-2000.0));
    let (b0, b1) = (ponto(0.0), ponto(10.0));
    let (c0, c1) = (ponto(5000.0), ponto(4000.0)); // desenhada ao contrário
    let a = faz_linha(&mut d, a0.0, a0.1, a1.0, a1.1);
    let b = faz_linha(&mut d, b0.0, b0.1, b1.0, b1.1);
    let cc = faz_linha(&mut d, c0.0, c0.1, c1.0, c1.1);
    let ctx = ctx();
    let r = unir(&mut d, &[a, b, cc], &ctx);
    assert!(r.mudou, "{}", r.mensagem());
    assert_eq!(d.modelo.len(), 1);
    let (p0, p1) = pontas(&d, a);
    let esperado0 = ponto(-3000.0);
    let esperado1 = ponto(5000.0);
    assert!(
        (p0.0 - esperado0.0).abs() < 1e-6 && (p0.1 - esperado0.1).abs() < 1e-6,
        "{p0:?}"
    );
    assert!(
        (p1.0 - esperado1.0).abs() < 1e-6 && (p1.1 - esperado1.1).abs() < 1e-6,
        "{p1:?}"
    );
}

#[test]
fn b1_vertical_com_ruido_une_com_vertical_exata_nos_dois_sentidos() {
    // Vertical "quase" exata (dx = +-1e-13): o ângulo cai dos dois lados do corte em +-90 graus.
    for ruido in [1e-13, -1e-13] {
        for (x, escala) in [(0.0, 1.0), (500.0, 1.0), (0.0, 1.0e4)] {
            let mut d = Documento2D::novo();
            let a = faz_linha(&mut d, x, 100.0 * escala, x + ruido, 60.0 * escala);
            let b = faz_linha(&mut d, x, 0.0, x, 50.0 * escala);
            let ctx = ctx();
            let r = unir(&mut d, &[a, b], &ctx);
            assert!(r.mudou, "ruido={ruido} x={x}: {}", r.mensagem());
            assert_eq!(d.modelo.len(), 1);
        }
    }
}

#[test]
fn b1_horizontal_com_ruido_une_com_horizontal_exata_nos_dois_sentidos() {
    // O mesmo corte em 0 graus (a direção é normalizada para o semiplano).
    for ruido in [1e-13, -1e-13] {
        let mut d = Documento2D::novo();
        let a = faz_linha(&mut d, 0.0, 5.0, 40.0, 5.0 + ruido);
        let b = faz_linha(&mut d, 60.0, 5.0, 100.0, 5.0);
        let ctx = ctx();
        let r = unir(&mut d, &[a, b], &ctx);
        assert!(r.mudou, "ruido={ruido}: {}", r.mensagem());
        assert_eq!(d.modelo.len(), 1);
    }
}

#[test]
fn b1_paralelas_proximas_nao_sao_colineares() {
    // Duas horizontais a 0,01 mm uma da outra não são a mesma reta: não unem.
    let mut d = Documento2D::novo();
    let a = faz_linha(&mut d, 0.0, 3.0, 50.0, 3.0);
    let b = faz_linha(&mut d, 60.0, 3.01, 100.0, 3.01);
    let original = d.clone();
    let ctx = ctx();
    let r = unir(&mut d, &[a, b], &ctx);
    assert!(!r.mudou && d == original, "{}", r.mensagem());
}

#[test]
fn b1_muitas_retas_em_alturas_diferentes_unem_cada_uma_no_seu_y() {
    // 40 retas horizontais (y = 0, 7, 14, ...), cada uma com dois pedaços de pontas em
    // magnitudes diferentes. Cada reta vira uma linha só.
    let mut d = Documento2D::novo();
    let mut ids = Vec::new();
    for k in 0..40 {
        let y = k as f64 * 7.0 + 0.5;
        ids.push(faz_linha(&mut d, 0.0, y, 30.0, y));
        ids.push(faz_linha(&mut d, 5000.0, y, 40.0, y));
    }
    let ctx = ctx();
    let r = unir(&mut d, &ids, &ctx);
    assert!(r.mudou, "{}", r.mensagem());
    assert_eq!(d.modelo.len(), 40, "uma linha por reta");
    for e in &d.modelo {
        let Forma2D::Linha(l) = &e.forma else {
            panic!("{:?}", e.forma)
        };
        assert!(
            (l.inicio.x - 0.0).abs() < 1e-6 && (l.fim.x - 5000.0).abs() < 1e-6,
            "{l:?}"
        );
        assert_eq!(l.inicio.y, l.fim.y);
    }
}

// ---------------------------------------------------------------------------------------
// Revisão do PR 38, I6: unir arcos não depende da ordem da seleção.
// ---------------------------------------------------------------------------------------

#[test]
fn i6_dois_arcos_do_mesmo_circulo_viram_um_arco_nas_duas_ordens() {
    for invertida in [false, true] {
        let mut d = Documento2D::novo();
        let a = faz_arco(&mut d, 3.0, -2.0, 10.0, 0.0, 60.0);
        let b = faz_arco(&mut d, 3.0, -2.0, 10.0, 60.0, 120.0);
        let ctx = ctx();
        let sel = if invertida { [b, a] } else { [a, b] };
        let r = unir(&mut d, &sel, &ctx);
        assert!(r.mudou, "invertida={invertida}: {}", r.mensagem());
        assert_eq!(d.modelo.len(), 1);
        match &d.modelo[0].forma {
            Forma2D::Arco(x) => {
                assert!(
                    perto(x.angulo_inicio, 0.0) && perto(x.angulo_fim, 120.0),
                    "invertida={invertida}: {x:?}"
                );
                assert!(perto(x.raio, 10.0) && perto(x.centro.x, 3.0) && perto(x.centro.y, -2.0));
            }
            o => panic!("invertida={invertida}: {o:?}"),
        }
    }
}

#[test]
fn i6_tres_arcos_em_qualquer_ordem_e_dois_semicirculos_viram_arco_e_circulo() {
    let ordens: [[usize; 3]; 6] = [
        [0, 1, 2],
        [0, 2, 1],
        [1, 0, 2],
        [1, 2, 0],
        [2, 0, 1],
        [2, 1, 0],
    ];
    for ordem in ordens {
        let mut d = Documento2D::novo();
        let ids = [
            faz_arco(&mut d, 0.0, 0.0, 5.0, 10.0, 50.0),
            faz_arco(&mut d, 0.0, 0.0, 5.0, 50.0, 90.0),
            faz_arco(&mut d, 0.0, 0.0, 5.0, 90.0, 200.0),
        ];
        let sel: Vec<_> = ordem.iter().map(|k| ids[*k]).collect();
        let ctx = ctx();
        let r = unir(&mut d, &sel, &ctx);
        assert!(r.mudou, "{ordem:?}: {}", r.mensagem());
        match &d.modelo[0].forma {
            Forma2D::Arco(x) => assert!(
                perto(x.angulo_inicio, 10.0) && perto(x.angulo_fim, 200.0),
                "{ordem:?}: {x:?}"
            ),
            o => panic!("{ordem:?}: {o:?}"),
        }
    }
    for invertida in [false, true] {
        let mut d = Documento2D::novo();
        let a = faz_arco(&mut d, 5.0, 5.0, 10.0, 0.0, 180.0);
        let b = faz_arco(&mut d, 5.0, 5.0, 10.0, 180.0, 360.0);
        let ctx = ctx();
        let sel = if invertida { [b, a] } else { [a, b] };
        assert!(unir(&mut d, &sel, &ctx).mudou);
        assert!(
            matches!(&d.modelo[0].forma, Forma2D::Circulo(c) if perto(c.raio, 10.0)),
            "invertida={invertida}: {:?}",
            d.modelo[0].forma
        );
    }
}

// ---------------------------------------------------------------------------------------
// Revisão do PR 38, I9: E4, E5 e E7 só passavam por coincidência (y = 0, ordem a, b). Os testes
// abaixo falham se a lógica estiver errada: outras alturas, ordem invertida, sentido contrário,
// e os controles negativos (o que NÃO deve virar linha nem arco).
// ---------------------------------------------------------------------------------------

#[test]
fn i9_e4_e_e5_em_varias_alturas_ordens_e_sentidos() {
    // Cada caso: (y, folga). Seleção em quatro ordens/sentidos; o resultado é sempre uma LINE do
    // menor ao maior x, com o Id do primeiro da seleção.
    for &y in &[0.0, 3.0, -250.0, 1200.0, 4.0e4] {
        for &folga in &[0.0, 10.0] {
            for variante in 0..4 {
                let mut d = Documento2D::novo();
                let (a0, a1, b0, b1) = (0.0, 50.0, 50.0 + folga, 100.0 + folga);
                let (a, b) = match variante {
                    0 => (
                        faz_linha(&mut d, a0, y, a1, y),
                        faz_linha(&mut d, b0, y, b1, y),
                    ),
                    // Segunda desenhada ao contrário.
                    1 => (
                        faz_linha(&mut d, a0, y, a1, y),
                        faz_linha(&mut d, b1, y, b0, y),
                    ),
                    // Primeira desenhada ao contrário.
                    2 => (
                        faz_linha(&mut d, a1, y, a0, y),
                        faz_linha(&mut d, b0, y, b1, y),
                    ),
                    // As duas ao contrário.
                    _ => (
                        faz_linha(&mut d, a1, y, a0, y),
                        faz_linha(&mut d, b1, y, b0, y),
                    ),
                };
                for sel in [[a, b], [b, a]] {
                    let mut dd = d.clone();
                    let ctx = ctx();
                    let r = unir(&mut dd, &sel, &ctx);
                    let rotulo = format!(
                        "y={y} folga={folga} variante={variante} sel0={:?}",
                        sel[0] == a
                    );
                    assert!(r.mudou, "{rotulo}: {}", r.mensagem());
                    assert_eq!(dd.modelo.len(), 1, "{rotulo}");
                    assert_eq!(
                        dd.modelo[0].id, sel[0],
                        "{rotulo}: o primeiro da seleção guarda o Id"
                    );
                    let Forma2D::Linha(l) = &dd.modelo[0].forma else {
                        panic!("{rotulo}: virou {:?}", dd.modelo[0].forma);
                    };
                    let (mn, mx) = (l.inicio.x.min(l.fim.x), l.inicio.x.max(l.fim.x));
                    assert!(
                        perto(mn, 0.0)
                            && perto(mx, 100.0 + folga)
                            && perto(l.inicio.y, y)
                            && perto(l.fim.y, y),
                        "{rotulo}: {l:?}"
                    );
                }
            }
        }
    }
}

#[test]
fn i9_controles_negativos_do_e4_e_e5() {
    let ctx = ctx();
    // Se tocam mas não são colineares: viram polilinha, nunca uma LINE reta.
    let mut d = Documento2D::novo();
    let a = faz_linha(&mut d, 0.0, 5.0, 50.0, 5.0);
    let b = faz_linha(&mut d, 50.0, 5.0, 80.0, 35.0);
    assert!(unir(&mut d, &[a, b], &ctx).mudou);
    assert!(
        matches!(&d.modelo[0].forma, Forma2D::Polilinha(pl) if pl.vertices.len() == 3),
        "{:?}",
        d.modelo[0].forma
    );
    // Colineares só em direção (paralelas deslocadas) com folga: nada se une.
    let mut d = Documento2D::novo();
    let a = faz_linha(&mut d, 0.0, 5.0, 50.0, 5.0);
    let b = faz_linha(&mut d, 60.0, 5.5, 100.0, 5.5);
    let original = d.clone();
    let r = unir(&mut d, &[a, b], &ctx);
    assert!(!r.mudou && d == original, "{}", r.mensagem());
    // Mesma reta com ângulo quase igual mas que se afasta (0,5 mm em 100): não é colinear.
    let mut d = Documento2D::novo();
    let a = faz_linha(&mut d, 0.0, 5.0, 50.0, 5.0);
    let b = faz_linha(&mut d, 60.0, 5.3, 160.0, 5.8);
    let original = d.clone();
    assert!(!unir(&mut d, &[a, b], &ctx).mudou && d == original);
}

#[test]
fn i9_e7_confere_centro_raio_ids_e_os_controles_negativos() {
    let ctx = ctx();
    // Dois arcos seguidos do mesmo círculo: um arco com o centro e o raio certos e o Id do primeiro.
    for invertida in [false, true] {
        let mut d = Documento2D::novo();
        let a = faz_arco(&mut d, 7.0, -3.0, 12.0, 20.0, 80.0);
        let b = faz_arco(&mut d, 7.0, -3.0, 12.0, 80.0, 170.0);
        let sel = if invertida { [b, a] } else { [a, b] };
        assert!(unir(&mut d, &sel, &ctx).mudou);
        assert_eq!(d.modelo.len(), 1);
        assert_eq!(d.modelo[0].id, sel[0]);
        let Forma2D::Arco(x) = &d.modelo[0].forma else {
            panic!("{:?}", d.modelo[0].forma)
        };
        assert!(perto(x.centro.x, 7.0) && perto(x.centro.y, -3.0) && perto(x.raio, 12.0));
        assert!(
            perto(x.angulo_inicio, 20.0) && perto(x.angulo_fim, 170.0),
            "{x:?}"
        );
    }
    // Arcos que se tocam mas são de círculos diferentes: viram polilinha, não um arco.
    let mut d = Documento2D::novo();
    let a = faz_arco(&mut d, 0.0, 0.0, 10.0, 0.0, 90.0);
    // Começa em (0,10), onde o primeiro termina, mas de outro centro e outro raio.
    let b = faz_arco(&mut d, 0.0, 15.0, 5.0, 270.0, 360.0);
    let r = unir(&mut d, &[a, b], &ctx);
    assert!(r.mudou, "{}", r.mensagem());
    assert!(
        matches!(d.modelo[0].forma, Forma2D::Polilinha(_)),
        "{:?}",
        d.modelo[0].forma
    );
    // Arcos do mesmo círculo mas de sentidos opostos de uma volta que passa de 360: não é arco.
    let mut d = Documento2D::novo();
    let a = faz_arco(&mut d, 0.0, 0.0, 10.0, 0.0, 200.0);
    let b = faz_arco(&mut d, 0.0, 0.0, 10.0, 200.0, 40.0);
    assert!(unir(&mut d, &[a, b], &ctx).mudou);
    assert!(
        !matches!(&d.modelo[0].forma, Forma2D::Arco(_)),
        "uma volta e meia não é um arco: {:?}",
        d.modelo[0].forma
    );
}
