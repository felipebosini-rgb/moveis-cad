//! T5 (revisão do PR 133): a parede sem nível fica no nível mais baixo do projeto, como na fachada
//! (S3). Com um subsolo a -3000 e um térreo a 0, a parede sem nível é do subsolo no IFC.

mod comum;

use comum::*;
use ifc::{exportar, perfis_de_fabrica};
use modelo::{Ambiente, Fase, LadoReferencia, Nivel, Parede, PontoPlanta, Projeto};

fn nivel(p: &mut Projeto, nome: &str, elevacao: f64, ordem: u32) {
    p.transacao("nível", |tx| {
        tx.inserir(Nivel {
            nome: nome.into(),
            elevacao,
            pe_direito: 2800.0,
            ordem,
            etiquetas: vec![],
        });
        Ok(())
    })
    .unwrap();
}

/// Subsolo a -3000 e Térreo a 0, com uma parede sem nível num ambiente sem nível.
fn projeto_com_subsolo() -> Projeto {
    let mut p = Projeto::novo("T5");
    nivel(&mut p, "Térreo", 0.0, 1);
    nivel(&mut p, "Subsolo", -3000.0, 0);
    p.transacao("casa", |tx| {
        let ambiente = tx.inserir(Ambiente {
            nome: "Adega".into(),
            pe_direito: 2800.0,
            ordem: 0,
            nivel: None,
            etiquetas: vec![],
            codigo: 1,
        });
        tx.inserir(Parede {
            ambiente,
            nivel: None,
            inicio: PontoPlanta::novo(0.0, 0.0),
            fim: PontoPlanta::novo(6000.0, 0.0),
            espessura: 150.0,
            altura: 2800.0,
            lado_referencia: LadoReferencia::Centro,
            material_face_esquerda: None,
            material_face_direita: None,
            fase: Fase::Existente,
            etiquetas: vec![],
        });
        Ok(())
    })
    .unwrap();
    p
}

/// Os números (`#n`) de uma lista de referências como `(#3,#4)`.
fn refs(lista: &str) -> Vec<String> {
    lista
        .split(|c: char| !(c == '#' || c.is_ascii_digit()))
        .filter(|t| t.starts_with('#'))
        .map(str::to_owned)
        .collect()
}

#[test]
fn t5_parede_sem_nivel_no_ifc_fica_no_nivel_mais_baixo() {
    let p = projeto_com_subsolo();
    let e = exportar(&p, &perfis_de_fabrica().remove(0), 1_796_434_386).expect("exportar");
    let texto = String::from_utf8(e.arquivos[ifc::NOME_DO_IFC].clone()).expect("ASCII");
    let step = Step::ler(&texto);

    let parede = step.de_tipo("IFCWALL").next().expect("uma parede").numero;
    let alvo = format!("#{parede}");
    let contencao = step
        .de_tipo("IFCRELCONTAINEDINSPATIALSTRUCTURE")
        .find(|r| refs(&step.argumentos_de(r)[4]).contains(&alvo))
        .expect("a parede está contida num nível");
    let nivel = step.entidade(&step.argumentos_de(contencao)[5]);
    let nome = step.argumentos_de(nivel)[2].clone();
    assert_eq!(nivel.tipo, "IFCBUILDINGSTOREY");
    assert_eq!(
        nome, "'Subsolo'",
        "a parede sem nível devia estar no nível mais baixo"
    );
}
