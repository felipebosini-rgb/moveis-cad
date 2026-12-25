//! O risco da caneta (`ler_risco`), o palpite do tipo (`palpite`) e a prévia (`previa`), com números
//! escritos à mão. A cena "sala" é a de `comum`; a sala girada, a de `sala_girada`.

mod comum;

use comum::{Cena, Sentido, cena, face_de, perto, pt, ret, sala_girada};
use croqui::elevacao::{Face, face, face_no_toque};
use croqui_movel::{
    IdsAleatorios, Retangulo, Risco, TipoDeMovel, criar_movel, ler_risco, moveis_da_face, palpite,
    previa,
};
use modelo::{LadoReferencia, Projeto};

const MSG_RISCO: &str = "Esse risco não é válido. Risque de novo.";
const MSG_DESENHO: &str = "O desenho do móvel não é válido. Desenhe de novo.";

/// A face de frente da parede de baixo de uma sala girada (a última parede da lista, como em
/// `sala_girada`), tocada no eixo da parede (y −75, lado Centro) e girada `graus`.
fn face_da_sala_girada(p: &comum::Planta, graus: f64) -> Face {
    let alvo = face_no_toque(&p.projeto, p.nivel, p.paredes[3], pt(2000.0, -75.0, graus))
        .expect("o toque acha a parede de baixo");
    face(&p.projeto, p.nivel, &alvo).expect("a face da parede de baixo")
}

/// O contorno que `ler_risco` devolve, ou o pânico com o que saiu.
fn contorno(traco: &[[f64; 2]]) -> Retangulo {
    match ler_risco(traco) {
        Ok(Risco::Contorno(r)) => r,
        outro => panic!("devia ser contorno, saiu {outro:?}"),
    }
}

/// Confere um retângulo com a tolerância de `comum` (1e-3 mm).
fn bate(r: Retangulo, x0: f64, x1: f64, z0: f64, z1: f64) {
    assert!(
        perto(r.x0, x0) && perto(r.x1, x1) && perto(r.z0, z0) && perto(r.z1, z1),
        "esperado x {x0}..{x1} z {z0}..{z1}, saiu {r:?}"
    );
}

// 1. Reta: pontas a 80% ou mais do caminho.

#[test]
fn reta_perfeita_tremida_de_duas_pontas_e_com_ponto_parado_saem_reta() {
    assert_eq!(ler_risco(&[[0.0, 0.0], [800.0, 0.0]]), Ok(Risco::Reta));
    // Zigue-zague de 5 mm em 800 mm: caminho 4 × 200,0125 = 800,05; pontas 800.
    let tremido = [
        [0.0, 0.0],
        [200.0, 5.0],
        [400.0, 0.0],
        [600.0, 5.0],
        [800.0, 0.0],
    ];
    assert_eq!(ler_risco(&tremido), Ok(Risco::Reta));
    assert_eq!(
        ler_risco(&[[100.0, 100.0], [900.0, 100.0]]),
        Ok(Risco::Reta)
    );
    // Ponto parado no fim: caminho 800, pontas 800.
    let parado = [[0.0, 0.0], [400.0, 0.0], [800.0, 0.0], [800.0, 0.0]];
    assert_eq!(ler_risco(&parado), Ok(Risco::Reta));
}

// 2. Contorno: fechado, aberto e em L, de qualquer canto e nos dois sentidos.

#[test]
fn contorno_fechado_vale_de_qualquer_canto_e_nos_dois_sentidos() {
    let cantos = [[0.0, 0.0], [800.0, 0.0], [800.0, 700.0], [0.0, 700.0]];
    for inicio in 0..4 {
        for passo in [1, 3] {
            // Cinco pontos: volta ao canto de partida (passo 3 anda ao contrário).
            let traco: Vec<[f64; 2]> = (0..=4).map(|k| cantos[(inicio + passo * k) % 4]).collect();
            bate(contorno(&traco), 0.0, 800.0, 0.0, 700.0);
        }
    }
}

#[test]
fn contorno_que_nao_fecha_sai_contorno() {
    // Falta o último lado: caminho 800 + 700 + 800 = 2300, pontas 700 (30%).
    let aberto = [[0.0, 0.0], [800.0, 0.0], [800.0, 700.0], [0.0, 700.0]];
    bate(contorno(&aberto), 0.0, 800.0, 0.0, 700.0);
}

#[test]
fn contorno_em_l_com_dois_lados_sai_contorno_nos_dois_sentidos() {
    // Caminho 700 + 800 = 1500; pontas sqrt(800² + 700²) = 1063,0, ou 70,9% (abaixo de 80%).
    let em_l = [[0.0, 700.0], [0.0, 0.0], [800.0, 0.0]];
    bate(contorno(&em_l), 0.0, 800.0, 0.0, 700.0);
    let ao_contrario = [[800.0, 0.0], [0.0, 0.0], [0.0, 700.0]];
    bate(contorno(&ao_contrario), 0.0, 800.0, 0.0, 700.0);
}

// 3. O limite de 80%: três pontos, base 800 e lados 500, com pontas a 800 (80%) e a 790 (79%).

#[test]
fn no_limite_de_oitenta_por_cento_e_reta_e_abaixo_e_contorno() {
    // Caminho 500 + 500 = 1000 e pontas 800: exatamente 80%.
    assert_eq!(
        ler_risco(&[[0.0, 0.0], [400.0, 300.0], [800.0, 0.0]]),
        Ok(Risco::Reta)
    );
    // Base 790 e lados 500 (vértice em x 395): pontas 790, ou 79%.
    let altura = (500.0f64 * 500.0 - 395.0 * 395.0).sqrt();
    let abaixo = [[0.0, 0.0], [395.0, altura], [790.0, 0.0]];
    let r = contorno(&abaixo);
    bate(r, 0.0, 790.0, 0.0, altura);
}

// 4. Recusas: a mesma frase de `pecas.rs`.

#[test]
fn traco_que_nao_serve_sai_com_a_frase_de_risco() {
    let recusas: [&[[f64; 2]]; 6] = [
        &[],
        &[[0.0, 0.0]],
        &[[0.0, 0.0], [f64::NAN, 10.0]],
        &[[0.0, 0.0], [f64::INFINITY, 10.0]],
        &[[0.0, 0.0], [200000.0, 0.0]],
        &[[5.0, 5.0], [5.0, 5.0], [5.0, 5.0]],
    ];
    for traco in recusas {
        assert_eq!(
            ler_risco(traco),
            Err(MSG_RISCO.to_string()),
            "traço {traco:?}"
        );
    }
}

// 5. Palpite: base e topo do retângulo contra a altura de fábrica (820 do balcão, 2200 da torre).

#[test]
fn palpite_pela_base_e_pelo_topo() {
    assert_eq!(palpite(&ret(0.0, 800.0, 40.0, 870.0)), TipoDeMovel::Base);
    assert_eq!(palpite(&ret(0.0, 800.0, 409.0, 870.0)), TipoDeMovel::Base);
    assert_eq!(palpite(&ret(0.0, 800.0, 410.0, 1100.0)), TipoDeMovel::Aereo);
    assert_eq!(palpite(&ret(0.0, 800.0, 0.0, 1510.0)), TipoDeMovel::Base);
    assert_eq!(palpite(&ret(0.0, 800.0, 0.0, 1511.0)), TipoDeMovel::Torre);
    assert_eq!(
        palpite(&ret(0.0, 800.0, 1400.0, 2100.0)),
        TipoDeMovel::Aereo
    );
}

#[test]
fn palpite_nao_muda_com_os_lados_trocados() {
    assert_eq!(palpite(&ret(0.0, 800.0, 870.0, 40.0)), TipoDeMovel::Base);
    assert_eq!(palpite(&ret(0.0, 800.0, 1511.0, 0.0)), TipoDeMovel::Torre);
    assert_eq!(
        palpite(&ret(0.0, 800.0, 2100.0, 1400.0)),
        TipoDeMovel::Aereo
    );
}

// 6. A prévia é o que `criar_movel` grava.

/// Cria o `tipo` no retângulo `r` da face `f` e confere que a prévia dá a mesma posição que o
/// móvel criado tem na face (distância, largura, base e altura, a 0,001 mm).
fn bate_com_o_criado(projeto: &mut Projeto, f: &Face, tipo: TipoDeMovel, r: Retangulo) {
    let antes = previa(projeto, f, tipo, &r).expect("a prévia sai");
    assert_eq!(antes.recusa, None, "{tipo:?} em {r:?} não devia recusar");
    let (criado, _) = criar_movel(projeto, f, tipo, &r, &mut IdsAleatorios).expect("cria");
    let m = moveis_da_face(projeto, f)
        .expect("os móveis da face")
        .into_iter()
        .find(|m| m.movel == criado.movel)
        .expect("o móvel criado está na face");
    let p = antes.retangulo;
    assert!(
        perto(p.x0, m.distancia) && perto(p.x1, m.distancia + m.largura),
        "{tipo:?} em {r:?}: prévia x {}..{}, criado {} + {}",
        p.x0,
        p.x1,
        m.distancia,
        m.largura
    );
    assert!(
        perto(p.z0, m.base) && perto(p.z1, m.base + m.altura),
        "{tipo:?} em {r:?}: prévia z {}..{}, criado {} + {}",
        p.z0,
        p.z1,
        m.base,
        m.altura
    );
}

#[test]
fn previa_corta_nos_cantos_e_arredonda_a_10_mm() {
    let c = cena(0.0);
    let f = face_de(&c, c.baixo, 2000.0, -75.0);
    // 503 vira 500 e 1297 vira 1300; 38 vira 40 e 866 vira 870. O balcão fica no piso (z 0).
    let base = previa(
        &c.projeto,
        &f,
        TipoDeMovel::Base,
        &ret(503.0, 1297.0, 38.0, 866.0),
    );
    bate(base.expect("base").retangulo, 500.0, 1300.0, 0.0, 870.0);
    let aereo = previa(
        &c.projeto,
        &f,
        TipoDeMovel::Aereo,
        &ret(503.0, 1297.0, 38.0, 866.0),
    );
    bate(aereo.expect("aéreo").retangulo, 500.0, 1300.0, 40.0, 870.0);
    // Canto esquerdo passado da parede corta em 0; a altura passa do topo da parede em 2104 → 2100.
    let torre = previa(
        &c.projeto,
        &f,
        TipoDeMovel::Torre,
        &ret(-60.0, 700.0, 1395.0, 2104.0),
    );
    bate(torre.expect("torre").retangulo, 0.0, 700.0, 0.0, 2100.0);
    let nicho = previa(
        &c.projeto,
        &f,
        TipoDeMovel::Nicho,
        &ret(-60.0, 700.0, 1395.0, 2104.0),
    );
    bate(nicho.expect("nicho").retangulo, 0.0, 700.0, 1400.0, 2100.0);
    // Canto direito passado da face corta na largura da face (4000 mm entre as paredes de dentro).
    let canto = previa(
        &c.projeto,
        &f,
        TipoDeMovel::Base,
        &ret(3500.0, 4100.0, 0.0, 2203.0),
    );
    bate(canto.expect("canto").retangulo, 3500.0, 4000.0, 0.0, 2200.0);
}

#[test]
fn previa_bate_com_o_criado_na_sala_e_numa_sala_girada() {
    let retangulos = [
        ret(503.0, 1297.0, 38.0, 866.0),
        ret(-60.0, 700.0, 1395.0, 2104.0),
        ret(3500.0, 4100.0, 0.0, 2203.0),
    ];
    for tipo in TipoDeMovel::TODOS {
        for r in retangulos {
            let mut c: Cena = cena(2800.0);
            let f = face_de(&c, c.baixo, 2000.0, -75.0);
            bate_com_o_criado(&mut c.projeto, &f, tipo, r);

            let mut g = sala_girada(Sentido::OesteLeste, LadoReferencia::Centro, 30.0, false);
            let fg = face_da_sala_girada(&g, 30.0);
            bate_com_o_criado(&mut g.projeto, &fg, tipo, r);
        }
    }
}

// 7. Recusa: a frase é a de `criar_movel`, e nada muda no projeto.

#[test]
fn previa_recusada_tem_a_frase_de_criar_e_nao_muda_o_projeto() {
    let casos = [
        // 30 mm de largura; 3000 mm; altura de 3000 mm; altura negativa (abaixo do piso).
        (TipoDeMovel::Base, ret(500.0, 530.0, 0.0, 870.0)),
        (TipoDeMovel::Base, ret(500.0, 3500.0, 0.0, 870.0)),
        (TipoDeMovel::Aereo, ret(500.0, 1300.0, 1000.0, 4000.0)),
        (TipoDeMovel::Aereo, ret(500.0, 1300.0, -300.0, -100.0)),
    ];
    for (tipo, r) in casos {
        let mut c = cena(0.0);
        let f = face_de(&c, c.baixo, 2000.0, -75.0);
        let antes = c.projeto.moveis().iter().count();

        let prev = previa(&c.projeto, &f, tipo, &r).expect("a prévia sai");
        let frase = prev.recusa.clone().expect("a prévia recusa");
        assert!(prev.retangulo.z1 >= prev.retangulo.z0, "{tipo:?} em {r:?}");

        let erro = criar_movel(&mut c.projeto, &f, tipo, &r, &mut IdsAleatorios)
            .expect_err("criar recusa");
        assert_eq!(frase, erro, "{tipo:?} em {r:?}");
        assert_eq!(c.projeto.moveis().iter().count(), antes);
    }
    // Altura negativa: o retângulo fica sem altura (z1 = z0).
    let c = cena(0.0);
    let f = face_de(&c, c.baixo, 2000.0, -75.0);
    let prev = previa(
        &c.projeto,
        &f,
        TipoDeMovel::Aereo,
        &ret(500.0, 1300.0, -300.0, -100.0),
    )
    .expect("a prévia sai");
    assert_eq!(prev.retangulo.z0, prev.retangulo.z1);
}

#[test]
fn previa_de_desenho_invalido_sai_como_erro() {
    let c = cena(0.0);
    let f = face_de(&c, c.baixo, 2000.0, -75.0);
    let r = ret(f64::NAN, 1300.0, 0.0, 870.0);
    assert_eq!(
        previa(&c.projeto, &f, TipoDeMovel::Base, &r),
        Err(MSG_DESENHO.to_string())
    );
}

// 8. Trocar o tipo refaz a prévia.

#[test]
fn trocar_o_tipo_refaz_a_previa() {
    let c = cena(0.0);
    let f = face_de(&c, c.baixo, 2000.0, -75.0);
    let r = ret(500.0, 1300.0, 300.0, 900.0);
    let como_base = previa(&c.projeto, &f, TipoDeMovel::Base, &r).expect("base");
    let como_aereo = previa(&c.projeto, &f, TipoDeMovel::Aereo, &r).expect("aéreo");
    bate(como_base.retangulo, 500.0, 1300.0, 0.0, 900.0);
    bate(como_aereo.retangulo, 500.0, 1300.0, 300.0, 900.0);
}
