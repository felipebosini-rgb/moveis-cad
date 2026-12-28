use super::*;
use modelo::{Fase, Nivel, PerfilPilar};

/// Os vértices do objeto no plano `(x, y)`.
fn xy_da_malha(o: &ObjetoVista) -> Vec<[f64; 2]> {
    (0..o.malha.triangulos.len())
        .flat_map(|ti| o.malha.vertices_do_triangulo(ti))
        .map(|v| [v[0], v[1]])
        .collect()
}

/// Os cantos do 3D e os da planta são os mesmos, com 1 mm de tolerância nos dois sentidos.
fn confere_cantos(xy: &[[f64; 2]], cantos: &[PontoPlanta]) {
    let perto = |a: [f64; 2], b: PontoPlanta| (a[0] - b.x).hypot(a[1] - b.y) < 1.0;
    for c in cantos {
        assert!(
            xy.iter().any(|p| perto(*p, *c)),
            "falta o canto {c:?} no 3D"
        );
    }
    for p in xy {
        assert!(
            cantos.iter().any(|c| perto(*p, *c)),
            "vértice {p:?} fora da planta"
        );
    }
}

fn projeto_com_nivel() -> (Projeto, Id<Nivel>) {
    let mut projeto = Projeto::novo("Teste");
    let (nivel, _) = projeto
        .transacao("Nível", |tx| {
            Ok(tx.inserir(Nivel {
                nome: "Térreo".into(),
                elevacao: 0.0,
                pe_direito: 2800.0,
                ordem: 0,
                etiquetas: vec![],
            }))
        })
        .expect("nível");
    (projeto, nivel)
}

fn viga(nivel: Id<Nivel>, inicio: (f64, f64), fim: (f64, f64)) -> Viga {
    Viga {
        nome: "Viga".into(),
        nivel,
        ambiente: None,
        material: None,
        inicio: PontoPlanta::novo(inicio.0, inicio.1),
        fim: PontoPlanta::novo(fim.0, fim.1),
        largura: 200.0,
        altura: 400.0,
        elevacao_base: 0.0,
        fase: Fase::Existente,
        etiquetas: vec![],
    }
}

fn pilar(nivel: Id<Nivel>, centro: (f64, f64), angulo_graus: f64) -> Pilar {
    Pilar {
        nome: "Pilar".into(),
        nivel,
        ambiente: None,
        material: None,
        perfil: PerfilPilar::Retangular {
            centro: PontoPlanta::novo(centro.0, centro.1),
            largura: 200.0,
            profundidade: 800.0,
            angulo_graus,
        },
        elevacao_base: 0.0,
        altura: 2800.0,
        fase: Fase::Existente,
        etiquetas: vec![],
    }
}

fn cena_com_viga(v: &Viga) -> CenaVista {
    let (mut projeto, _) = projeto_com_nivel();
    let v = Viga {
        nivel: projeto
            .niveis()
            .iter()
            .next()
            .map(|(id, _)| id)
            .expect("nível"),
        ..v.clone()
    };
    projeto
        .transacao("Viga", |tx| {
            tx.inserir(v);
            Ok(())
        })
        .expect("viga");
    CenaVista::montar(&projeto, &CenasImportadas::new())
}

fn objeto_da_viga(cena: &CenaVista) -> &ObjetoVista {
    cena.objetos
        .iter()
        .find(|o| matches!(o.referencia, ReferenciaObjeto::Viga { .. }))
        .expect("viga na cena")
}

#[test]
fn viga_em_y_tem_os_cantos_da_planta() {
    let v = viga(Id::novo(), (0.0, 0.0), (0.0, 4000.0));
    let cena = cena_com_viga(&v);
    confere_cantos(
        &xy_da_malha(objeto_da_viga(&cena)),
        &v.cantos_planta().expect("viga com comprimento"),
    );
}

#[test]
fn viga_na_diagonal_tem_os_cantos_da_planta() {
    let v = viga(Id::novo(), (1000.0, -500.0), (4000.0, 3500.0));
    let cena = cena_com_viga(&v);
    confere_cantos(
        &xy_da_malha(objeto_da_viga(&cena)),
        &v.cantos_planta().expect("viga com comprimento"),
    );
}

fn cena_com_pilar(p: &Pilar) -> CenaVista {
    let (mut projeto, _) = projeto_com_nivel();
    let p = Pilar {
        nivel: projeto
            .niveis()
            .iter()
            .next()
            .map(|(id, _)| id)
            .expect("nível"),
        ..p.clone()
    };
    projeto
        .transacao("Pilar", |tx| {
            tx.inserir(p);
            Ok(())
        })
        .expect("pilar");
    CenaVista::montar(&projeto, &CenasImportadas::new())
}

fn confere_pilar(angulo_graus: f64) {
    let p = pilar(Id::novo(), (1000.0, 2000.0), angulo_graus);
    let cena = cena_com_pilar(&p);
    let o = cena
        .objetos
        .iter()
        .find(|o| matches!(o.referencia, ReferenciaObjeto::Pilar { .. }))
        .expect("pilar na cena");
    confere_cantos(
        &xy_da_malha(o),
        &p.cantos_retangulo().expect("pilar retangular"),
    );
}

#[test]
fn pilar_a_45_graus_tem_os_cantos_da_planta() {
    confere_pilar(45.0);
}

#[test]
fn pilar_a_90_graus_tem_os_cantos_da_planta() {
    confere_pilar(90.0);
}
