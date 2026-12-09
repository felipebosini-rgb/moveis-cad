//! Canto diagonal (onda 3, motor 12): o caso principal do briefing (2.3) e as variações que
//! mudam a geometria: porta, rodapé, espelhado, lado das dobradiças, ângulo fora de 45°, inválidos
//! e recálculo. Os números saem da geometria do briefing (|D| = 480,83 para t = 340 e wS = 340).

mod comum;

use chapas::motor::FerragemGerada;
use chapas::pontos_de_partida::MateriaisPartida;
use chapas::verificacao::{Nivel, verificar};
use chapas::{CodigoPendencia, Geracao, IdsSequenciais, recalcular_movel};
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
    receita_em_l_com_a(virada, 900.0, b_largura, porta_de_a)
}

/// Como [`receita_em_l`], com a largura de A dada: `t = wP − 560` (a profundidade de B é 560).
/// Com A de 760 e B de 500, `t = 200` e `wS = 500`: a frente a 68,2°.
fn receita_em_l_com_a(
    virada: Lado,
    a_largura: f64,
    b_largura: f64,
    porta_de_a: Option<LadoPorta>,
) -> Receita {
    let frentes = porta_de_a.map(|l| vec![porta(l)]).unwrap_or_default();
    let a = trecho(
        a_largura,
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
fn porta_tem_441_8_de_largura_e_a_face_de_dentro_cai_sobre_d() {
    let g = gerar_simples(&caso_principal(), &[]);
    let p = chapa_de(&g, Papel::Porta, 0, 30).expect("porta");
    assert_eq!(p.comprimento.mm().round(), 717.0);
    assert!(
        (p.largura.mm() - 441.8).abs() < 0.05,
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
fn rodape_diagonal_sai_so_de_a_com_as_pontas_nos_planos_de_fora() {
    let g = gerar_simples(&caso_principal(), &[]);
    assert!(
        chapa_de(&g, Papel::Rodape, 1, 20).is_none(),
        "rodapé reto de B saiu"
    );
    let r = chapa_de(&g, Papel::Rodape, 0, 10).expect("rodapé diagonal de A");
    // |D| = 480,83; s1 = |D| + r·t/wS = 480,83 + 50 = 530,8; s0 = −50: comprimento 580,8.
    assert!(
        (r.comprimento.mm() - 580.8).abs() < 0.05,
        "comprimento {}",
        r.comprimento.mm()
    );
    assert!((r.largura.mm() - 100.0).abs() < 0.05);
    assert!((r.espessura.mm() - 18.0).abs() < 0.05);
    pontas_do_rodape_nos_planos(r, (0.0, 0.0), (340.0, -340.0), 0.0, -340.0, (900.0, -340.0));
}

/// Confere a face de fora do rodapé (a 50 mm de D, do lado de fora): as duas pontas dela caem nos
/// planos `x = x_plano` (a face de fora da lateral de P) e `y = y_plano` (a da lateral de S), com
/// 0,1 mm de tolerância, e os oito cantos ficam na caixa envolvente do móvel (0..x_max × y_min..560
/// × 0..820, com `envolvente = (x_max, y_min)`). `a → b` é a diagonal D no plano do móvel.
fn pontas_do_rodape_nos_planos(
    r: &Chapa,
    a: (f64, f64),
    b: (f64, f64),
    x_plano: f64,
    y_plano: f64,
    envolvente: (f64, f64),
) {
    let (x_max, y_min) = envolvente;
    let (c, l, e) = (r.comprimento.mm(), r.largura.mm(), r.espessura.mm());
    let mut cantos = Vec::new();
    for x in [0.0, c] {
        for y in [0.0, l] {
            for z in [0.0, e] {
                cantos.push(r.posicao.aplicar([x, y, z]));
            }
        }
    }
    for q in &cantos {
        assert!(
            (-0.1..=x_max + 0.1).contains(&q[0])
                && (y_min - 0.1..=560.1).contains(&q[1])
                && (-0.1..=820.1).contains(&q[2]),
            "canto fora da caixa envolvente: {q:?}"
        );
    }
    let de_fora: Vec<&[f64; 3]> = cantos
        .iter()
        .filter(|q| (distancia(a, b, **q).abs() - 50.0).abs() < 0.1)
        .collect();
    assert_eq!(de_fora.len(), 4, "face de fora: {cantos:?}");
    assert!(
        de_fora.iter().any(|q| (q[0] - x_plano).abs() < 0.1),
        "nenhuma ponta de fora no plano x = {x_plano}: {de_fora:?}"
    );
    assert!(
        de_fora.iter().any(|q| (q[1] - y_plano).abs() < 0.1),
        "nenhuma ponta de fora no plano y = {y_plano}: {de_fora:?}"
    );
}

#[test]
fn espelhado_e_a_porta_sobre_d_do_outro_lado() {
    let g = gerar_simples(
        &receita_em_l(Lado::Esquerda, 340.0, Some(LadoPorta::Direita)),
        &[],
    );
    let p = chapa_de(&g, Papel::Porta, 0, 30).expect("porta espelhada");
    assert!((p.largura.mm() - 441.8).abs() < 0.05);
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
    // A largura W é arredondada a 0,1 mm (441,8, e não 441,83): a sobra de 0,03 mm é dividida
    // metade em cada ponta, para a porta ancorada em P e a ancorada em B caírem no mesmo lugar.
    assert!(
        a.iter().zip(b.iter()).all(|(x, y)| (x - y).abs() < 0.01),
        "{a:?} != {b:?}"
    );
}

/// Os oito cantos da porta girada (duas faces, com a largura e a espessura da peça) no plano do
/// móvel: `(x, y)` de cada um.
fn cantos_da_porta_no_movel(p: &Chapa) -> Vec<(f64, f64)> {
    let (c, l, e) = (p.comprimento.mm(), p.largura.mm(), p.espessura.mm());
    let mut v = Vec::new();
    for x in [0.0, c] {
        for y in [0.0, l] {
            for z in [0.0, e] {
                let q = p.posicao.aplicar([x, y, z]);
                v.push((q[0], q[1]));
            }
        }
    }
    v
}

/// Confere que todos os cantos da porta girada ficam do lado de dentro dos planos de fora das
/// laterais, com 0,05 mm: x ≥ 0 na virada Direita (x ≤ `wp` na Esquerda) e y ≥ −`ws` nas duas.
fn confere_porta_dentro_dos_planos(g: &Geracao, virada: Lado, wp: f64, ws: f64) {
    let p = chapa_de(g, Papel::Porta, 0, 30).expect("porta");
    for (x, y) in cantos_da_porta_no_movel(p) {
        let dentro_de_x = match virada {
            Lado::Direita => x >= -0.05,
            Lado::Esquerda => x <= wp + 0.05,
        };
        assert!(
            dentro_de_x && y >= -ws - 0.05,
            "canto da porta fora dos planos: ({x:.3}, {y:.3}) na virada {virada:?}"
        );
    }
}

#[test]
fn porta_a_45_fica_dentro_dos_planos_com_recuo_de_19_5_por_ponta() {
    // |D| = 480,83 (t = wS = 340). Cada ponta recua efr·wS/t + borda = 18 + 1,5 = 19,5 (o canto de
    // fora da porta, a 18 da face de dentro, pede s ≥ 18 no plano de P e s ≤ |D| − 18 no de S).
    // W = 480,83 − 2·19,5 = 441,83, arredondado a 441,8; a sobra de 0,03 vai metade em cada ponta.
    for lado in [LadoPorta::Esquerda, LadoPorta::Direita] {
        let g = gerar_simples(&receita_em_l(Lado::Direita, 340.0, Some(lado)), &[]);
        let p = chapa_de(&g, Papel::Porta, 0, 30).expect("porta");
        assert!((p.largura.mm() - 441.8).abs() < 0.05, "{}", p.largura.mm());
        confere_porta_dentro_dos_planos(&g, Lado::Direita, 900.0, 340.0);
    }
    // Com a dobradiça em A, a porta começa a 19,5 + 0,016 de pp: a ponta de pp fica a 19,5 do canto.
    let g = gerar_simples(&caso_principal(), &[]);
    let p = chapa_de(&g, Papel::Porta, 0, 30).expect("porta");
    let inicio = p.posicao.aplicar([0.0, 0.0, p.espessura.mm()]);
    let d_pp = (inicio[0] * inicio[0] + inicio[1] * inicio[1]).sqrt();
    assert!((d_pp - 19.516).abs() < 0.05, "{d_pp}");
}

#[test]
fn porta_a_45_fica_dentro_dos_planos_nas_quatro_combinacoes() {
    // Duas viradas, com a dobradiça em A (lado de P) e em B (lado de S).
    for (virada, lado) in [
        (Lado::Direita, LadoPorta::Esquerda),
        (Lado::Direita, LadoPorta::Direita),
        (Lado::Esquerda, LadoPorta::Direita),
        (Lado::Esquerda, LadoPorta::Esquerda),
    ] {
        let g = gerar_simples(&receita_em_l(virada, 340.0, Some(lado)), &[]);
        let p = chapa_de(&g, Papel::Porta, 0, 30).expect("porta");
        assert!((p.largura.mm() - 441.8).abs() < 0.05, "{virada:?} {lado:?}");
        confere_porta_dentro_dos_planos(&g, virada, 900.0, 340.0);
    }
}

#[test]
fn porta_fora_de_45_fica_dentro_dos_planos_nas_duas_viradas() {
    // A 760 e B 500: t = 200, wS = 500, frente a atan(500/200) = 68,2°. |D| = 538,52; recuo de P
    // = 18·500/200 + 1,5 = 46,5; recuo de S = 18·200/500 + 1,5 = 8,7; W = 483,3.
    for (virada, wp, lado) in [
        (Lado::Direita, 760.0, LadoPorta::Esquerda),
        (Lado::Direita, 760.0, LadoPorta::Direita),
        (Lado::Esquerda, 760.0, LadoPorta::Direita),
        (Lado::Esquerda, 760.0, LadoPorta::Esquerda),
    ] {
        let g = gerar_simples(&receita_em_l_com_a(virada, wp, 500.0, Some(lado)), &[]);
        let p = chapa_de(&g, Papel::Porta, 0, 30).expect("porta");
        assert!(
            (p.largura.mm() - 483.3).abs() < 0.05,
            "{virada:?} {lado:?}: {}",
            p.largura.mm()
        );
        confere_porta_dentro_dos_planos(&g, virada, wp, 500.0);
        assert!(
            pends(&g).iter().any(|m| m.contains("porta a 68,2°")),
            "{:?}",
            pends(&g)
        );
    }
}

#[test]
fn rodape_fora_de_45_tem_as_pontas_nos_planos_nas_duas_viradas() {
    // A 760 e B 500 (t = 200, wS = 500): |D| = 538,52; s0 = −50·500/200 = −125 e s1 = |D| + 50·200/500
    // = 558,52; comprimento 683,52. As pontas da face de fora caem nos planos de P e de S.
    let g = gerar_simples(
        &receita_em_l_com_a(Lado::Direita, 760.0, 500.0, Some(LadoPorta::Esquerda)),
        &[],
    );
    let r = chapa_de(&g, Papel::Rodape, 0, 10).expect("rodapé diagonal de A");
    assert!(
        (r.comprimento.mm() - 683.5).abs() < 0.1,
        "{}",
        r.comprimento.mm()
    );
    pontas_do_rodape_nos_planos(r, (0.0, 0.0), (200.0, -500.0), 0.0, -500.0, (760.0, -500.0));
    let g = gerar_simples(
        &receita_em_l_com_a(Lado::Esquerda, 760.0, 500.0, Some(LadoPorta::Direita)),
        &[],
    );
    let r = chapa_de(&g, Papel::Rodape, 0, 10).expect("rodapé diagonal espelhado");
    assert!(
        (r.comprimento.mm() - 683.5).abs() < 0.1,
        "{}",
        r.comprimento.mm()
    );
    pontas_do_rodape_nos_planos(
        r,
        (760.0, 0.0),
        (560.0, -500.0),
        760.0,
        -500.0,
        (760.0, -500.0),
    );
}

#[test]
fn espelhado_dobradica_em_a_vai_na_lateral_direita_de_a() {
    // Esquerda com a porta de A: a dobradiça fica do lado de P (x = 900), na LateralDireita de A.
    let g = gerar_simples(&espelhado(), &[]);
    let lateral = id_de(&g, Papel::LateralDireita, 0, 10).expect("lateral direita de A");
    let porta_id = id_de(&g, Papel::Porta, 0, 30).expect("porta");
    let dobradicas = com_dobradica(&g);
    assert_eq!(dobradicas.len(), 2, "{dobradicas:?}");
    for f in &dobradicas {
        assert!(
            f.ferragem.chapas.contains(&lateral),
            "{:?}",
            f.ferragem.chapas
        );
        assert!(f.ferragem.chapas.contains(&porta_id));
    }
    assert!(!codigos(&g).contains(&CodigoPendencia::FrenteInvalida));
}

#[test]
fn espelhado_dobradica_em_b_vai_na_lateral_esquerda_de_b() {
    // Esquerda com a porta do lado de B: a dobradiça fica na LateralEsquerda de B (x de 0 a 560),
    // com a folha ancorada em S. Nada de FrenteInvalida, e a verificação não acusa erro.
    let r = receita_em_l(Lado::Esquerda, 340.0, Some(LadoPorta::Esquerda));
    let g = gerar_simples(&r, &[]);
    let lateral_b = id_de(&g, Papel::LateralEsquerda, 1, 20).expect("lateral esquerda de B");
    let porta_id = id_de(&g, Papel::Porta, 0, 30).expect("porta");
    let dobradicas = com_dobradica(&g);
    assert_eq!(dobradicas.len(), 2, "{dobradicas:?}");
    for f in &dobradicas {
        assert!(
            f.ferragem.chapas.contains(&lateral_b),
            "{:?}",
            f.ferragem.chapas
        );
        assert!(f.ferragem.chapas.contains(&porta_id));
    }
    assert!(
        !codigos(&g).contains(&CodigoPendencia::FrenteInvalida),
        "{:?}",
        pends(&g)
    );
    let mut projeto = projeto_com(Some(r));
    let mut ids = IdsSequenciais::novo(1);
    recalcular_movel(&mut projeto, id(MOVEL), &mut ids).expect("recalcular");
    assert!(erros(&projeto).is_empty(), "{:?}", erros(&projeto));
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
    // A B de 400 (wS = 400): o rodapé tem as pontas nos planos de P (x = 0) e de S (y = −400).
    let r = chapa_de(&g, Papel::Rodape, 0, 10).expect("rodapé diagonal de A");
    pontas_do_rodape_nos_planos(r, (0.0, 0.0), (340.0, -400.0), 0.0, -400.0, (900.0, -400.0));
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

fn espelhado() -> Receita {
    receita_em_l(Lado::Esquerda, 340.0, Some(LadoPorta::Direita))
}

/// O id da chapa gerada com a chave `(trecho, no, papel)`.
fn id_de(g: &Geracao, papel: Papel, trecho: u8, no: u32) -> Option<Id<Chapa>> {
    let chave = Chave::no_trecho(trecho, no, papel, 0);
    g.chapas
        .iter()
        .find(|c| c.chapa.chave() == Some(&chave))
        .map(|c| c.id)
}

/// Os furos da face principal, em micrômetros (x, y, Ø, profundidade), ordenados.
fn furos(c: &Chapa) -> Vec<(i64, i64, i64, i64)> {
    let um = |m: Medida| (m.mm() * 1000.0).round() as i64;
    let mut v: Vec<_> = c
        .usinagens
        .iter()
        .filter_map(|u| match u {
            Usinagem::Furo {
                face: Face::Principal,
                x,
                y,
                diametro,
                profundidade,
                ..
            } => Some((um(*x), um(*y), um(*diametro), um(*profundidade))),
            _ => None,
        })
        .collect();
    v.sort();
    v
}

/// A porta de 441,8 de sobreposição total, com a dobradiça à esquerda, feita reta: a referência
/// dos furos da porta diagonal. Um trecho de 444,8 dá porta de 441,8 (a folga é 3 mm).
fn porta_reta_de_441_8() -> Receita {
    let mut r = molde();
    r.trechos = vec![trecho(
        444.8,
        base_pes(),
        livre(10, vec![]),
        vec![porta(LadoPorta::Esquerda)],
    )];
    r.cantos.clear();
    r.proximo_no = 1000;
    r
}

fn com_dobradica(g: &Geracao) -> Vec<&FerragemGerada> {
    g.ferragens
        .iter()
        .filter(|f| f.ferragem.item == id::<ItemFerragem>(DOBRADICA))
        .collect()
}

#[test]
fn caso_principal_dobradica_na_lateral_em_q() {
    // Q é a quina da porta em pp (x = 0): a dobradiça vai na LateralEsquerda de A, com as duas
    // dobradiças (calços) e a porta. Nada de FrenteInvalida.
    let g = gerar_simples(&caso_principal(), &[]);
    let lateral = id_de(&g, Papel::LateralEsquerda, 0, 10).expect("lateral esquerda de A");
    let porta_id = id_de(&g, Papel::Porta, 0, 30).expect("porta");
    let dobradicas = com_dobradica(&g);
    assert_eq!(dobradicas.len(), 2, "{dobradicas:?}");
    for f in &dobradicas {
        assert!(
            f.ferragem.chapas.contains(&lateral),
            "{:?}",
            f.ferragem.chapas
        );
        assert!(f.ferragem.chapas.contains(&porta_id));
    }
    assert!(!codigos(&g).contains(&CodigoPendencia::FrenteInvalida));
}

#[test]
fn caso_principal_furos_da_porta_iguais_aos_de_porta_reta() {
    // Coordenadas locais da porta: caneco (Ø35) a 22,5 da borda da dobradiça, nas alturas 100 e
    // 617; puxador (Ø5, prof. 18) no lado oposto, a 50 da borda da porta, em y = 391,8. A porta
    // reta de 441,8 com a dobradiça à esquerda tem exatamente estes mesmos furos.
    let diagonal = gerar_simples(&caso_principal(), &[]);
    let reta = gerar_simples(&porta_reta_de_441_8(), &[]);
    let pd = chapa_de(&diagonal, Papel::Porta, 0, 30).expect("porta diagonal");
    let pr = chapa_de(&reta, Papel::Porta, 0, 30).expect("porta reta");
    assert!(
        (pr.largura.mm() - 441.8).abs() < 0.05,
        "{}",
        pr.largura.mm()
    );
    assert_eq!(furos(pd), furos(pr));
    assert!(furos(pd).contains(&(100_000, 22_500, 35_000, 12_500)));
    assert!(furos(pd).contains(&(617_000, 22_500, 35_000, 12_500)));
}

#[test]
fn caso_principal_puxador_do_lado_oposto_a_dobradica() {
    // O puxador (Ø5, prof. 18) fica no lado oposto ao caneco: y acima da metade da porta (441,8).
    let g = gerar_simples(&caso_principal(), &[]);
    let pd = chapa_de(&g, Papel::Porta, 0, 30).expect("porta");
    let meio = pd.largura.mm() / 2.0;
    let puxador: Vec<_> = pd
        .usinagens
        .iter()
        .filter_map(|u| match u {
            Usinagem::Furo {
                y,
                diametro,
                profundidade,
                ..
            } if (diametro.mm() - 5.0).abs() < 1e-6 && (profundidade.mm() - 18.0).abs() < 1e-6 => {
                Some(y.mm())
            }
            _ => None,
        })
        .collect();
    assert_eq!(puxador.len(), 2, "{puxador:?}");
    assert!(
        puxador.iter().all(|y| *y > meio),
        "{puxador:?} (meio {meio})"
    );
}

#[test]
fn porta_com_dobradica_em_b_tem_calco_na_lateral_direita_de_b() {
    let r = receita_em_l(Lado::Direita, 340.0, Some(LadoPorta::Direita));
    let g = gerar_simples(&r, &[]);
    let lateral_b = id_de(&g, Papel::LateralDireita, 1, 20).expect("lateral direita de B");
    let porta_id = id_de(&g, Papel::Porta, 0, 30).expect("porta");
    let dobradicas = com_dobradica(&g);
    assert_eq!(dobradicas.len(), 2, "{dobradicas:?}");
    for f in &dobradicas {
        assert!(
            f.ferragem.chapas.contains(&lateral_b),
            "{:?}",
            f.ferragem.chapas
        );
        assert!(f.ferragem.chapas.contains(&porta_id));
    }
    assert!(
        !codigos(&g).contains(&CodigoPendencia::FrenteInvalida),
        "{:?}",
        pends(&g)
    );
    let mut projeto = projeto_com(Some(r));
    let mut ids = IdsSequenciais::novo(1);
    recalcular_movel(&mut projeto, id(MOVEL), &mut ids).expect("recalcular");
    assert!(erros(&projeto).is_empty(), "{:?}", erros(&projeto));
}

#[test]
fn espelhado_tem_as_peças_do_canto_e_verificacao_sem_erro() {
    let g = gerar_simples(&espelhado(), &[]);
    for (papel, trecho, no) in [
        (Papel::Base, 1, 20),
        (Papel::Tampo, 1, 20),
        (Papel::PrateleiraRegulavel, 0, 11),
        (Papel::Rodape, 0, 10),
        (Papel::Porta, 0, 30),
    ] {
        assert!(
            id_de(&g, papel.clone(), trecho, no).is_some(),
            "falta {papel:?} ({trecho}, {no})"
        );
    }
    assert_eq!(com_dobradica(&g).len(), 2);
    let mut projeto = projeto_com(Some(espelhado()));
    let mut ids = IdsSequenciais::novo(1);
    recalcular_movel(&mut projeto, id(MOVEL), &mut ids).expect("recalcular");
    assert!(erros(&projeto).is_empty(), "{:?}", erros(&projeto));
}

#[test]
fn espelhado_rodape_tem_as_pontas_nos_planos_de_fora() {
    // Com `Esquerda`, P é o trecho à direita: as pontas caem em x = 900 (face de fora da lateral
    // direita de A) e em y = −340 (a de S).
    let g = gerar_simples(&espelhado(), &[]);
    let r = chapa_de(&g, Papel::Rodape, 0, 10).expect("rodapé diagonal espelhado");
    assert!((r.comprimento.mm() - 580.8).abs() < 0.05);
    pontas_do_rodape_nos_planos(
        r,
        (900.0, 0.0),
        (560.0, -340.0),
        900.0,
        -340.0,
        (900.0, -340.0),
    );
}

/// Os pontos (x, y) da prateleira de canto, em coordenadas locais da peça: o retângulo da peça
/// (`[0, comprimento] × [0, largura]`) e os recortes dela.
fn recortes_da_prateleira(p: &Chapa) -> Vec<Vec<(f64, f64)>> {
    p.usinagens
        .iter()
        .filter_map(|u| match u {
            Usinagem::Recorte { contorno, .. } => {
                Some(contorno.iter().map(|q| (q.x.mm(), q.y.mm())).collect())
            }
            _ => None,
        })
        .collect()
}

/// Se `p` está dentro do polígono (regra par-ímpar, sem contar a borda).
fn dentro(p: (f64, f64), poligono: &[(f64, f64)]) -> bool {
    let n = poligono.len();
    let mut d = false;
    for i in 0..n {
        let (x1, y1) = poligono[i];
        let (x2, y2) = poligono[(i + 1) % n];
        if (y1 > p.1) != (y2 > p.1) && p.0 < (x2 - x1) * (p.1 - y1) / (y2 - y1) + x1 {
            d = !d;
        }
    }
    d
}

/// Confere a prateleira de canto (item 3) numa virada: `ay0 = −(322 − f)`; nenhum ponto restante
/// da prateleira do lado de fora de D' (o lado de fora da diagonal, deslocada `y0` para dentro); os
/// recortes sem área comum; e os vértices de D' a `y0` da face de dentro da porta.
fn confere_prateleira_de_canto(g: &Geracao, receita: &Receita, virada: Lado) {
    let p = chapa_de(g, Papel::PrateleiraRegulavel, 0, 11).expect("prateleira de A");
    let (c, l) = (p.comprimento.mm(), p.largura.mm());
    let em_movel = |x: f64, y: f64| {
        let q = p.posicao.aplicar([x, y, 0.0]);
        (q[0], q[1])
    };
    // ay0: a menor Y da caixa da peça no móvel.
    let ay0 = [(0.0, 0.0), (c, 0.0), (c, l), (0.0, l)]
        .into_iter()
        .map(|(x, y)| em_movel(x, y).1)
        .fold(f64::INFINITY, f64::min);
    let f = receita.padrao.prateleira.lateral.mm();
    assert!((ay0 + (322.0 - f)).abs() < 0.1, "ay0 {ay0}, f {f}");
    // Os pontos de D e D' (y0 = 20, a frente da prateleira): u = versor de pp a ps, normal para
    // dentro sinal·(−u_y, u_x).
    let (pp, ps, sinal) = match virada {
        Lado::Direita => ((0.0, 0.0), (340.0, -340.0), 1.0),
        Lado::Esquerda => ((900.0, 0.0), (560.0, -340.0), -1.0),
    };
    let dist_dentro = |q: (f64, f64)| {
        let (dx, dy): (f64, f64) = (ps.0 - pp.0, ps.1 - pp.1);
        let n = dx.hypot(dy);
        let (nx, ny) = (sinal * -dy / n, sinal * dx / n);
        (q.0 - pp.0) * nx + (q.1 - pp.1) * ny
    };
    let recortes = recortes_da_prateleira(p);
    let em_recorte = |q: (f64, f64)| recortes.iter().any(|r| dentro(q, r));
    // Os pontos da peça que sobram (fora dos recortes) estão do lado de dentro de D' (≥ y0 − 0,1).
    let passo = 0.5;
    let mut sobrando = 0;
    let mut area_comum = 0;
    let mut x = passo / 2.0;
    while x < c {
        let mut y = passo / 2.0;
        while y < l {
            let q = em_movel(x, y);
            if !em_recorte((x, y)) {
                sobrando += 1;
                assert!(
                    dist_dentro(q) >= 20.0 - 0.1,
                    "ponto restante do lado de fora de D': {q:?} ({})",
                    dist_dentro(q)
                );
            }
            let nos_dois = recortes.len() == 2 && recortes.iter().all(|r| dentro((x, y), r));
            if nos_dois {
                area_comum += 1;
            }
            y += passo;
        }
        x += passo;
    }
    assert!(sobrando > 0);
    assert_eq!(area_comum, 0, "recortes com área comum");
    // A frente da prateleira é D': os vértices dos recortes que não são canto da peça, na faixa de
    // distância de 15 a 25 mm da diagonal, estão a 20 mm (± 0,1) da face de dentro da porta.
    let mut na_frente = 0;
    for r in &recortes {
        for &(x, y) in r {
            let canto = [(0.0, 0.0), (c, 0.0), (c, l), (0.0, l)]
                .into_iter()
                .any(|(cx, cy)| (x - cx).abs() < 1e-6 && (y - cy).abs() < 1e-6);
            let dist = dist_dentro(em_movel(x, y));
            if !canto && (15.0..=25.0).contains(&dist) {
                na_frente += 1;
                assert!(
                    (dist - 20.0).abs() < 0.1,
                    "vértice a {dist} da porta: {:?}",
                    em_movel(x, y)
                );
            }
        }
    }
    assert!(na_frente >= 2, "a frente de D' não aparece nos recortes");
}

#[test]
fn prateleira_de_canto_direita_e_espelhada_seguem_o_triangulo_do_lado_certo() {
    let g = gerar_simples(&caso_principal(), &[]);
    confere_prateleira_de_canto(&g, &caso_principal(), Lado::Direita);
    let g = gerar_simples(&espelhado(), &[]);
    confere_prateleira_de_canto(&g, &espelhado(), Lado::Esquerda);
}

#[test]
fn espelhado_passa_na_verificacao_sem_aviso_de_atravessamento() {
    let mut projeto = projeto_com(Some(espelhado()));
    let mut ids = IdsSequenciais::novo(1);
    recalcular_movel(&mut projeto, id(MOVEL), &mut ids).expect("recalcular");
    let achados = verificar(&projeto);
    assert!(
        !achados
            .iter()
            .any(|a| format!("{:?}", a.codigo).contains("Atravess")),
        "{:?}",
        achados
            .iter()
            .map(|a| format!("{:?}", a.codigo))
            .collect::<Vec<_>>()
    );
    assert!(erros(&projeto).is_empty(), "{:?}", erros(&projeto));
}

#[test]
fn caso_principal_e_espelhado_sem_falso_positivo_de_furo_nem_fita() {
    // CH010 (furo de caneco perto da borda) e CH015 (borda à vista sem fita) não saem: o caneco
    // da porta diagonal é isento e a C1 da base e do tampo de B é tomada pelo recorte.
    for r in [caso_principal(), espelhado()] {
        let mut projeto = projeto_com(Some(r));
        let mut ids = IdsSequenciais::novo(1);
        recalcular_movel(&mut projeto, id(MOVEL), &mut ids).expect("recalcular");
        let achados = verificar(&projeto);
        let codigos_achados: Vec<String> =
            achados.iter().map(|a| format!("{:?}", a.codigo)).collect();
        assert!(
            !codigos_achados
                .iter()
                .any(|c| c.contains("FuroPertoDaBorda") || c.contains("BordaAVistaSemFita")),
            "{codigos_achados:?}"
        );
    }
}

#[test]
fn comparar_movel_fica_vazio_depois_de_recalcular_o_caso_principal() {
    let mut projeto = projeto_com(Some(caso_principal()));
    let mut ids = IdsSequenciais::novo(1);
    recalcular_movel(&mut projeto, id(MOVEL), &mut ids).expect("recalcular");
    let dif = chapas::comparar_movel(&projeto, id(MOVEL)).expect("comparar");
    assert!(dif.e_vazio());
}

#[test]
fn porta_diagonal_com_dobradica_pede_dobradica_de_angulo() {
    let g = gerar_simples(&caso_principal(), &[]);
    let pendencia = g
        .pendencias
        .iter()
        .find(|p| p.mensagem.contains("porta a 45,0°"))
        .expect("pendência de 45,0°");
    assert_eq!(pendencia.codigo, CodigoPendencia::ReceitaAdaptada);
    assert!(pendencia.mensagem.contains("calço angular"));
    // Sem dobradica na receita, a pendência não sai (a porta sai sem ferragem de dobradiça).
    let mut r = caso_principal();
    if let Some(f) = r.trechos[0].frentes.first_mut() {
        f.dobradica = None;
    }
    let g = gerar_simples(&r, &[]);
    assert!(
        !g.pendencias
            .iter()
            .any(|p| p.mensagem.contains("porta a 45,0°"))
    );
}

fn erros(projeto: &modelo::Projeto) -> Vec<String> {
    verificar(projeto)
        .iter()
        .filter(|a| a.nivel == Nivel::Erro)
        .map(|a| format!("{:?} {}", a.codigo, a.mensagem))
        .collect()
}

fn pends(g: &Geracao) -> Vec<String> {
    g.pendencias
        .iter()
        .map(|p| format!("{:?} | {}", p.codigo, p.mensagem))
        .collect()
}

/// Um U com dois cantos diagonais (cada um inválido: o diagonal é só para móvel em L).
fn receita_em_u() -> Receita {
    let mut u = caso_principal();
    let c = trecho(340.0, base_pes(), livre(40, vec![]), vec![]);
    u.trechos = vec![
        trecho(340.0, base_pes(), livre(5, vec![]), vec![]),
        u.trechos[0].clone(),
        c,
    ];
    u.trechos[1].interior = livre(10, vec![]);
    u.trechos[1].frentes = vec![];
    u.cantos = vec![
        Canto {
            virada: Lado::Esquerda,
            passa: Passa::Segundo,
            tipo: TipoDeCanto::Diagonal,
            regua: mm(0.0),
        },
        Canto {
            virada: Lado::Direita,
            passa: Passa::Primeiro,
            tipo: TipoDeCanto::Diagonal,
            regua: mm(0.0),
        },
    ];
    u
}

#[test]
fn u_com_diagonal_cai_em_duas_pendencias_de_em_l() {
    let g = gerar_simples(&receita_em_u(), &[]);
    let n = g
        .pendencias
        .iter()
        .filter(|p| p.mensagem.contains("só para móvel em L"))
        .count();
    assert_eq!(n, 2, "{:?}", pends(&g));
}

#[test]
fn altura_diferente_cai_em_duas_pendencias() {
    let mut r = caso_principal();
    r.trechos[1].caixa.altura = mm(700.0);
    let g = gerar_simples(&r, &[]);
    let n = g
        .pendencias
        .iter()
        .filter(|p| p.mensagem.contains("canto diagonal") || p.mensagem.contains("mesma altura"))
        .count();
    assert_eq!(n, 2, "{:?}", pends(&g));
    assert!(
        chapa_de(&g, Papel::LateralEsquerda, 1, 20).is_some(),
        "lateral de B voltou"
    );
}

#[test]
fn a_com_travessas_pede_tampo_inteiro() {
    let mut r = caso_principal();
    r.trechos[0].caixa.tampo = Tampo::Travessas { largura: mm(100.0) };
    let g = gerar_simples(&r, &[]);
    assert!(
        g.pendencias
            .iter()
            .any(|p| p.mensagem.contains("tampo inteiro")),
        "{:?}",
        pends(&g)
    );
}

/// O id da chapa `(papel, trecho, no)` no projeto recalculado.
fn id_no_projeto(projeto: &Projeto, papel: Papel, trecho: u8, no: u32) -> Id<Chapa> {
    let chave = Chave::no_trecho(trecho, no, papel, 0);
    projeto
        .chapas_do_movel(id(MOVEL))
        .find(|(_, c)| c.chave() == Some(&chave))
        .map(|(i, _)| i)
        .expect("chapa no projeto")
}

/// Projeto do caso principal, recalculado.
fn projeto_recalculado(receita: Receita) -> Projeto {
    let mut projeto = projeto_com(Some(receita));
    let mut ids = IdsSequenciais::novo(1);
    recalcular_movel(&mut projeto, id(MOVEL), &mut ids).expect("recalcular");
    projeto
}

#[test]
fn recorte_que_toma_a_borda_sem_fita_acusa_ch015_com_a_borda_inclinada() {
    // A base de B tem a C1 inteira tomada pelo triângulo: a borda nova (a diagonal) fica à vista.
    // Sem fita no recorte, a CH015 aparece; com a fita, não.
    let mut projeto = projeto_recalculado(caso_principal());
    let base_b = id_no_projeto(&projeto, Papel::Base, 1, 20);
    projeto
        .transacao("tirar a fita dos recortes da base de B", |tx| {
            tx.alterar(base_b, |c| {
                for u in &mut c.usinagens {
                    if let Usinagem::Recorte { fita, .. } = u {
                        *fita = None;
                    }
                }
            })
        })
        .expect("transação");
    let achados = verificar(&projeto);
    let ch015: Vec<_> = achados
        .iter()
        .filter(|a| format!("{:?}", a.codigo).contains("BordaAVistaSemFita"))
        .collect();
    assert_eq!(ch015.len(), 1, "{:?}", erros(&projeto));
    assert!(
        ch015[0].mensagem.contains("a borda inclinada do recorte"),
        "{}",
        ch015[0].mensagem
    );
}

#[test]
fn recorte_que_toma_a_borda_com_fita_nao_acusa_ch015() {
    let projeto = projeto_recalculado(caso_principal());
    let achados = verificar(&projeto);
    assert!(
        !achados
            .iter()
            .any(|a| format!("{:?}", a.codigo).contains("BordaAVistaSemFita")),
        "{:?}",
        achados
            .iter()
            .map(|a| format!("{:?}", a.codigo))
            .collect::<Vec<_>>()
    );
}

/// Motor defensivo (I2): uma receita à mão com o diagonal fora da regra (t = 0,1 e t = 20, B 340)
/// não gera o diagonal. O canto cai no aberto com pendência, nenhuma peça sai com medida ≤ 0 e
/// nenhuma passa da caixa do móvel (A + B na planta).
#[test]
fn diagonal_fora_da_regra_cai_no_aberto_com_pendencia_e_nenhuma_peca_sai_errada() {
    for a in [560.1, 580.0] {
        let r = receita_em_l_com_a(Lado::Direita, a, 340.0, Some(LadoPorta::Esquerda));
        let g = gerar_simples(&r, &[]);
        assert!(
            g.pendencias
                .iter()
                .any(|p| p.mensagem.contains("canto diagonal")),
            "A {a}: {:?}",
            codigos(&g)
        );
        for c in &g.chapas {
            let (comprimento, largura) = (c.chapa.comprimento.mm(), c.chapa.largura.mm());
            assert!(
                comprimento > 0.0 && largura > 0.0,
                "A {a}: peça sem medida {:?}",
                c.chapa
            );
            assert!(
                comprimento <= a + 340.0 && largura <= a + 340.0,
                "A {a}: peça maior que o móvel: {comprimento} × {largura}"
            );
        }
    }
}

/// Um L com A (passa, com a porta) e B (para), as duas de profundidade `d`, e o recuo do rodapé de
/// A `recuo` (I2 do PR A).
fn em_l_com_profundidade(a: f64, b: f64, d: f64, recuo: f64) -> Receita {
    let mut r = receita_em_l_com_a(Lado::Direita, a, b, Some(LadoPorta::Esquerda));
    for t in &mut r.trechos {
        t.caixa.profundidade = mm(d);
    }
    r.trechos[0].caixa.base = Base::Pes {
        altura: mm(100.0),
        recuo_rodape: mm(recuo),
    };
    r
}

/// O canto saiu aberto por causa do diagonal (a pendência de `diagonal_invalido_que_para`).
fn saiu_aberto(g: &Geracao) -> bool {
    g.pendencias
        .iter()
        .any(|p| p.mensagem.contains("canto diagonal entre"))
}

/// I2: o balcão raso (profundidade 300, A 450, B 259, a 59,9°, recuo 100) cabe, e continua
/// diagonal. A diagonal da caixa (wP × wS) recusava esse caso; o critério é o das pontas do rodapé.
#[test]
fn balcao_raso_com_recuo_100_continua_diagonal() {
    let g = gerar_simples(&em_l_com_profundidade(450.0, 259.0, 300.0, 100.0), &[]);
    assert!(!saiu_aberto(&g), "{:?}", pends(&g));
    assert!(chapa_de(&g, Papel::Porta, 0, 30).is_some());
    assert!(chapa_de(&g, Papel::Rodape, 0, 10).is_some());
}

/// I2: o balcão raso com recuo 140 também continua diagonal. A ponta em P, `r·|D|/t + efr·t/|D|`,
/// dá 288 mm (P tem 300); com a fórmula sem o recuo do canto ela passaria de 300 e cairia no aberto.
#[test]
fn balcao_raso_com_recuo_140_continua_diagonal() {
    let g = gerar_simples(&em_l_com_profundidade(450.0, 259.0, 300.0, 140.0), &[]);
    assert!(!saiu_aberto(&g), "{:?}", pends(&g));
    assert!(chapa_de(&g, Papel::Porta, 0, 30).is_some());
    assert!(chapa_de(&g, Papel::Rodape, 0, 10).is_some());
}

/// I2: a 75° com recuo 150 (A 710, B 560) o rodapé sairia pelas costas de P: a ponta em P é
/// `r·|D|/t + efr·t/|D|` = 584,4 mm, e P tem 560. O canto cai no aberto, e a pendência fala do
/// rodapé.
#[test]
fn rodape_que_sai_pelas_costas_a_75_graus_cai_no_aberto() {
    let g = gerar_simples(&em_l_com_profundidade(710.0, 560.0, 560.0, 150.0), &[]);
    assert!(saiu_aberto(&g), "{:?}", pends(&g));
    assert!(
        g.pendencias
            .iter()
            .any(|p| p.mensagem.contains("rodapé do trecho A no canto diagonal")),
        "a pendência devia falar do rodapé: {:?}",
        pends(&g)
    );
}
