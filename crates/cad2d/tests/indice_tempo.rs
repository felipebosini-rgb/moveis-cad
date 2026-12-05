//! M5 da revisão do PR 32: `atualizar_cotas` não pode ser quadrático no número de cotas.
//!
//! Antes do índice, 8 000 cotas desatualizadas levavam 6,2 s em release (cada cota achava a si
//! mesma por varredura linear e varria todas as entidades para saber se o bloco `*D` era só
//! dela). Depois, 0,12 s, e o tempo cresce com o número de cotas. Os tetos abaixo são folgados
//! (cerca de 8 vezes o medido em debug) para não falhar por ruído de máquina e ainda pegar a
//! volta do custo quadrático (que passaria de 60 s em debug).

use std::time::Instant;

use cad2d::cotas::{atualizar_cotas, nova_cota_linear};
use cad2d::documento::{CotaExt, Documento2D, Forma2D, Id};

/// Documento com `n` cotas lineares (cada uma com o bloco `*D` dela), todas marcadas como
/// desatualizadas pela API (`mudar_texto`). Uma cota de verdade é criada e copiada `n` vezes com
/// bloco e `Id` próprios: criar `n` cotas por `nova_cota_linear` é quadrático (cada uma procura o
/// próximo nome livre entre os blocos) e levaria minutos em debug, antes de medir o que importa.
fn documento_com_cotas_desatualizadas(n: usize) -> Documento2D {
    let mut doc = Documento2D::novo();
    let modelo = nova_cota_linear(
        &mut doc,
        (0.0, 0.0),
        (100.0, 0.0),
        (50.0, 5.0),
        0.0,
        "Standard",
    )
    .expect("cota nova");
    let entidade = doc.modelo.pop().expect("a cota");
    let bloco = doc.blocos.pop().expect("o bloco da cota");
    assert_eq!(bloco.nome, modelo.bloco.nome);
    for k in 0..n {
        let mut e = entidade.clone();
        e.id = Id::novo();
        let mut b = bloco.clone();
        b.nome = format!("*D{}", k + 1);
        for dentro in &mut b.entidades {
            dentro.id = Id::novo();
        }
        if let Forma2D::Cota(c) = &mut e.forma {
            c.nome_bloco = b.nome.clone();
            c.ponto14.x += k as f64;
            c.mudar_texto("X");
        }
        doc.modelo.push(e);
        doc.blocos.push(b);
    }
    doc
}

/// Milissegundos de `atualizar_cotas` e quantas cotas refez.
fn medir(n: usize) -> (f64, usize) {
    let mut doc = documento_com_cotas_desatualizadas(n);
    let t = Instant::now();
    let r = atualizar_cotas(&mut doc);
    (t.elapsed().as_secs_f64() * 1000.0, r.refeitas)
}

/// O menor de três medidas (o ruído só aumenta o tempo).
fn melhor(n: usize) -> f64 {
    (0..3)
        .map(|_| {
            let (ms, refeitas) = medir(n);
            assert_eq!(refeitas, n);
            ms
        })
        .fold(f64::INFINITY, f64::min)
}

#[test]
fn oito_mil_cotas_desatualizadas_nao_sao_quadraticas() {
    let pequeno = melhor(2000);
    let grande = melhor(8000);
    eprintln!("atualizar_cotas: 2000 cotas {pequeno:.1} ms, 8000 cotas {grande:.1} ms");
    // Teto absoluto folgado (medido: 0,5 s em debug, 0,11 s em release).
    assert!(grande < 4000.0, "8000 cotas levaram {grande:.0} ms");
    // Quatro vezes mais cotas: linear é 4x; quadrático é 16x. O limite 10x deixa folga para o
    // ruído e ainda pega o custo quadrático.
    assert!(
        grande < 10.0 * pequeno.max(1.0),
        "2000 cotas {pequeno:.1} ms, 8000 cotas {grande:.1} ms: cresceu mais que o linear"
    );
}

#[test]
fn cotas_que_dividem_o_bloco_tambem_crescem_de_forma_aproximadamente_linear() {
    // Pares de cotas que apontam o mesmo `*D`: refazer a primeira de cada par cria um bloco
    // próprio (o outro continua com o antigo).
    fn par(n: usize) -> (f64, usize) {
        let mut doc = documento_com_cotas_desatualizadas(n);
        let nomes: Vec<String> = doc
            .modelo
            .iter()
            .map(|e| match &e.forma {
                Forma2D::Cota(c) => c.nome_bloco.clone(),
                _ => String::new(),
            })
            .collect();
        for (k, e) in doc.modelo.iter_mut().enumerate() {
            if let Forma2D::Cota(c) = &mut e.forma {
                c.nome_bloco = nomes[k - k % 2].clone();
            }
        }
        let t = Instant::now();
        let r = atualizar_cotas(&mut doc);
        (t.elapsed().as_secs_f64() * 1000.0, r.refeitas)
    }
    let (pequeno, a) = par(1000);
    let (grande, b) = par(4000);
    eprintln!("blocos divididos: 1000 cotas {pequeno:.1} ms, 4000 cotas {grande:.1} ms");
    assert_eq!((a, b), (1000, 4000));
    assert!(grande < 8000.0, "4000 cotas levaram {grande:.0} ms");
    assert!(
        grande < 10.0 * pequeno.max(1.0),
        "1000 cotas {pequeno:.1} ms, 4000 cotas {grande:.1} ms: cresceu mais que o linear"
    );
}
