//! Canto aberto (F2c-1, motor 8): o trecho que para não tem lateral na ponta de canto; no lugar
//! entra o reforço de canto, e o vão do canto recebe a prateleira de canto do trecho que passa
//! (com recorte). Os números são os da especificação do F2c-1 (seções 3.4 e 3.5), com
//! `/mnt/project-files/editor-movel-f2c/especificacao-f2c1.md`. As receitas dos exemplos são
//! montadas à mão aqui (os pontos de partida do editor são da etapa 4).
//!
//! Padrão: o do balcão de fábrica, com caixa e frente de 18 mm e fundo de 6 mm (rasgo a 18 mm
//! da traseira), `prateleira.lateral` = 1 mm, `recuo_prateleira` = 20 mm e `reforco_de_canto` =
//! 100 mm. Yf (a face do fundo) fica em 575,8 mm para 600 mm de profundidade.

mod comum;

use chapas::geometria::{Eixo, caixa_envolvente};
use chapas::pontos_de_partida::MateriaisPartida;
use chapas::verificacao::Codigo;
use chapas::{CodigoPendencia, IdsSequenciais, motor::Geracao, recalcular_movel, verificar};
use comum::*;
use modelo::*;

/// Face do fundo de 600 mm de profundidade (ver o cabeçalho).
const YF: f64 = 575.8;
/// Tolerância das conferências em mm.
const TOL: f64 = 0.05;

fn materiais_f2c() -> MateriaisPartida {
    MateriaisPartida {
        caixa: id(MDF18),
        fundo: id(MDF6),
        frente: id(MDF18),
        fita_caixa: Some(id(FITA)),
        fita_frente: Some(id(FITA)),
    }
}

/// O padrão do balcão de fábrica, com caixa e frente de 18 mm.
fn molde() -> Receita {
    chapas::pontos_de_partida::balcao(&materiais_f2c(), &ferragens_partida())
}

fn trecho(largura: f64, altura: f64, profundidade: f64, base: Base, raiz: Vao) -> Trecho {
    let mut t = molde().trechos.remove(0);
    t.caixa.largura = mm(largura);
    t.caixa.altura = mm(altura);
    t.caixa.profundidade = mm(profundidade);
    t.caixa.base = base;
    t.caixa.tampo = Tampo::Inteiro;
    t.interior = raiz;
    t.frentes = Vec::new();
    t
}

fn livre(no: u32, itens: Vec<Item>) -> Vao {
    Vao {
        no,
        conteudo: Conteudo::Livre(itens),
    }
}

fn dividido(no: u32, sentido: Sentido, partes: Vec<(Tamanho, Vao)>) -> Vao {
    Vao {
        no,
        conteudo: Conteudo::Dividido {
            sentido,
            partes: partes
                .into_iter()
                .map(|(tamanho, vao)| Parte::nova(tamanho, vao))
                .collect(),
        },
    }
}

fn prateleiras(no: u32, quantidade: u8) -> Item {
    Item::PrateleirasRegulaveis {
        no,
        quantidade,
        recuo: mm(20.0),
    }
}

fn aberto(virada: Lado, passa: Passa) -> Canto {
    Canto {
        virada,
        passa,
        tipo: TipoDeCanto::Aberto,
        regua: mm(0.0),
    }
}

fn cego(virada: Lado, passa: Passa) -> Canto {
    Canto {
        tipo: TipoDeCanto::Cego,
        ..aberto(virada, passa)
    }
}

/// O mesmo canto com a régua (folga, ou coluna de canto no aberto) de `regua` mm.
fn com_regua(canto: Canto, regua: f64) -> Canto {
    Canto {
        regua: mm(regua),
        ..canto
    }
}

fn receita_com(trechos: Vec<Trecho>, cantos: Vec<Canto>) -> Receita {
    let mut r = molde();
    r.trechos = trechos;
    r.cantos = cantos;
    r.proximo_no = 1000;
    r
}

// ---------- L: A (passa) 1600 × 2200 × 600, B (para) 1000 × 2200 × 600 ----------

/// A (P): parte de canto à direita com 600 livres e 4 prateleiras (nós 12 e 13); a outra parte
/// livre, sem nada.
fn a_l() -> Trecho {
    a_l_de(600.0)
}

/// O mesmo A (P) com a profundidade dada.
fn a_l_de(profundidade: f64) -> Trecho {
    trecho(
        1600.0,
        2200.0,
        profundidade,
        Base::Chao,
        dividido(
            10,
            Sentido::Vertical,
            vec![
                (Tamanho::Proporcao(1), livre(11, vec![])),
                (
                    Tamanho::Fixo(mm(600.0)),
                    livre(12, vec![prateleiras(13, 4)]),
                ),
            ],
        ),
    )
}

/// B (S): a parte da ponta de canto (400 livres, nó 21) é o vão do canto; a outra tem 4
/// prateleiras (nós 22 e 23).
fn b_l(altura: f64, base: Base, profundidade: f64, canto: Vao) -> Trecho {
    trecho(
        1000.0,
        altura,
        profundidade,
        base,
        dividido(
            20,
            Sentido::Vertical,
            vec![
                (Tamanho::Fixo(mm(400.0)), canto),
                (Tamanho::Proporcao(1), livre(22, vec![prateleiras(23, 4)])),
            ],
        ),
    )
}

fn l_com(canto: Canto, b: Trecho) -> Receita {
    receita_com(vec![a_l(), b], vec![canto])
}

// ---------- U: B (passa nos dois) 1800; A (esquerda) e C (direita) 1000 ----------

/// A (S do canto 0, `virada = Esquerda`): o vão do canto é a última parte (400 livres, nó 32).
fn a_u() -> Trecho {
    trecho(
        1000.0,
        2200.0,
        600.0,
        Base::Chao,
        dividido(
            30,
            Sentido::Vertical,
            vec![
                (Tamanho::Proporcao(1), livre(31, vec![])),
                (Tamanho::Fixo(mm(400.0)), livre(32, vec![])),
            ],
        ),
    )
}

/// B (P nos dois cantos): a parte da esquerda (600, nó 41) e a da direita (600, nó 44) têm 4
/// prateleiras; a do meio (nó 43) é livre.
fn b_u() -> Trecho {
    trecho(
        1800.0,
        2200.0,
        600.0,
        Base::Chao,
        dividido(
            40,
            Sentido::Vertical,
            vec![
                (
                    Tamanho::Fixo(mm(600.0)),
                    livre(41, vec![prateleiras(42, 4)]),
                ),
                (Tamanho::Proporcao(1), livre(43, vec![])),
                (
                    Tamanho::Fixo(mm(600.0)),
                    livre(44, vec![prateleiras(45, 4)]),
                ),
            ],
        ),
    )
}

/// C (S do canto 1, `virada = Direita`): o vão do canto é a primeira parte (400 livres, nó 51).
fn c_u() -> Trecho {
    trecho(
        1000.0,
        2200.0,
        600.0,
        Base::Chao,
        dividido(
            50,
            Sentido::Vertical,
            vec![
                (Tamanho::Fixo(mm(400.0)), livre(51, vec![])),
                (Tamanho::Proporcao(1), livre(52, vec![])),
            ],
        ),
    )
}

fn u_com(c0: Canto, c1: Canto) -> Receita {
    receita_com(vec![a_u(), b_u(), c_u()], vec![c0, c1])
}

// ---------- conferências ----------

fn chave_pr(trecho: u8, no: u32, i: u16) -> Chave {
    Chave::no_trecho(trecho, no, Papel::PrateleiraRegulavel, i)
}

fn peca<'g>(g: &'g Geracao, k: &Chave) -> &'g Chapa {
    g.chapas
        .iter()
        .map(|c| &c.chapa)
        .find(|c| c.chave() == Some(k))
        .unwrap_or_else(|| panic!("sem peça {k:?}"))
}

fn existe(g: &Geracao, k: &Chave) -> bool {
    g.chapas.iter().any(|c| c.chapa.chave() == Some(k))
}

/// Faixas (X, Y, Z) da peça no móvel, em mm.
fn mundo(c: &Chapa) -> [(f64, f64); 3] {
    let caixa = caixa_envolvente(c).expect("geometria");
    [Eixo::X, Eixo::Y, Eixo::Z].map(|e| {
        let (a, b) = caixa.faixa(e);
        (a.mm(), b.mm())
    })
}

fn assert_faixa(obtido: (f64, f64), esperado: (f64, f64), qual: &str) {
    assert!(
        (obtido.0 - esperado.0).abs() < TOL && (obtido.1 - esperado.1).abs() < TOL,
        "{qual}: obtido {obtido:?}, esperado {esperado:?}"
    );
}

fn assert_mundo(c: &Chapa, x: (f64, f64), y: (f64, f64), z: (f64, f64), qual: &str) {
    let [ox, oy, oz] = mundo(c);
    assert_faixa(ox, x, &format!("{qual} em X"));
    assert_faixa(oy, y, &format!("{qual} em Y"));
    assert_faixa(oz, z, &format!("{qual} em Z"));
}

/// O retângulo de um recorte (x0, x1, y0, y1), conferindo que o contorno tem 4 pontos e que é
/// anti-horário (área positiva).
fn retangulo(pontos: &[Ponto2]) -> (f64, f64, f64, f64) {
    assert_eq!(pontos.len(), 4, "recorte com {} pontos", pontos.len());
    let xs: Vec<f64> = pontos.iter().map(|p| p.x.mm()).collect();
    let ys: Vec<f64> = pontos.iter().map(|p| p.y.mm()).collect();
    let area: f64 = (0..4)
        .map(|i| {
            let j = (i + 1) % 4;
            xs[i] * ys[j] - xs[j] * ys[i]
        })
        .sum::<f64>()
        / 2.0;
    assert!(area > 0.0, "contorno não é anti-horário: {pontos:?}");
    let min = |v: &[f64]| v.iter().copied().fold(f64::MAX, f64::min);
    let max = |v: &[f64]| v.iter().copied().fold(f64::MIN, f64::max);
    (min(&xs), max(&xs), min(&ys), max(&ys))
}

/// Os recortes de uma peça (o retângulo de cada um, na ordem em que a peça os tem).
fn recortes(c: &Chapa) -> Vec<(f64, f64, f64, f64)> {
    c.usinagens
        .iter()
        .filter_map(|u| match u {
            Usinagem::Recorte { contorno, .. } => Some(retangulo(contorno)),
            _ => None,
        })
        .collect()
}

fn assert_recortes(c: &Chapa, esperados: &[(f64, f64, f64, f64)], qual: &str) {
    let obtidos = recortes(c);
    assert_eq!(
        obtidos.len(),
        esperados.len(),
        "{qual}: recortes {obtidos:?}"
    );
    for (o, e) in obtidos.iter().zip(esperados) {
        let ok = (o.0 - e.0).abs() < TOL
            && (o.1 - e.1).abs() < TOL
            && (o.2 - e.2).abs() < TOL
            && (o.3 - e.3).abs() < TOL;
        assert!(ok, "{qual}: recorte {o:?}, esperado {e:?}");
    }
}

fn tem_pendencia(g: &Geracao, codigo: CodigoPendencia, texto: &str) -> bool {
    g.pendencias
        .iter()
        .any(|p| p.codigo == codigo && p.mensagem.contains(texto))
}

/// A pendência de canto aberto (qualquer uma).
fn tem_pendencia_de_canto(g: &Geracao) -> bool {
    tem_pendencia(g, CodigoPendencia::ReceitaAdaptada, "canto aberto")
}

// ---------- exemplos 3.4 e 3.5 ----------

#[test]
fn exemplo_3_4_l_direita_reforco_e_prateleira_de_canto() {
    let r = l_com(
        aberto(Lado::Direita, Passa::Primeiro),
        b_l(2200.0, Base::Chao, 600.0, livre(21, vec![])),
    );
    let g = gerar_simples(&r, &[]);
    assert!(g.pendencias.is_empty(), "pendências: {:?}", g.pendencias);

    // Reforço de B: no mundo X ∈ [1000, 1100], Y ∈ [−18, 0], Z da lateral de B.
    let reforco = peca(&g, &Chave::no_trecho(1, 20, Papel::ReforcoDeCanto, 0));
    assert_mundo(
        reforco,
        (1000.0, 1100.0),
        (-18.0, 0.0),
        (0.0, 2200.0),
        "reforço de B",
    );
    assert_eq!(
        reforco.comprimento.mm().round(),
        2200.0,
        "reforço: comprimento é a altura"
    );
    assert_eq!(
        reforco.largura.mm().round(),
        100.0,
        "reforço: largura é o reforço"
    );

    // Sem a lateral de canto de B (a da ponta, x = 0); a outra fica.
    assert!(!existe(
        &g,
        &Chave::no_trecho(1, 20, Papel::LateralEsquerda, 0)
    ));
    assert!(existe(
        &g,
        &Chave::no_trecho(1, 20, Papel::LateralDireita, 0)
    ));

    // Prateleira de canto de A: X ∈ [983, 1581] (598), Y ∈ [−417, yf] (992,8), recortes no
    // sistema local: x ∈ [0, 118] e x ∈ [592,8, 598], y ∈ [0, 437].
    for i in 0..4 {
        let p = peca(&g, &chave_pr(0, 13, i));
        let [x, y, _] = mundo(p);
        assert_faixa(x, (983.0, 1581.0), "prateleira de canto em X");
        assert_faixa(y, (-417.0, YF), "prateleira de canto em Y");
        assert!(
            (p.comprimento.mm() - 598.0).abs() < TOL,
            "comprimento {}",
            p.comprimento
        );
        assert!(
            (p.largura.mm() - (YF + 417.0)).abs() < TOL,
            "largura {}",
            p.largura
        );
        assert_recortes(
            p,
            &[(0.0, 118.0, 0.0, 437.0), (592.8, 598.0, 0.0, 437.0)],
            "prateleira de canto",
        );
    }
}

#[test]
fn exemplo_3_4_base_e_tampo_de_s_iguais_ao_cego() {
    let b = || b_l(2200.0, Base::Chao, 600.0, livre(21, vec![]));
    let aberta = gerar_simples(&l_com(aberto(Lado::Direita, Passa::Primeiro), b()), &[]);
    let cega = gerar_simples(&l_com(cego(Lado::Direita, Passa::Primeiro), b()), &[]);
    for papel in [Papel::Base, Papel::Tampo] {
        let k = Chave::no_trecho(1, 20, papel.clone(), 0);
        assert_eq!(
            mundo(peca(&aberta, &k)),
            mundo(peca(&cega, &k)),
            "{papel:?} de B"
        );
    }
}

#[test]
fn exemplo_3_5_u_dois_cantos_abertos() {
    let g = gerar_simples(
        &u_com(
            aberto(Lado::Esquerda, Passa::Segundo),
            aberto(Lado::Direita, Passa::Primeiro),
        ),
        &[],
    );
    assert!(g.pendencias.is_empty(), "pendências: {:?}", g.pendencias);

    // Reforço de A (canto 0): X ∈ [500, 600], Y ∈ [−18, 0]; sem a lateral da ponta (direita).
    let ra = peca(&g, &Chave::no_trecho(0, 30, Papel::ReforcoDeCanto, 0));
    assert_mundo(
        ra,
        (500.0, 600.0),
        (-18.0, 0.0),
        (0.0, 2200.0),
        "reforço de A",
    );
    assert!(!existe(
        &g,
        &Chave::no_trecho(0, 30, Papel::LateralDireita, 0)
    ));
    assert!(existe(
        &g,
        &Chave::no_trecho(0, 30, Papel::LateralEsquerda, 0)
    ));

    // Reforço de C (canto 1, o espelho): X ∈ [1200, 1300], Y ∈ [−18, 0]; sem a lateral da
    // ponta (esquerda).
    let rc = peca(&g, &Chave::no_trecho(2, 50, Papel::ReforcoDeCanto, 0));
    assert_mundo(
        rc,
        (1200.0, 1300.0),
        (-18.0, 0.0),
        (0.0, 2200.0),
        "reforço de C",
    );
    assert!(!existe(
        &g,
        &Chave::no_trecho(2, 50, Papel::LateralEsquerda, 0)
    ));
    assert!(existe(
        &g,
        &Chave::no_trecho(2, 50, Papel::LateralDireita, 0)
    ));

    // Prateleira de canto de B no canto 0: X ∈ [19, 617] (598), Y ∈ [−417, yf]; recortes
    // x ∈ [0, 5,2] e x ∈ [480, 598], y ∈ [0, 437].
    for i in 0..4 {
        let p = peca(&g, &chave_pr(1, 42, i));
        let [x, y, _] = mundo(p);
        assert_faixa(x, (19.0, 617.0), "prateleira do canto 0 em X");
        assert_faixa(y, (-417.0, YF), "prateleira do canto 0 em Y");
        assert_recortes(
            p,
            &[(0.0, 5.2, 0.0, 437.0), (480.0, 598.0, 0.0, 437.0)],
            "prateleira do canto 0",
        );
    }
    // Prateleira de canto de B no canto 1 (o espelho): X ∈ [1183, 1781], recortes
    // x ∈ [0, 118] e x ∈ [592,8, 598].
    for i in 0..4 {
        let p = peca(&g, &chave_pr(1, 45, i));
        let [x, y, _] = mundo(p);
        assert_faixa(x, (1183.0, 1781.0), "prateleira do canto 1 em X");
        assert_faixa(y, (-417.0, YF), "prateleira do canto 1 em Y");
        assert_recortes(
            p,
            &[(0.0, 118.0, 0.0, 437.0), (592.8, 598.0, 0.0, 437.0)],
            "prateleira do canto 1",
        );
    }
}

#[test]
fn u_com_um_canto_cego_e_um_aberto() {
    let g = gerar_simples(
        &u_com(
            aberto(Lado::Esquerda, Passa::Segundo),
            cego(Lado::Direita, Passa::Primeiro),
        ),
        &[],
    );
    assert!(g.pendencias.is_empty(), "pendências: {:?}", g.pendencias);
    // O canto 0 é aberto: A tem reforço e a prateleira do canto esquerdo de B vira de canto.
    assert!(existe(
        &g,
        &Chave::no_trecho(0, 30, Papel::ReforcoDeCanto, 0)
    ));
    for i in 0..4 {
        assert_faixa(
            mundo(peca(&g, &chave_pr(1, 42, i)))[0],
            (19.0, 617.0),
            "canto aberto",
        );
    }
    // O canto 1 é cego: C mantém a lateral da ponta, sem reforço, e a prateleira do canto direito
    // de B continua como era (X ∈ [1183, 1781], sem recorte).
    assert!(!existe(
        &g,
        &Chave::no_trecho(2, 50, Papel::ReforcoDeCanto, 0)
    ));
    assert!(existe(
        &g,
        &Chave::no_trecho(2, 50, Papel::LateralEsquerda, 0)
    ));
    for i in 0..4 {
        let p = peca(&g, &chave_pr(1, 45, i));
        assert_faixa(mundo(p)[0], (1183.0, 1781.0), "prateleira do canto cego");
        assert!(
            recortes(p).is_empty(),
            "prateleira do canto cego sem recorte"
        );
    }
}

// ---------- pendências: cada uma com um caso que acusa e um que não acusa ----------

#[test]
fn alturas_diferentes_acusam_e_iguais_nao() {
    // Acusa: B 2000 contra A 2200. A lateral de B fica, sem reforço; a prateleira de A não muda.
    let g = gerar_simples(
        &l_com(
            aberto(Lado::Direita, Passa::Primeiro),
            b_l(2000.0, Base::Chao, 600.0, livre(21, vec![])),
        ),
        &[],
    );
    let k = Chave::no_trecho(1, 20, Papel::LateralEsquerda, 0);
    assert!(
        g.pendencias
            .iter()
            .any(|p| p.codigo == CodigoPendencia::ReceitaAdaptada
                && p.alvo == Some(Alvo::Chapa(k.clone()))
                && p.mensagem.contains("canto aberto entre A e B")
                && p.mensagem.contains("lateral de B")),
        "pendências: {:?}",
        g.pendencias
    );
    assert!(existe(&g, &k), "a lateral de B tem que ficar");
    assert!(!existe(
        &g,
        &Chave::no_trecho(1, 20, Papel::ReforcoDeCanto, 0)
    ));
    let p = peca(&g, &chave_pr(0, 13, 0));
    assert_faixa(mundo(p)[1], (20.0, YF), "prateleira de A não muda");

    // Não acusa: mesma altura.
    let g = gerar_simples(
        &l_com(
            aberto(Lado::Direita, Passa::Primeiro),
            b_l(2200.0, Base::Chao, 600.0, livre(21, vec![])),
        ),
        &[],
    );
    assert!(
        !tem_pendencia_de_canto(&g),
        "pendências: {:?}",
        g.pendencias
    );
}

#[test]
fn bases_diferentes_acusam_e_iguais_nao() {
    // Acusa: A com pés de 100 mm e B direto no chão.
    let a_pes = Base::Pes {
        altura: mm(100.0),
        recuo_rodape: mm(50.0),
    };
    let r = receita_com(
        vec![
            trecho(1600.0, 2200.0, 600.0, a_pes, a_l().interior),
            b_l(2200.0, Base::Chao, 600.0, livre(21, vec![])),
        ],
        vec![aberto(Lado::Direita, Passa::Primeiro)],
    );
    let g = gerar_simples(&r, &[]);
    assert!(tem_pendencia_de_canto(&g), "pendências: {:?}", g.pendencias);
    assert!(existe(
        &g,
        &Chave::no_trecho(1, 20, Papel::LateralEsquerda, 0)
    ));

    // Não acusa: a mesma base nos dois.
    let r = receita_com(
        vec![
            trecho(1600.0, 2200.0, 600.0, a_pes, a_l().interior),
            b_l(2200.0, a_pes, 600.0, livre(21, vec![])),
        ],
        vec![aberto(Lado::Direita, Passa::Primeiro)],
    );
    let g = gerar_simples(&r, &[]);
    assert!(
        !tem_pendencia_de_canto(&g),
        "pendências: {:?}",
        g.pendencias
    );
    assert!(existe(
        &g,
        &Chave::no_trecho(1, 20, Papel::ReforcoDeCanto, 0)
    ));
}

#[test]
fn vao_do_canto_com_item_acusa_e_vazio_nao() {
    // Acusa: há uma prateleira no vão do canto de B.
    let g = gerar_simples(
        &l_com(
            aberto(Lado::Direita, Passa::Primeiro),
            b_l(
                2200.0,
                Base::Chao,
                600.0,
                livre(21, vec![prateleiras(24, 1)]),
            ),
        ),
        &[],
    );
    assert!(
        tem_pendencia(&g, CodigoPendencia::ReceitaAdaptada, "tem itens"),
        "pendências: {:?}",
        g.pendencias
    );
    // A prateleira de A não vira de canto.
    assert_faixa(
        mundo(peca(&g, &chave_pr(0, 13, 0)))[0],
        (983.0, 1581.0),
        "não muda",
    );
    assert!(recortes(peca(&g, &chave_pr(0, 13, 0))).is_empty());

    // Não acusa: o vão do canto vazio.
    let g = gerar_simples(
        &l_com(
            aberto(Lado::Direita, Passa::Primeiro),
            b_l(2200.0, Base::Chao, 600.0, livre(21, vec![])),
        ),
        &[],
    );
    assert!(!tem_pendencia(
        &g,
        CodigoPendencia::ReceitaAdaptada,
        "tem itens"
    ));
}

#[test]
fn vao_do_canto_dividido_na_horizontal_acusa_e_vertical_nao() {
    // Acusa: o vão do canto de B está dividido na horizontal.
    let horizontal = dividido(
        21,
        Sentido::Horizontal,
        vec![
            (Tamanho::Proporcao(1), livre(25, vec![])),
            (Tamanho::Proporcao(1), livre(26, vec![])),
        ],
    );
    let g = gerar_simples(
        &l_com(
            aberto(Lado::Direita, Passa::Primeiro),
            b_l(2200.0, Base::Chao, 600.0, horizontal),
        ),
        &[],
    );
    assert!(
        tem_pendencia(
            &g,
            CodigoPendencia::ReceitaAdaptada,
            "dividido na horizontal"
        ),
        "pendências: {:?}",
        g.pendencias
    );
    assert_faixa(
        mundo(peca(&g, &chave_pr(0, 13, 0)))[0],
        (983.0, 1581.0),
        "não muda",
    );

    // Não acusa: o vão do canto livre.
    let g = gerar_simples(
        &l_com(
            aberto(Lado::Direita, Passa::Primeiro),
            b_l(2200.0, Base::Chao, 600.0, livre(21, vec![])),
        ),
        &[],
    );
    assert!(!tem_pendencia(
        &g,
        CodigoPendencia::ReceitaAdaptada,
        "dividido na horizontal"
    ));
}

#[test]
fn aba_que_nao_cabe_acusa_e_cabendo_nao() {
    // Acusa: B com 120 mm de profundidade não passa do reforço (100 mm): a aba não cabe.
    let g = gerar_simples(
        &l_com(
            aberto(Lado::Direita, Passa::Primeiro),
            b_l(2200.0, Base::Chao, 120.0, livre(21, vec![])),
        ),
        &[],
    );
    assert!(
        g.pendencias
            .iter()
            .any(|p| p.codigo == CodigoPendencia::ReceitaAdaptada
                && p.alvo == Some(Alvo::Chapa(chave_pr(0, 13, 0)))
                && p.mensagem.contains("não cabe no vão de B")),
        "pendências: {:?}",
        g.pendencias
    );
    // A prateleira de A não muda.
    assert_faixa(
        mundo(peca(&g, &chave_pr(0, 13, 0)))[1],
        (20.0, YF),
        "não muda",
    );

    // Não acusa: 600 mm de profundidade.
    let g = gerar_simples(
        &l_com(
            aberto(Lado::Direita, Passa::Primeiro),
            b_l(2200.0, Base::Chao, 600.0, livre(21, vec![])),
        ),
        &[],
    );
    assert!(!tem_pendencia(
        &g,
        CodigoPendencia::ReceitaAdaptada,
        "não cabe"
    ));
}

// ---------- reforço zero, régua do canto aberto ----------

#[test]
fn reforco_de_canto_zero_nao_sai_peca_de_reforco() {
    let mut r = l_com(
        aberto(Lado::Direita, Passa::Primeiro),
        b_l(2200.0, Base::Chao, 600.0, livre(21, vec![])),
    );
    r.padrao.reforco_de_canto = Medida::ZERO;
    let g = gerar_simples(&r, &[]);
    assert!(
        !g.chapas
            .iter()
            .any(|c| c.chapa.papel == Papel::ReforcoDeCanto)
    );
    // A lateral da ponta sai do mesmo jeito (o canto continua aberto), e a prateleira de canto
    // continua com a mesma caixa.
    assert!(!existe(
        &g,
        &Chave::no_trecho(1, 20, Papel::LateralEsquerda, 0)
    ));
    assert_faixa(
        mundo(peca(&g, &chave_pr(0, 13, 0)))[0],
        (983.0, 1581.0),
        "prateleira",
    );
    // Sem reforço a aba começa a 1 mm da frente de B (`max(y0 do vão, L_r) + folga`), e não a
    // 101 mm: a sobra da esquerda vai só até X = 1001, ou seja, x ∈ [0, 18].
    assert_recortes(
        peca(&g, &chave_pr(0, 13, 0)),
        &[(0.0, 18.0, 0.0, 437.0), (592.8, 598.0, 0.0, 437.0)],
        "prateleira sem reforço",
    );
}

#[test]
fn l_com_regua_50_no_aberto_tem_coluna_reforco_prateleira_e_base_do_cego() {
    // Régua 50 no canto aberto (seção 3.3): a coluna de canto ocupa a folga, o reforço fica em
    // Y ∈ [−68, −50] e a prateleira de canto desce até Y = −467. Base e tampo de B saem como no
    // canto cego com a mesma régua.
    let g = gerar_simples(
        &l_com(
            com_regua(aberto(Lado::Direita, Passa::Primeiro), 50.0),
            b_l(2200.0, Base::Chao, 600.0, livre(21, vec![])),
        ),
        &[],
    );
    assert!(g.pendencias.is_empty(), "pendências: {:?}", g.pendencias);

    let coluna = peca(&g, &Chave::no_trecho(1, 20, Papel::Regua, 0));
    assert_mundo(
        coluna,
        (982.0, 1000.0),
        (-50.0, 0.0),
        (0.0, 2200.0),
        "coluna",
    );
    let reforco = peca(&g, &Chave::no_trecho(1, 20, Papel::ReforcoDeCanto, 0));
    assert_mundo(
        reforco,
        (1000.0, 1100.0),
        (-68.0, -50.0),
        (0.0, 2200.0),
        "reforço",
    );

    let p = peca(&g, &chave_pr(0, 13, 0));
    let [x, y, _] = mundo(p);
    assert_faixa(x, (983.0, 1581.0), "prateleira de canto em X");
    assert_faixa(y, (-467.0, YF), "prateleira de canto em Y");
    assert_recortes(
        p,
        &[(0.0, 118.0, 0.0, 487.0), (592.8, 598.0, 0.0, 487.0)],
        "prateleira de canto com régua 50",
    );

    let b = || b_l(2200.0, Base::Chao, 600.0, livre(21, vec![]));
    let cega = gerar_simples(
        &l_com(com_regua(cego(Lado::Direita, Passa::Primeiro), 50.0), b()),
        &[],
    );
    for papel in [Papel::Base, Papel::Tampo] {
        let k = Chave::no_trecho(1, 20, papel.clone(), 0);
        assert_eq!(
            mundo(peca(&g, &k)),
            mundo(peca(&cega, &k)),
            "{papel:?} de B com régua 50"
        );
    }
}

#[test]
fn u_dois_cantos_abertos_com_regua_50_tem_coluna_em_cada_canto() {
    // Seção 3.4 com régua 50 nos dois cantos: a coluna de A e a de C, os reforços e as duas
    // prateleiras de canto de B.
    let g = gerar_simples(
        &u_com(
            com_regua(aberto(Lado::Esquerda, Passa::Segundo), 50.0),
            com_regua(aberto(Lado::Direita, Passa::Primeiro), 50.0),
        ),
        &[],
    );
    assert!(g.pendencias.is_empty(), "pendências: {:?}", g.pendencias);

    // Canto 0 (A, `Esquerda`).
    let coluna_a = peca(&g, &Chave::no_trecho(0, 30, Papel::Regua, 0));
    assert_mundo(
        coluna_a,
        (600.0, 618.0),
        (-50.0, 0.0),
        (0.0, 2200.0),
        "coluna de A",
    );
    let reforco_a = peca(&g, &Chave::no_trecho(0, 30, Papel::ReforcoDeCanto, 0));
    assert_mundo(
        reforco_a,
        (500.0, 600.0),
        (-68.0, -50.0),
        (0.0, 2200.0),
        "reforço de A",
    );

    // Canto 1 (C, `Direita`, o espelho).
    let coluna_c = peca(&g, &Chave::no_trecho(2, 50, Papel::Regua, 0));
    assert_mundo(
        coluna_c,
        (1182.0, 1200.0),
        (-50.0, 0.0),
        (0.0, 2200.0),
        "coluna de C",
    );
    let reforco_c = peca(&g, &Chave::no_trecho(2, 50, Papel::ReforcoDeCanto, 0));
    assert_mundo(
        reforco_c,
        (1200.0, 1300.0),
        (-68.0, -50.0),
        (0.0, 2200.0),
        "reforço de C",
    );

    for i in 0..4 {
        let p = peca(&g, &chave_pr(1, 42, i));
        let [x, y, _] = mundo(p);
        assert_faixa(x, (19.0, 617.0), "prateleira do canto 0 em X");
        assert_faixa(y, (-467.0, YF), "prateleira do canto 0 em Y");
        assert_recortes(
            p,
            &[(0.0, 5.2, 0.0, 487.0), (480.0, 598.0, 0.0, 487.0)],
            "prateleira do canto 0 com régua 50",
        );
    }
    for i in 0..4 {
        let p = peca(&g, &chave_pr(1, 45, i));
        let [x, y, _] = mundo(p);
        assert_faixa(x, (1183.0, 1781.0), "prateleira do canto 1 em X");
        assert_faixa(y, (-467.0, YF), "prateleira do canto 1 em Y");
        assert_recortes(
            p,
            &[(0.0, 118.0, 0.0, 487.0), (592.8, 598.0, 0.0, 487.0)],
            "prateleira do canto 1 com régua 50",
        );
    }
}

#[test]
fn reforco_tem_ferragem_de_juncao_com_base_e_tampo() {
    // As junções do reforço (100 mm) com a base e o tampo saem sem pendência: minifix e cavilha
    // em cada uma das duas.
    let g = gerar_simples(
        &l_com(
            aberto(Lado::Direita, Passa::Primeiro),
            b_l(2200.0, Base::Chao, 600.0, livre(21, vec![])),
        ),
        &[],
    );
    assert!(g.pendencias.is_empty(), "pendências: {:?}", g.pendencias);
    let id_de = |k: &Chave| {
        g.chapas
            .iter()
            .find(|c| c.chapa.chave() == Some(k))
            .map(|c| c.id)
            .unwrap_or_else(|| panic!("sem peça {k:?}"))
    };
    let reforco = id_de(&Chave::no_trecho(1, 20, Papel::ReforcoDeCanto, 0));
    for papel in [Papel::Base, Papel::Tampo] {
        let outra = id_de(&Chave::no_trecho(1, 20, papel.clone(), 0));
        for tipo in [TipoFerragem::Minifix, TipoFerragem::Cavilha] {
            let achou = g.ferragens.iter().any(|f| {
                let une =
                    f.ferragem.chapas.contains(&reforco) && f.ferragem.chapas.contains(&outra);
                let do_tipo =
                    matches!(&f.ferragem.origem, Origem::Gerada { chave } if chave.tipo == tipo);
                une && do_tipo
            });
            assert!(achou, "sem {tipo:?} entre o reforço e {papel:?} de B");
        }
    }
}

// ---------- verificação (seção 4): CH016 com recorte, e o achado da chapa posta na aba ----------

/// O projeto do móvel com a receita, com as chapas geradas pelo motor (e as pendências dele).
fn projeto_gerado(receita: Receita) -> (Projeto, Vec<chapas::Pendencia>) {
    let mut p = projeto_com(Some(receita));
    let mut ids = IdsSequenciais::novo(INICIO_IDS);
    let (resumo, _) = recalcular_movel(&mut p, id(MOVEL), &mut ids).expect("recalcular");
    (p, resumo.pendencias)
}

/// O trecho com um par de portas na frente, cobrindo o trecho inteiro (a raiz de vãos). Nó 2,
/// como o balcão de fábrica. Par (e não porta única) porque o trecho tem quase 1 m de largura,
/// acima do limite de uma porta de abrir (CH013).
fn com_porta(mut t: Trecho) -> Trecho {
    let f = ferragens_partida();
    t.frentes = vec![Frente {
        ligacao: None,
        no: 2,
        cobre: vec![t.interior.no],
        tipo: TipoFrente::ParDePortas,
        sobreposicao: Sobreposicao::Total,
        dobradica: f.dobradica,
        puxador: f.puxador,
        pistao: None,
        correr: None,
    }];
    t
}

fn tem_achado_de_ch016(achados: &[chapas::Achado]) -> bool {
    achados
        .iter()
        .any(|a| a.codigo == Codigo::ChapasSeAtravessam)
}

#[test]
fn exemplo_3_4_ch016_prateleira_em_l_contra_a_porta_e_reforco_sem_achado() {
    let r = l_com(
        aberto(Lado::Direita, Passa::Primeiro),
        com_porta(b_l(2200.0, Base::Chao, 600.0, livre(21, vec![]))),
    );
    let (p, pendencias) = projeto_gerado(r);
    assert!(pendencias.is_empty(), "pendências: {pendencias:?}");
    // As portas de B estão lá (senão o teste não diz nada sobre a porta).
    let portas = p
        .chapas_do_movel(id(MOVEL))
        .filter(|(_, c)| c.papel == Papel::Porta && c.chave().is_some_and(|k| k.trecho == 1))
        .count();
    assert!(portas >= 1, "sem a porta de B");
    let achados = verificar(&p);
    assert!(!tem_achado_de_ch016(&achados), "{achados:#?}");
}

#[test]
fn exemplo_3_5_u_aberto_sem_achado_de_ch016() {
    let (p, pendencias) = projeto_gerado(u_com(
        aberto(Lado::Esquerda, Passa::Segundo),
        aberto(Lado::Direita, Passa::Primeiro),
    ));
    assert!(pendencias.is_empty(), "pendências: {pendencias:?}");
    let achados = verificar(&p);
    assert!(!tem_achado_de_ch016(&achados), "{achados:#?}");
}

/// Uma chapa manual de `dim` (X, Y, Z) com o canto de menor coordenada em `min`, sem rotação.
fn chapa_manual(min: [f64; 3], dim: [f64; 3], material: Id<Material>) -> Chapa {
    Chapa {
        movel: id(MOVEL),
        nome: Some("Teste CH016".into()),
        origem: Origem::Manual,
        papel: Papel::Outro("Teste CH016".into()),
        comprimento: mm(dim[0]),
        largura: mm(dim[1]),
        espessura: mm(dim[2]),
        material,
        veio: Veio::Indiferente,
        fitas: Fitas::default(),
        usinagens: vec![],
        posicao: Transformacao {
            translacao: min,
            rotacao: [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]],
        },
        etiquetas: vec![],
        numero: 0,
    }
}

#[test]
fn chapa_manual_posta_dentro_da_aba_acusa_ch016() {
    let (mut p, _) = projeto_gerado(l_com(
        aberto(Lado::Direita, Passa::Primeiro),
        com_porta(b_l(2200.0, Base::Chao, 600.0, livre(21, vec![]))),
    ));
    // A prateleira de canto de A (a aba entra no vão de B): a chapa manual fica dentro da aba
    // (X de 1200 a 1300, Y de −300 a −200, na faixa Z da prateleira), e o recorte não a tira.
    let prateleira = p
        .chapas_do_movel(id(MOVEL))
        .find(|(_, c)| c.chave() == Some(&chave_pr(0, 13, 0)))
        .map(|(_, c)| c.clone())
        .expect("prateleira de canto de A");
    let z0 = caixa_envolvente(&prateleira)
        .expect("geometria")
        .faixa(Eixo::Z)
        .0
        .mm();
    let manual = id(9_001);
    let chapa = chapa_manual(
        [1200.0, -300.0, z0],
        [100.0, 100.0, 18.0],
        materiais_f2c().caixa,
    );
    p.transacao("chapa manual", |tx| {
        tx.inserir_com_id(manual, chapa).map(drop)
    })
    .expect("chapa manual");
    let achados = verificar(&p);
    assert!(
        achados
            .iter()
            .any(|a| a.codigo == Codigo::ChapasSeAtravessam
                && a.objetos.contains(&RefObjeto::Chapa(manual))),
        "esperava CH016 com a chapa manual: {achados:#?}"
    );
}

// ---------- item 3 do motor: a prateleira do trecho do meio (U) nos dois cantos ----------

/// Texto da pendência de prateleira nos dois cantos, para A e B (o trecho do meio é B).
const NOS_DOIS_CANTOS: &str = "a prateleira de B fica nos dois cantos abertos; só o canto com A \
     recebeu a prateleira de canto: divida o vão de B para ter uma parte em cada canto";

#[test]
fn u_com_b_sem_divisao_acusa_a_prateleira_nos_dois_cantos() {
    // B tem um vão só (sem divisão): o canto de A e o de C veem o mesmo vão.
    let b = trecho(
        1800.0,
        2200.0,
        600.0,
        Base::Chao,
        livre(40, vec![prateleiras(42, 4)]),
    );
    let g = gerar_simples(
        &receita_com(
            vec![a_u(), b, c_u()],
            vec![
                aberto(Lado::Esquerda, Passa::Segundo),
                aberto(Lado::Direita, Passa::Primeiro),
            ],
        ),
        &[],
    );
    for i in 0..4 {
        let k = chave_pr(1, 42, i);
        assert!(
            g.pendencias
                .iter()
                .any(|p| p.codigo == CodigoPendencia::ReceitaAdaptada
                    && p.mensagem == NOS_DOIS_CANTOS
                    && p.alvo == Some(Alvo::Chapa(k.clone()))),
            "sem a pendência da prateleira {i}: {:#?}",
            g.pendencias
        );
    }
}

#[test]
fn u_com_b_dividido_nao_acusa_a_prateleira_nos_dois_cantos() {
    // B dividido: cada canto tem a sua parte, e nenhuma prateleira serve aos dois.
    let g = gerar_simples(
        &u_com(
            aberto(Lado::Esquerda, Passa::Segundo),
            aberto(Lado::Direita, Passa::Primeiro),
        ),
        &[],
    );
    assert!(
        !tem_pendencia(
            &g,
            CodigoPendencia::ReceitaAdaptada,
            "nos dois cantos abertos"
        ),
        "{:#?}",
        g.pendencias
    );
}

// ---------- revisão do F2c-1 (D1 e D3): travessas no trecho que para, e reforço na caixa rasa ----------

/// S com travessas no lugar do tampo (a largura do padrão, 80 mm).
fn com_travessas(mut t: Trecho) -> Trecho {
    t.caixa.tampo = Tampo::Travessas { largura: mm(80.0) };
    t
}

#[test]
fn canto_aberto_com_travessas_em_s_sai_fechado_e_sem_ch020() {
    let b = || com_travessas(b_l(2200.0, Base::Chao, 600.0, livre(21, vec![])));
    let fechada = l_com(aberto(Lado::Direita, Passa::Primeiro), b());
    let g = gerar_simples(&fechada, &[]);

    // Sai fechado: a lateral de B fica, sem reforço. A prateleira de canto de A não entra: ela
    // sai igual à do canto cego.
    let lateral_b = Chave::no_trecho(1, 20, Papel::LateralEsquerda, 0);
    assert!(existe(&g, &lateral_b), "a lateral de B tem que ficar");
    assert!(!existe(
        &g,
        &Chave::no_trecho(1, 20, Papel::ReforcoDeCanto, 0)
    ));
    let cega = gerar_simples(&l_com(cego(Lado::Direita, Passa::Primeiro), b()), &[]);
    for i in 0..4 {
        let (de_aberto, de_cego) = (
            peca(&g, &chave_pr(0, 13, i)),
            peca(&cega, &chave_pr(0, 13, i)),
        );
        assert_eq!(mundo(de_aberto), mundo(de_cego), "prateleira {i} de A");
        assert_eq!(
            recortes(de_aberto),
            recortes(de_cego),
            "recortes da prateleira {i} de A"
        );
    }

    // A pendência leva a chave da lateral de B e diz o motivo (as travessas).
    let texto = "canto aberto entre A e B: o trecho B tem travessas no lugar do tampo, e a \
                 travessa de trás ficaria solta no canto; o canto saiu fechado, com a lateral de B";
    assert!(
        g.pendencias
            .iter()
            .any(|p| p.codigo == CodigoPendencia::ReceitaAdaptada
                && p.alvo == Some(Alvo::Chapa(lateral_b.clone()))
                && p.mensagem == texto),
        "pendências: {:#?}",
        g.pendencias
    );

    // Na verificação inteira: sem CH020 e sem nenhum erro.
    let (projeto, _) = projeto_gerado(fechada);
    let achados = verificar(&projeto);
    assert!(
        !achados
            .iter()
            .any(|a| a.codigo == Codigo::JuncaoSemFerragem),
        "{achados:#?}"
    );
    assert!(
        !achados
            .iter()
            .any(|a| a.nivel == chapas::verificacao::Nivel::Erro),
        "{achados:#?}"
    );

    // Com tampo inteiro em B, o mesmo canto continua aberto (com reforço).
    let inteiro = gerar_simples(
        &l_com(
            aberto(Lado::Direita, Passa::Primeiro),
            b_l(2200.0, Base::Chao, 600.0, livre(21, vec![])),
        ),
        &[],
    );
    assert!(existe(
        &inteiro,
        &Chave::no_trecho(1, 20, Papel::ReforcoDeCanto, 0)
    ));
}

#[test]
fn reforco_mais_fundo_que_a_caixa_nao_atravessa_o_fundo() {
    // Caixa de 250 mm: a face do fundo (yf) fica 24,2 mm antes da traseira, em 225,8 mm; o
    // reforço de 300 mm tem que parar nela, e não atravessar o fundo.
    let mut r = receita_com(
        vec![
            a_l_de(250.0),
            b_l(2200.0, Base::Chao, 250.0, livre(21, vec![])),
        ],
        vec![aberto(Lado::Direita, Passa::Primeiro)],
    );
    r.padrao.reforco_de_canto = mm(300.0);

    let g = gerar_simples(&r, &[]);
    let reforco = peca(&g, &Chave::no_trecho(1, 20, Papel::ReforcoDeCanto, 0));
    let yf_caixa = 250.0 - (600.0 - YF);
    assert!(
        (reforco.largura.mm() - yf_caixa).abs() < TOL,
        "profundidade do reforço {} (esperada {yf_caixa:.1})",
        reforco.largura
    );

    let (projeto, _) = projeto_gerado(r);
    let achados = verificar(&projeto);
    assert!(!tem_achado_de_ch016(&achados), "{achados:#?}");
}
