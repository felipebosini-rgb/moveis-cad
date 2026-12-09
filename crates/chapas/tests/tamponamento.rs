//! O tamponamento por trecho (motor 11): a chapa de acabamento por fora da caixa. As medidas
//! são conferidas à mão (ver os comentários de cada caso): o avanço, as faixas de cada lado, a
//! fita nas bordas que aparecem, a emenda de canto (L), as pendências de lado de canto e de
//! inferior com pés, e o ajuste manual que vale e sobrevive ao recálculo.

mod comum;

use chapas::geometria::{Eixo, caixa_envolvente};
use chapas::{CodigoPendencia, Geracao};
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
    // Fita na frente (C1) e em cima (L1); nem fundo (C2) nem embaixo (L2), que não aparece.
    assert!(esq.fitas.c1.is_some() && esq.fitas.l1.is_some());
    assert!(esq.fitas.c2.is_none() && esq.fitas.l2.is_none());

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
    assert!(inf.fitas.c1.is_some() && inf.fitas.l2.is_some());
    assert!(inf.fitas.l1.is_none() && inf.fitas.c2.is_none());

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
