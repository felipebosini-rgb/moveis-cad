//! Revisão do PR 34, camadas: M2 (a camada atual vai e volta no DXF, e a `0` congelada não se
//! perde) e M4 (`Defpoints` não é nome novo).

mod comum;

use cad2d::documento::{Camada, Documento2D};
use cad2d::edicao::{Recusa, congelar_camada, definir_camada_atual, renomear_camada};
use cad2d::ler_dxf;

fn grava_e_abre(d: &Documento2D) -> (String, Documento2D) {
    let g = cad2d::gravar_dxf(d).expect("gravar");
    let texto = String::from_utf8_lossy(&g.bytes).replace("\r\n", "\n");
    (texto, ler_dxf(&g.bytes).expect("abrir").documento)
}

/// O valor do `$CLAYER` do arquivo.
fn clayer(texto: &str) -> String {
    let k = texto.find("$CLAYER").expect("$CLAYER");
    texto[k..].lines().nth(2).expect("valor").trim().to_owned()
}

/// M2 (a sonda `s5b`): com a camada atual PAREDE a `0` pode ser congelada (C5); gravar e abrir
/// conserva as duas coisas: a `0` congelada e a camada atual PAREDE (`$CLAYER`).
#[test]
fn camada_zero_congelada_e_camada_atual_sobrevivem_ao_dxf() {
    let mut d = Documento2D::novo();
    d.camadas.push(Camada::nova("PAREDE"));
    assert!(definir_camada_atual(&mut d, "PAREDE").mudou);
    let r = congelar_camada(&mut d, "0", true);
    assert!(r.mudou, "{}", r.mensagem());
    let (texto, relido) = grava_e_abre(&d);
    assert_eq!(clayer(&texto), "PAREDE");
    assert_eq!(relido.nome_da_camada_atual(), "PAREDE");
    assert_eq!(relido.camada("0").map(|c| c.congelada), Some(true));
    // Regravar o que foi aberto dá os mesmos bytes (ponto fixo).
    let de_novo = cad2d::gravar_dxf(&relido).expect("regravar").bytes;
    assert_eq!(de_novo, cad2d::gravar_dxf(&d).expect("gravar").bytes);
}

/// M2: documento sem camada atual grava `$CLAYER = 0` (como sempre) e a `0` nunca sai congelada
/// quando é a atual.
#[test]
fn sem_camada_atual_o_clayer_continua_zero_e_a_atual_nao_sai_congelada() {
    let mut d = Documento2D::novo();
    let (texto, relido) = grava_e_abre(&d);
    assert_eq!(clayer(&texto), "0");
    assert_eq!(relido.camada_atual, None);
    // Documento fora das regras (a 0 é a atual e está congelada): o DXF é válido, a 0 sai livre.
    d.camadas[0].congelada = true;
    let (_, relido) = grava_e_abre(&d);
    assert_eq!(relido.camada("0").map(|c| c.congelada), Some(false));
}

/// M2: a camada atual que não existe na tabela, ou está congelada, volta a ser a `0` no arquivo.
#[test]
fn camada_atual_invalida_vira_zero_no_arquivo() {
    let mut d = Documento2D::novo();
    d.camada_atual = Some("NAO_EXISTE".into());
    let (texto, relido) = grava_e_abre(&d);
    assert_eq!(clayer(&texto), "0");
    assert_eq!(relido.camada_atual, None);
    let mut d = Documento2D::novo();
    let mut gelo = Camada::nova("GELO");
    gelo.congelada = true;
    d.camadas.push(gelo);
    d.camada_atual = Some("GELO".into());
    let (texto, relido) = grava_e_abre(&d);
    assert_eq!(clayer(&texto), "0");
    assert_eq!(relido.camada_atual, None);
}

/// M2: a leitura de um `$CLAYER` que é a `0` (qualquer caixa) deixa `camada_atual` vazia (`None`
/// = `0`), e o de uma camada que existe vira `Some` com o nome da tabela.
#[test]
fn leitura_do_clayer() {
    let mut d = Documento2D::novo();
    d.camadas.push(Camada::nova("Parede"));
    let g = cad2d::gravar_dxf(&d).expect("gravar");
    let texto = String::from_utf8_lossy(&g.bytes).replace("\r\n", "\n");
    let com =
        |valor: &str| texto.replacen("$CLAYER\n  8\n0\n", &format!("$CLAYER\n  8\n{valor}\n"), 1);
    assert_ne!(com("PAREDE"), texto, "o trecho do cabeçalho existe");
    let atual = |valor: &str| {
        ler_dxf(com(valor).as_bytes())
            .expect("abrir")
            .documento
            .camada_atual
    };
    assert_eq!(atual("0"), None);
    assert_eq!(
        atual("PAREDE").as_deref(),
        Some("Parede"),
        "o nome da tabela"
    );
    assert_eq!(atual("NAO_EXISTE"), None);
}
/// M4 (a sonda `s5d`): renomear para `Defpoints` (em qualquer caixa) é recusado, e a camada que
/// seria "reservada" não nasce; renomear a camada do programa continua recusado.
#[test]
fn nao_se_renomeia_para_defpoints() {
    for nome in ["Defpoints", "defpoints", "DEFPOINTS"] {
        let mut d = Documento2D::novo();
        d.camadas.push(Camada::nova("MINHA"));
        let original = d.clone();
        let r = renomear_camada(&mut d, "MINHA", nome);
        assert!(!r.mudou, "{nome}: {}", r.mensagem());
        assert_eq!(r.recusa, Some(Recusa::CamadaReservada), "{nome}");
        assert_eq!(d, original);
    }
    // Trocar só a caixa da própria Defpoints continua recusado (a camada é do programa).
    let mut d = Documento2D::novo();
    d.camadas.push(Camada::nova("Defpoints"));
    let r = renomear_camada(&mut d, "Defpoints", "OUTRA");
    assert_eq!(r.recusa, Some(Recusa::CamadaReservada));
    // Outro nome continua valendo.
    let mut d = Documento2D::novo();
    d.camadas.push(Camada::nova("MINHA"));
    assert!(renomear_camada(&mut d, "MINHA", "OUTRA").mudou);
}
