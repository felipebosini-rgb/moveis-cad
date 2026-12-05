//! Revisão do PR 34 (I4): gravar e abrir de novo não pode mudar o que a edição faz.
//!
//! Um documento associativo (`tem_associacao`) sem nenhuma ligação (a cota solta, o caso C2) não
//! escreve nenhum `DIMASSOC`; a releitura o via como "sem associação" e a regra por posição ligava
//! a cota à linha na passada seguinte do ponto fixo. O arquivo saía com `DIMASSOC` que o usuário
//! não tinha, e a mesma edição dava medida diferente depois de gravar e abrir.

mod comum;

use cad2d::cotas::nova_cota_linear;
use cad2d::documento::{Documento2D, Entidade2D, Forma2D, Id};
use cad2d::edicao::TipoAlca;
use cad2d::ler_dxf;
use comum::edicao::{cota_do, linha_n, mover, pt};

/// Uma linha de 0 a 100 e uma cota linear solta nas pontas dela, num documento associativo (o caso
/// C2 da especificação, "associatividade 1").
fn documento_associativo_com_cota_solta() -> (Documento2D, Id<Entidade2D>, Id<Entidade2D>) {
    let mut d = Documento2D::novo();
    d.tem_associacao = true;
    let linha = Entidade2D::nova(Forma2D::Linha(cad2d::documento::Linha {
        inicio: cad2d::documento::Vetor3D::novo(0.0, 0.0, 0.0),
        fim: cad2d::documento::Vetor3D::novo(100.0, 0.0, 0.0),
    }));
    let id_linha = linha.id;
    d.modelo.push(linha);
    let cota = nova_cota_linear(
        &mut d,
        (0.0, 0.0),
        (100.0, 0.0),
        (50.0, 20.0),
        0.0,
        "Standard",
    )
    .expect("cota")
    .id;
    assert!(!cota_do(&d, cota).ligada());
    (d, id_linha, cota)
}

fn contar_dimassoc(bytes: &[u8]) -> usize {
    String::from_utf8_lossy(bytes)
        .replace("\r\n", "\n")
        .matches("\n  0\nDIMASSOC\n")
        .count()
}

/// I4: gravar -> abrir -> a mesma edição -> a mesma medida; e o arquivo não ganha `DIMASSOC`.
#[test]
fn documento_associativo_sem_ligacao_grava_abre_e_edita_do_mesmo_jeito() {
    let (d, linha, cota) = documento_associativo_com_cota_solta();

    // Na memória: a cota solta de um documento associativo não acompanha a linha (C2).
    let mut na_memoria = d.clone();
    let r = mover(&mut na_memoria, linha, TipoAlca::Ponta, 1, pt(150.0, 0.0));
    assert!(r.mudou, "{}", r.mensagem());
    assert_eq!(r.cotas_refeitas, 0, "{}", r.mensagem());
    let medida_na_memoria = cota_do(&na_memoria, cota).medida;
    assert!((medida_na_memoria - 100.0).abs() < 1e-9);

    // Grava: nenhum DIMASSOC (a cota é solta) e o documento continua associativo ao abrir.
    let g = cad2d::gravar_dxf_com_cotas(&d).expect("gravar");
    assert_eq!(
        contar_dimassoc(&g.bytes),
        0,
        "a cota solta não ganha DIMASSOC"
    );
    let mut relido = ler_dxf(&g.bytes).expect("abrir").documento;
    assert!(
        relido.tem_associacao,
        "continua associativo depois de gravar e abrir"
    );
    let cota_relida = relido
        .modelo
        .iter()
        .find(|e| matches!(e.forma, Forma2D::Cota(_)))
        .expect("a cota")
        .id;
    assert!(
        !cota_do(&relido, cota_relida).ligada(),
        "a cota continua solta"
    );

    // A mesma edição dá a mesma medida.
    let linha_relida = linha_n(&relido, 1);
    let r = mover(
        &mut relido,
        linha_relida,
        TipoAlca::Ponta,
        1,
        pt(150.0, 0.0),
    );
    assert!(r.mudou, "{}", r.mensagem());
    assert_eq!(r.cotas_refeitas, 0, "{}", r.mensagem());
    assert_eq!(
        cota_do(&relido, cota_relida).medida,
        medida_na_memoria,
        "a mesma edição dá resultado diferente antes e depois de gravar"
    );
}

/// I4: o arquivo gravado é um ponto fixo e regravar o que foi aberto dá os mesmos bytes (sem
/// `DIMASSOC` novo em nenhuma passada).
#[test]
fn documento_associativo_sem_ligacao_regrava_os_mesmos_bytes() {
    let (d, _, _) = documento_associativo_com_cota_solta();
    let primeira = cad2d::gravar_dxf_com_cotas(&d).expect("gravar").bytes;
    let relido = ler_dxf(&primeira).expect("abrir").documento;
    let segunda = cad2d::gravar_dxf_com_cotas(&relido)
        .expect("regravar")
        .bytes;
    assert_eq!(primeira, segunda, "regravar o arquivo aberto muda os bytes");
    assert_eq!(contar_dimassoc(&segunda), 0);
}

/// I4: o documento SEM associação (de outro programa) continua ganhando o `DIMASSOC` da regra por
/// posição, e o que abre dele é associativo (como antes); a marca nova só vale para o documento
/// associativo sem nenhuma ligação.
#[test]
fn documento_sem_associacao_continua_ganhando_dimassoc_pela_posicao() {
    let (mut d, _, cota) = documento_associativo_com_cota_solta();
    d.tem_associacao = false;
    assert!(!cota_do(&d, cota).ligada());
    let g = cad2d::gravar_dxf_com_cotas(&d).expect("gravar");
    assert_eq!(contar_dimassoc(&g.bytes), 1);
    let relido = ler_dxf(&g.bytes).expect("abrir").documento;
    assert!(relido.tem_associacao);
    let texto = String::from_utf8_lossy(&g.bytes);
    assert!(
        !texto.contains("AXIORDOS_DIMASSOC"),
        "sem marca: já há um DIMASSOC no arquivo"
    );
}
