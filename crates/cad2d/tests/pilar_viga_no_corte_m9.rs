//! M9: pilares e vigas do nível aparecem no corte, cortados pelo plano (camadas AX-PILAR e AX-VIGA).

use cad2d::vistas::{Escopo, Olhar, ParametrosVista, gerar_corte};
use modelo::{Fase, Nivel, PerfilPilar, Pilar, PontoPlanta, Projeto, Viga};

/// Um nível com um pilar quadrado de 200 mm em (1000, 1000) e uma viga de (0, 0) a (4000, 0).
fn projeto_com_pilar_e_viga() -> (Projeto, Escopo) {
    let mut p = Projeto::novo("Pilar e viga M9");
    let mut nivel_id = None;
    p.transacao("pilar e viga no corte", |tx| {
        let n0 = tx.inserir(Nivel {
            nome: "Térreo".into(),
            elevacao: 0.0,
            pe_direito: 2800.0,
            ordem: 0,
            etiquetas: vec![],
        });
        tx.inserir(Pilar {
            nome: "P1".into(),
            nivel: n0,
            ambiente: None,
            material: None,
            perfil: PerfilPilar::Retangular {
                centro: PontoPlanta::novo(1000.0, 1000.0),
                largura: 200.0,
                profundidade: 200.0,
                angulo_graus: 0.0,
            },
            elevacao_base: 0.0,
            altura: 2800.0,
            fase: Fase::Existente,
            etiquetas: vec![],
        });
        tx.inserir(Viga {
            nome: "V1".into(),
            nivel: n0,
            ambiente: None,
            material: None,
            inicio: PontoPlanta::novo(0.0, 0.0),
            fim: PontoPlanta::novo(4000.0, 0.0),
            largura: 150.0,
            altura: 300.0,
            elevacao_base: 2500.0,
            fase: Fase::Existente,
            etiquetas: vec![],
        });
        nivel_id = Some(n0);
        Ok(())
    })
    .expect("montar pilar e viga");
    (p, Escopo::Nivel(nivel_id))
}

fn contar_camada(vista: &cad2d::vistas::Vista, camada: &str) -> usize {
    vista
        .documento
        .modelo
        .iter()
        .filter(|e| e.comuns.camada == camada)
        .count()
}

#[test]
fn pilar_cortado_pelo_plano_aparece_no_corte() {
    let (p, escopo) = projeto_com_pilar_e_viga();
    // Corte horizontal em y = 1000: atravessa o pilar entre x = 900 e x = 1100.
    let vista = gerar_corte(
        &p,
        escopo,
        PontoPlanta::novo(-500.0, 1000.0),
        PontoPlanta::novo(4500.0, 1000.0),
        Olhar::ParaEsquerda,
        &ParametrosVista::default(),
    );
    assert_eq!(
        contar_camada(&vista, "AX-PILAR"),
        1,
        "o pilar cortado deve sair no corte"
    );
}

#[test]
fn pilar_fora_do_plano_nao_aparece_no_corte() {
    let (p, escopo) = projeto_com_pilar_e_viga();
    // Corte em y = 5000: passa longe do pilar.
    let vista = gerar_corte(
        &p,
        escopo,
        PontoPlanta::novo(-500.0, 5000.0),
        PontoPlanta::novo(4500.0, 5000.0),
        Olhar::ParaEsquerda,
        &ParametrosVista::default(),
    );
    assert_eq!(contar_camada(&vista, "AX-PILAR"), 0);
}

#[test]
fn viga_cortada_pelo_plano_aparece_no_corte() {
    let (p, escopo) = projeto_com_pilar_e_viga();
    // Corte vertical em x = 2000: atravessa a viga, que vai de x = 0 a x = 4000.
    let vista = gerar_corte(
        &p,
        escopo,
        PontoPlanta::novo(2000.0, -500.0),
        PontoPlanta::novo(2000.0, 500.0),
        Olhar::ParaEsquerda,
        &ParametrosVista::default(),
    );
    assert_eq!(
        contar_camada(&vista, "AX-VIGA"),
        1,
        "a viga cortada deve sair no corte"
    );
}
