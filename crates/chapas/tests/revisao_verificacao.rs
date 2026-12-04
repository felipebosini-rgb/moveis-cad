//! Regressões dos achados da revisão do pacote `chapas` que se provam só com a verificação
//! (cenário montado à mão, sem o motor). Cada teste falhava antes da correção.

mod verificacao;

use chapas::verificacao::Codigo;
use modelo::*;
use verificacao::*;

/// Achado 4: CH003 com cilindros de eixos ortogonais. Furo de face Ø15 e furo de borda Ø8
/// que se cruzam 2,5 mm; a conta antiga (caixa do furo de borda contra o círculo de face) não
/// pegava.
#[test]
fn ch003_cilindros_ortogonais_que_se_cruzam() {
    let mut c = Cenario::armario();
    let l = c.chapa(LATERAL_DIR);
    // Lateral 720 × 560 × 15. Face principal: Ø15 em (300, 30), 12 de fundo (z de 3 a 15).
    l.usinagens
        .push(furo(Face::Principal, 300.0, 30.0, 15.0, 12.0));
    // Borda C1: Ø8 em x = 309, no meio da espessura, 35 de fundo. Ocupa x de 305 a 313; o
    // Ø15 ocupa x de 292,5 a 307,5.
    l.usinagens.push(furo(Face::C1, 309.0, 7.5, 8.0, 35.0));
    let achados = c.verificar();
    assert!(
        !do_codigo(&achados, Codigo::UsinagensSobrepostas).is_empty(),
        "{achados:#?}"
    );
}

/// Achado 4, o outro lado: os mesmos furos afastados (x = 313, cilindros a 1 mm) não se
/// tocam; a conta exata não acusa o que a caixa envolvente acusaria.
#[test]
fn ch003_cilindros_ortogonais_que_nao_se_cruzam() {
    let mut c = Cenario::armario();
    let l = c.chapa(LATERAL_DIR);
    l.usinagens
        .push(furo(Face::Principal, 300.0, 30.0, 15.0, 12.0));
    // Ø8 de x 308,5 a 316,5 (em x = 312,5); o Ø15 vai até 307,5: 1 mm de parede.
    l.usinagens.push(furo(Face::C1, 312.5, 7.5, 8.0, 35.0));
    nao_dispara(&c.verificar(), Codigo::UsinagensSobrepostas);
}

/// Achado 5: o caneco a 20 mm da ponta da porta (a parede fica a 2,5 mm da borda) não é a
/// isenção da regra: a isenção vale só na borda do lado das dobradiças e na distância da
/// regra.
#[test]
fn ch010_caneco_perto_da_ponta_da_porta() {
    let mut c = Cenario::armario();
    let p = c.chapa(PORTA);
    for u in &mut p.usinagens {
        if let Usinagem::Furo { x, .. } = u
            && *x == mm(100.0)
        {
            *x = mm(20.0);
        }
    }
    c.ferragem(DOB1).posicao = mm(20.0);
    let achados = c.verificar();
    assert!(
        !do_codigo(&achados, Codigo::FuroPertoDaBorda).is_empty(),
        "{achados:#?}"
    );
}

/// Achado 5, a isenção que fica: o caneco na distância da regra até a borda do lado das
/// dobradiças continua sem aviso (o armário correto).
#[test]
fn ch010_caneco_na_distancia_da_regra_continua_isento() {
    nao_dispara(&Cenario::armario().verificar(), Codigo::FuroPertoDaBorda);
}

/// Achado 5: o caneco na distância da regra, mas medido da borda oposta às dobradiças, não é
/// isento.
#[test]
fn ch010_caneco_do_lado_oposto_as_dobradicas() {
    let mut c = Cenario::armario();
    let p = c.chapa(PORTA);
    // Porta 717 × 597: y = 22,5 é a distância da regra até a borda das dobradiças; do outro
    // lado, y = 597 − 22,5.
    for u in &mut p.usinagens {
        if let Usinagem::Furo { y, .. } = u {
            *y = mm(597.0 - 22.5);
        }
    }
    let achados = c.verificar();
    assert!(
        !do_codigo(&achados, Codigo::FuroPertoDaBorda).is_empty(),
        "{achados:#?}"
    );
}

/// Achado 6: o fundo que entra nas laterais fora do rasgo é CH016. A isenção do fundo só
/// vale quando a parte comum cabe num rasgo da receita.
#[test]
fn ch016_fundo_fora_do_rasgo() {
    let mut c = Cenario::armario();
    // Fundo de y = 536 para y = 300 (o rasgo das laterais está perto de y = 539).
    c.chapa(FUNDO).posicao.translacao[1] -= 236.0;
    let achados = c.verificar();
    assert!(
        !do_codigo(&achados, Codigo::ChapasSeAtravessam).is_empty(),
        "{achados:#?}"
    );
}

/// Achado 6, o lado certo: o fundo dentro do rasgo (o armário correto) não é CH016.
#[test]
fn ch016_fundo_no_rasgo_continua_isento() {
    nao_dispara(&Cenario::armario().verificar(), Codigo::ChapasSeAtravessam);
}

/// Achado 7: furo de borda Ø8 fora do meio da espessura (parede de 1 mm até a face) é CH004.
#[test]
fn ch004_furo_de_borda_fora_do_meio() {
    let mut c = Cenario::armario();
    c.chapa(LATERAL_DIR)
        .usinagens
        .push(furo(Face::C1, 300.0, 5.0, 8.0, 20.0));
    let achados = c.verificar();
    assert!(
        !do_codigo(&achados, Codigo::FuroDeBordaEmChapaFina).is_empty(),
        "{achados:#?}"
    );
}

/// Achado 7, o lado certo: o mesmo Ø8 no meio da espessura de 15 (3,5 mm de cada lado) não
/// é CH004.
#[test]
fn ch004_furo_de_borda_no_meio_nao_dispara() {
    let mut c = Cenario::armario();
    c.chapa(LATERAL_DIR)
        .usinagens
        .push(furo(Face::C1, 300.0, 7.5, 8.0, 20.0));
    nao_dispara(&c.verificar(), Codigo::FuroDeBordaEmChapaFina);
}

/// Achado 1: porta de receita sem nenhuma dobradiça é erro (CH021).
#[test]
fn ch021_porta_sem_dobradica() {
    let mut c = Cenario::armario();
    c.remover_ferragem(DOB1);
    c.remover_ferragem(DOB2);
    dispara(&c.verificar(), Codigo::PortaSemDobradica, &[chapa(PORTA)]);
}

/// Achado 9 (CH024): receita com duas frentes sobre o mesmo vão é erro.
#[test]
fn ch024_duas_frentes_no_mesmo_vao() {
    let mut c = Cenario::armario();
    let mut outra = c.receita().frentes[0].clone();
    outra.no = 2;
    c.receita().frentes.push(outra);
    c.receita().proximo_no = 3;
    dispara(&c.verificar(), Codigo::ReceitaComConflito, &[movel()]);
}
