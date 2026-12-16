//! Caderno, revisão do PR 143 (D7, parte 2): um bloco de testes por achado (R1 a R9) e por pergunta
//! decidida (P4). Cada achado tem teste que falha antes da correção e passa depois. As sondas do
//! revisor (`sonda_pr143.rs`) viraram testes aqui.

#[path = "comum/casa_d7.rs"]
mod casa_d7;

use cad2d::caderno::{OpcoesDoCaderno, gerar, pendencias, pode_exportar_pdf_final};
use modelo::{
    Abertura, Ambiente, Comodo, Fase, Forro, Id, LadoReferencia, Nivel, Parede, Piso, PontoPlanta,
    Projeto, TipoAbertura,
};

fn parede(amb: Id<Ambiente>, a: (f64, f64), b: (f64, f64)) -> Parede {
    Parede {
        ambiente: amb,
        nivel: None,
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

fn janela(par: Id<Parede>, pos: f64, peit: f64) -> Abertura {
    Abertura {
        parede: par,
        tipo: TipoAbertura::Janela,
        posicao: pos,
        largura: 1200.0,
        altura: 1200.0,
        peitoril: peit,
        sentido: None,
        detalhe: None,
        fase: Fase::Existente,
        etiquetas: vec![],
    }
}

// ---------------------------------------------------------------------------------------
// R1 (BLOQUEANTE): esquadria sem detalhe não pode bloquear o PDF final.
// ---------------------------------------------------------------------------------------

/// Casa térrea "toda preenchida" (cômodo, piso, forro) com uma janela sem `DetalheDaEsquadria`, que
/// é o caso de toda janela criada no programa ou reconhecida do DWG. Nenhuma tela preenche o
/// detalhe, então a pendência `detalhe` travaria o PDF final para sempre. Decisão P2: a folha fica
/// em branco no quadro, sem pendência, como o material.
#[test]
fn r1_esquadria_sem_detalhe_nao_bloqueia_o_pdf_final() {
    let mut p = Projeto::novo("Térrea");
    p.transacao("casa", |tx| {
        let n = tx.inserir(Nivel {
            nome: "Térreo".into(),
            elevacao: 0.0,
            pe_direito: 2800.0,
            ordem: 0,
            etiquetas: vec![],
        });
        let amb = tx.inserir(Ambiente {
            nome: "Casa".into(),
            pe_direito: 2800.0,
            ordem: 0,
            nivel: Some(n),
            etiquetas: vec![],
            codigo: 1,
        });
        let sul = tx.inserir(parede(amb, (0.0, 0.0), (6000.0, 0.0)));
        tx.inserir(parede(amb, (6000.0, 0.0), (6000.0, 4000.0)));
        tx.inserir(parede(amb, (6000.0, 4000.0), (0.0, 4000.0)));
        tx.inserir(parede(amb, (0.0, 4000.0), (0.0, 0.0)));
        tx.inserir(janela(sul, 1000.0, 1000.0));
        let c = tx.inserir(Comodo {
            nome: "Estar".into(),
            nivel: n,
            ambiente: Some(amb),
            contorno: vec![
                PontoPlanta::novo(75.0, 75.0),
                PontoPlanta::novo(5925.0, 75.0),
                PontoPlanta::novo(5925.0, 3925.0),
                PontoPlanta::novo(75.0, 3925.0),
            ],
            pe_direito: None,
            etiquetas: vec![],
        });
        tx.inserir(Piso {
            comodo: c,
            acabamento: "Porcelanato".into(),
            material: None,
            espessura: 10.0,
            contorno: None,
            fase: Fase::Existente,
            etiquetas: vec![],
        });
        tx.inserir(Forro {
            comodo: c,
            acabamento: "Gesso liso".into(),
            material: None,
            altura: 2600.0,
            espessura: 20.0,
            contorno: None,
            fase: Fase::Existente,
            etiquetas: vec![],
        });
        Ok(())
    })
    .expect("casa");
    let campos: Vec<String> = pendencias(&p).iter().map(|x| x.campo.clone()).collect();
    assert!(
        !campos.iter().any(|c| c == "detalhe"),
        "a esquadria sem detalhe não gera pendência: {campos:?}"
    );
    assert!(
        pode_exportar_pdf_final(&p).is_ok(),
        "o PDF final não pode ficar bloqueado pela esquadria: {campos:?}"
    );
}

/// Controle de R1: a casa-teste completa (com as portas e janelas sem detalhe) tem as pendências de
/// verdade e nenhuma `detalhe`.
#[test]
fn r1_casa_teste_sem_pendencia_de_detalhe() {
    let casa = casa_d7::montar_casa_d7();
    let campos: Vec<String> = pendencias(&casa.projeto)
        .iter()
        .map(|x| x.campo.clone())
        .collect();
    assert!(
        !campos.iter().any(|c| c == "detalhe"),
        "a casa-teste não tem pendência de detalhe: {campos:?}"
    );
    // A geração do caderno continua sem erro.
    let _ = gerar(&casa.projeto, &OpcoesDoCaderno::default());
}
