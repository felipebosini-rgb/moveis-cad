//! S3 (revisão 2 do PR 130): num projeto com níveis, parede e ambiente sem nível contam como do nível
//! mais baixo (cota, depois ordem) na planta, nos cortes e no caderno. É a mesma regra do forro (PR 129)
//! e do R4. Antes, a planta e os cortes do Térreo saíam sem nenhuma parede.

use cad2d::caderno::{OpcoesDoCaderno, gerar};
use cad2d::vistas::{Escopo, Olhar, ParametrosVista, gerar_corte, gerar_planta};
use modelo::{
    Ambiente, EscopoDaVista, Fase, Id, LadoReferencia, Nivel, Parede, PontoPlanta, Projeto,
    TipoDaVista,
};

fn parede(
    ambiente: Id<Ambiente>,
    nivel: Option<Id<Nivel>>,
    a: (f64, f64),
    b: (f64, f64),
) -> Parede {
    Parede {
        ambiente,
        nivel,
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

/// Dois níveis. A casa (4 paredes e o ambiente) não tem nível; um sobrado com uma parede no Superior
/// faz o caderno ter paredes só no Superior, que é o caso em que o Térreo ficava sem corte.
fn projeto_com_niveis_e_paredes_sem_nivel() -> (Projeto, Id<Nivel>, Id<Nivel>) {
    let mut p = Projeto::novo("S3");
    let (niveis, _) = p
        .transacao("níveis", |tx| {
            let terreo = tx.inserir(Nivel {
                nome: "Térreo".into(),
                elevacao: 0.0,
                pe_direito: 2800.0,
                ordem: 0,
                etiquetas: vec![],
            });
            let superior = tx.inserir(Nivel {
                nome: "Superior".into(),
                elevacao: 3000.0,
                pe_direito: 2800.0,
                ordem: 1,
                etiquetas: vec![],
            });
            Ok((terreo, superior))
        })
        .expect("níveis");
    let (terreo, superior) = niveis;
    p.transacao("casa e sobrado", |tx| {
        let casa = tx.inserir(Ambiente {
            nome: "Casa".into(),
            pe_direito: 2800.0,
            ordem: 0,
            nivel: None,
            etiquetas: vec![],
            codigo: 1,
        });
        let cantos = [(0.0, 0.0), (6000.0, 0.0), (6000.0, 4000.0), (0.0, 4000.0)];
        for i in 0..4 {
            tx.inserir(parede(casa, None, cantos[i], cantos[(i + 1) % 4]));
        }
        let sobrado = tx.inserir(Ambiente {
            nome: "Sobrado".into(),
            pe_direito: 2800.0,
            ordem: 1,
            nivel: Some(superior),
            etiquetas: vec![],
            codigo: 2,
        });
        tx.inserir(parede(sobrado, None, (10_000.0, 0.0), (13_000.0, 0.0)));
        Ok(())
    })
    .expect("casa e sobrado");
    (p, terreo, superior)
}

fn paredes_da_planta(p: &Projeto, nivel: Option<Id<Nivel>>) -> usize {
    gerar_planta(p, Escopo::Nivel(nivel), &ParametrosVista::default()).paredes
}

fn paredes_do_corte_predio(p: &Projeto) -> usize {
    gerar_corte(
        p,
        Escopo::Predio,
        PontoPlanta::novo(-500.0, 2_000.0),
        PontoPlanta::novo(6_500.0, 2_000.0),
        Olhar::ParaEsquerda,
        &ParametrosVista::default(),
    )
    .paredes
}

fn paredes_do_corte(p: &Projeto, nivel: Option<Id<Nivel>>) -> usize {
    gerar_corte(
        p,
        Escopo::Nivel(nivel),
        PontoPlanta::novo(-500.0, 2_000.0),
        PontoPlanta::novo(6_500.0, 2_000.0),
        Olhar::ParaEsquerda,
        &ParametrosVista::default(),
    )
    .paredes
}

#[test]
fn s3_planta_do_terreo_tem_as_paredes_sem_nivel() {
    let (p, terreo, superior) = projeto_com_niveis_e_paredes_sem_nivel();
    assert_eq!(
        paredes_da_planta(&p, Some(terreo)),
        4,
        "as 4 paredes sem nível são do Térreo"
    );
    // O Superior tem só a parede dele: as sem nível não sobem.
    assert_eq!(paredes_da_planta(&p, Some(superior)), 1);
}

#[test]
fn s3_corte_do_termeo_tem_as_paredes_sem_nivel() {
    let (p, terreo, _) = projeto_com_niveis_e_paredes_sem_nivel();
    assert_eq!(paredes_do_corte(&p, Some(terreo)), 4);
    // O escopo sem nível continua mostrando as paredes sem nível (como antes).
    assert_eq!(paredes_do_corte(&p, None), 4);
}

#[test]
fn s3_caderno_tem_corte_do_termeo_com_as_paredes() {
    let (p, _, _) = projeto_com_niveis_e_paredes_sem_nivel();
    let plano = gerar(&p, &OpcoesDoCaderno::default());
    let corte_aa = plano
        .vistas
        .iter()
        .find(|v| v.definicao.nome == "Corte AA")
        .expect("o caderno gera o corte AA do prédio");
    let TipoDaVista::Corte {
        escopo: EscopoDaVista::Predio,
        ..
    } = &corte_aa.definicao.tipo
    else {
        panic!("o corte AA do caderno não é o do prédio inteiro");
    };
    // O prédio leva as paredes do Térreo (as sem nível entram como do mais baixo, S3) e as do
    // Superior: 4 + 1.
    assert_eq!(paredes_do_corte_predio(&p), 5);
    let planta_terreo = plano
        .vistas
        .iter()
        .find(|v| v.definicao.nome == "Planta - Térreo")
        .expect("planta do Térreo");
    let TipoDaVista::PlantaDoCaderno {
        escopo: EscopoDaVista::Nivel { nivel },
        ..
    } = &planta_terreo.definicao.tipo
    else {
        panic!("planta do Térreo com escopo errado");
    };
    assert_eq!(paredes_da_planta(&p, *nivel), 4);
}
