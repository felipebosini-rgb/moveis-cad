//! Revisão do PR 34 (M5): a recusa `CotaLigadaNaoRedesenhada` diz **qual** cota e **por quê**, e a
//! edição continua "tudo ou nada" (a sonda `s1e`: a segunda cota falha no meio do redesenho e o
//! documento e o DXF ficam como estavam, sem passo no histórico).

mod comum;

use cad2d::GanchosCotas;
use cad2d::cotas::{nova_cota_alinhada, nova_cota_linear};
use cad2d::documento::{
    Documento2D, Entidade2D, Forma2D, GanchosPadrao, Id, Insercao, Linha, Vetor3D,
};
use cad2d::edicao::{Recusa, TipoAlca, alcas_da_selecao, mover_alca};
use comum::edicao::{Cena, mover, pt, so};
use modelo::VariavelCota;

fn v3(x: f64, y: f64) -> Vetor3D {
    Vetor3D::novo(x, y, 0.0)
}

/// Uma linha com duas cotas ligadas por posição: a segunda tem DIMSCALE enorme (o desenho sai com
/// número que não é finito) e a primeira divide o `*D` com uma inserção (ganha bloco novo no fim da
/// lista de blocos quando é refeita).
fn linha_com_uma_cota_boa_e_uma_que_falha()
-> (Documento2D, Id<Entidade2D>, Id<Entidade2D>, Id<Entidade2D>) {
    let mut d = Documento2D::novo();
    let linha = Entidade2D::nova(Forma2D::Linha(Linha {
        inicio: v3(0.0, 0.0),
        fim: v3(100.0, 0.0),
    }));
    let id_linha = linha.id;
    d.modelo.push(linha);
    // (a primeira cota, c1, é a que divide o bloco com a inserção)
    let c1 = nova_cota_linear(
        &mut d,
        (0.0, 0.0),
        (100.0, 0.0),
        (50.0, 20.0),
        0.0,
        "Standard",
    )
    .expect("cota 1");
    let id_c1 = c1.id;
    let c2 = nova_cota_alinhada(&mut d, (0.0, 0.0), (100.0, 0.0), (50.0, -20.0), "Standard")
        .expect("cota 2")
        .id;
    d.modelo.push(Entidade2D::nova(Forma2D::Insercao(Insercao {
        nome_bloco: c1.bloco.nome.clone(),
        ..Insercao::default()
    })));
    for e in &mut d.modelo {
        if e.id == c2
            && let Forma2D::Cota(c) = &mut e.forma
        {
            c.ajustes.push(VariavelCota {
                codigo: 40,
                valor: "1e308".into(),
            });
        }
    }
    (d, id_linha, id_c1, c2)
}

/// M5: a recusa aponta a cota que falhou (o `Id`), os avisos dizem a medida e as origens dela e o
/// motivo; o documento, o DXF e o histórico ficam como estavam (tudo ou nada).
#[test]
fn recusa_da_cota_ligada_diz_qual_cota_e_o_motivo() {
    let (d, linha, _, c2) = linha_com_uma_cota_boa_e_uma_que_falha();
    let antes = d.clone();
    let bytes_antes = comum::gravar(&d);
    let mut cena = Cena::nova(d);
    let r = cena.editar("Mover ponta", |d| {
        mover(d, linha, TipoAlca::Ponta, 1, pt(150.0, 0.0))
    });
    assert!(!r.mudou, "a edição devia ser recusada");
    assert_eq!(
        r.recusa,
        Some(Recusa::CotaLigadaNaoRedesenhada { cota: c2 }),
        "{r:?}"
    );
    let mensagem = r.mensagem();
    assert!(
        mensagem.contains("Uma cota ligada não pôde ser redesenhada"),
        "{mensagem}"
    );
    assert!(mensagem.contains("medida 100"), "diz qual cota: {mensagem}");
    assert!(mensagem.contains("origens (0, 0) e (100, 0)"), "{mensagem}");
    assert!(mensagem.contains("Motivo"), "diz por quê: {mensagem}");
    // Tudo ou nada.
    assert_eq!(cena.doc(), &antes, "o documento mudou");
    assert_eq!(comum::gravar(cena.doc()), bytes_antes, "o DXF mudou");
    assert!(
        !cena.historico.pode_desfazer(),
        "a recusa não vai ao histórico"
    );
}

/// M5: com os ganchos que não redesenham (a etapa 1) o motivo diz isso.
#[test]
fn sem_a_rotina_de_redesenho_o_motivo_diz_isso() {
    let (mut d, linha, c1, c2) = linha_com_uma_cota_boa_e_uma_que_falha();
    let sel = so(linha);
    let n = alcas_da_selecao(&d, &sel)
        .iter()
        .position(|a| a.alca.tipo == TipoAlca::Ponta && a.alca.indice == 1)
        .expect("a ponta final");
    let r = mover_alca(&mut d, &sel, n, pt(150.0, 0.0), &GanchosPadrao);
    assert!(!r.mudou);
    // A primeira cota candidata é a que falha (nenhuma é refeita).
    assert_eq!(
        r.recusa,
        Some(Recusa::CotaLigadaNaoRedesenhada { cota: c1 })
    );
    assert!(
        r.mensagem().contains("não redesenham cotas"),
        "{}",
        r.mensagem()
    );
    // Com os ganchos das cotas a mesma edição falha só por causa da cota de DIMSCALE enorme.
    let r = mover_alca(&mut d, &sel, n, pt(150.0, 0.0), &GanchosCotas::default());
    assert_eq!(
        r.recusa,
        Some(Recusa::CotaLigadaNaoRedesenhada { cota: c2 })
    );
}
