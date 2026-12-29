//! Explodir (etapa 5B): caso E15, inserção, cota, hachura e recusas.

mod comum;

use cad2d::comandos::MotivoDeComando;
use cad2d::comandos::explodir::explodir;
use cad2d::documento::{
    Bloco, Camada, Documento2D, Entidade2D, Forma2D, Hachura, Insercao, Linha, Vetor3D,
};
use cad2d::edicao::Recusa;
use comum::comandos::*;
use comum::edicao::igual;

fn comprimento(e: &Entidade2D) -> f64 {
    match &e.forma {
        Forma2D::Linha(l) => (l.fim.x - l.inicio.x).hypot(l.fim.y - l.inicio.y),
        Forma2D::Arco(a) => {
            let v = (a.angulo_fim - a.angulo_inicio)
                .rem_euclid(360.0)
                .to_radians();
            a.raio * v
        }
        o => panic!("{o:?}"),
    }
}

#[test]
fn caso_e15_explodir_polilinha_de_3_segmentos_2_retos_e_1_arco() {
    let mut d = Documento2D::novo();
    // (0,0) -> (100,0) reto; (100,0) -> (100,100) em semicírculo (bojo 1, anti-horário); depois
    // (100,100) -> (0,100) reto.
    let pl = faz_poli(
        &mut d,
        &[
            (0.0, 0.0, 0.0),
            (100.0, 0.0, 1.0),
            (100.0, 100.0, 0.0),
            (0.0, 100.0, 0.0),
        ],
        false,
    );
    let esperado = 100.0 + std::f64::consts::PI * 50.0 + 100.0;
    let ctx = ctx();
    let r = explodir(&mut d, &[pl], &ctx);
    assert!(r.mudou, "{}", r.mensagem());
    let linhas_n = d
        .modelo
        .iter()
        .filter(|e| matches!(e.forma, Forma2D::Linha(_)))
        .count();
    let arcos_n = d
        .modelo
        .iter()
        .filter(|e| matches!(e.forma, Forma2D::Arco(_)))
        .count();
    assert_eq!(
        (linhas_n, arcos_n),
        (2, 1),
        "{:?}",
        d.modelo.iter().map(|e| &e.forma).collect::<Vec<_>>()
    );
    let soma: f64 = d.modelo.iter().map(comprimento).sum();
    assert!((soma - esperado).abs() < 1e-6, "{soma} vs {esperado}");
    // Na mesma ordem, no lugar do original.
    assert!(matches!(d.modelo[0].forma, Forma2D::Linha(_)));
    assert!(matches!(d.modelo[1].forma, Forma2D::Arco(_)));
}

#[test]
fn polilinha_fechada_e_arco_horario() {
    let mut d = Documento2D::novo();
    let pl = faz_poli(
        &mut d,
        &[
            (0.0, 0.0, 0.0),
            (100.0, 0.0, 0.0),
            (100.0, 100.0, -0.4142135623730951),
            (0.0, 100.0, 0.0),
        ],
        true,
    );
    let ctx = ctx();
    let r = explodir(&mut d, &[pl], &ctx);
    assert!(r.mudou, "{}", r.mensagem());
    assert_eq!(d.modelo.len(), 4);
    assert_eq!(
        d.modelo
            .iter()
            .filter(|e| matches!(e.forma, Forma2D::Arco(_)))
            .count(),
        1
    );
    // Três lados retos de 100 e um arco horário de 90 graus com corda 100.
    let r_arco = 100.0 / (2.0 * (std::f64::consts::FRAC_PI_4).sin());
    let esperado = 300.0 + r_arco * std::f64::consts::FRAC_PI_2;
    let soma: f64 = d.modelo.iter().map(comprimento).sum();
    assert!((soma - esperado).abs() < 1e-6, "{soma} vs {esperado}");
}

fn bloco_de_teste(d: &mut Documento2D) {
    let mut b = Bloco::novo("MOD");
    let mut l = Entidade2D::nova(Forma2D::Linha(Linha {
        inicio: Vetor3D::novo(0.0, 0.0, 0.0),
        fim: Vetor3D::novo(10.0, 0.0, 0.0),
    }));
    l.comuns.camada = "0".into();
    b.entidades.push(l);
    b.entidades.push(Entidade2D::nova(Forma2D::Circulo(
        cad2d::documento::Circulo {
            centro: Vetor3D::novo(10.0, 0.0, 0.0),
            raio: 1.0,
        },
    )));
    d.blocos.push(b);
}

#[test]
fn insercao_vira_as_entidades_do_bloco_transformadas() {
    let mut d = Documento2D::novo();
    d.camadas.push(Camada::nova("PORTAS"));
    bloco_de_teste(&mut d);
    let mut ins = Entidade2D::nova(Forma2D::Insercao(Insercao {
        nome_bloco: "MOD".into(),
        posicao: Vetor3D::novo(100.0, 50.0, 0.0),
        escala: Vetor3D::novo(2.0, 2.0, 2.0),
        rotacao: 90.0,
        atributos: vec![],
    }));
    ins.comuns.camada = "PORTAS".into();
    let id = ins.id;
    d.modelo.push(ins);
    let ctx = ctx();
    let r = explodir(&mut d, &[id], &ctx);
    assert!(r.mudou, "{}", r.mensagem());
    assert_eq!(d.modelo.len(), 2);
    match &d.modelo[0].forma {
        Forma2D::Linha(l) => {
            assert!(perto(l.inicio.x, 100.0) && perto(l.inicio.y, 50.0), "{l:?}");
            assert!(perto(l.fim.x, 100.0) && perto(l.fim.y, 70.0), "{l:?}");
        }
        o => panic!("{o:?}"),
    }
    assert_eq!(
        d.modelo[0].comuns.camada, "PORTAS",
        "a camada 0 vira a da inserção"
    );
    match &d.modelo[1].forma {
        Forma2D::Circulo(c) => assert!(perto(c.raio, 2.0) && perto(c.centro.y, 70.0)),
        o => panic!("{o:?}"),
    }
    assert!(d.modelo.iter().all(|e| e.id != id));
}

#[test]
fn insercao_com_escala_nao_uniforme_ou_espelhada_nao_explode() {
    let mut d = Documento2D::novo();
    bloco_de_teste(&mut d);
    let mut ids = vec![];
    for esc in [(2.0, 1.0), (1.0, -1.0)] {
        let e = Entidade2D::nova(Forma2D::Insercao(Insercao {
            nome_bloco: "MOD".into(),
            posicao: Vetor3D::novo(0.0, 0.0, 0.0),
            escala: Vetor3D::novo(esc.0, esc.1, 1.0),
            rotacao: 0.0,
            atributos: vec![],
        }));
        ids.push(e.id);
        d.modelo.push(e);
    }
    let original = d.clone();
    let ctx = ctx();
    for id in ids {
        let r = explodir(&mut d, &[id], &ctx);
        assert!(
            matches!(
                r.recusa,
                Some(Recusa::Comando(MotivoDeComando::NadaParaExplodir { .. }))
            ),
            "{:?}",
            r.recusa
        );
        assert!(d == original);
    }
}

#[test]
fn cota_explode_nas_entidades_do_desenho_dela() {
    let mut d = Documento2D::novo();
    let l = faz_linha(&mut d, 0.0, 0.0, 100.0, 0.0);
    let ctx = ctx();
    let r = cad2d::comandos::desenho::cota_alinhada(
        &mut d,
        cad2d::comandos::desenho::PontoDaCota {
            ponto: p(0.0, 0.0),
            entidade: Some(l),
            objeto: None,
        },
        cad2d::comandos::desenho::PontoDaCota {
            ponto: p(100.0, 0.0),
            entidade: Some(l),
            objeto: None,
        },
        p(50.0, 20.0),
        "Standard",
        &ctx,
    );
    let cota = r.ids_afetados[0];
    let n_bloco = match &entidade(&d, cota).forma {
        Forma2D::Cota(c) => d.bloco(&c.nome_bloco).expect("bloco").entidades.len(),
        o => panic!("{o:?}"),
    };
    assert!(n_bloco > 0);
    let antes = d.modelo.len();
    let r = explodir(&mut d, &[cota], &ctx);
    assert!(r.mudou, "{}", r.mensagem());
    assert_eq!(d.modelo.len(), antes - 1 + n_bloco);
    assert!(
        d.modelo
            .iter()
            .all(|e| !matches!(e.forma, Forma2D::Cota(_)))
    );
}

/// M15 (revisão do PR 38): as partes da cota explodida com cor PorBloco herdam a cor da cota.
#[test]
fn cota_explodida_herda_a_cor_da_cota_nas_partes_porbloco() {
    let mut d = Documento2D::novo();
    let l = faz_linha(&mut d, 0.0, 0.0, 100.0, 0.0);
    let ctx = ctx();
    let r = cad2d::comandos::desenho::cota_alinhada(
        &mut d,
        cad2d::comandos::desenho::PontoDaCota {
            ponto: p(0.0, 0.0),
            entidade: Some(l),
            objeto: None,
        },
        cad2d::comandos::desenho::PontoDaCota {
            ponto: p(100.0, 0.0),
            entidade: Some(l),
            objeto: None,
        },
        p(50.0, 20.0),
        "Standard",
        &ctx,
    );
    let cota = r.ids_afetados[0];
    let nome = match &entidade(&d, cota).forma {
        Forma2D::Cota(c) => c.nome_bloco.clone(),
        o => panic!("{o:?}"),
    };
    // A cota é vermelha (ACI 1); as partes dela estão PorBloco (0), exceto uma azul (ACI 5).
    for e in &mut d.bloco_mut(&nome).expect("bloco").entidades {
        e.comuns.cor = 0;
    }
    d.bloco_mut(&nome).unwrap().entidades[0].comuns.cor = 5;
    d.modelo
        .iter_mut()
        .find(|e| e.id == cota)
        .expect("cota")
        .comuns
        .cor = 1;
    assert!(explodir(&mut d, &[cota], &ctx).mudou);
    let partes: Vec<_> = d
        .modelo
        .iter()
        .filter(|e| e.id != l)
        .map(|e| e.comuns.cor)
        .collect();
    assert!(partes.len() >= 2);
    assert_eq!(partes[0], 5, "a cor explícita fica");
    assert!(
        partes[1..].iter().all(|c| *c == 1),
        "PorBloco herda a da cota: {partes:?}"
    );
}

#[test]
fn hachura_linha_e_camada_travada_nao_explodem_e_desfaz_em_um_passo() {
    let mut d = Documento2D::novo();
    d.camadas.push(Camada::nova("T"));
    d.camada_mut("T").unwrap().travada = true;
    let h = Entidade2D::nova(Forma2D::Hachura(Hachura::default()));
    let hid = h.id;
    d.modelo.push(h);
    let l = faz_linha(&mut d, 0.0, 0.0, 1.0, 0.0);
    let pl = faz_poli(
        &mut d,
        &[(0.0, 5.0, 0.0), (5.0, 5.0, 0.0), (5.0, 9.0, 0.0)],
        false,
    );
    d.modelo[2].comuns.camada = "T".into();
    let original = d.clone();
    let ctx = ctx();
    let r = explodir(&mut d, &[hid, l], &ctx);
    assert!(
        matches!(
            r.recusa,
            Some(Recusa::Comando(MotivoDeComando::NadaParaExplodir { .. }))
        ),
        "{:?}",
        r.recusa
    );
    let r = explodir(&mut d, &[pl], &ctx);
    assert!(matches!(r.recusa, Some(Recusa::CamadaTravada { .. })));
    assert!(d == original);
    // Misturado: o que explode, explode, e o resto vira aviso.
    let mut e = Documento2D::novo();
    let pl2 = faz_poli(
        &mut e,
        &[(0.0, 0.0, 0.0), (5.0, 0.0, 0.0), (5.0, 5.0, 0.0)],
        false,
    );
    let l2 = faz_linha(&mut e, 0.0, 0.0, 1.0, 0.0);
    let base = e.clone();
    let mut cena = Cena::nova(e);
    let r = cena.editar("Explodir", |dd| explodir(dd, &[pl2, l2], &ctx));
    assert!(r.mudou, "{}", r.mensagem());
    assert!(r.mensagem().contains("não se explode"), "{}", r.mensagem());
    assert!(cena.desfazer());
    igual("explodir+desfazer", cena.doc(), &base);
    assert!(!cena.desfazer());
    assert!(!explodir(&mut d, &[], &ctx).mudou);
}
