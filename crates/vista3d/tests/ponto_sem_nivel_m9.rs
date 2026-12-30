//! M9: ponto técnico em parede sem nível usa a mesma cota da parede (o nível mais baixo do projeto),
//! e não o zero. Num projeto só com um nível a 3000 mm, a parede e o ponto sobem juntos.

use modelo::{
    Ambiente, ApoioDoPonto, Fase, Id, LadoReferencia, Nivel, Parede, Ponto, PontoPlanta, Projeto,
    TipoDePonto,
};
use vista3d::{CenaVista, CenasImportadas, ReferenciaObjeto};

fn projeto_com_ponto_na_parede_sem_nivel() -> (Projeto, Id<Parede>, Id<Ponto>) {
    let mut projeto = Projeto::novo("M9");
    let ((parede, ponto), _) = projeto
        .transacao("Montar", |tx| {
            tx.inserir(Nivel {
                nome: "Segundo".into(),
                elevacao: 3000.0,
                pe_direito: 2800.0,
                ordem: 0,
                etiquetas: vec![],
            });
            let sala = tx.inserir(Ambiente {
                codigo: 0,
                nome: "Sala".into(),
                pe_direito: 2800.0,
                ordem: 0,
                nivel: None,
                etiquetas: vec![],
            });
            let parede = tx.inserir(Parede {
                ambiente: sala,
                nivel: None,
                inicio: PontoPlanta::novo(0.0, 0.0),
                fim: PontoPlanta::novo(3000.0, 0.0),
                espessura: 150.0,
                altura: 2600.0,
                lado_referencia: LadoReferencia::Centro,
                fase: Fase::Existente,
                etiquetas: vec![],
                material_face_esquerda: None,
                material_face_direita: None,
            });
            let ponto = tx.inserir(Ponto {
                tipo: TipoDePonto::Interruptor,
                apoio: ApoioDoPonto::Parede {
                    parede,
                    posicao: 800.0,
                    lado_referencia: true,
                },
                altura: Some(1100.0),
                cano: Vec::new(),
                potencia_w: None,
                comandos: Vec::new(),
                circuito: None,
                observacao: String::new(),
                fase: Fase::Existente,
                etiquetas: vec![],
            });
            Ok((parede, ponto))
        })
        .expect("montar");
    (projeto, parede, ponto)
}

fn menor_z(cena: &CenaVista, referencia: ReferenciaObjeto) -> f64 {
    let objeto = cena
        .objetos
        .iter()
        .find(|o| o.referencia == referencia)
        .expect("objeto na cena");
    (0..objeto.malha.triangulos.len())
        .flat_map(|ti| objeto.malha.vertices_do_triangulo(ti))
        .map(|v| v[2])
        .fold(f64::INFINITY, f64::min)
}

#[test]
fn ponto_em_parede_sem_nivel_sobe_com_a_cota_da_parede() {
    let (projeto, parede, ponto) = projeto_com_ponto_na_parede_sem_nivel();
    let cena = CenaVista::montar(&projeto, &CenasImportadas::new());

    let z_parede = menor_z(&cena, ReferenciaObjeto::Parede { parede });
    assert!(
        (z_parede - 3000.0).abs() < 1e-6,
        "a parede sai no nível mais baixo: {z_parede}"
    );

    let z_ponto = menor_z(&cena, ReferenciaObjeto::Ponto { ponto });
    assert!(
        (z_ponto - 4100.0).abs() < 1e-6,
        "o ponto a 1100 do piso do nível mais baixo (3000) sai a 4100: {z_ponto}"
    );
}
