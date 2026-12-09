//! O tamponamento por trecho (motor 11): a chapa de acabamento por fora da caixa. As medidas
//! são conferidas à mão (ver os comentários de cada caso): o avanço, as faixas de cada lado, a
//! fita nas bordas que aparecem, a emenda de canto (L), as pendências de lado de canto e de
//! inferior com pés, e o ajuste manual que vale e sobrevive ao recálculo.

mod comum;

use chapas::geometria::{Eixo, caixa_envolvente};
use chapas::verificacao::Codigo;
use chapas::{CodigoPendencia, Geracao, IdsSequenciais, recalcular_movel, verificar};
use comum::*;
use modelo::*;

/// Tolerância das faixas, em mm (as medidas já vêm arredondadas ao décimo).
const EPS: f64 = 0.05;

/// Receita de balcão com a caixa de 18 mm (caixa e frente), o padrão da casa para o tamponamento.
fn balcao_18() -> Receita {
    let mut r = chapas::pontos_de_partida::balcao(&materiais_partida(), &ferragens_partida());
    r.trechos[0].caixa.material_caixa = id(MDF18);
    r.trechos[0].caixa.material_frente = id(MDF18);
    r
}

/// Receita de aéreo suspenso, 800 × 700 × 350, com a caixa de 18 mm.
fn aereo_18() -> Receita {
    let mut r = chapas::pontos_de_partida::aereo(&materiais_partida(), &ferragens_partida());
    r.trechos[0].caixa.material_caixa = id(MDF18);
    r.trechos[0].caixa.material_frente = id(MDF18);
    r
}

/// Marca o tamponamento de um lado do trecho `i` (material e avanço de fábrica).
fn com_lado(r: &mut Receita, i: usize, lado: LadoDoTamponamento) {
    r.trechos[i].acabamentos.tamponamento[lado.indice()] = Some(Tamponamento {
        material: None,
        avanco_frontal: None,
    });
}

/// A chapa de tamponamento do trecho `trecho` no lado `lado`, se saiu.
fn tamponamento_de(g: &Geracao, trecho: u8, lado: LadoDoTamponamento) -> Option<&Chapa> {
    g.chapas.iter().map(|c| &c.chapa).find(|c| {
        c.papel == Papel::Tamponamento
            && c.chave()
                .is_some_and(|k| k.trecho == trecho && k.indice == lado.indice() as u16)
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

/// As chapas que não são de tamponamento, resumidas (para comparar duas gerações). Os ids das
/// ferragens nas usinagens mudam a cada geração, então entram só a contagem delas.
fn sem_tamponamento(g: &Geracao) -> Vec<String> {
    g.chapas
        .iter()
        .filter(|c| c.chapa.papel != Papel::Tamponamento)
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

// --- Medidas e fita ---------------------------------------------------------------------------

#[test]
fn balcao_lateral_esquerda_e_direita_com_o_avanco_do_padrao() {
    // Balcão 800 × 720 × 560, pés de 100, caixa e frente de 18 mm. O avanço padrão é a frente
    // (18) mais 2 = 20 mm; a chapa vai de Y = −20 até a traseira (560) e do chão (0) até o topo
    // (100 + 720 = 820). Sem inferior nem superior, a altura é a da caixa mais os pés.
    let base = balcao_18();
    let mut com = base.clone();
    com_lado(&mut com, 0, LadoDoTamponamento::Esquerdo);
    com_lado(&mut com, 0, LadoDoTamponamento::Direito);
    let g = gerar_simples(&com, &[]);

    let esq = tamponamento_de(&g, 0, LadoDoTamponamento::Esquerdo).expect("lateral esquerda");
    let [x, y, z] = faixas(esq);
    confere(x, (-18.0, 0.0), "x esquerdo");
    confere(y, (-20.0, 560.0), "y esquerdo");
    confere(z, (0.0, 820.0), "z esquerdo");
    // 820 de comprimento (Z), 580 de largura (Y), 18 de espessura: o veio segue a chapa.
    assert_eq!(esq.comprimento, mm(820.0));
    assert_eq!(esq.largura, mm(580.0));
    assert_eq!(esq.espessura, mm(18.0));
    assert_eq!(esq.material, id(MDF18), "material da frente");
    // Fita na frente (C1) e em cima (L2: o comprimento vai do chão ao topo); nem fundo (C2) nem
    // embaixo (L1), que não aparece.
    assert!(esq.fitas.c1.is_some() && esq.fitas.l2.is_some());
    assert!(esq.fitas.c2.is_none() && esq.fitas.l1.is_none());

    let dir = tamponamento_de(&g, 0, LadoDoTamponamento::Direito).expect("lateral direita");
    let [x, y, z] = faixas(dir);
    confere(x, (800.0, 818.0), "x direito");
    confere(y, (-20.0, 560.0), "y direito");
    confere(z, (0.0, 820.0), "z direito");
}

#[test]
fn balcao_com_lateral_tamponada_so_acrescenta_as_chapas_de_fora() {
    // Nenhuma outra peça muda: as da caixa, o fundo, a frente e o rodapé saem iguais.
    let base = balcao_18();
    let sem = gerar_simples(&base, &[]);
    let mut com = base.clone();
    com_lado(&mut com, 0, LadoDoTamponamento::Esquerdo);
    com_lado(&mut com, 0, LadoDoTamponamento::Direito);
    let g = gerar_simples(&com, &[]);
    assert_eq!(sem_tamponamento(&sem), sem_tamponamento(&g));
    assert_eq!(g.chapas.len(), sem.chapas.len() + 2);
}

#[test]
fn aereo_com_superior_inferior_e_esquerdo_tem_as_faixas_e_as_fitas_certas() {
    // Aéreo 800 × 700 × 350, suspenso, caixa de 18 mm. Superior em cima da caixa, inferior
    // embaixo, e esquerdo que vai do fundo do inferior ao topo do superior.
    let mut r = aereo_18();
    com_lado(&mut r, 0, LadoDoTamponamento::Superior);
    com_lado(&mut r, 0, LadoDoTamponamento::Inferior);
    com_lado(&mut r, 0, LadoDoTamponamento::Esquerdo);
    let g = gerar_simples(&r, &[]);

    let sup = tamponamento_de(&g, 0, LadoDoTamponamento::Superior).expect("superior");
    let [x, y, z] = faixas(sup);
    confere(x, (0.0, 800.0), "x superior");
    confere(y, (-20.0, 350.0), "y superior");
    confere(z, (700.0, 718.0), "z superior");
    // Frente (C1) e ponta direita (L2, em X = 800) com fita; a ponta esquerda (L1) não, porque
    // encosta no tamponamento esquerdo; o fundo (C2) não tem fita.
    assert!(sup.fitas.c1.is_some() && sup.fitas.l2.is_some());
    assert!(sup.fitas.l1.is_none() && sup.fitas.c2.is_none());

    let inf = tamponamento_de(&g, 0, LadoDoTamponamento::Inferior).expect("inferior");
    let [x, _, z] = faixas(inf);
    confere(x, (0.0, 800.0), "x inferior");
    confere(z, (-18.0, 0.0), "z inferior");
    // A ponta direita do inferior (X = 800) é a L1 nesta orientação; a esquerda não tem fita.
    assert!(inf.fitas.c1.is_some() && inf.fitas.l1.is_some());
    assert!(inf.fitas.l2.is_none() && inf.fitas.c2.is_none());

    let esq = tamponamento_de(&g, 0, LadoDoTamponamento::Esquerdo).expect("esquerdo");
    let [x, y, z] = faixas(esq);
    confere(x, (-18.0, 0.0), "x esquerdo");
    confere(y, (-20.0, 350.0), "y esquerdo");
    confere(z, (-18.0, 718.0), "z esquerdo");
    // No suspenso a borda de baixo também leva fita.
    assert!(esq.fitas.c1.is_some() && esq.fitas.l1.is_some() && esq.fitas.l2.is_some());
}

#[test]
fn material_proprio_e_avanco_de_30_mudam_a_espessura_e_o_y() {
    // Material de 25 mm e avanço de 30 mm: a chapa tem 25 de espessura e vai de Y = −30.
    let mut r = balcao_18();
    r.trechos[0].acabamentos.tamponamento[LadoDoTamponamento::Esquerdo.indice()] =
        Some(Tamponamento {
            material: Some(id(MDF25)),
            avanco_frontal: Some(mm(30.0)),
        });
    let g = gerar_simples(&r, &[]);
    let esq = tamponamento_de(&g, 0, LadoDoTamponamento::Esquerdo).expect("esquerdo");
    assert_eq!(esq.espessura, mm(25.0));
    assert_eq!(esq.material, id(MDF25));
    let [x, y, _] = faixas(esq);
    confere(x, (-25.0, 0.0), "x com 25 mm");
    confere(y, (-30.0, 560.0), "y com avanço de 30");
}

// --- Canto -----------------------------------------------------------------------------------

/// Dois trechos de aéreo em L (A passa, B para à direita de A, pelo canto de virada `virada`),
/// com a régua `regua_mm` no canto. `sup_a` e `sup_b` marcam o superior tamponado de cada um.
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
        com_lado(&mut r, 0, LadoDoTamponamento::Superior);
    }
    if sup_b {
        com_lado(&mut r, 1, LadoDoTamponamento::Superior);
    }
    r
}

#[test]
fn superior_de_s_estende_r_menos_o_avanco_de_p_na_ponta_de_canto() {
    // Régua R = 50, avanço padrão 20 em P (A_P = 20). S (B) para no canto e a caixa dele acaba em
    // Y = −50 (= −R). A ponta do superior de S estende R − A_P = 30 e vai até a frente de P
    // (Y = −20); o superior de S vai de Y = −850 (800 de comprimento) até −20.
    let g = gerar_simples(&aereos_em_l(Lado::Esquerda, 50.0, true, true), &[]);
    let s = tamponamento_de(&g, 1, LadoDoTamponamento::Superior).expect("superior de S");
    confere(faixas(s)[1], (-850.0, -20.0), "superior de S com emenda");
    // E o de P segue na frente dele, de −20 até a traseira (350).
    let p = tamponamento_de(&g, 0, LadoDoTamponamento::Superior).expect("superior de P");
    confere(faixas(p)[1], (-20.0, 350.0), "superior de P");
    // Nenhuma pendência: a emenda não é recusa.
    assert_eq!(pendencias(&g, CodigoPendencia::ReceitaEmConflito), 0);
}

#[test]
fn com_regua_zero_a_ponta_de_s_encurta_20() {
    // R = 0: sem folga, a ponta de S (sem emenda, em Y = 0) encurta 20 para chegar a −20.
    // R = 0: a caixa de S acaba em Y = 0, e a emenda dá R − A_P = −20: a ponta vai a −20, e o
    // superior de S vai de −800 (comprimento) até −20.
    let g = gerar_simples(&aereos_em_l(Lado::Esquerda, 0.0, true, true), &[]);
    let s = tamponamento_de(&g, 1, LadoDoTamponamento::Superior).expect("superior de S");
    confere(faixas(s)[1], (-800.0, -20.0), "y de S com R = 0");
}

#[test]
fn sem_superior_em_p_s_fica_como_o_de_sempre() {
    // Só S tem superior: não há emenda, e a ponta fica na caixa dele, em Y = −50 (= −R).
    let g = gerar_simples(&aereos_em_l(Lado::Esquerda, 50.0, false, true), &[]);
    let s = tamponamento_de(&g, 1, LadoDoTamponamento::Superior).expect("superior de S");
    confere(faixas(s)[1], (-850.0, -50.0), "y de S sem emenda");
    // Superior deitado: a profundidade (350) mais o avanço (20) vai em X.
    confere(faixas(s)[0], (0.0, 370.0), "x de S sem emenda");
    assert_eq!(pendencias(&g, CodigoPendencia::ReceitaEmConflito), 0);
}

// --- Pendências -------------------------------------------------------------------------------

#[test]
fn lado_de_canto_marcado_nao_sai_e_vira_pendencia() {
    // Virada Esquerda: A (que passa) tem o esquerdo no canto, e B (que para) tem o direito.
    let mut r = aereos_em_l(Lado::Esquerda, 50.0, false, false);
    com_lado(&mut r, 0, LadoDoTamponamento::Esquerdo);
    com_lado(&mut r, 1, LadoDoTamponamento::Direito);
    let g = gerar_simples(&r, &[]);
    assert!(tamponamento_de(&g, 0, LadoDoTamponamento::Esquerdo).is_none());
    assert!(tamponamento_de(&g, 1, LadoDoTamponamento::Direito).is_none());
    assert_eq!(pendencias(&g, CodigoPendencia::ReceitaEmConflito), 2);
}

#[test]
fn no_u_o_trecho_do_meio_nao_leva_os_dois_lados_de_canto() {
    // Receita de U (do disco, sem validação): B passa nos dois cantos e tem os dois lados
    // de canto; A e C param cada um num canto. Nada dos lados de canto sai.
    let mut r = aereos_em_l(Lado::Esquerda, 50.0, false, false);
    let mut c = r.trechos[1].clone();
    c.interior = Vao {
        no: 11,
        conteudo: Conteudo::Livre(Vec::new()),
    };
    r.trechos.push(c);
    r.cantos = vec![
        Canto {
            virada: Lado::Esquerda,
            passa: Passa::Segundo,
            tipo: TipoDeCanto::Cego,
            regua: mm(50.0),
        },
        Canto {
            virada: Lado::Direita,
            passa: Passa::Primeiro,
            tipo: TipoDeCanto::Cego,
            regua: mm(50.0),
        },
    ];
    r.trechos[1].acabamentos.tamponamento[LadoDoTamponamento::Esquerdo.indice()] =
        Some(Tamponamento {
            material: None,
            avanco_frontal: None,
        });
    r.trechos[1].acabamentos.tamponamento[LadoDoTamponamento::Direito.indice()] =
        Some(Tamponamento {
            material: None,
            avanco_frontal: None,
        });
    let g = gerar_simples(&r, &[]);
    assert!(tamponamento_de(&g, 1, LadoDoTamponamento::Esquerdo).is_none());
    assert!(tamponamento_de(&g, 1, LadoDoTamponamento::Direito).is_none());
    assert_eq!(pendencias(&g, CodigoPendencia::ReceitaEmConflito), 2);
}

#[test]
fn superior_de_quem_passa_nao_sai_se_o_que_para_e_mais_alto_e_vira_pendencia() {
    // Receita do disco (sem validação): B, que para no canto, tem 100 mm a mais de altura. O
    // superior de A (que passa) não sai, e a pendência diz por quê. Com as alturas iguais, sai.
    let mut r = aereos_em_l(Lado::Esquerda, 50.0, true, false);
    r.trechos[1].caixa.altura += mm(100.0);
    let g = gerar_simples(&r, &[]);
    assert!(tamponamento_de(&g, 0, LadoDoTamponamento::Superior).is_none());
    assert_eq!(pendencias(&g, CodigoPendencia::ReceitaEmConflito), 1);

    let igual = gerar_simples(&aereos_em_l(Lado::Esquerda, 50.0, true, false), &[]);
    assert!(tamponamento_de(&igual, 0, LadoDoTamponamento::Superior).is_some());
    assert_eq!(pendencias(&igual, CodigoPendencia::ReceitaEmConflito), 0);

    // Com só 10 mm a mais, as faixas Z de A e B se cruzam, mas A não tem superior: a ponta de B
    // não se emenda num superior que não existe. Fica a de sem emenda (R − A_P não entra).
    let mut r = aereos_em_l(Lado::Esquerda, 50.0, true, true);
    r.trechos[1].caixa.altura += mm(10.0);
    let g = gerar_simples(&r, &[]);
    assert!(tamponamento_de(&g, 0, LadoDoTamponamento::Superior).is_none());
    let s = tamponamento_de(&g, 1, LadoDoTamponamento::Superior).expect("superior de S");
    confere(faixas(s)[1], (-850.0, -50.0), "y de S sem emenda");
    assert_eq!(pendencias(&g, CodigoPendencia::ReceitaEmConflito), 1);
}

#[test]
fn inferior_com_pes_nao_sai_e_vira_pendencia() {
    // Balcão com pés (não suspenso): o inferior não sai e a pendência diz por quê.
    let mut r = balcao_18();
    com_lado(&mut r, 0, LadoDoTamponamento::Inferior);
    let g = gerar_simples(&r, &[]);
    assert!(tamponamento_de(&g, 0, LadoDoTamponamento::Inferior).is_none());
    assert_eq!(pendencias(&g, CodigoPendencia::ReceitaEmConflito), 1);
}

// --- Ajuste manual -------------------------------------------------------------------------------

#[test]
fn ajuste_de_suprimir_e_de_material_valem_e_sobrevivem_ao_recalculo() {
    let mut r = balcao_18();
    com_lado(&mut r, 0, LadoDoTamponamento::Esquerdo);
    com_lado(&mut r, 0, LadoDoTamponamento::Direito);
    let esquerdo = Alvo::Chapa(Chave::nova(0, Papel::Tamponamento, 0));
    let direito = Alvo::Chapa(Chave::nova(0, Papel::Tamponamento, 1));

    // Suprimir o esquerdo: a chapa some e o direito continua.
    let suprimido = gerar_simples(
        &r,
        &[Ajuste {
            alvo: esquerdo.clone(),
            mudanca: Mudanca::Suprimir,
        }],
    );
    assert!(tamponamento_de(&suprimido, 0, LadoDoTamponamento::Esquerdo).is_none());
    assert!(tamponamento_de(&suprimido, 0, LadoDoTamponamento::Direito).is_some());

    // Material de 25 mm no direito: a chapa sai com 25 de espessura, e o ajuste sobrevive a
    // outra geração (o recálculo) com o mesmo resultado.
    let ajustes = [Ajuste {
        alvo: direito,
        mudanca: Mudanca::Material(id(MDF25)),
    }];
    let g1 = gerar_simples(&r, &ajustes);
    let g2 = gerar_simples(&r, &ajustes);
    let dir = tamponamento_de(&g1, 0, LadoDoTamponamento::Direito).expect("direito");
    assert_eq!(dir.espessura, mm(25.0));
    assert_eq!(
        tamponamento_de(&g2, 0, LadoDoTamponamento::Direito).map(|c| c.espessura),
        Some(mm(25.0))
    );
}

#[test]
fn ajuste_de_material_faz_o_tamponamento_crescer_para_fora_em_cada_lado() {
    // Aéreo 800 × 700 × 350 com os quatro lados, e MDF 25 no lugar do de 18 em cada um, um de
    // cada vez. A espessura cresce a partir da face que encosta na caixa, para fora dela: o
    // esquerdo fica em X [−25, 0], o direito em X [800, 825], o superior em Z [700, 725] e o
    // inferior em Z [−25, 0]. Nenhum CH016 entre as chapas (a caixa não é atravessada).
    let mut r = aereo_18();
    for lado in LadoDoTamponamento::TODOS {
        com_lado(&mut r, 0, lado);
    }
    let sem_ajuste = mensagens_de_ch016_com(r.clone(), Vec::new());
    assert!(sem_ajuste.is_empty(), "{sem_ajuste:?}");

    // (lado, eixo da espessura, faixa esperada nesse eixo).
    let casos = [
        (LadoDoTamponamento::Esquerdo, 0, (-25.0, 0.0)),
        (LadoDoTamponamento::Direito, 0, (800.0, 825.0)),
        (LadoDoTamponamento::Superior, 2, (700.0, 725.0)),
        (LadoDoTamponamento::Inferior, 2, (-25.0, 0.0)),
    ];
    for (lado, eixo, esperado) in casos {
        let ajuste = vec![Ajuste {
            alvo: Alvo::Chapa(Chave::nova(0, Papel::Tamponamento, lado.indice() as u16)),
            mudanca: Mudanca::Material(id(MDF25)),
        }];
        let g = gerar_simples(&r, &ajuste);
        let c = tamponamento_de(&g, 0, lado).expect("tamponamento");
        assert_eq!(c.espessura, mm(25.0), "{}", lado.descricao());
        let f = faixas(c)[eixo];
        confere(f, esperado, lado.descricao());
        let com_ajuste = mensagens_de_ch016_com(r.clone(), ajuste);
        assert!(
            com_ajuste.is_empty(),
            "{}: {com_ajuste:?}",
            lado.descricao()
        );
    }
}

// --- Porta de correr por fora e checagem entre as chapas do móvel ------------------------------

/// O roupeiro de correr de fábrica, com a porta de correr por fora (o trilho entra no avanço).
fn roupeiro_por_fora() -> Receita {
    let mut r =
        chapas::pontos_de_partida::roupeiro_de_correr(&materiais_partida(), &ferragens_partida());
    r.trechos[0].frentes[0].correr.as_mut().unwrap().montagem = MontagemCorrer::Externa;
    r
}

#[test]
fn avanco_padrao_soma_o_trilho_so_na_porta_de_correr_por_fora() {
    // Por dentro, o avanço é o padrão (18 + 2 = 20). Por fora, a frente sai do vão pelo trilho:
    // o avanço padrão soma o recuo frontal do trilho e a largura dele (catálogo de teste).
    let trilho = match &catalogo().itens[&id(TRILHO)].regra {
        RegraFuracao::Trilho(r) => *r,
        _ => panic!("o item de teste não é trilho"),
    };
    let fora_do_trilho = arredondar_mm(trilho.recuo_frontal.mm() + trilho.largura.mm());
    let mut dentro =
        chapas::pontos_de_partida::roupeiro_de_correr(&materiais_partida(), &ferragens_partida());
    com_lado(&mut dentro, 0, LadoDoTamponamento::Esquerdo);
    let g = gerar_simples(&dentro, &[]);
    let y_min =
        faixas(tamponamento_de(&g, 0, LadoDoTamponamento::Esquerdo).expect("esquerdo"))[1].0;
    confere((y_min, y_min), (-20.0, -20.0), "avanço por dentro");

    let mut fora = roupeiro_por_fora();
    com_lado(&mut fora, 0, LadoDoTamponamento::Esquerdo);
    let g = gerar_simples(&fora, &[]);
    let y_min =
        faixas(tamponamento_de(&g, 0, LadoDoTamponamento::Esquerdo).expect("esquerdo"))[1].0;
    confere(
        (y_min, y_min),
        (-(20.0 + fora_do_trilho), -(20.0 + fora_do_trilho)),
        "avanço por fora do trilho",
    );
}

/// Arredonda um valor em mm ao décimo (como o motor arredonda as medidas).
fn arredondar_mm(v: f64) -> f64 {
    (v * 10.0).round() / 10.0
}

/// As mensagens de CH016 (chapas que se atravessam) do móvel dessa receita.
fn mensagens_de_ch016(r: Receita) -> Vec<String> {
    mensagens_de_ch016_com(r, Vec::new())
}

/// Como [`mensagens_de_ch016`], com os ajustes manuais gravados no móvel.
fn mensagens_de_ch016_com(r: Receita, ajustes: Vec<Ajuste>) -> Vec<String> {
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
        .filter(|a| a.codigo == Codigo::ChapasSeAtravessam)
        .map(|a| a.mensagem)
        .collect()
}

#[test]
fn l_com_superior_nos_dois_trechos_nao_acrescenta_chapas_se_atravessando() {
    // Superior nos dois trechos, com régua 0, 20 e 50: o tamponamento não pode trazer CH016 que a
    // receita sem ele não tem (o do aéreo, porta contra régua de ajuste, já existe sem ele).
    for regua in [0.0, 20.0, 50.0] {
        let com = mensagens_de_ch016(aereos_em_l(Lado::Esquerda, regua, true, true));
        let sem = mensagens_de_ch016(aereos_em_l(Lado::Esquerda, regua, false, false));
        assert_eq!(com, sem, "régua {regua}");
    }
}

#[test]
fn ponta_de_canto_de_quem_passa_nao_leva_fita() {
    // A passa até a parede, com a virada Esquerda: a ponta de canto dele (X = 0) encosta na
    // parede, fita escondida, então o superior de A não leva fita nela. A ponta da direita
    // (X = l) leva. Sem tamponamento lateral em A, a ponta de canto é a única sem fita.
    let g = gerar_simples(&aereos_em_l(Lado::Esquerda, 50.0, true, false), &[]);
    let p = tamponamento_de(&g, 0, LadoDoTamponamento::Superior).expect("superior de P");
    assert!(p.fitas.l1.is_none(), "a ponta de canto de P não leva fita");
    assert!(p.fitas.l2.is_some(), "a ponta livre de P leva fita");
    assert!(p.fitas.c1.is_some(), "a frente de P leva fita");
}
