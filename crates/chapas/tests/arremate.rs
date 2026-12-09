//! O arremate contra parede e teto (motor 13): a régua de acabamento que fecha a folga entre o
//! móvel e a parede ou o teto. As medidas são conferidas à mão (ver os comentários de cada caso): a
//! frente e o retorno de cada lado, a sobra, a emenda de canto, a fita nas bordas que aparecem, as
//! pendências de lado de canto, o aviso de folga larga (CH032) e o de retorno que não cabe (CH033),
//! e o ajuste manual que vale e sobrevive ao recálculo.

mod comum;

use chapas::geometria::{Eixo, caixa_envolvente};
use chapas::verificacao::Codigo;
use chapas::{CodigoPendencia, Geracao, IdsSequenciais, recalcular_movel, verificar};
use comum::*;
use modelo::*;

/// Tolerância das faixas, em mm (as medidas já vêm arredondadas ao décimo).
const EPS: f64 = 0.05;

/// Roupeiro reto 1000 × 2200 × 560 com a caixa de 18 mm, base no chão e frente de portas. A base
/// no chão deixa o `z` da caixa em [0, 2200], como as contas do briefing.
fn roupeiro_18() -> Receita {
    let mut r = chapas::pontos_de_partida::balcao(&materiais_partida(), &ferragens_partida());
    r.trechos[0].caixa.material_caixa = id(MDF18);
    r.trechos[0].caixa.material_frente = id(MDF18);
    r.trechos[0].caixa.largura = mm(1000.0);
    r.trechos[0].caixa.altura = mm(2200.0);
    r.trechos[0].caixa.base = Base::Chao;
    r
}

/// Aéreo 800 × 700 × 350, suspenso, com a caixa de 18 mm.
fn aereo_18() -> Receita {
    let mut r = chapas::pontos_de_partida::aereo(&materiais_partida(), &ferragens_partida());
    r.trechos[0].caixa.material_caixa = id(MDF18);
    r.trechos[0].caixa.material_frente = id(MDF18);
    r
}

/// Marca o tamponamento de um lado do trecho `i` (material e avanço de fábrica).
fn com_tamponamento(r: &mut Receita, i: usize, lado: LadoDoTamponamento) {
    r.trechos[i].acabamentos.tamponamento[lado.indice()] = Some(Tamponamento {
        material: None,
        avanco_frontal: None,
    });
}

/// Marca o arremate de um lado do trecho `i`, com a folga dada e sobra, retorno e material de
/// fábrica.
fn com_arremate(r: &mut Receita, i: usize, lado: LadoDoArremate, folga_mm: f64) {
    r.trechos[i].acabamentos.arremate[lado.indice()] = Some(Arremate {
        folga: mm(folga_mm),
        sobra: None,
        retorno: None,
        material: None,
    });
}

/// A chapa de arremate do trecho `trecho` no lado `lado`: `parte` 0 é a frente e 1 o retorno.
fn arremate_de(g: &Geracao, trecho: u8, lado: LadoDoArremate, parte: u16) -> Option<&Chapa> {
    let indice = lado.indice() as u16 * 2 + parte;
    g.chapas.iter().map(|c| &c.chapa).find(|c| {
        c.papel == Papel::Fechamento
            && c.chave()
                .is_some_and(|k| k.trecho == trecho && k.indice == indice)
    })
}

/// As faixas (X, Y, Z) da chapa no móvel, em mm.
fn faixas(c: &Chapa) -> [(f64, f64); 3] {
    let caixa = caixa_envolvente(c).expect("geometria");
    [Eixo::X, Eixo::Y, Eixo::Z].map(|e| {
        let (a, b) = caixa.faixa(e);
        (a.mm(), b.mm())
    })
}

fn confere(obtido: (f64, f64), esperado: (f64, f64), qual: &str) {
    assert!(
        (obtido.0 - esperado.0).abs() < EPS && (obtido.1 - esperado.1).abs() < EPS,
        "{qual}: obtido {obtido:?}, esperado {esperado:?}"
    );
}

fn pendencias(g: &Geracao, codigo: CodigoPendencia) -> usize {
    g.pendencias.iter().filter(|p| p.codigo == codigo).count()
}

/// As chapas que não são de arremate, resumidas (para comparar duas gerações). Os ids das
/// ferragens nas usinagens mudam a cada geração, então entram só a contagem delas.
fn sem_arremate(g: &Geracao) -> Vec<String> {
    g.chapas
        .iter()
        .filter(|c| c.chapa.papel != Papel::Fechamento)
        .map(|c| {
            let ch = &c.chapa;
            format!(
                "{:?}|{:?}|{:?}|{:?}|{:?}|{:?}|{:?}|{:?}|{}",
                ch.chave(),
                ch.papel,
                ch.comprimento,
                ch.largura,
                ch.espessura,
                ch.material,
                ch.veio,
                ch.fitas,
                ch.usinagens.len()
            ) + &format!("|{:?}", ch.posicao)
        })
        .collect()
}

/// As mensagens de um código de verificação do móvel dessa receita (ajustes incluídos).
fn mensagens(r: Receita, codigo: Codigo, ajustes: Vec<Ajuste>) -> Vec<String> {
    let mut p = projeto_com(Some(r));
    p.transacao("ajustes", |tx| {
        tx.alterar(id::<Movel>(MOVEL), |m| m.ajustes = ajustes)
            .map(drop)
    })
    .expect("ajustes");
    let mut ids = IdsSequenciais::novo(INICIO_IDS);
    let (resumo, _) = recalcular_movel(&mut p, id(MOVEL), &mut ids).expect("recalcular");
    assert!(resumo.pendencias.is_empty(), "{:?}", resumo.pendencias);
    verificar(&p)
        .into_iter()
        .filter(|a| a.codigo == codigo)
        .map(|a| a.mensagem)
        .collect()
}

/// Dois trechos de aéreo em L (A passa, B para no canto de virada `virada`), com a régua
/// `regua_mm`. `sup_a` e `sup_b` marcam o arremate superior de cada um.
fn aereos_em_l(virada: Lado, regua_mm: f64, sup_a: bool, sup_b: bool) -> Receita {
    let mut r = aereo_18();
    let mut b = r.trechos[0].clone();
    b.interior = Vao {
        no: 10,
        conteudo: Conteudo::Livre(Vec::new()),
    };
    b.frentes.clear();
    b.acabamentos = Acabamentos::default();
    r.trechos.push(b);
    r.cantos = vec![Canto {
        virada,
        passa: Passa::Primeiro,
        tipo: TipoDeCanto::Cego,
        regua: mm(regua_mm),
    }];
    r.proximo_no = 20;
    if sup_a {
        com_arremate(&mut r, 0, LadoDoArremate::Superior, 40.0);
    }
    if sup_b {
        com_arremate(&mut r, 1, LadoDoArremate::Superior, 40.0);
    }
    r
}

// --- Frente, retorno e fita ------------------------------------------------------------------

#[test]
fn esquerdo_folga_40_no_roupeiro_reto_com_as_medidas_do_briefing() {
    // Frente: x de −(40 + 10) a 0, y de −20 (A = frente 18 + 2) a −2, z do chão (0) ao topo (2200).
    // Peça de 2200 × 50 × 18. Retorno: x de −18 a 0 (a espessura contra o móvel), y de −2 a 48
    // (50 de retorno), z igual à frente.
    let mut r = roupeiro_18();
    com_arremate(&mut r, 0, LadoDoArremate::Esquerdo, 40.0);
    let g = gerar_simples(&r, &[]);

    let frente = arremate_de(&g, 0, LadoDoArremate::Esquerdo, 0).expect("frente do esquerdo");
    let [x, y, z] = faixas(frente);
    confere(x, (-50.0, 0.0), "x da frente");
    confere(y, (-20.0, -2.0), "y da frente");
    confere(z, (0.0, 2200.0), "z da frente");
    assert_eq!(frente.comprimento, mm(2200.0));
    assert_eq!(frente.largura, mm(50.0));
    assert_eq!(frente.espessura, mm(18.0));
    // Fita na borda de dentro (a que encosta no móvel, C1 da frente) e em cima (L2, o topo). A de
    // fora (C2, na parede) e a de baixo (L1, sem suspenso) não levam.
    assert!(frente.fitas.c1.is_some() && frente.fitas.l2.is_some());
    assert!(frente.fitas.c2.is_none() && frente.fitas.l1.is_none());

    let retorno = arremate_de(&g, 0, LadoDoArremate::Esquerdo, 1).expect("retorno do esquerdo");
    let [x, y, z] = faixas(retorno);
    confere(x, (-18.0, 0.0), "x do retorno");
    confere(y, (-2.0, 48.0), "y do retorno");
    confere(z, (0.0, 2200.0), "z do retorno");
    // O retorno não leva fita.
    assert!(retorno.fitas.c1.is_none() && retorno.fitas.c2.is_none());
    assert!(retorno.fitas.l1.is_none() && retorno.fitas.l2.is_none());

    // Nenhuma outra peça muda: as da caixa saem iguais.
    let sem = gerar_simples(&roupeiro_18(), &[]);
    assert_eq!(sem_arremate(&sem), sem_arremate(&g));
    assert_eq!(g.chapas.len(), sem.chapas.len() + 2);
}

#[test]
fn com_tamponamento_esquerdo_tudo_desloca_18_para_fora() {
    // Com a chapa de 18 do tamponamento, o arremate começa em −18 (o `o_esq`) e o avanço é o
    // mesmo do tamponamento (20). Com avanço de 30 no tamponamento, a frente vai de −30 a −12.
    let mut r = roupeiro_18();
    com_tamponamento(&mut r, 0, LadoDoTamponamento::Esquerdo);
    com_arremate(&mut r, 0, LadoDoArremate::Esquerdo, 40.0);
    let g = gerar_simples(&r, &[]);
    let frente = arremate_de(&g, 0, LadoDoArremate::Esquerdo, 0).expect("frente");
    let [x, y, _] = faixas(frente);
    confere(x, (-68.0, -18.0), "x com tamponamento");
    confere(y, (-20.0, -2.0), "y com tamponamento de avanço padrão");
    let retorno = arremate_de(&g, 0, LadoDoArremate::Esquerdo, 1).expect("retorno");
    confere(
        faixas(retorno)[0],
        (-36.0, -18.0),
        "x do retorno com tamponamento",
    );

    let mut r = roupeiro_18();
    r.trechos[0].acabamentos.tamponamento[LadoDoTamponamento::Esquerdo.indice()] =
        Some(Tamponamento {
            material: None,
            avanco_frontal: Some(mm(30.0)),
        });
    com_arremate(&mut r, 0, LadoDoArremate::Esquerdo, 40.0);
    let g = gerar_simples(&r, &[]);
    let frente = arremate_de(&g, 0, LadoDoArremate::Esquerdo, 0).expect("frente");
    confere(faixas(frente)[1], (-30.0, -12.0), "y com avanço de 30");
}

#[test]
fn superior_180_com_esquerdo_40_e_direito_25_fecha_o_teto_e_as_pontas() {
    // Superior de 180 (com sobra de 10, a frente tem 190 de altura): z de 2200 a 2390. Entre as
    // laterais, a frente vai de −50 (40 + 10 da esquerda) a 1035 (1000 + 25 + 10 da direita). O
    // retorno do superior vai de 0 a 1000, deitado, de 2200 a 2218.
    let mut r = roupeiro_18();
    com_arremate(&mut r, 0, LadoDoArremate::Esquerdo, 40.0);
    com_arremate(&mut r, 0, LadoDoArremate::Direito, 25.0);
    com_arremate(&mut r, 0, LadoDoArremate::Superior, 180.0);
    let g = gerar_simples(&r, &[]);

    let sup = arremate_de(&g, 0, LadoDoArremate::Superior, 0).expect("frente do superior");
    let [x, y, z] = faixas(sup);
    confere(x, (-50.0, 1035.0), "x do superior");
    confere(y, (-20.0, -2.0), "y do superior");
    confere(z, (2200.0, 2390.0), "z do superior");
    // Fita: a de baixo (C1, sem tamponamento superior); nenhuma ponta, porque as laterais as
    // cobrem; nem a de cima (a sobra, na parede).
    assert!(sup.fitas.c1.is_some());
    assert!(sup.fitas.c2.is_none() && sup.fitas.l1.is_none() && sup.fitas.l2.is_none());

    let ret = arremate_de(&g, 0, LadoDoArremate::Superior, 1).expect("retorno do superior");
    let [x, _, z] = faixas(ret);
    confere(x, (0.0, 1000.0), "x do retorno do superior");
    confere(z, (2200.0, 2218.0), "z do retorno do superior");
    assert!(ret.fitas.c1.is_none() && ret.fitas.l1.is_none());

    // As laterais param no topo do móvel (2200): a fita de cima não leva (o superior cobre).
    let esq = arremate_de(&g, 0, LadoDoArremate::Esquerdo, 0).expect("esquerdo");
    confere(faixas(esq)[2], (0.0, 2200.0), "z do esquerdo com superior");
    assert!(esq.fitas.l2.is_none(), "sem fita em cima com o superior");
    assert!(esq.fitas.c1.is_some(), "a de dentro leva fita");

    // Nenhuma colisão entre as peças do arremate e as da caixa.
    assert!(mensagens(r, Codigo::ChapasSeAtravessam, Vec::new()).is_empty());
}

#[test]
fn folga_menor_que_a_chapa_nao_tem_retorno_e_da_aviso_ch033() {
    // Folga 10 (< 18 da chapa): o retorno não sai e o aviso CH033 diz que sai sem retorno.
    let mut r = roupeiro_18();
    com_arremate(&mut r, 0, LadoDoArremate::Esquerdo, 10.0);
    let g = gerar_simples(&r, &[]);
    assert!(
        arremate_de(&g, 0, LadoDoArremate::Esquerdo, 0).is_some(),
        "a frente sai"
    );
    assert!(
        arremate_de(&g, 0, LadoDoArremate::Esquerdo, 1).is_none(),
        "sem retorno"
    );
    assert_eq!(pendencias(&g, CodigoPendencia::ReceitaEmConflito), 0);
    let msgs = mensagens(r, Codigo::ArremateSemRetorno, Vec::new());
    assert_eq!(msgs.len(), 1, "{msgs:?}");
    assert!(
        msgs[0].contains("a folga do arremate esquerdo do trecho A (10 mm) é menor que a espessura da chapa: sai sem retorno"),
        "{msgs:?}"
    );

    // Retorno zero: não sai, e não é pedido, então sem aviso.
    let mut r = roupeiro_18();
    com_arremate(&mut r, 0, LadoDoArremate::Esquerdo, 10.0);
    r.trechos[0].acabamentos.arremate[LadoDoArremate::Esquerdo.indice()]
        .as_mut()
        .expect("marcado")
        .retorno = Some(Medida::ZERO);
    let g = gerar_simples(&r, &[]);
    assert!(arremate_de(&g, 0, LadoDoArremate::Esquerdo, 1).is_none());
    assert!(mensagens(r, Codigo::ArremateSemRetorno, Vec::new()).is_empty());

    // Sobra 0: a frente tem só a folga, `w = folga`.
    let mut r = roupeiro_18();
    com_arremate(&mut r, 0, LadoDoArremate::Esquerdo, 40.0);
    r.trechos[0].acabamentos.arremate[LadoDoArremate::Esquerdo.indice()]
        .as_mut()
        .expect("marcado")
        .sobra = Some(Medida::ZERO);
    let g = gerar_simples(&r, &[]);
    confere(
        faixas(arremate_de(&g, 0, LadoDoArremate::Esquerdo, 0).expect("frente"))[0],
        (-40.0, 0.0),
        "x com sobra 0",
    );
}

#[test]
fn folga_larga_lateral_da_aviso_ch032_e_o_superior_nao() {
    // Lateral de 200 mm: CH032 (a régua empena). Superior de 500 mm: nada.
    let mut r = roupeiro_18();
    com_arremate(&mut r, 0, LadoDoArremate::Esquerdo, 200.0);
    let msgs = mensagens(r, Codigo::ArremateLateralLargo, Vec::new());
    assert_eq!(msgs.len(), 1, "{msgs:?}");
    assert!(
        msgs[0].contains(
            "o arremate esquerdo do trecho A fecha uma folga de 200 mm: régua larga empena"
        ),
        "{msgs:?}"
    );

    let mut r = roupeiro_18();
    com_arremate(&mut r, 0, LadoDoArremate::Superior, 500.0);
    assert!(mensagens(r, Codigo::ArremateLateralLargo, Vec::new()).is_empty());
}

#[test]
fn suspenso_com_tamponamento_inferior_comeca_em_menos_e_inf_e_leva_fita_embaixo() {
    // Aéreo (suspenso, 700 de altura) com tamponamento inferior de 18: a lateral começa em −18 e
    // leva fita embaixo (L1, o lado de baixo da frente).
    let mut r = aereo_18();
    com_tamponamento(&mut r, 0, LadoDoTamponamento::Inferior);
    com_arremate(&mut r, 0, LadoDoArremate::Esquerdo, 40.0);
    let g = gerar_simples(&r, &[]);
    let frente = arremate_de(&g, 0, LadoDoArremate::Esquerdo, 0).expect("frente");
    confere(faixas(frente)[2], (-18.0, 700.0), "z do arremate suspenso");
    assert!(frente.fitas.l1.is_some(), "fita embaixo no suspenso");
}

// --- Canto -------------------------------------------------------------------------------------

#[test]
fn l_cego_com_superior_nos_dois_estende_r_menos_o_avanco_de_p() {
    // R = 50 e A de P = 20: a frente e o retorno de S (B, que para) estendem 30 na ponta de canto
    // (o comprimento vai de 800 a 830). P (A) não estende. Nenhum CH016 entre as peças.
    let r = aereos_em_l(Lado::Esquerda, 50.0, true, true);
    let g = gerar_simples(&r, &[]);
    let s_frente = arremate_de(&g, 1, LadoDoArremate::Superior, 0).expect("frente de S");
    assert_eq!(s_frente.comprimento, mm(830.0), "frente de S com a emenda");
    let s_ret = arremate_de(&g, 1, LadoDoArremate::Superior, 1).expect("retorno de S");
    assert_eq!(s_ret.comprimento, mm(830.0), "retorno de S com a emenda");
    let p_frente = arremate_de(&g, 0, LadoDoArremate::Superior, 0).expect("frente de P");
    assert_eq!(p_frente.comprimento, mm(800.0), "frente de P sem emenda");
    assert_eq!(pendencias(&g, CodigoPendencia::ReceitaEmConflito), 0);
    // O CH016 que já existe sem arremate (a porta do aéreo contra a régua de ajuste do B) não
    // conta: o arremate não pode trazer nenhum outro.
    for regua in [0.0, 20.0, 50.0] {
        let com = mensagens(
            aereos_em_l(Lado::Esquerda, regua, true, true),
            Codigo::ChapasSeAtravessam,
            Vec::new(),
        );
        let sem = mensagens(
            aereos_em_l(Lado::Esquerda, regua, false, false),
            Codigo::ChapasSeAtravessam,
            Vec::new(),
        );
        assert_eq!(com, sem, "régua {regua}");
    }
}

#[test]
fn l_com_regua_zero_encurta_a_ponta_de_s_em_20_e_so_um_marcado_vai_ate_a_ponta() {
    // R = 0 e A_P = 20: a ponta de S encurta 20 (780). Só S marcado: não há emenda, cada um vai
    // até a sua ponta (800). Só P marcado: idem.
    let g = gerar_simples(&aereos_em_l(Lado::Esquerda, 0.0, true, true), &[]);
    assert_eq!(
        arremate_de(&g, 1, LadoDoArremate::Superior, 0)
            .expect("S")
            .comprimento,
        mm(780.0)
    );
    let g = gerar_simples(&aereos_em_l(Lado::Esquerda, 50.0, false, true), &[]);
    assert_eq!(
        arremate_de(&g, 1, LadoDoArremate::Superior, 0)
            .expect("S")
            .comprimento,
        mm(800.0)
    );
    let g = gerar_simples(&aereos_em_l(Lado::Esquerda, 50.0, true, false), &[]);
    assert_eq!(
        arremate_de(&g, 0, LadoDoArremate::Superior, 0)
            .expect("P")
            .comprimento,
        mm(800.0)
    );
}

#[test]
fn lado_de_canto_marcado_do_disco_vira_pendencia_e_nada_sai() {
    // Sem a validação (o disco), o arremate no lado de canto de P (esquerdo, com a virada da
    // esquerda) não sai: vira pendência de receita em conflito.
    let mut r = aereos_em_l(Lado::Esquerda, 50.0, false, false);
    com_arremate(&mut r, 0, LadoDoArremate::Esquerdo, 40.0);
    let g = gerar_simples(&r, &[]);
    assert!(arremate_de(&g, 0, LadoDoArremate::Esquerdo, 0).is_none());
    assert!(arremate_de(&g, 0, LadoDoArremate::Esquerdo, 1).is_none());
    assert_eq!(pendencias(&g, CodigoPendencia::ReceitaEmConflito), 1);
}

#[test]
fn superior_de_quem_passa_do_disco_vira_pendencia_se_o_que_para_e_mais_alto() {
    // B (que para) é 100 mm mais alto: o superior de A (que passa) é recusado. Do disco, vira
    // pendência e nada sai.
    let mut r = aereos_em_l(Lado::Esquerda, 50.0, true, false);
    r.trechos[1].caixa.altura += mm(100.0);
    let g = gerar_simples(&r, &[]);
    assert!(arremate_de(&g, 0, LadoDoArremate::Superior, 0).is_none());
    assert_eq!(pendencias(&g, CodigoPendencia::ReceitaEmConflito), 1);
}

#[test]
fn superior_no_canto_diagonal_do_disco_vira_pendencia_e_nada_sai() {
    // Do disco (sem a validação), o canto de A e B é diagonal e os dois têm superior marcado: o
    // superior de cada um não sai e vira pendência de receita em conflito com a frase do modelo.
    let mut r = aereos_em_l(Lado::Esquerda, 50.0, true, true);
    r.cantos[0].tipo = TipoDeCanto::Diagonal;
    r.cantos[0].regua = Medida::ZERO;
    let g = gerar_simples(&r, &[]);
    assert!(arremate_de(&g, 0, LadoDoArremate::Superior, 0).is_none());
    assert!(arremate_de(&g, 1, LadoDoArremate::Superior, 0).is_none());
    let conflitos: Vec<&str> = g
        .pendencias
        .iter()
        .filter(|p| p.codigo == CodigoPendencia::ReceitaEmConflito)
        .map(|p| p.mensagem.as_str())
        .collect();
    assert_eq!(conflitos.len(), 2, "{conflitos:?}");
    assert!(
        conflitos
            .iter()
            .all(|m| m.contains("o canto diagonal ainda não leva arremate superior")),
        "{conflitos:?}"
    );
}

// --- Ajuste manual -----------------------------------------------------------------------------

#[test]
fn ajuste_de_suprimir_e_de_material_na_frente_do_esquerdo_valem_e_sobrevivem() {
    let mut r = roupeiro_18();
    com_arremate(&mut r, 0, LadoDoArremate::Esquerdo, 40.0);
    let frente = Alvo::Chapa(Chave::nova(0, Papel::Fechamento, 0));

    // Suprimir a frente: ela some e o retorno continua.
    let suprimido = gerar_simples(
        &r,
        &[Ajuste {
            alvo: frente.clone(),
            mudanca: Mudanca::Suprimir,
        }],
    );
    assert!(arremate_de(&suprimido, 0, LadoDoArremate::Esquerdo, 0).is_none());
    assert!(arremate_de(&suprimido, 0, LadoDoArremate::Esquerdo, 1).is_some());

    // Material de 25 mm na frente: a chapa sai com 25 de espessura, e o ajuste sobrevive a outra
    // geração (o recálculo) com o mesmo resultado.
    let ajustes = [Ajuste {
        alvo: frente,
        mudanca: Mudanca::Material(id(MDF25)),
    }];
    let g1 = gerar_simples(&r, &ajustes);
    let g2 = gerar_simples(&r, &ajustes);
    let f1 = arremate_de(&g1, 0, LadoDoArremate::Esquerdo, 0).expect("frente");
    assert_eq!(f1.espessura, mm(25.0));
    assert_eq!(
        arremate_de(&g2, 0, LadoDoArremate::Esquerdo, 0).map(|c| c.espessura),
        Some(mm(25.0))
    );
}

// --- Receitas sem arremate e pendências do material --------------------------------------------

#[test]
fn receitas_sem_arremate_nao_geram_nenhuma_peca_de_fechamento() {
    // Reto, aéreo, L cego e um com tamponamento: sem arremate, nada de `Papel::Fechamento`, e a
    // versão do motor é a 13 (os goldens dos resultados gravados provam que o resto é o de antes).
    let retos = [
        roupeiro_18(),
        aereo_18(),
        aereos_em_l(Lado::Esquerda, 50.0, false, false),
    ];
    for r in retos {
        let g = gerar_simples(&r, &[]);
        assert!(
            g.chapas.iter().all(|c| c.chapa.papel != Papel::Fechamento),
            "sem arremate não sai peça de fechamento"
        );
    }
    assert_eq!(chapas::VERSAO_MOTOR, 13);
}

#[test]
fn material_que_nao_e_chapa_nao_sai_e_vira_pendencia() {
    let mut r = roupeiro_18();
    r.trechos[0].acabamentos.arremate[LadoDoArremate::Esquerdo.indice()] = Some(Arremate {
        folga: mm(40.0),
        sobra: None,
        retorno: None,
        material: Some(id(FITA)),
    });
    let g = gerar_simples(&r, &[]);
    assert!(arremate_de(&g, 0, LadoDoArremate::Esquerdo, 0).is_none());
    assert_eq!(pendencias(&g, CodigoPendencia::ItemAusente), 1);
}
