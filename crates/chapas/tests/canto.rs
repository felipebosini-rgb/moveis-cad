//! Cantos em L e em U (F2a): cada trecho sai reto e o canto o gira e o posiciona no fim. Os
//! números são os da especificação do F2a (`/mnt/project-files/editor-movel-f2a/`): as caixas
//! de cada trecho, em X e Y, com a frente de cada trecho em Y = 0.

mod comum;

use std::collections::BTreeMap;

use chapas::geometria::{Eixo, caixa_envolvente};
use chapas::{Entrada, Geracao, IdsSequenciais};
use comum::*;
use modelo::*;

/// Trecho do balcão com nós próprios (`base`, `base + 1`, `base + 2`) e as medidas dadas.
fn trecho(base: u32, largura: f64, profundidade: f64) -> Trecho {
    let mut t = balcao().trechos.remove(0);
    t.caixa.largura = mm(largura);
    t.caixa.profundidade = mm(profundidade);
    t.interior.no = base;
    match &mut t.interior.conteudo {
        Conteudo::Livre(itens) => match &mut itens[0] {
            Item::PrateleirasRegulaveis { no, .. } => *no = base + 1,
            outro => panic!("item inesperado {outro:?}"),
        },
        outro => panic!("conteúdo inesperado {outro:?}"),
    }
    t.frentes[0].no = base + 2;
    t.frentes[0].cobre = vec![base];
    t
}

fn balcao() -> Receita {
    chapas::pontos_de_partida::balcao(&materiais_partida(), &ferragens_partida())
}

fn canto(virada: Lado, passa: Passa, regua: f64) -> Canto {
    Canto {
        virada,
        passa,
        tipo: TipoDeCanto::Cego,
        regua: mm(regua),
    }
}

/// Receita de trechos (largura, profundidade) com os cantos dados.
fn receita(medidas: &[(f64, f64)], cantos: Vec<Canto>) -> Receita {
    let mut r = balcao();
    r.trechos = medidas
        .iter()
        .enumerate()
        .map(|(i, (l, p))| trecho(3 * i as u32, *l, *p))
        .collect();
    r.cantos = cantos;
    r.proximo_no = 3 * medidas.len() as u32;
    r
}

/// Envelope (X, Y) das peças do corpo do trecho `i` (laterais, base, tampo, fundo, rodapé):
/// as frentes ficam de fora, porque avançam para Y negativo e não são o corpo da caixa.
fn corpo(g: &Geracao, i: u8) -> ((f64, f64), (f64, f64)) {
    let mut x = (f64::MAX, f64::MIN);
    let mut y = (f64::MAX, f64::MIN);
    for c in &g.chapas {
        let Some(k) = c.chapa.chave() else { continue };
        if k.trecho != i {
            continue;
        }
        let corpo = matches!(
            k.papel,
            Papel::LateralEsquerda
                | Papel::LateralDireita
                | Papel::Base
                | Papel::Tampo
                | Papel::Fundo
                | Papel::Rodape
        );
        if !corpo {
            continue;
        }
        let caixa = caixa_envolvente(&c.chapa).expect("geometria");
        let (x0, x1) = caixa.faixa(Eixo::X);
        let (y0, y1) = caixa.faixa(Eixo::Y);
        x = (x.0.min(x0.mm()), x.1.max(x1.mm()));
        y = (y.0.min(y0.mm()), y.1.max(y1.mm()));
    }
    (x, y)
}

fn assert_faixa(obtido: (f64, f64), esperado: (f64, f64), qual: &str) {
    let tol = 0.05;
    assert!(
        (obtido.0 - esperado.0).abs() < tol && (obtido.1 - esperado.1).abs() < tol,
        "{qual}: obtido {obtido:?}, esperado {esperado:?}"
    );
}

#[test]
fn l_com_a_passando_e_b_parando_a_esquerda() {
    // Especificação 4.1: A 1000 × 560 passa; B 800 × 560 para na frente de A, à esquerda.
    let g = gerar_simples(
        &receita(
            &[(1000.0, 560.0), (800.0, 560.0)],
            vec![canto(Lado::Esquerda, Passa::Primeiro, 0.0)],
        ),
        &[],
    );
    assert_faixa(corpo(&g, 0).0, (0.0, 1000.0), "A em X");
    assert_faixa(corpo(&g, 0).1, (0.0, 560.0), "A em Y");
    assert_faixa(corpo(&g, 1).0, (0.0, 560.0), "B em X");
    assert_faixa(corpo(&g, 1).1, (-800.0, 0.0), "B em Y");
}

#[test]
fn l_com_regua_de_50_e_virada_direita() {
    // Especificação 4.2: B vai para o lado direito de A e fica 50 mm à frente dele.
    let g = gerar_simples(
        &receita(
            &[(1000.0, 560.0), (800.0, 560.0)],
            vec![canto(Lado::Direita, Passa::Primeiro, 50.0)],
        ),
        &[],
    );
    assert_faixa(corpo(&g, 1).0, (440.0, 1000.0), "B em X");
    assert_faixa(corpo(&g, 1).1, (-850.0, -50.0), "B em Y");
}

#[test]
fn l_com_b_passando_e_a_parando() {
    // O trecho que passa é o B (índice 1): a origem fica nele e o A para na sua frente.
    let g = gerar_simples(
        &receita(
            &[(800.0, 560.0), (1000.0, 560.0)],
            vec![canto(Lado::Direita, Passa::Segundo, 0.0)],
        ),
        &[],
    );
    assert_faixa(corpo(&g, 1).0, (0.0, 1000.0), "B em X");
    assert_faixa(corpo(&g, 1).1, (0.0, 560.0), "B em Y");
    assert_faixa(corpo(&g, 0).0, (440.0, 1000.0), "A em X");
    assert_faixa(corpo(&g, 0).1, (-800.0, 0.0), "A em Y");
}

#[test]
fn u_com_fundo_passando_e_asas_nos_dois_lados() {
    // Especificação 4.3: B 1400 × 560 no fundo; A 600 × 560 à esquerda; C 600 × 560 à direita.
    let g = gerar_simples(
        &receita(
            &[(600.0, 560.0), (1400.0, 560.0), (600.0, 560.0)],
            vec![
                canto(Lado::Esquerda, Passa::Segundo, 0.0),
                canto(Lado::Direita, Passa::Primeiro, 0.0),
            ],
        ),
        &[],
    );
    assert_faixa(corpo(&g, 1).0, (0.0, 1400.0), "fundo em X");
    assert_faixa(corpo(&g, 1).1, (0.0, 560.0), "fundo em Y");
    assert_faixa(corpo(&g, 0).0, (0.0, 560.0), "asa A em X");
    assert_faixa(corpo(&g, 0).1, (-600.0, 0.0), "asa A em Y");
    assert_faixa(corpo(&g, 2).0, (840.0, 1400.0), "asa C em X");
    assert_faixa(corpo(&g, 2).1, (-600.0, 0.0), "asa C em Y");
}

/// Envelope (X, Y, Z) das peças de `papel` do trecho `i`, e a primeira delas.
fn envelope_do_papel(g: &Geracao, i: u8, papel: Papel) -> ([(f64, f64); 3], &Chapa) {
    let mut env = [(f64::MAX, f64::MIN); 3];
    let mut primeira = None;
    for c in &g.chapas {
        let Some(k) = c.chapa.chave() else { continue };
        if k.trecho != i || k.papel != papel {
            continue;
        }
        primeira.get_or_insert(&c.chapa);
        let caixa = caixa_envolvente(&c.chapa).expect("geometria");
        for (e, eixo) in env.iter_mut().zip([Eixo::X, Eixo::Y, Eixo::Z]) {
            let (a, b) = caixa.faixa(eixo);
            e.0 = e.0.min(a.mm());
            e.1 = e.1.max(b.mm());
        }
    }
    let peca = primeira.unwrap_or_else(|| panic!("sem peça {papel:?} no trecho {i}"));
    (env, peca)
}

fn assert_regua(env: [(f64, f64); 3], x: (f64, f64), y: (f64, f64), z: (f64, f64), qual: &str) {
    assert_faixa(env[0], x, &format!("{qual} em X"));
    assert_faixa(env[1], y, &format!("{qual} em Y"));
    assert_faixa(env[2], z, &format!("{qual} em Z"));
}

#[test]
fn regua_do_l_direita_fica_na_folga_de_b_com_as_medidas_da_chapa() {
    // Especificação 2.1: B 800 × 560 para do lado direito de A (1000 × 560), régua 50. A régua
    // fica em X ∈ [422, 440] e Y ∈ [−50, 0], na altura da lateral de B nessa ponta (x = 0).
    let g = gerar_simples(
        &receita(
            &[(1000.0, 560.0), (800.0, 560.0)],
            vec![canto(Lado::Direita, Passa::Primeiro, 50.0)],
        ),
        &[],
    );
    let (regua, peca) = envelope_do_papel(&g, 1, Papel::Regua);
    let (lateral, _) = envelope_do_papel(&g, 1, Papel::LateralEsquerda);
    assert_regua(
        regua,
        (422.0, 440.0),
        (-50.0, 0.0),
        lateral[2],
        "régua do L direita",
    );
    // A chapa: comprimento = altura, largura = R, espessura = a frente de B (MDF 18).
    assert_faixa(
        (peca.comprimento.mm(), 0.0),
        (lateral[2].1 - lateral[2].0, 0.0),
        "comprimento",
    );
    assert_faixa((peca.largura.mm(), 0.0), (50.0, 0.0), "largura");
    assert_faixa((peca.espessura.mm(), 0.0), (18.0, 0.0), "espessura");
    let k = peca.chave().expect("a régua tem chave");
    assert_eq!((k.trecho, k.indice), (1, 0), "a régua é do trecho que para");
}

#[test]
fn regua_do_l_esquerda_fica_na_folga_de_b() {
    // Especificação 2.1: com virada Esquerda, B fica em X ∈ [0, 560] e a régua em X ∈ [560, 578].
    let g = gerar_simples(
        &receita(
            &[(1000.0, 560.0), (800.0, 560.0)],
            vec![canto(Lado::Esquerda, Passa::Primeiro, 50.0)],
        ),
        &[],
    );
    let (lateral, _) = envelope_do_papel(&g, 1, Papel::LateralDireita);
    let (regua, _) = envelope_do_papel(&g, 1, Papel::Regua);
    assert_regua(
        regua,
        (560.0, 578.0),
        (-50.0, 0.0),
        lateral[2],
        "régua do L esquerda",
    );
    assert_faixa(corpo(&g, 1).0, (0.0, 560.0), "B em X");
}

#[test]
fn u_com_regua_de_50_nos_dois_cantos() {
    // Especificação 2.1: o U da seção 4.3 do F2a com régua 50 nos dois cantos. As asas descem para
    // Y ∈ [−650, −50] e as réguas ficam em X ∈ [560, 578] (a de A) e X ∈ [822, 840] (a de C).
    let g = gerar_simples(
        &receita(
            &[(600.0, 560.0), (1400.0, 560.0), (600.0, 560.0)],
            vec![
                canto(Lado::Esquerda, Passa::Segundo, 50.0),
                canto(Lado::Direita, Passa::Primeiro, 50.0),
            ],
        ),
        &[],
    );
    let (lateral_a, _) = envelope_do_papel(&g, 0, Papel::LateralDireita);
    let (regua_a, _) = envelope_do_papel(&g, 0, Papel::Regua);
    assert_regua(
        regua_a,
        (560.0, 578.0),
        (-50.0, 0.0),
        lateral_a[2],
        "régua da asa A",
    );
    let (lateral_c, _) = envelope_do_papel(&g, 2, Papel::LateralEsquerda);
    let (regua_c, _) = envelope_do_papel(&g, 2, Papel::Regua);
    assert_regua(
        regua_c,
        (822.0, 840.0),
        (-50.0, 0.0),
        lateral_c[2],
        "régua da asa C",
    );
    assert_faixa(corpo(&g, 0).1, (-650.0, -50.0), "asa A em Y");
    assert_faixa(corpo(&g, 2).1, (-650.0, -50.0), "asa C em Y");
    assert_faixa(corpo(&g, 1).0, (0.0, 1400.0), "fundo em X");
}

#[test]
fn regua_zero_nao_gera_peca_de_regua() {
    // Com régua 0 o canto não tem peça: o L e o U saem como antes da régua (motor 6).
    let g = gerar_simples(
        &receita(
            &[(1000.0, 560.0), (800.0, 560.0)],
            vec![canto(Lado::Direita, Passa::Primeiro, 0.0)],
        ),
        &[],
    );
    assert!(g.chapas.iter().all(|c| c.chapa.papel != Papel::Regua));
}

#[test]
fn erro_de_um_trecho_diz_qual_trecho_falhou() {
    // S3: com mais de um trecho, o erro do motor diz o trecho. O B tem um material de fita no lugar
    // da chapa da caixa (não é uma chapa): o erro é o do B, e o texto começa por "trecho B".
    let mut r = receita(
        &[(1000.0, 560.0), (800.0, 560.0)],
        vec![canto(Lado::Direita, Passa::Primeiro, 50.0)],
    );
    r.trechos[1].caixa.material_caixa = id(FITA);
    let cat = catalogo();
    let vazio_c = BTreeMap::new();
    let vazio_f = BTreeMap::new();
    let erro = chapas::gerar(
        &Entrada {
            movel: id(MOVEL),
            receita: &r,
            ajustes: &[],
            catalogo: &cat,
            chapas_existentes: &vazio_c,
            ferragens_existentes: &vazio_f,
        },
        &mut IdsSequenciais::novo(INICIO_IDS),
    )
    .expect_err("o material do B não é chapa");
    let texto = erro.to_string();
    assert!(texto.starts_with("trecho B: "), "{texto}");
    assert!(texto.contains("não é uma chapa"), "{texto}");
    // Com um trecho só, o erro não ganha prefixo de trecho.
    let mut um = receita(&[(1000.0, 560.0)], Vec::new());
    um.trechos[0].caixa.material_caixa = id(FITA);
    let erro = chapas::gerar(
        &Entrada {
            movel: id(MOVEL),
            receita: &um,
            ajustes: &[],
            catalogo: &cat,
            chapas_existentes: &vazio_c,
            ferragens_existentes: &vazio_f,
        },
        &mut IdsSequenciais::novo(INICIO_IDS),
    )
    .expect_err("o material da caixa não é chapa");
    assert!(!erro.to_string().starts_with("trecho"), "{erro}");
}
