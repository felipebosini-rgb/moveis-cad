//! Comandos de desenho (etapa 5B): linha, polilinha, círculo, arco, retângulo, texto, MTEXT,
//! ponto, cota ligada e hachura. Cada um é um passo de desfazer; a recusa deixa o documento igual.

mod comum;

use cad2d::comandos::MotivoDeComando;
use cad2d::comandos::desenho::*;
use cad2d::documento::{Camada, Documento2D, Forma2D};
use cad2d::edicao::Recusa;
use comum::comandos::*;
use comum::edicao::igual;

fn ultima(d: &Documento2D) -> &cad2d::documento::Entidade2D {
    d.modelo.last().expect("há entidade")
}

#[test]
fn linha_nasce_na_camada_atual_e_desfaz_em_um_passo() {
    let mut d = Documento2D::novo();
    d.camadas.push(Camada::nova("PAREDE"));
    d.camada_atual = Some("PAREDE".into());
    let antes = d.clone();
    let mut c = Cena::nova(d);
    let ctx = ctx();
    let r = c.editar("linha", |d| linha(d, p(0.0, 0.0), p(100.0, 0.0), &ctx));
    assert!(r.mudou, "{}", r.mensagem());
    assert_eq!(c.doc().modelo.len(), 1);
    assert_eq!(ultima(c.doc()).comuns.camada, "PAREDE");
    assert_eq!(r.ids_afetados, vec![ultima(c.doc()).id]);
    assert!(c.desfazer());
    igual("depois do desfazer", c.doc(), &antes);
    assert!(c.refazer());
    assert_eq!(c.doc().modelo.len(), 1);
}

#[test]
fn recusas_deixam_o_documento_igual() {
    let ctx = ctx();
    let mut d = Documento2D::novo();
    let antes = d.clone();
    let casos: Vec<(&str, cad2d::edicao::ResultadoEdicao)> = vec![
        ("nan", linha(&mut d, p(f64::NAN, 0.0), p(1.0, 0.0), &ctx)),
        (
            "inf",
            linha(&mut d, p(0.0, 0.0), p(f64::INFINITY, 0.0), &ctx),
        ),
        ("zero", linha(&mut d, p(1.0, 1.0), p(1.0, 1.0), &ctx)),
        ("raio0", circulo_centro_raio(&mut d, p(0.0, 0.0), 0.0, &ctx)),
        (
            "raio-",
            circulo_centro_raio(&mut d, p(0.0, 0.0), -3.0, &ctx),
        ),
        (
            "3p alinhados",
            circulo_3p(&mut d, p(0.0, 0.0), p(1.0, 1.0), p(2.0, 2.0), &ctx),
        ),
        (
            "arco alinhado",
            arco_3p(&mut d, p(0.0, 0.0), p(1.0, 0.0), p(2.0, 0.0), &ctx),
        ),
        (
            "poli 1",
            polilinha(&mut d, &[(p(0.0, 0.0), 0.0)], false, &ctx),
        ),
        (
            "poli bojo",
            polilinha(
                &mut d,
                &[(p(0.0, 0.0), 1e300), (p(1.0, 0.0), 0.0)],
                false,
                &ctx,
            ),
        ),
        (
            "rect zero",
            retangulo(&mut d, p(0.0, 0.0), p(0.0, 5.0), 0.0, &ctx),
        ),
        (
            "rect raio grande",
            retangulo(&mut d, p(0.0, 0.0), p(10.0, 4.0), 3.0, &ctx),
        ),
        (
            "texto vazio",
            texto(&mut d, p(0.0, 0.0), 2.5, 0.0, "  ", &ctx),
        ),
        (
            "texto altura",
            texto(&mut d, p(0.0, 0.0), 0.0, 0.0, "A", &ctx),
        ),
        ("ponto nan", ponto(&mut d, p(f64::NAN, 0.0), &ctx)),
    ];
    for (nome, r) in casos {
        assert!(!r.mudou, "{nome} não devia mudar");
        assert!(r.recusa.is_some(), "{nome} sem recusa");
        assert!(!r.mensagem().is_empty());
    }
    assert!(d == antes, "o documento mudou numa recusa");
}

#[test]
fn camada_atual_congelada_recusa_e_desligada_avisa() {
    let ctx = ctx();
    let mut d = Documento2D::novo();
    d.camadas.push(Camada::nova("A"));
    d.camada_atual = Some("A".into());
    d.camada_mut("A").unwrap().congelada = true;
    let antes = d.clone();
    let r = linha(&mut d, p(0.0, 0.0), p(1.0, 0.0), &ctx);
    assert!(!r.mudou);
    assert!(matches!(
        r.recusa,
        Some(Recusa::Comando(MotivoDeComando::CamadaAtualNaoServe { .. }))
    ));
    assert!(d == antes);
    d.camada_mut("A").unwrap().congelada = false;
    d.camada_mut("A").unwrap().ligada = false;
    let r = linha(&mut d, p(0.0, 0.0), p(1.0, 0.0), &ctx);
    assert!(r.mudou);
    assert!(r.mensagem().contains("desligada"));
}

#[test]
fn polilinha_com_bojo_fechada_e_aberta() {
    let ctx = ctx();
    let mut d = Documento2D::novo();
    let v = [
        (p(0.0, 0.0), 0.0),
        (p(10.0, 0.0), 0.5),
        (p(10.0, 10.0), 0.0),
    ];
    assert!(polilinha(&mut d, &v, true, &ctx).mudou);
    assert!(polilinha(&mut d, &v, false, &ctx).mudou);
    let Forma2D::Polilinha(a) = &d.modelo[0].forma else {
        panic!()
    };
    let Forma2D::Polilinha(b) = &d.modelo[1].forma else {
        panic!()
    };
    assert!(a.fechada && !b.fechada);
    assert_eq!(a.vertices[1].bojo, 0.5);
}

#[test]
fn circulos_por_centro_2p_e_3p() {
    let ctx = ctx();
    let mut d = Documento2D::novo();
    assert!(circulo_centro_raio(&mut d, p(5.0, 5.0), 3.0, &ctx).mudou);
    assert!(circulo_2p(&mut d, p(0.0, 0.0), p(10.0, 0.0), &ctx).mudou);
    assert!(circulo_3p(&mut d, p(10.0, 0.0), p(0.0, 10.0), p(-10.0, 0.0), &ctx).mudou);
    let Forma2D::Circulo(b) = &d.modelo[1].forma else {
        panic!()
    };
    assert!(perto(b.centro.x, 5.0) && perto(b.raio, 5.0));
    let Forma2D::Circulo(c) = &d.modelo[2].forma else {
        panic!()
    };
    assert!(perto(c.centro.x, 0.0) && perto(c.centro.y, 0.0) && perto(c.raio, 10.0));
}

#[test]
fn arcos_por_3_pontos_e_centro_inicio_fim() {
    let ctx = ctx();
    let mut d = Documento2D::novo();
    assert!(arco_3p(&mut d, p(10.0, 0.0), p(0.0, 10.0), p(-10.0, 0.0), &ctx).mudou);
    let Forma2D::Arco(a) = &d.modelo[0].forma else {
        panic!()
    };
    assert!(perto(a.raio, 10.0) && perto(a.angulo_inicio, 0.0) && perto(a.angulo_fim, 180.0));
    assert!(arco_centro_inicio_fim(&mut d, p(0.0, 0.0), p(10.0, 0.0), p(0.0, 5.0), &ctx).mudou);
    let Forma2D::Arco(a) = &d.modelo[1].forma else {
        panic!()
    };
    assert!(perto(a.raio, 10.0) && perto(a.angulo_inicio, 0.0) && perto(a.angulo_fim, 90.0));
    // Fim na mesma direção do início: não existe.
    let r = arco_centro_inicio_fim(&mut d, p(0.0, 0.0), p(10.0, 0.0), p(5.0, 0.0), &ctx);
    assert!(!r.mudou);
}

#[test]
fn retangulo_simples_e_com_canto_concordado() {
    let ctx = ctx();
    let mut d = Documento2D::novo();
    assert!(retangulo(&mut d, p(10.0, 10.0), p(0.0, 0.0), 0.0, &ctx).mudou);
    let Forma2D::Polilinha(a) = &d.modelo[0].forma else {
        panic!()
    };
    assert!(a.fechada && a.vertices.len() == 4);
    assert!(retangulo(&mut d, p(0.0, 0.0), p(20.0, 10.0), 3.0, &ctx).mudou);
    let Forma2D::Polilinha(b) = &d.modelo[1].forma else {
        panic!()
    };
    assert!(b.fechada && b.vertices.len() == 8);
    assert_eq!(b.vertices.iter().filter(|v| v.bojo != 0.0).count(), 4);
    // Raio igual à metade do menor lado: os trechos retos curtos somem (sem vértice repetido).
    assert!(retangulo(&mut d, p(0.0, 0.0), p(20.0, 10.0), 5.0, &ctx).mudou);
    let Forma2D::Polilinha(c) = &d.modelo[2].forma else {
        panic!()
    };
    for (i, v) in c.vertices.iter().enumerate() {
        let w = &c.vertices[(i + 1) % c.vertices.len()];
        assert!((v.x - w.x).hypot(v.y - w.y) > 1e-9, "vértice repetido");
    }
}

#[test]
fn texto_mtexto_e_ponto() {
    let ctx = ctx();
    let mut d = Documento2D::novo();
    assert!(texto(&mut d, p(1.0, 2.0), 2.5, 380.0, "ABC", &ctx).mudou);
    let Forma2D::Texto(t) = &d.modelo[0].forma else {
        panic!()
    };
    assert_eq!(t.valor, "ABC");
    assert!(perto(t.rotacao, 20.0));
    assert!(texto_multilinha(&mut d, p(0.0, 0.0), 3.0, 50.0, "linha 1\nlinha 2", &ctx).mudou);
    let Forma2D::TextoMultilinha(m) = &d.modelo[1].forma else {
        panic!()
    };
    assert_eq!(m.valor, "linha 1\\Plinha 2");
    assert!(ponto(&mut d, p(3.0, 4.0), &ctx).mudou);
    assert!(matches!(d.modelo[2].forma, Forma2D::Ponto(_)));
}

#[test]
fn cota_linear_e_alinhada_ligadas_a_captura() {
    let ctx = ctx();
    let mut d = Documento2D::novo();
    let l = faz_linha(&mut d, 0.0, 0.0, 100.0, 0.0);
    let mut c = Cena::nova(d);
    let r = c.editar("cota", |d| {
        cota_alinhada(
            d,
            PontoDaCota {
                ponto: p(0.0, 0.0),
                entidade: Some(l),
                objeto: None,
            },
            PontoDaCota {
                ponto: p(100.0, 0.0),
                entidade: Some(l),
                objeto: None,
            },
            p(50.0, 20.0),
            "Standard",
            &ctx,
        )
    });
    assert!(r.mudou, "{}", r.mensagem());
    let id = r.ids_afetados[0];
    let cota = cota_do(c.doc(), id);
    assert_eq!(cota.ligacoes[0].entidade, Some(l));
    assert_eq!(cota.ligacoes[1].entidade, Some(l));
    assert!(perto(cota.medida, 100.0));
    assert!(!cota.nome_bloco.is_empty());
    // Um passo só: desfazer volta a linha sozinha (e o bloco *D some).
    assert!(c.desfazer());
    assert_eq!(c.doc().modelo.len(), 1);
    assert!(c.doc().blocos.iter().all(|b| !b.nome.starts_with("*D")));
    // Linear vertical, sem a entidade da captura: pela regra da posição.
    let r = c.editar("cota", |d| {
        cota_linear(
            d,
            PontoDaCota::solto(p(0.0, 0.0)),
            PontoDaCota::solto(p(100.0, 0.0)),
            p(50.0, -20.0),
            0.0,
            "Standard",
            &ctx,
        )
    });
    assert!(r.mudou, "{}", r.mensagem());
    let cota = cota_do(c.doc(), r.ids_afetados[0]);
    assert_eq!(cota.ligacoes[0].entidade, Some(l));
    // Recusas: pontos iguais, estilo inexistente.
    let antes = c.doc().clone();
    let r = c.editar("cota", |d| {
        cota_linear(
            d,
            PontoDaCota::solto(p(1.0, 1.0)),
            PontoDaCota::solto(p(1.0, 1.0)),
            p(0.0, 0.0),
            0.0,
            "Standard",
            &ctx,
        )
    });
    assert!(!r.mudou);
    let r = c.editar("cota", |d| {
        cota_linear(
            d,
            PontoDaCota::solto(p(0.0, 1.0)),
            PontoDaCota::solto(p(5.0, 1.0)),
            p(0.0, 0.0),
            0.0,
            "NaoExiste",
            &ctx,
        )
    });
    assert!(!r.mudou);
    igual("recusas da cota", c.doc(), &antes);
}

#[test]
fn hachura_por_contorno_e_padroes() {
    let ctx = ctx();
    let mut d = Documento2D::novo();
    let quadro = faz_poli(
        &mut d,
        &[
            (0.0, 0.0, 0.0),
            (50.0, 0.0, 0.0),
            (50.0, 50.0, 0.0),
            (0.0, 50.0, 0.0),
        ],
        true,
    );
    let furo = faz_circulo(&mut d, 25.0, 25.0, 5.0);
    let aberta = faz_poli(
        &mut d,
        &[(0.0, 0.0, 0.0), (5.0, 0.0, 0.0), (5.0, 5.0, 0.0)],
        false,
    );
    let l = faz_linha(&mut d, 0.0, 0.0, 1.0, 1.0);
    let mut c = Cena::nova(d);
    for padrao in [
        PadraoDeHachura::Solido,
        PadraoDeHachura::Usuario {
            angulo: 30.0,
            espacamento: 4.0,
            dupla: true,
        },
        PadraoDeHachura::Ansi31 { escala: 2.0 },
        PadraoDeHachura::Ansi37 { escala: 1.0 },
    ] {
        let r = c.editar("hachura", |d| hachura(d, &[quadro, furo], padrao, &ctx));
        assert!(r.mudou, "{padrao:?}: {}", r.mensagem());
        let Forma2D::Hachura(h) = &ultima(c.doc()).forma else {
            panic!()
        };
        assert_eq!(h.contornos.len(), 2);
        assert_eq!(h.solida, matches!(padrao, PadraoDeHachura::Solido));
        assert!(!h.associativa);
    }
    let Forma2D::Hachura(h) = &ultima(c.doc()).forma else {
        panic!()
    };
    assert_eq!(h.nome_padrao, "ANSI37");
    assert_eq!(h.linhas.len(), 2);
    let antes = c.doc().clone();
    for (nome, ids) in [
        ("aberta", vec![aberta]),
        ("linha", vec![l]),
        ("vazio", vec![]),
    ] {
        let r = c.editar("hachura", |d| {
            hachura(d, &ids, PadraoDeHachura::Solido, &ctx)
        });
        assert!(!r.mudou, "{nome}");
    }
    let r = c.editar("hachura", |d| {
        hachura(
            d,
            &[quadro],
            PadraoDeHachura::Usuario {
                angulo: 0.0,
                espacamento: 0.0,
                dupla: false,
            },
            &ctx,
        )
    });
    assert!(!r.mudou);
    igual("hachura recusada", c.doc(), &antes);
}
