//! Canto diagonal (onda 3, motor 11): o caso principal do briefing (2.3) e as variações que
//! mudam a geometria: porta, rodapé, espelhado, lado das dobradiças, ângulo fora de 45°, inválidos
//! e recálculo. Os números saem da geometria do briefing (|D| = 480,83 para t = 340 e wS = 340).

mod comum;

use chapas::CodigoPendencia;
use chapas::pontos_de_partida::MateriaisPartida;
use chapas::verificacao::{Nivel, verificar};
use chapas::{Geracao, IdsSequenciais, recalcular_movel};
use comum::*;
use modelo::*;

fn materiais_f2c() -> MateriaisPartida {
    MateriaisPartida {
        caixa: id(MDF18),
        fundo: id(MDF6),
        frente: id(MDF18),
        fita_caixa: Some(id(FITA)),
        fita_frente: Some(id(FITA)),
    }
}

fn molde() -> Receita {
    chapas::pontos_de_partida::balcao(&materiais_f2c(), &ferragens_partida())
}

fn trecho(largura: f64, base: Base, raiz: Vao, frentes: Vec<Frente>) -> Trecho {
    let mut t = molde().trechos.remove(0);
    t.caixa.largura = mm(largura);
    t.caixa.altura = mm(720.0);
    t.caixa.profundidade = mm(560.0);
    t.caixa.base = base;
    t.caixa.tampo = Tampo::Inteiro;
    t.interior = raiz;
    t.frentes = frentes;
    t
}

fn livre(no: u32, itens: Vec<Item>) -> Vao {
    Vao {
        no,
        conteudo: Conteudo::Livre(itens),
    }
}

fn prateleiras(no: u32, quantidade: u8) -> Item {
    Item::PrateleirasRegulaveis {
        no,
        quantidade,
        recuo: mm(20.0),
    }
}

fn porta(lado: LadoPorta) -> Frente {
    Frente {
        no: 30,
        cobre: vec![10],
        tipo: TipoFrente::Porta { lado },
        sobreposicao: Sobreposicao::Total,
        dobradica: Some(id(DOBRADICA)),
        puxador: Some(id(PUXADOR)),
        pistao: None,
        ligacao: None,
        correr: None,
    }
}

fn base_pes() -> Base {
    Base::Pes {
        altura: mm(100.0),
        recuo_rodape: mm(50.0),
    }
}

fn receita_em_l(virada: Lado, b_largura: f64, porta_de_a: Option<LadoPorta>) -> Receita {
    let frentes = porta_de_a.map(|l| vec![porta(l)]).unwrap_or_default();
    let a = trecho(
        900.0,
        base_pes(),
        livre(10, vec![prateleiras(11, 1)]),
        frentes,
    );
    let b = trecho(b_largura, base_pes(), livre(20, vec![]), vec![]);
    let mut r = molde();
    r.trechos = vec![a, b];
    r.cantos = vec![Canto {
        virada,
        passa: Passa::Primeiro,
        tipo: TipoDeCanto::Diagonal,
        regua: mm(0.0),
    }];
    r.proximo_no = 1000;
    r
}

/// O caso principal do briefing 2.3: A 900 (passa) com `Porta { Esquerda }`, B 340 vazio, `Direita`.
fn caso_principal() -> Receita {
    receita_em_l(Lado::Direita, 340.0, Some(LadoPorta::Esquerda))
}

/// Distância com sinal de `p` à reta `a → b`, em mm (positiva à esquerda de quem anda de a para b).
fn distancia(a: (f64, f64), b: (f64, f64), p: [f64; 3]) -> f64 {
    let (dx, dy) = (b.0 - a.0, b.1 - a.1);
    let n = dx.hypot(dy);
    ((dx) * (p[1] - a.1) - (dy) * (p[0] - a.0)) / n
}

fn chapa_de(g: &Geracao, papel: Papel, trecho: u8, no: u32) -> Option<&Chapa> {
    let chave = Chave::no_trecho(trecho, no, papel, 0);
    g.chapas
        .iter()
        .map(|c| &c.chapa)
        .find(|c| c.chave() == Some(&chave))
}

fn codigos(g: &Geracao) -> Vec<CodigoPendencia> {
    g.pendencias.iter().map(|p| p.codigo).collect()
}

#[test]
fn caso_principal_nao_acusa_frente_nem_regra() {
    let g = gerar_simples(&caso_principal(), &[]);
    let c = codigos(&g);
    assert!(!c.contains(&CodigoPendencia::FrenteInvalida), "{c:?}");
    assert!(!c.contains(&CodigoPendencia::MedidaImpossivel), "{c:?}");
    assert!(!c.contains(&CodigoPendencia::RegraNaoServe), "{c:?}");
}

#[test]
fn porta_tem_477_8_de_largura_e_a_face_de_dentro_cai_sobre_d() {
    let g = gerar_simples(&caso_principal(), &[]);
    let p = chapa_de(&g, Papel::Porta, 0, 30).expect("porta");
    assert_eq!(p.comprimento.mm().round(), 717.0);
    assert!(
        (p.largura.mm() - 477.8).abs() < 0.05,
        "largura {}",
        p.largura.mm()
    );
    // A face de dentro: o plano local z = 18 (a espessura), os cantos (0,0), (W,0), (0,larg).
    let d_a = (0.0, 0.0);
    let d_b = (340.0, -340.0);
    for (x, y) in [(0.0, 0.0), (0.0, p.largura.mm())] {
        let q = p.posicao.aplicar([x, y, p.espessura.mm()]);
        assert!(distancia(d_a, d_b, q).abs() < 0.01, "fora de D: {q:?}");
    }
    // A porta gira −45°: o eixo da largura sai na direção de D.
    let ini = p.posicao.aplicar([0.0, 0.0, 0.0]);
    let fim = p.posicao.aplicar([0.0, p.largura.mm(), 0.0]);
    let (ux, uy) = (fim[0] - ini[0], fim[1] - ini[1]);
    let n = ux.hypot(uy);
    assert!(
        (ux / n - std::f64::consts::FRAC_1_SQRT_2).abs() < 1e-6
            && (uy / n + std::f64::consts::FRAC_1_SQRT_2).abs() < 1e-6
    );
}

#[test]
fn rodape_diagonal_sai_recuado_e_sem_rodapes_retos() {
    let g = gerar_simples(&caso_principal(), &[]);
    assert!(
        chapa_de(&g, Papel::Rodape, 1, 20).is_none(),
        "rodapé reto de B saiu"
    );
    let r = chapa_de(&g, Papel::Rodape, 0, 10).expect("rodapé diagonal de A");
    assert!(
        (r.comprimento.mm() - 462.8).abs() < 0.05,
        "comprimento {}",
        r.comprimento.mm()
    );
    // A face de fora do rodapé (a 68 mm = recuo 50 + espessura 18) de D, no lado de dentro.
    let q = r.posicao.aplicar([0.0, 0.0, 0.0]);
    assert!(
        (distancia((0.0, 0.0), (340.0, -340.0), q).abs() - 68.0).abs() < 0.01,
        "{q:?}"
    );
}

#[test]
fn espelhado_e_a_porta_sobre_d_do_outro_lado() {
    let g = gerar_simples(
        &receita_em_l(Lado::Esquerda, 340.0, Some(LadoPorta::Direita)),
        &[],
    );
    let p = chapa_de(&g, Papel::Porta, 0, 30).expect("porta espelhada");
    assert!((p.largura.mm() - 477.8).abs() < 0.05);
    // Canto de P em (900, 0); S vai para (560, −340): a reta de D.
    for (x, y) in [(0.0, 0.0), (0.0, p.largura.mm())] {
        let q = p.posicao.aplicar([x, y, p.espessura.mm()]);
        assert!(
            distancia((900.0, 0.0), (560.0, -340.0), q).abs() < 0.01,
            "{q:?}"
        );
    }
}

#[test]
fn porta_de_b_sai_no_mesmo_lugar_final() {
    let direita = gerar_simples(
        &receita_em_l(Lado::Direita, 340.0, Some(LadoPorta::Esquerda)),
        &[],
    );
    let de_b = gerar_simples(
        &receita_em_l(Lado::Direita, 340.0, Some(LadoPorta::Direita)),
        &[],
    );
    let p1 = chapa_de(&direita, Papel::Porta, 0, 30).expect("porta de P");
    let p2 = chapa_de(&de_b, Papel::Porta, 0, 30).expect("porta com dobradiça em B");
    let a = p1.posicao.aplicar([0.0, 0.0, 0.0]);
    let b = p2.posicao.aplicar([0.0, 0.0, 0.0]);
    // A diferença de 0,03 mm é a largura W arredondada a 0,1 mm (477,8, e não 477,83), que sobra
    // no extremo ancorado em S quando a porta gira a partir de S (ver o relatório da onda 3).
    assert!(
        a.iter().zip(b.iter()).all(|(x, y)| (x - y).abs() < 0.05),
        "{a:?} != {b:?}"
    );
}

#[test]
fn angulo_fora_de_45_pende_e_a_geometria_sai() {
    let g = gerar_simples(
        &receita_em_l(Lado::Direita, 400.0, Some(LadoPorta::Esquerda)),
        &[],
    );
    let pendeu = g.pendencias.iter().any(|p| p.mensagem.contains("não 45"));
    assert!(pendeu, "{:?}", codigos(&g));
    assert!(chapa_de(&g, Papel::Porta, 0, 30).is_some());
}

#[test]
fn b_com_prateleira_cai_em_aberto_com_pendencia_de_canto() {
    let mut r = caso_principal();
    r.trechos[1].interior = livre(20, vec![prateleiras(21, 1)]);
    let g = gerar_simples(&r, &[]);
    assert!(
        g.pendencias
            .iter()
            .any(|p| p.mensagem.contains("canto diagonal")),
        "{:?}",
        codigos(&g)
    );
}

#[test]
fn recalculo_do_canto_diagonal_e_estavel() {
    let a = gerar_simples(&caso_principal(), &[]);
    let b = gerar_simples(&caso_principal(), &[]);
    let pos = |g: &Geracao| -> Vec<String> {
        g.chapas
            .iter()
            .map(|c| format!("{:?}", c.chapa.posicao.aplicar([0.0, 0.0, 0.0])))
            .collect()
    };
    assert_eq!(pos(&a), pos(&b));
}

#[test]
fn caso_principal_passa_na_verificacao_sem_erro() {
    let mut projeto = projeto_com(Some(caso_principal()));
    let mut ids = IdsSequenciais::novo(1);
    recalcular_movel(&mut projeto, id(MOVEL), &mut ids).expect("recalcular");
    let achados = verificar(&projeto);
    let erros: Vec<_> = achados
        .iter()
        .filter(|a| a.nivel == Nivel::Erro)
        .map(|a| format!("{:?}", a.codigo))
        .collect();
    assert!(erros.is_empty(), "{erros:?}");
}

#[test]
fn base_de_s_leva_o_recorte_triangular_da_frente() {
    let g = gerar_simples(&caso_principal(), &[]);
    let base = chapa_de(&g, Papel::Base, 1, 20).expect("base de B");
    let recortes = base
        .usinagens
        .iter()
        .filter(|u| matches!(u, Usinagem::Recorte { .. }))
        .count();
    assert_eq!(recortes, 1, "{:?}", base.usinagens);
}

#[test]
fn prateleira_de_a_tem_recorte_na_diagonal() {
    let g = gerar_simples(&caso_principal(), &[]);
    let pr = chapa_de(&g, Papel::PrateleiraRegulavel, 0, 11).expect("prateleira de A");
    let recortes = pr
        .usinagens
        .iter()
        .filter(|u| matches!(u, Usinagem::Recorte { .. }))
        .count();
    assert!(recortes >= 1, "{:?}", pr.usinagens);
}
