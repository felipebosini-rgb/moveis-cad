//! Testes das correções da segunda revisão (N1, N2, m1, m2, m4, m5).
#![allow(clippy::unwrap_used)]

use modelo::{Fase, LadoReferencia, Parede};

use crate::calculo::{Quantitativos, calcular};
use crate::testes_comuns::*;

fn altura_da_parede(s: &mut Sala, indice: usize, altura: f64) {
    let id = s.paredes[indice];
    s.projeto
        .transacao("altura", |tx| {
            tx.alterar(id, |p: &mut Parede| p.altura = altura)
        })
        .unwrap();
}

fn codigos(q: &Quantitativos) -> Vec<&'static str> {
    q.avisos.iter().map(|a| a.codigo).collect()
}

// ---- N1 -------------------------------------------------------------------------------------

#[test]
fn mureta_cobre_o_trecho_so_com_a_propria_altura() {
    let mut s = sala_simples(Contorno::NoEixo);
    altura_da_parede(&mut s, 2, 1100.0);
    let q = calcular(&s.projeto, &perfil_exato());
    let l = &q.acabamentos[0];
    // Três paredes de 2,70 (4 + 3 + 3 m) e a mureta de 1,10 sobre os 4 m do norte.
    let esperado = 10.0 * l.altura_parede_m + 4.0 * 1.1;
    assert_aprox(l.parede_bruta_m2, esperado);
    // O rodapé continua contando o trecho da mureta: 14 m menos a porta (0,80).
    assert_aprox(l.rodape_m, 13.2);
    assert!(!codigos(&q).contains(&"QT007"), "{:?}", q.avisos);
}

#[test]
fn parede_mais_alta_que_o_acabamento_e_limitada_a_ele() {
    let mut s = sala_simples(Contorno::NoEixo);
    altura_da_parede(&mut s, 0, 9000.0);
    let q = calcular(&s.projeto, &perfil_exato());
    let l = &q.acabamentos[0];
    assert_aprox(l.parede_bruta_m2, 14.0 * l.altura_parede_m);
}

#[test]
fn parede_de_altura_zero_nao_cobre_o_contorno() {
    let mut s = sala_simples(Contorno::NoEixo);
    altura_da_parede(&mut s, 2, 0.0);
    let q = calcular(&s.projeto, &perfil_exato());
    let l = &q.acabamentos[0];
    assert_aprox(l.parede_bruta_m2, 10.0 * l.altura_parede_m);
    // O QT006 diz que a parede foi ignorada, e o contorno do norte fica sem parede (QT007).
    let c = codigos(&q);
    assert!(c.contains(&"QT006"), "{c:?}");
    assert!(c.contains(&"QT007"), "{c:?}");
}

#[test]
fn onde_duas_paredes_cobrem_o_mesmo_trecho_vale_a_maior_altura() {
    let mut s = sala_simples(Contorno::NoEixo);
    // Mureta de 1,10 sobre o norte, mais uma parede de 2,70 coincidente em metade dele.
    altura_da_parede(&mut s, 2, 1100.0);
    s.inserir(parede(
        s.ambiente,
        (3000.0, 3000.0),
        (1000.0, 3000.0),
        150.0,
        2700.0,
        LadoReferencia::Centro,
        Fase::Existente,
    ));
    let q = calcular(&s.projeto, &perfil_exato());
    let l = &q.acabamentos[0];
    // Norte: as pontas da parede cheia (1000 a 3000) tocam a mureta e se estendem 75 mm
    // (150 / 2) cada uma: cobre 2,15 m e a mureta (1,10) fica com 1,85 m. As outras 3 paredes
    // têm 10 m.
    let h = l.altura_parede_m;
    assert_aprox(l.parede_bruta_m2, 10.0 * h + 1.85 * 1.1 + 2.15 * h);
    assert_aprox(l.rodape_m, 13.2);
}

// ---- N2 -------------------------------------------------------------------------------------

/// Sala com as portas 0,72, 0,82 e 0,60 x 2,10 (existentes) e as casas de comprimento dadas.
fn esquadrias_com_casas(casas: u8) -> Quantitativos {
    use modelo::TipoAbertura::Porta;
    let mut s = sala_simples(Contorno::NoEixo);
    let (sul, leste) = (s.paredes[0], s.paredes[1]);
    for (parede, posicao, largura) in [
        (sul, 100.0, 720.0),
        (sul, 1500.0, 820.0),
        (leste, 1000.0, 600.0),
    ] {
        s.inserir(abertura(
            parede,
            Porta,
            posicao,
            largura,
            2100.0,
            0.0,
            Fase::Existente,
        ));
    }
    // A porta e a janela da sala de teste saem do caminho.
    for id in [s.porta, s.janela] {
        s.projeto.transacao("remover", |tx| tx.remover(id)).unwrap();
    }
    let mut perfil = perfil_exato();
    perfil.numeros.casas_comprimento = casas;
    calcular(&s.projeto, &perfil)
}

#[test]
fn esquadrias_de_medidas_diferentes_nao_se_juntam_com_poucas_casas() {
    for casas in [0u8, 1, 2] {
        let q = esquadrias_com_casas(casas);
        assert_eq!(q.esquadrias.len(), 3, "casas {casas}: {:?}", q.esquadrias);
        // Área real: (0,72 + 0,82 + 0,60) x 2,10 = 4,494 m², com a área unitária de cada
        // porta somada pela medida real (1,512 + 1,722 + 1,26).
        let real: f64 = q
            .esquadrias
            .iter()
            .map(|e| e.quantidade as f64 * e.area_unitaria_m2)
            .sum();
        assert_aprox(real, 4.494);
        let larguras: Vec<f64> = q.esquadrias.iter().map(|e| e.largura_m).collect();
        for esperada in [0.6, 0.72, 0.82] {
            assert!(larguras.iter().any(|l| aprox(*l, esperada)), "{larguras:?}");
        }
    }
}

#[test]
fn qt009_so_quando_dois_codigos_se_escrevem_iguais() {
    let qt009 = |casas| {
        esquadrias_com_casas(casas)
            .avisos
            .iter()
            .filter(|a| a.codigo == "QT009")
            .map(|a| a.texto.clone())
            .collect::<Vec<_>>()
    };
    // 0 casa: as três portas viram "1 x 2 m" e se escrevem iguais (dois pares seguidos).
    let avisos = qt009(0);
    assert_eq!(avisos.len(), 2, "{avisos:?}");
    assert!(avisos[0].contains("P1 e P2"), "{avisos:?}");
    assert!(avisos[0].contains("com 0 casas decimais"), "{avisos:?}");
    // 1 casa: 0,6 / 0,7 / 0,8 são diferentes. 2 casas: idem.
    assert!(qt009(1).is_empty());
    assert!(qt009(2).is_empty());
}

#[test]
fn qt009_com_uma_casa_para_075_e_080() {
    use modelo::TipoAbertura::Porta;
    let mut s = sala_simples(Contorno::NoEixo);
    let sul = s.paredes[0];
    s.inserir(abertura(
        sul,
        Porta,
        100.0,
        750.0,
        2100.0,
        0.0,
        Fase::Existente,
    ));
    let mut perfil = perfil_exato();
    perfil.numeros.casas_comprimento = 1;
    let q = calcular(&s.projeto, &perfil);
    let avisos: Vec<_> = q.avisos.iter().filter(|a| a.codigo == "QT009").collect();
    assert_eq!(avisos.len(), 1, "{:?}", q.avisos);
    assert!(avisos[0].texto.contains("com 1 casa decimal"), "{avisos:?}");
}

// ---- m5 -------------------------------------------------------------------------------------

fn trocar_eixo(s: &mut Sala, indice: usize, inicio: (f64, f64), fim: (f64, f64)) {
    let id = s.paredes[indice];
    s.projeto
        .transacao("eixo", |tx| {
            tx.alterar(id, |p: &mut Parede| {
                p.inicio = ponto(inicio.0, inicio.1);
                p.fim = ponto(fim.0, fim.1);
            })
        })
        .unwrap();
}

#[test]
fn contorno_no_eixo_com_parede_aparada_na_face_da_outra_nao_da_qt007() {
    // Sul e norte de canto a canto; leste e oeste aparadas na face interna das outras (75 mm),
    // com o contorno no eixo (sonda i2_paredes_aparadas_na_face_com_contorno_no_eixo).
    let mut s = sala_simples(Contorno::NoEixo);
    trocar_eixo(&mut s, 0, (-75.0, 0.0), (4075.0, 0.0));
    trocar_eixo(&mut s, 1, (4000.0, 75.0), (4000.0, 2925.0));
    trocar_eixo(&mut s, 2, (4075.0, 3000.0), (-75.0, 3000.0));
    trocar_eixo(&mut s, 3, (0.0, 2925.0), (0.0, 75.0));
    let q = calcular(&s.projeto, &perfil_exato());
    let l = &q.acabamentos[0];
    assert!(!codigos(&q).contains(&"QT007"), "{:?}", q.avisos);
    // 14 m de contorno menos a porta (0,80); a parede bruta cobre os 14 m.
    assert_aprox(l.rodape_m, 13.2);
    assert_aprox(l.parede_bruta_m2, 14.0 * l.altura_parede_m);
}

#[test]
fn sala_fechada_desenhada_na_face_continua_igual() {
    let s = sala_simples(Contorno::NaFaceInterna);
    let q = calcular(&s.projeto, &perfil_exato());
    let l = &q.acabamentos[0];
    assert!(!codigos(&q).contains(&"QT007"), "{:?}", q.avisos);
    assert_aprox(l.rodape_m, 13.2);
    assert_aprox(l.parede_bruta_m2, 14.0 * l.altura_parede_m);
}

#[test]
fn ponta_solta_ao_lado_de_divisa_aberta_nao_se_estende() {
    // Parede sul só até 2000: a ponta em 2000 não toca outra parede, então a divisa aberta
    // continua inteira (2,00 m) e o rodapé não ganha nada.
    let mut s = sala_simples(Contorno::NoEixo);
    trocar_eixo(&mut s, 0, (0.0, 0.0), (2000.0, 0.0));
    let q = calcular(&s.projeto, &perfil_exato());
    assert_aprox(q.acabamentos[0].rodape_m, 12.0 - 0.8);
    let qt007: Vec<_> = q.avisos.iter().filter(|a| a.codigo == "QT007").collect();
    assert_eq!(qt007.len(), 1, "{:?}", q.avisos);
    assert!(qt007[0].texto.contains("2,00 m"), "{}", qt007[0].texto);
}
