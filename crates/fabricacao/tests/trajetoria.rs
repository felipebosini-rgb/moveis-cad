//! Trajetória dos furos da face principal, provada pelo simulador de remoção: o furo sai no
//! diâmetro e na profundidade pedidos, nada sai fora dele, e a ferramenta é a do cadastro.

mod comum;

use comum::simulador::Grade;
use comum::{
    cadastro_de_maquina, mm, projeto_com_ferragem, projeto_de_pecas_com_usinagens,
    projeto_de_uma_peca,
};
use std::f64::consts::PI;

/// Micrômetros de uma medida em mm (o simulador e a trajetória usam `i64`).
fn um(v: f64) -> i64 {
    (v * 1000.0).round() as i64
}
use fabricacao::maquina::{Ferramenta, TipoFerramenta, UsoDaFresa};
use fabricacao::perfil::ConfigNesting;
use fabricacao::trajetoria::{
    Movimento, Operacao, TipoDeOperacao, Trajetorias, trajetorias_do_projeto,
};
use fabricacao::verificacao::Nivel;
use fabricacao::{Perfil, perfis_de_fabrica};
use modelo::{Face, OrigemUsinagem, Projeto, Usinagem};

/// Perfil dos testes: o de furos com o cadastro de máquina e o arranjo livre (nesting) da fresa de
/// contorno do cadastro, sem folga. Sem nesting não há trajetória.
fn perfil() -> Perfil {
    let mut p = perfis_de_fabrica().remove(2);
    p.maquina = Some(cadastro_de_maquina());
    p.plano.nesting = Some(ConfigNesting {
        diametro_da_fresa: None,
        folga: mm(0.0),
    });
    p
}

fn furo(x: f64, y: f64, diametro: f64, profundidade: f64, passante: bool) -> Usinagem {
    Usinagem::Furo {
        face: Face::Principal,
        x: mm(x),
        y: mm(y),
        diametro: mm(diametro),
        profundidade: mm(profundidade),
        passante,
        escareado: false,
        origem: OrigemUsinagem::Manual,
    }
}

fn trajetoria(projeto: &Projeto) -> Trajetorias {
    trajetorias_do_projeto(projeto, &perfil())
}

fn erros(t: &Trajetorias) -> Vec<&str> {
    t.verificacoes
        .iter()
        .filter(|v| v.nivel == Nivel::Erro)
        .map(|v| v.codigo)
        .collect()
}

/// Operações de todas as chapas, na ordem delas.
fn operacoes(t: &Trajetorias) -> Vec<&Operacao> {
    t.chapas.iter().flat_map(|c| c.operacoes.iter()).collect()
}

/// Só os furos (as operações de furo), na ordem.
fn furos(t: &Trajetorias) -> Vec<&Operacao> {
    operacoes(t)
        .into_iter()
        .filter(|o| o.tipo == TipoDeOperacao::Furo)
        .collect()
}

/// Centro do furo: o centro dos arcos, se a operação tem arcos (hélice); senão, o ponto de entrada
/// do mergulho, que é o próprio centro.
fn centro(op: &Operacao) -> (i64, i64) {
    if let Some(Movimento::Arco { cx, cy, .. }) = op
        .movimentos
        .iter()
        .find(|m| matches!(m, Movimento::Arco { .. }))
    {
        return (*cx, *cy);
    }
    match op.movimentos[0] {
        Movimento::Rapido { x, y, .. } => (x, y),
        outro => panic!("a operação começa com {outro:?}"),
    }
}

/// Profundidade do movimento mais fundo, em micrômetros (negativa).
fn fundo_da_operacao(op: &Operacao) -> i64 {
    op.movimentos
        .iter()
        .map(|m| match *m {
            Movimento::Rapido { z, .. }
            | Movimento::Corte { z, .. }
            | Movimento::Arco { z, .. } => z,
        })
        .min()
        .expect("há movimentos")
}

/// Simula só o furo `op` numa janela de `lado` mm em volta do centro, com célula de 0,5 mm.
fn simular(op: &Operacao, diametro: f64, lado: f64) -> (Grade, (i64, i64)) {
    let (cx, cy) = centro(op);
    let meia = um(lado / 2.0);
    let mut g = Grade::janela(cx - meia, cy - meia, 2 * meia, 2 * meia, um(0.5));
    g.executar(&op.movimentos, um(diametro));
    (g, (cx, cy))
}

fn dist(p: (i64, i64), c: (i64, i64)) -> f64 {
    ((p.0 - c.0) as f64).hypot((p.1 - c.1) as f64)
}

#[test]
fn broca_de_8_mm_faz_o_furo_ate_a_profundidade() {
    let projeto = projeto_de_uma_peca(vec![furo(50.0, 60.0, 8.0, 12.0, false)], 200.0, 150.0, 18.0);
    let t = trajetoria(&projeto);
    assert!(erros(&t).is_empty(), "{:?}", t.verificacoes);
    let ops = furos(&t);
    assert_eq!(ops.len(), 1);
    let op = ops[0];
    assert_eq!(op.tipo, TipoDeOperacao::Furo);
    assert_eq!(op.ferramenta, 2, "a broca de 8 mm é a posição 2");
    assert_eq!(fundo_da_operacao(op), um(-12.0));
    let (g, c) = simular(op, 8.0, 30.0);
    let r = um(4.0) as f64;
    let falta = g.faltou(|x, y| dist((x, y), c) <= r - 500.0, um(-12.0), um(0.5));
    assert!(falta.is_empty(), "o furo não saiu até o fundo: {falta:?}");
    let fora = g.cortes_fora_do_permitido(|x, y| dist((x, y), c) <= r + 250.0);
    assert!(fora.is_empty(), "cortou fora do furo: {fora:?}");
    assert!(g.abaixo_de(um(-12.0) - 500).is_empty(), "passou do fundo");
}

#[test]
fn furo_passante_desce_a_espessura_mais_o_passar() {
    let projeto = projeto_de_uma_peca(vec![furo(50.0, 60.0, 5.0, 10.0, true)], 200.0, 150.0, 18.0);
    let t = trajetoria(&projeto);
    assert!(erros(&t).is_empty(), "{:?}", t.verificacoes);
    let op = operacoes(&t)[0];
    assert_eq!(op.ferramenta, 3, "a broca de 5 mm é a posição 3");
    assert_eq!(
        fundo_da_operacao(op),
        um(-18.5),
        "18 mm mais 0,5 mm de passar"
    );
    let (g, c) = simular(op, 5.0, 24.0);
    let falta = g.faltou(|x, y| dist((x, y), c) <= 2_000.0, um(-18.5), um(0.5));
    assert!(falta.is_empty(), "{falta:?}");
}

#[test]
fn furo_ate_0_1_mm_maior_que_a_fresa_mergulha_sem_helice() {
    // R9: com fresa de 12, furo de 12,002 e de 12,1 é o furo do diâmetro da fresa, em mergulho
    // (3 passadas de 5 mm: rápido, 3 cortes e 3 subidas), sem hélice. Sai até 0,1 mm menor.
    for diametro in [12.002, 12.1] {
        let projeto = projeto_de_uma_peca(
            vec![furo(60.0, 60.0, diametro, 12.0, false)],
            200.0,
            150.0,
            18.0,
        );
        let t = trajetoria(&projeto);
        assert!(erros(&t).is_empty(), "{diametro}: {:?}", t.verificacoes);
        let op = furos(&t)[0];
        assert_eq!(
            op.ferramenta, 4,
            "{diametro}: a fresa de 12 mm é a posição 4"
        );
        assert!(
            !op.movimentos
                .iter()
                .any(|m| matches!(m, Movimento::Arco { .. })),
            "{diametro}: não deve haver hélice"
        );
        assert_eq!(op.movimentos.len(), 7, "{diametro}: poucos movimentos");
        assert_eq!(fundo_da_operacao(op), um(-12.0));
        let (g, c) = simular(op, 12.0, 30.0);
        let falta = g.faltou(|x, y| dist((x, y), c) <= 5_500.0, um(-12.0), um(0.5));
        assert!(falta.is_empty(), "{diametro}: não saiu o furo: {falta:?}");
        let fora = g.cortes_fora_do_permitido(|x, y| dist((x, y), c) <= 6_250.0);
        assert!(fora.is_empty(), "{diametro}: cortou fora do furo: {fora:?}");
    }
}

#[test]
fn furo_de_12_5_com_fresa_de_12_segue_em_helice() {
    // R9: acima de 0,1 mm de folga o furo continua em hélice.
    let projeto = projeto_de_uma_peca(
        vec![furo(60.0, 60.0, 12.5, 12.0, false)],
        200.0,
        150.0,
        18.0,
    );
    let t = trajetoria(&projeto);
    assert!(erros(&t).is_empty(), "{:?}", t.verificacoes);
    let op = furos(&t)[0];
    assert_eq!(op.ferramenta, 4);
    assert!(
        op.movimentos
            .iter()
            .any(|m| matches!(m, Movimento::Arco { .. })),
        "12,5 com fresa de 12 deve ter hélice"
    );
}

#[test]
fn furo_maior_que_a_fresa_sai_em_helice_ate_o_diametro_pedido() {
    // 35 mm sem broca: a fresa de 12 mm (uso furo) anda em círculos dentro do furo.
    let projeto = projeto_de_uma_peca(
        vec![furo(60.0, 60.0, 35.0, 12.0, false)],
        200.0,
        150.0,
        18.0,
    );
    let t = trajetoria(&projeto);
    assert!(erros(&t).is_empty(), "{:?}", t.verificacoes);
    let op = operacoes(&t)[0];
    assert_eq!(op.ferramenta, 4, "a fresa de 12 mm é a posição 4");
    assert_eq!(fundo_da_operacao(op), um(-12.0));
    let (g, c) = simular(op, 12.0, 50.0);
    let raio_do_furo = 17.5;
    let falta = g.faltou(
        |x, y| dist((x, y), c) <= um(raio_do_furo - 1.5) as f64,
        um(-12.0),
        um(0.5),
    );
    assert!(
        falta.is_empty(),
        "miolo do furo não chegou ao fundo: {}",
        falta.len()
    );
    let fora = g.cortes_fora_do_permitido(|x, y| dist((x, y), c) <= um(raio_do_furo + 0.25) as f64);
    assert!(fora.is_empty(), "a fresa saiu do diâmetro: {}", fora.len());
}

#[test]
fn furo_sem_ferramenta_e_fb020_e_a_trajetoria_fica_vazia() {
    // 4 mm: nenhuma broca de 4 mm e nenhuma fresa de furo que caiba nele.
    let projeto = projeto_de_uma_peca(vec![furo(50.0, 60.0, 4.0, 10.0, false)], 200.0, 150.0, 18.0);
    let t = trajetoria(&projeto);
    assert_eq!(erros(&t), ["FB020"]);
    assert!(t.chapas.is_empty());
}

#[test]
fn furo_mais_fundo_que_as_ferramentas_e_fb020() {
    // 8 mm com 25 mm de profundidade: a broca tem 20 mm de comprimento útil. A peça tem 30 mm, para
    // o furo caber nela (furo mais fundo que a peça é erro da chapa, CH002).
    let projeto = projeto_de_uma_peca(vec![furo(50.0, 60.0, 8.0, 25.0, false)], 200.0, 150.0, 30.0);
    let t = trajetoria(&projeto);
    assert_eq!(erros(&t), ["FB020"]);
    assert!(t.chapas.is_empty());
}

#[test]
fn furo_do_verso_nao_entra_na_trajetoria() {
    let verso = Usinagem::Furo {
        face: Face::Verso,
        x: mm(50.0),
        y: mm(60.0),
        diametro: mm(8.0),
        profundidade: mm(12.0),
        passante: false,
        escareado: false,
        origem: OrigemUsinagem::Manual,
    };
    let projeto = projeto_de_uma_peca(vec![verso], 200.0, 150.0, 18.0);
    let t = trajetoria(&projeto);
    assert!(furos(&t).is_empty());
}

#[test]
fn operacao_do_furo_comeca_e_termina_na_altura_segura() {
    let projeto = projeto_de_uma_peca(
        vec![furo(50.0, 60.0, 35.0, 12.0, false)],
        200.0,
        150.0,
        18.0,
    );
    let t = trajetoria(&projeto);
    let op = operacoes(&t)[0];
    let topo = um(10.0);
    assert!(matches!(op.movimentos.first(), Some(Movimento::Rapido { z, .. }) if *z == topo));
    assert!(matches!(op.movimentos.last(), Some(Movimento::Rapido { z, .. }) if *z == topo));
}

#[test]
fn a_mesma_entrada_da_a_mesma_trajetoria() {
    let projeto = projeto_de_uma_peca(
        vec![
            furo(50.0, 60.0, 8.0, 12.0, false),
            furo(90.0, 60.0, 35.0, 12.0, false),
        ],
        200.0,
        150.0,
        18.0,
    );
    assert_eq!(trajetoria(&projeto).chapas, trajetoria(&projeto).chapas);
}

#[test]
fn sem_corte_no_cadastro_nao_ha_trajetoria() {
    let projeto = projeto_de_uma_peca(vec![furo(50.0, 60.0, 8.0, 12.0, false)], 200.0, 150.0, 18.0);
    let mut p = perfil();
    p.maquina.as_mut().expect("maquina").corte = None;
    let t = trajetorias_do_projeto(&projeto, &p);
    assert_eq!(erros(&t), ["PF002"], "{:?}", t.verificacoes);
    assert!(t.chapas.is_empty());
}

/// Distância de um ponto ao retângulo `(x0, y0, x1, y1)` (zero dentro), em micrômetros.
fn dist_ao_retangulo(p: (i64, i64), r: (i64, i64, i64, i64)) -> f64 {
    let dx = (r.0 - p.0).max(p.0 - r.2).max(0) as f64;
    let dy = (r.1 - p.1).max(p.1 - r.3).max(0) as f64;
    dx.hypot(dy)
}

/// Retângulo da peça na chapa, do plano: canto inferior esquerdo e ocupação.
fn um_medida(m: modelo::Medida) -> i64 {
    i64::from(m.um())
}

fn retangulo_no_plano(t: &Trajetorias) -> (i64, i64, i64, i64) {
    let plano = t.plano.as_ref().expect("plano");
    let chapa = &plano.chapas[0];
    let p = &chapa.pecas[0];
    let (x0, y0) = (
        um_medida(chapa.refilo) + um_medida(p.x),
        um_medida(chapa.refilo) + um_medida(p.y),
    );
    (
        x0,
        y0,
        x0 + um_medida(p.comprimento),
        y0 + um_medida(p.largura),
    )
}

/// Caixa (x0, y0, x1, y1) de todos os pontos de uma operação, com `margem` em volta.
fn caixa_da_operacao(op: &Operacao, margem: i64) -> (i64, i64, i64, i64) {
    let mut c = (i64::MAX, i64::MAX, i64::MIN, i64::MIN);
    for m in &op.movimentos {
        let (x, y) = match *m {
            Movimento::Rapido { x, y, .. }
            | Movimento::Corte { x, y, .. }
            | Movimento::Arco { x, y, .. } => (x, y),
        };
        c = (c.0.min(x), c.1.min(y), c.2.max(x), c.3.max(y));
    }
    (c.0 - margem, c.1 - margem, c.2 + margem, c.3 + margem)
}

#[test]
fn contorno_corta_so_fora_da_peca_e_passa_do_fundo() {
    let projeto = projeto_de_uma_peca(vec![], 200.0, 150.0, 18.0);
    let t = trajetoria(&projeto);
    assert!(erros(&t).is_empty(), "{:?}", t.verificacoes);
    let ops = operacoes(&t);
    assert_eq!(ops.len(), 1, "um contorno");
    let op = ops[0];
    assert_eq!(op.tipo, TipoDeOperacao::Contorno);
    assert_eq!(op.ferramenta, 1, "a fresa de 6 mm é a posição 1");
    // Passante: 18 mm mais 0,5 mm de passar.
    assert_eq!(fundo_da_operacao(op), um(-18.5));
    let peca = retangulo_no_plano(&t);
    let janela = (
        peca.0 - um(10.0),
        peca.1 - um(10.0),
        peca.2 + um(10.0),
        peca.3 + um(10.0),
    );
    let mut g = Grade::janela(
        janela.0,
        janela.1,
        janela.2 - janela.0,
        janela.3 - janela.1,
        um(0.5),
    );
    g.executar(&op.movimentos, um(6.0));
    let dentro_recuado = |x: i64, y: i64| {
        x >= peca.0 + um(0.25)
            && x <= peca.2 - um(0.25)
            && y >= peca.1 + um(0.25)
            && y <= peca.3 - um(0.25)
    };
    let cortou_dentro = g.cortes_fora_do_permitido(|x, y| !dentro_recuado(x, y));
    assert!(
        cortou_dentro.is_empty(),
        "cortou dentro da peça: {:?}",
        &cortou_dentro[..cortou_dentro.len().min(5)]
    );
    let faltou = g.faltou(
        |x, y| {
            let d = dist_ao_retangulo((x, y), peca);
            d > 0.0 && d <= um(2.25) as f64
        },
        um(-18.5),
        um(0.5),
    );
    assert!(
        faltou.is_empty(),
        "faltou na faixa de corte: {}",
        faltou.len()
    );
    assert!(
        g.abaixo_de(um(-18.5) - um(0.5)).is_empty(),
        "passou do fundo"
    );
}

#[test]
fn contorno_de_560_tem_o_centro_da_fresa_um_raio_para_fora() {
    let projeto = projeto_de_uma_peca(vec![], 560.0, 400.0, 18.0);
    let t = trajetoria(&projeto);
    assert!(erros(&t).is_empty(), "{:?}", t.verificacoes);
    let op = operacoes(&t)[0];
    let peca = retangulo_no_plano(&t);
    let (x0, _, x1, _) = caixa_da_operacao(op, 0);
    assert_eq!(x0, peca.0 - um(3.0), "centro a 3 mm da borda, para fora");
    assert_eq!(x1, peca.2 + um(3.0));
}

#[test]
fn peca_pequena_com_pele_deixa_fundo_e_solta_numa_volta_leve() {
    let projeto = projeto_de_uma_peca(vec![], 200.0, 150.0, 18.0);
    let mut p = perfil();
    {
        let c = p
            .maquina
            .as_mut()
            .expect("maquina")
            .corte
            .as_mut()
            .expect("corte");
        // 300 cm² de peça: pequena com o limite de 400 cm²; pele de 1 mm.
        c.area_da_peca_pequena = 400;
        c.pele = mm(1.0);
    }
    let t = trajetorias_do_projeto(&projeto, &p);
    assert!(erros(&t).is_empty(), "{:?}", t.verificacoes);
    let ops = operacoes(&t);
    assert_eq!(ops.len(), 2, "contorno e soltar a pele");
    assert_eq!(ops[0].tipo, TipoDeOperacao::Contorno);
    assert_eq!(ops[1].tipo, TipoDeOperacao::SoltarPele);
    // A pele de 1 mm fica presa à chapa: a primeira volta para em 18 - 1 = 17 mm. (Antes da correção
    // da revisão B5 parava em 17,5, e a peça ficava presa só por 0,5 mm: pele menos o passar.)
    assert_eq!(fundo_da_operacao(ops[0]), um(-17.0), "a pele fica de 1 mm");
    assert_eq!(
        fundo_da_operacao(ops[1]),
        um(-18.5),
        "a volta leve chega ao fundo"
    );
}

#[test]
fn sentido_concordante_faz_o_contorno_externo_no_sentido_horario() {
    let projeto = projeto_de_uma_peca(vec![], 200.0, 150.0, 18.0);
    for (sentido, esperado) in [
        (fabricacao::maquina::SentidoDoCorte::Concordante, true),
        (fabricacao::maquina::SentidoDoCorte::Discordante, false),
    ] {
        let mut p = perfil();
        p.maquina
            .as_mut()
            .expect("maquina")
            .corte
            .as_mut()
            .expect("corte")
            .sentido = sentido;
        let t = trajetorias_do_projeto(&projeto, &p);
        let op = operacoes(&t)[0];
        let primeiro_arco = op
            .movimentos
            .iter()
            .find_map(|m| match m {
                Movimento::Arco { horario, .. } => Some(*horario),
                _ => None,
            })
            .expect("o contorno tem cantos arredondados (arcos)");
        assert_eq!(primeiro_arco, esperado, "{sentido:?}");
    }
}

/// Recorte (passante) de contorno `pontos`, em mm, na face principal.
fn recorte(pontos: &[(f64, f64)]) -> Usinagem {
    Usinagem::Recorte {
        contorno: pontos
            .iter()
            .map(|&(x, y)| modelo::Ponto2::novo(mm(x), mm(y)))
            .collect(),
        origem: OrigemUsinagem::Manual,
        fita: None,
    }
}

/// Ponto de uma peça (em mm, coordenadas de corte) na chapa inteira, em micrômetros, conforme o
/// plano: a peça pode ter sido girada.
fn na_chapa_da_peca(t: &Trajetorias, (px, py): (f64, f64)) -> (i64, i64) {
    let plano = t.plano.as_ref().expect("plano");
    let chapa = &plano.chapas[0];
    let p = &chapa.pecas[0];
    let refilo = um_medida(chapa.refilo);
    let (ox, oy) = (refilo + um_medida(p.x), refilo + um_medida(p.y));
    let (px, py) = (um(px), um(py));
    if p.girada {
        (ox + um_medida(p.comprimento) - py, oy + px)
    } else {
        (ox + px, oy + py)
    }
}

/// Polígono de pontos (mm, da peça) levado para a chapa, em micrômetros.
fn poligono_da_peca(t: &Trajetorias, pontos: &[(f64, f64)]) -> Vec<(i64, i64)> {
    pontos.iter().map(|&p| na_chapa_da_peca(t, p)).collect()
}

/// Cantos onde a fresa redonda deixa resíduo ao cortar a região de `poli` (na chapa, em µm): cada
/// vértice cuja região cortada tem ângulo `a` menor que π. `por_dentro` é a região de dentro do
/// polígono (rebaixo, recorte interno); senão, a de fora (entalhe na borda). Vértice sobre a borda
/// da peça (`caixa`, a da peça na chapa) não deixa resíduo: a fresa passa da borda. Devolve
/// `(vértice, a)`.
fn cantos_do_residuo(
    poli: &[(i64, i64)],
    por_dentro: bool,
    caixa: (i64, i64, i64, i64),
) -> Vec<((i64, i64), f64)> {
    let n = poli.len();
    let dobro_area: f64 = (0..n)
        .map(|i| {
            let (a, b) = (poli[i], poli[(i + 1) % n]);
            (a.0 as f64) * (b.1 as f64) - (b.0 as f64) * (a.1 as f64)
        })
        .sum();
    let sentido = if dobro_area > 0.0 { 1.0 } else { -1.0 };
    (0..n)
        .filter_map(|i| {
            let (p, c, q) = (poli[(i + n - 1) % n], poli[i], poli[(i + 1) % n]);
            let (ax, ay) = ((c.0 - p.0) as f64, (c.1 - p.1) as f64);
            let (bx, by) = ((q.0 - c.0) as f64, (q.1 - c.1) as f64);
            // Giro positivo = volta à esquerda, convexa para um polígono anti-horário.
            let giro = sentido * (ax * by - ay * bx).atan2(ax * bx + ay * by);
            let interno = PI - giro;
            let a = if por_dentro {
                interno
            } else {
                2.0 * PI - interno
            };
            let na_borda = c.0 == caixa.0 || c.0 == caixa.2 || c.1 == caixa.1 || c.1 == caixa.3;
            (a < PI - 1e-9 && !na_borda).then_some((c, a))
        })
        .collect()
}

/// Resíduo previsto, em mm²: `r²·(cot(a/2) − (π−a)/2)` por canto de ângulo `a` (a fórmula da
/// abertura, ver `varredura.rs`).
fn residuo_previsto(cantos: &[((i64, i64), f64)], raio_mm: f64) -> f64 {
    cantos
        .iter()
        .map(|&(_, a)| raio_mm * raio_mm * (1.0 / (a / 2.0).tan() - (PI - a) / 2.0))
        .sum()
}

/// Prova o resíduo de uma região. As células que deviam ter saído (`deve`, e não chegaram a `ate`
/// com a `tolerancia`) só podem estar perto dos cantos previstos, a até `r / sen(a/2)` do vértice,
/// e a área delas não passa da fórmula, mais 1 mm² e 0,5 mm² por canto (folga da grade de 0,5 mm).
/// Com o alívio de canto ligado, o resíduo previsto é zero.
fn provar_residuo(
    g: &Grade,
    deve: impl Fn(i64, i64) -> bool,
    ate: i64,
    tolerancia: i64,
    cantos: &[((i64, i64), f64)],
    raio_mm: f64,
    alivio: bool,
) {
    let sobra = g.faltou(deve, ate, tolerancia);
    let raio = um(raio_mm) as f64;
    let na_zona = |p: (i64, i64)| {
        cantos
            .iter()
            .any(|&(c, a)| dist(p, c) <= raio / (a / 2.0).sin())
    };
    let fora: Vec<_> = sobra
        .iter()
        .filter(|&&(x, y, _)| !na_zona((x, y)))
        .collect();
    assert!(
        fora.is_empty(),
        "resíduo fora dos cantos previstos: {:?}",
        &fora[..fora.len().min(5)]
    );
    let passo_mm = g.passo() as f64 / 1_000.0;
    let area = sobra.len() as f64 * passo_mm * passo_mm;
    let previsto = if alivio {
        0.0
    } else {
        residuo_previsto(cantos, raio_mm)
    };
    let folga = 1.0 + 0.5 * cantos.len() as f64;
    assert!(
        area <= previsto + folga,
        "resíduo de {area:.2} mm², a fórmula prevê {previsto:.2} mm² ({} cantos)",
        cantos.len()
    );
}

/// Dentro do polígono (regra de cruzamentos).
fn dentro_do_poligono(p: (i64, i64), poli: &[(i64, i64)]) -> bool {
    let mut dentro = false;
    let n = poli.len();
    for i in 0..n {
        let (a, b) = (poli[i], poli[(i + 1) % n]);
        if (a.1 > p.1) != (b.1 > p.1) {
            let x = a.0 as f64 + (p.1 - a.1) as f64 * (b.0 - a.0) as f64 / (b.1 - a.1) as f64;
            if (p.0 as f64) < x {
                dentro = !dentro;
            }
        }
    }
    dentro
}

/// Distância do ponto à borda do polígono, em micrômetros.
fn dist_a_borda(p: (i64, i64), poli: &[(i64, i64)]) -> f64 {
    let n = poli.len();
    (0..n)
        .map(|i| {
            let (a, b) = (poli[i], poli[(i + 1) % n]);
            let (ax, ay, bx, by) = (a.0 as f64, a.1 as f64, b.0 as f64, b.1 as f64);
            let (dx, dy) = (bx - ax, by - ay);
            let len2 = dx * dx + dy * dy;
            let t = if len2 > 0.0 {
                (((p.0 as f64 - ax) * dx + (p.1 as f64 - ay) * dy) / len2).clamp(0.0, 1.0)
            } else {
                0.0
            };
            (p.0 as f64 - (ax + t * dx)).hypot(p.1 as f64 - (ay + t * dy))
        })
        .fold(f64::MAX, f64::min)
}

#[test]
fn entalhe_na_borda_entra_no_contorno_e_o_caminho_contorna_ele() {
    // Entalhe de 40 x 50 mm no canto (160, 100) a (200, 150): toca a borda, então não é furo.
    let entalhe = recorte(&[
        (160.0, 100.0),
        (200.0, 100.0),
        (200.0, 150.0),
        (160.0, 150.0),
    ]);
    let projeto = projeto_de_uma_peca(vec![entalhe], 200.0, 150.0, 18.0);
    let t = trajetoria(&projeto);
    assert!(erros(&t).is_empty(), "{:?}", t.verificacoes);
    let ops = operacoes(&t);
    assert_eq!(ops.len(), 1, "só o contorno: o entalhe é parte da linha");
    let op = ops[0];
    assert_eq!(op.tipo, TipoDeOperacao::Contorno);
    // A linha da peça (retângulo menos o entalhe), na chapa.
    let linha = poligono_da_peca(
        &t,
        &[
            (0.0, 0.0),
            (200.0, 0.0),
            (200.0, 100.0),
            (160.0, 100.0),
            (160.0, 150.0),
            (0.0, 150.0),
        ],
    );
    let peca = retangulo_no_plano(&t);
    let mut g = Grade::janela(
        peca.0 - um(10.0),
        peca.1 - um(10.0),
        um(220.0),
        um(220.0),
        um(0.5),
    );
    g.executar(&op.movimentos, um(6.0));
    // Dentro da linha (a 0,25 mm da borda): nada sai.
    let dentro_recuado =
        |p: (i64, i64)| dentro_do_poligono(p, &linha) && dist_a_borda(p, &linha) >= um(0.25) as f64;
    let cortou = g.cortes_fora_do_permitido(|x, y| !dentro_recuado((x, y)));
    assert!(
        cortou.is_empty(),
        "cortou dentro da peça: {:?}",
        &cortou[..cortou.len().min(4)]
    );
    // A faixa fora da linha, até 2,25 mm dela, sai toda até o fundo.
    let faixa = |x: i64, y: i64| {
        let p = (x, y);
        !dentro_do_poligono(p, &linha) && dist_a_borda(p, &linha) <= um(2.25) as f64
    };
    // O canto do entalhe (reentrante na peça) é o único que deixa resíduo: 90°, raio de 3 mm.
    let cantos = cantos_do_residuo(&linha, false, retangulo_no_plano(&t));
    provar_residuo(&g, faixa, um(-18.5), um(0.5), &cantos, 3.0, false);
}

#[test]
fn recorte_interno_sai_com_caminho_para_dentro_do_miolo() {
    // Furo quadrado de 30 mm, todo dentro da peça.
    let miolo = recorte(&[(50.0, 50.0), (80.0, 50.0), (80.0, 80.0), (50.0, 80.0)]);
    let projeto = projeto_de_uma_peca(vec![miolo], 200.0, 150.0, 18.0);
    let t = trajetoria(&projeto);
    assert!(erros(&t).is_empty(), "{:?}", t.verificacoes);
    let ops = operacoes(&t);
    assert_eq!(ops.len(), 2, "o recorte e o contorno");
    // Recortes vêm antes dos contornos na chapa.
    assert_eq!(ops[0].tipo, TipoDeOperacao::Recorte);
    assert_eq!(ops[1].tipo, TipoDeOperacao::Contorno);
    let peca = retangulo_no_plano(&t);
    let retangulo = poligono_da_peca(
        &t,
        &[(0.0, 0.0), (200.0, 0.0), (200.0, 150.0), (0.0, 150.0)],
    );
    let furo = poligono_da_peca(
        &t,
        &[(50.0, 50.0), (80.0, 50.0), (80.0, 80.0), (50.0, 80.0)],
    );
    let mut g = Grade::janela(
        peca.0 - um(10.0),
        peca.1 - um(10.0),
        um(220.0),
        um(220.0),
        um(0.5),
    );
    g.executar(&ops[0].movimentos, um(6.0));
    // Material (dentro do retângulo e fora do furo, a 0,25 mm das bordas): nada sai.
    let material = |p: (i64, i64)| {
        dentro_do_poligono(p, &retangulo)
            && dist_a_borda(p, &retangulo) >= um(0.25) as f64
            && !dentro_do_poligono(p, &furo)
            && dist_a_borda(p, &furo) >= um(0.25) as f64
    };
    let cortou = g.cortes_fora_do_permitido(|x, y| !material((x, y)));
    assert!(cortou.is_empty(), "cortou o material: {}", cortou.len());
    // O anel dentro do furo, até 2,25 mm da borda dele, sai até o fundo.
    let anel = |x: i64, y: i64| {
        let p = (x, y);
        dentro_do_poligono(p, &furo) && dist_a_borda(p, &furo) <= um(2.25) as f64
    };
    let cantos = cantos_do_residuo(&furo, true, retangulo_no_plano(&t));
    provar_residuo(&g, anel, um(-18.5), um(0.5), &cantos, 3.0, false);
}

#[test]
fn recorte_de_borda_que_divide_a_peca_e_fb021() {
    // Faixa de ponta a ponta: divide a peça em duas.
    let faixa = recorte(&[(0.0, 70.0), (200.0, 70.0), (200.0, 80.0), (0.0, 80.0)]);
    let projeto = projeto_de_uma_peca(vec![faixa], 200.0, 150.0, 18.0);
    let t = trajetoria(&projeto);
    assert_eq!(erros(&t), ["FB021"], "{:?}", t.verificacoes);
    assert!(t.chapas.is_empty());
}

/// Rasgo na face principal, de `de` a `ate` (mm, da peça), com `largura` e `profundidade`.
fn rasgo(de: (f64, f64), ate: (f64, f64), largura: f64, profundidade: f64) -> Usinagem {
    Usinagem::Rasgo {
        face: Face::Principal,
        de: modelo::Ponto2::novo(mm(de.0), mm(de.1)),
        ate: modelo::Ponto2::novo(mm(ate.0), mm(ate.1)),
        largura: mm(largura),
        profundidade: mm(profundidade),
        origem: OrigemUsinagem::Manual,
    }
}

/// Rebaixo na face principal: a área fechada por `pontos` (mm, da peça), escavada `profundidade`.
fn rebaixo(pontos: &[(f64, f64)], profundidade: f64) -> Usinagem {
    Usinagem::Rebaixo {
        face: Face::Principal,
        contorno: pontos
            .iter()
            .map(|&(x, y)| modelo::Ponto2::novo(mm(x), mm(y)))
            .collect(),
        profundidade: mm(profundidade),
        origem: OrigemUsinagem::Manual,
    }
}

/// Operações de um tipo, na ordem delas.
fn do_tipo(t: &Trajetorias, tipo: TipoDeOperacao) -> Vec<&Operacao> {
    operacoes(t)
        .into_iter()
        .filter(|o| o.tipo == tipo)
        .collect()
}

/// Simula `op` com fresa de `diametro` mm na chapa inteira da peça (margem de 10 mm, célula de
/// 0,5 mm).
fn simular_na_peca(t: &Trajetorias, op: &Operacao, diametro: f64) -> Grade {
    let r = retangulo_no_plano(t);
    let m = um(10.0);
    let mut g = Grade::janela(
        r.0 - m,
        r.1 - m,
        r.2 - r.0 + 2 * m,
        r.3 - r.1 + 2 * m,
        um(0.5),
    );
    g.executar(&op.movimentos, um(diametro));
    g
}

/// Dentro do polígono (da peça, em mm) ou a até 0,25 mm da borda dele: a folga de corte.
fn na_area_com_folga(t: &Trajetorias, pontos: &[(f64, f64)]) -> impl Fn(i64, i64) -> bool {
    let poli = poligono_da_peca(t, pontos);
    move |x, y| dentro_do_poligono((x, y), &poli) || dist_a_borda((x, y), &poli) <= um(0.25) as f64
}

#[test]
fn rasgo_de_ponta_a_ponta_sai_com_a_largura_e_passa_das_bordas() {
    // Rasgo de 10 mm (fresa de 8) de uma borda à outra da peça de 200 x 150 mm.
    let projeto = projeto_de_uma_peca(
        vec![rasgo((0.0, 75.0), (200.0, 75.0), 10.0, 5.0)],
        200.0,
        150.0,
        18.0,
    );
    let t = trajetoria(&projeto);
    assert!(erros(&t).is_empty(), "{:?}", t.verificacoes);
    let ops = do_tipo(&t, TipoDeOperacao::Rasgo);
    assert_eq!(ops.len(), 1, "um rasgo");
    let op = ops[0];
    assert_eq!(op.ferramenta, 5, "a fresa de 8 mm de rasgo");
    assert_eq!(fundo_da_operacao(op), um(-5.0));
    let g = simular_na_peca(&t, op, 8.0);
    // Fora do rasgo só a folga de um raio além de cada ponta, que é o que a borda pede.
    let ponta = na_area_com_folga(
        &t,
        &[(-4.0, 70.0), (204.0, 70.0), (204.0, 80.0), (-4.0, 80.0)],
    );
    let cortou_fora = g.cortes_fora_do_permitido(ponta);
    assert!(
        cortou_fora.is_empty(),
        "cortou fora do rasgo: {:?}",
        &cortou_fora[..cortou_fora.len().min(5)]
    );
    let vertices = poligono_da_peca(
        &t,
        &[(0.0, 70.0), (200.0, 70.0), (200.0, 80.0), (0.0, 80.0)],
    );
    let miolo = poligono_da_peca(
        &t,
        &[(0.5, 70.5), (199.5, 70.5), (199.5, 79.5), (0.5, 79.5)],
    );
    let cantos = cantos_do_residuo(&vertices, true, retangulo_no_plano(&t));
    provar_residuo(
        &g,
        |x, y| dentro_do_poligono((x, y), &miolo),
        um(-5.0),
        um(0.5),
        &cantos,
        4.0,
        false,
    );
    assert!(
        g.abaixo_de(um(-5.0) - um(0.5)).is_empty(),
        "passou da profundidade"
    );
}

#[test]
fn rasgo_da_largura_da_fresa_sai_pelo_eixo_sem_sobrar_parede() {
    // Rasgo de 8 mm, igual à fresa: não há área para voltas, a fresa corre pelo eixo.
    let projeto = projeto_de_uma_peca(
        vec![rasgo((30.0, 75.0), (170.0, 75.0), 8.0, 5.0)],
        200.0,
        150.0,
        18.0,
    );
    let t = trajetoria(&projeto);
    assert!(erros(&t).is_empty(), "{:?}", t.verificacoes);
    let ops = do_tipo(&t, TipoDeOperacao::Rasgo);
    assert_eq!(ops.len(), 1);
    let op = ops[0];
    assert_eq!(fundo_da_operacao(op), um(-5.0));
    let g = simular_na_peca(&t, op, 8.0);
    let area = na_area_com_folga(
        &t,
        &[(30.0, 71.0), (170.0, 71.0), (170.0, 79.0), (30.0, 79.0)],
    );
    let cortou_fora = g.cortes_fora_do_permitido(area);
    assert!(
        cortou_fora.is_empty(),
        "cortou fora do rasgo: {:?}",
        &cortou_fora[..cortou_fora.len().min(5)]
    );
    let vertices = poligono_da_peca(
        &t,
        &[(30.0, 71.0), (170.0, 71.0), (170.0, 79.0), (30.0, 79.0)],
    );
    let miolo = poligono_da_peca(
        &t,
        &[(30.5, 71.5), (169.5, 71.5), (169.5, 78.5), (30.5, 78.5)],
    );
    let cantos = cantos_do_residuo(&vertices, true, retangulo_no_plano(&t));
    provar_residuo(
        &g,
        |x, y| dentro_do_poligono((x, y), &miolo),
        um(-5.0),
        um(0.5),
        &cantos,
        4.0,
        false,
    );
}

#[test]
fn rebaixo_no_meio_da_peca_sai_ate_a_profundidade_e_nao_passa_da_parede() {
    let projeto = projeto_de_uma_peca(
        vec![rebaixo(
            &[(70.0, 55.0), (130.0, 55.0), (130.0, 95.0), (70.0, 95.0)],
            5.0,
        )],
        200.0,
        150.0,
        18.0,
    );
    let t = trajetoria(&projeto);
    assert!(erros(&t).is_empty(), "{:?}", t.verificacoes);
    let ops = do_tipo(&t, TipoDeOperacao::Rebaixo);
    assert_eq!(ops.len(), 1, "um rebaixo");
    let op = ops[0];
    assert_eq!(op.ferramenta, 5);
    assert_eq!(fundo_da_operacao(op), um(-5.0));
    let g = simular_na_peca(&t, op, 8.0);
    let area = na_area_com_folga(
        &t,
        &[(70.0, 55.0), (130.0, 55.0), (130.0, 95.0), (70.0, 95.0)],
    );
    let cortou_fora = g.cortes_fora_do_permitido(area);
    assert!(
        cortou_fora.is_empty(),
        "cortou fora do rebaixo: {:?}",
        &cortou_fora[..cortou_fora.len().min(5)]
    );
    let vertices = poligono_da_peca(
        &t,
        &[(70.0, 55.0), (130.0, 55.0), (130.0, 95.0), (70.0, 95.0)],
    );
    let miolo = poligono_da_peca(
        &t,
        &[(70.5, 55.5), (129.5, 55.5), (129.5, 94.5), (70.5, 94.5)],
    );
    let cantos = cantos_do_residuo(&vertices, true, retangulo_no_plano(&t));
    provar_residuo(
        &g,
        |x, y| dentro_do_poligono((x, y), &miolo),
        um(-5.0),
        um(0.5),
        &cantos,
        4.0,
        false,
    );
}

#[test]
fn rebaixo_aberto_na_borda_nao_deixa_resto_na_ponta() {
    // Rebaixo que encosta na borda esquerda: o raio a mais para fora tira a ponta inteira.
    let pontos = [(0.0, 40.0), (60.0, 40.0), (60.0, 80.0), (0.0, 80.0)];
    let projeto = projeto_de_uma_peca(vec![rebaixo(&pontos, 5.0)], 200.0, 150.0, 18.0);
    let t = trajetoria(&projeto);
    assert!(erros(&t).is_empty(), "{:?}", t.verificacoes);
    let ops = do_tipo(&t, TipoDeOperacao::Rebaixo);
    assert_eq!(ops.len(), 1);
    let g = simular_na_peca(&t, ops[0], 8.0);
    let area = na_area_com_folga(
        &t,
        &[(-4.0, 40.0), (60.0, 40.0), (60.0, 80.0), (-4.0, 80.0)],
    );
    let cortou_fora = g.cortes_fora_do_permitido(area);
    assert!(
        cortou_fora.is_empty(),
        "cortou fora: {:?}",
        &cortou_fora[..cortou_fora.len().min(5)]
    );
    let vertices = poligono_da_peca(&t, &pontos);
    let miolo = poligono_da_peca(&t, &[(0.5, 40.5), (59.5, 40.5), (59.5, 79.5), (0.5, 79.5)]);
    let cantos = cantos_do_residuo(&vertices, true, retangulo_no_plano(&t));
    provar_residuo(
        &g,
        |x, y| dentro_do_poligono((x, y), &miolo),
        um(-5.0),
        um(0.5),
        &cantos,
        4.0,
        false,
    );
}

#[test]
fn rasgo_mais_largo_que_so_a_fresa_de_menor_diametro_e_fb021() {
    // Rasgo de 6 mm: a única fresa de rasgo tem 8 mm.
    let projeto = projeto_de_uma_peca(
        vec![rasgo((30.0, 75.0), (170.0, 75.0), 6.0, 5.0)],
        200.0,
        150.0,
        18.0,
    );
    let t = trajetoria(&projeto);
    assert_eq!(erros(&t), vec!["FB021"], "{:?}", t.verificacoes);
    assert!(t.chapas.is_empty());
}

#[test]
fn recorte_interno_pequeno_e_varrido_e_nao_sobra_miolo() {
    // Miolo de 20 x 20 mm (4 cm²) com área de peça pequena de 10 cm²: a varredura tira tudo.
    let miolo_contorno = [(90.0, 65.0), (110.0, 65.0), (110.0, 85.0), (90.0, 85.0)];
    let projeto = projeto_de_uma_peca(vec![recorte(&miolo_contorno)], 200.0, 150.0, 18.0);
    let mut perfil_pequeno = perfil();
    if let Some(corte) = perfil_pequeno
        .maquina
        .as_mut()
        .and_then(|m| m.corte.as_mut())
    {
        corte.area_da_peca_pequena = 10;
    }
    let t = trajetorias_do_projeto(&projeto, &perfil_pequeno);
    assert!(erros(&t).is_empty(), "{:?}", t.verificacoes);
    let ops = do_tipo(&t, TipoDeOperacao::Recorte);
    assert_eq!(ops.len(), 1, "um recorte");
    let op = ops[0];
    assert_eq!(fundo_da_operacao(op), um(-18.5));
    let g = simular_na_peca(&t, op, 6.0);
    let dentro = na_area_com_folga(&t, &miolo_contorno);
    let cortou_fora = g.cortes_fora_do_permitido(dentro);
    assert!(
        cortou_fora.is_empty(),
        "cortou fora do miolo: {:?}",
        &cortou_fora[..cortou_fora.len().min(5)]
    );
    let vertices = poligono_da_peca(&t, &miolo_contorno);
    let interior = poligono_da_peca(
        &t,
        &[(90.5, 65.5), (109.5, 65.5), (109.5, 84.5), (90.5, 84.5)],
    );
    let cantos = cantos_do_residuo(&vertices, true, retangulo_no_plano(&t));
    provar_residuo(
        &g,
        |x, y| dentro_do_poligono((x, y), &interior),
        um(-18.5),
        um(0.5),
        &cantos,
        3.0,
        false,
    );
}

#[test]
fn alivio_de_canto_deixa_os_cantos_do_rebaixo_vivos() {
    // Com o alívio ligado, a fresa de 8 mm vai até tocar cada canto do rebaixo e volta: nenhum
    // resíduo no canto, e só um pouco de material além dele (até dois raios).
    let pontos = [(70.0, 55.0), (130.0, 55.0), (130.0, 95.0), (70.0, 95.0)];
    let projeto = projeto_de_uma_peca(vec![rebaixo(&pontos, 5.0)], 200.0, 150.0, 18.0);
    let mut p = perfil();
    p.usinagem.alivio_de_canto = Some(mm(8.0));
    let t = trajetorias_do_projeto(&projeto, &p);
    assert!(erros(&t).is_empty(), "{:?}", t.verificacoes);
    let ops = do_tipo(&t, TipoDeOperacao::Rebaixo);
    assert_eq!(ops.len(), 1);
    let g = simular_na_peca(&t, ops[0], 8.0);
    let vertices = poligono_da_peca(&t, &pontos);
    let area = na_area_com_folga(&t, &pontos);
    let perto_do_canto = |q: (i64, i64)| vertices.iter().any(|&v| dist(q, v) <= um(8.25) as f64);
    let cortou_fora = g.cortes_fora_do_permitido(|x, y| area(x, y) || perto_do_canto((x, y)));
    assert!(
        cortou_fora.is_empty(),
        "cortou longe do canto: {:?}",
        &cortou_fora[..cortou_fora.len().min(5)]
    );
    let miolo = poligono_da_peca(
        &t,
        &[(70.5, 55.5), (129.5, 55.5), (129.5, 94.5), (70.5, 94.5)],
    );
    let faltou = g.faltou(|x, y| dentro_do_poligono((x, y), &miolo), um(-5.0), um(0.5));
    assert!(
        faltou.is_empty(),
        "sobrou resíduo no canto: {}",
        faltou.len()
    );
}

#[test]
fn ordem_da_chapa_e_furo_depois_rasgo_depois_contorno() {
    let projeto = projeto_de_uma_peca(
        vec![
            rasgo((30.0, 75.0), (170.0, 75.0), 10.0, 5.0),
            furo(20.0, 20.0, 8.0, 10.0, false),
        ],
        200.0,
        150.0,
        18.0,
    );
    let t = trajetoria(&projeto);
    assert!(erros(&t).is_empty(), "{:?}", t.verificacoes);
    let tipos: Vec<TipoDeOperacao> = operacoes(&t).iter().map(|o| o.tipo).collect();
    assert_eq!(
        tipos,
        vec![
            TipoDeOperacao::Furo,
            TipoDeOperacao::Rasgo,
            TipoDeOperacao::Contorno
        ]
    );
}

#[test]
fn peca_pequena_sem_pele_tem_aviso_fb022_e_a_trajetoria_sai() {
    let projeto = projeto_de_uma_peca(vec![], 20.0, 20.0, 18.0);
    let mut p = perfil();
    if let Some(corte) = p.maquina.as_mut().and_then(|m| m.corte.as_mut()) {
        corte.area_da_peca_pequena = 10;
    }
    let t = trajetorias_do_projeto(&projeto, &p);
    assert!(erros(&t).is_empty(), "{:?}", t.verificacoes);
    assert!(
        t.verificacoes
            .iter()
            .any(|v| v.codigo == "FB022" && v.nivel == Nivel::Aviso),
        "{:?}",
        t.verificacoes
    );
    assert!(!t.chapas.is_empty(), "o aviso não bloqueia");
}

#[test]
fn chapa_maior_que_a_mesa_e_fb023_sem_trajetoria() {
    let projeto = projeto_de_uma_peca(vec![], 200.0, 150.0, 18.0);
    let mut p = perfil();
    if let Some(m) = p.maquina.as_mut() {
        m.mesa.tamanho_x = mm(100.0);
    }
    let t = trajetorias_do_projeto(&projeto, &p);
    assert_eq!(erros(&t), vec!["FB023"], "{:?}", t.verificacoes);
    assert!(t.chapas.is_empty());
}

#[test]
fn duzentas_pecas_saem_sem_erro_em_poucos_segundos_e_iguais_nas_duas_vezes() {
    let projeto = comum::projeto_de_pecas(200, 150.0, 100.0, 18.0);
    let inicio = std::time::Instant::now();
    let t = trajetoria(&projeto);
    let decorrido = inicio.elapsed();
    assert!(
        erros(&t).is_empty(),
        "{:?}",
        &t.verificacoes[..t.verificacoes.len().min(3)]
    );
    assert!(!t.chapas.is_empty());
    let pecas_com_contorno = operacoes(&t)
        .iter()
        .filter(|o| o.tipo == TipoDeOperacao::Contorno)
        .count();
    assert_eq!(pecas_com_contorno, 200, "um contorno por peça");
    assert!(
        decorrido.as_secs_f64() < 10.0,
        "200 peças levaram {decorrido:?} em debug"
    );
    let outra = trajetoria(&projeto);
    assert_eq!(t, outra, "a mesma entrada dá a mesma trajetória");
}

#[test]
fn fb009_ferragem_nao_conferida_segura_a_trajetoria() {
    let t = trajetoria(&projeto_com_ferragem(false));
    assert_eq!(erros(&t), ["FB009"], "{:?}", t.verificacoes);
    assert!(t.chapas.is_empty(), "o FB009 segura a trajetória");
    let t = trajetoria(&projeto_com_ferragem(true));
    assert!(erros(&t).is_empty(), "{:?}", t.verificacoes);
    assert!(!t.chapas.is_empty());
}

#[test]
fn fb019_aparece_na_trajetoria_e_nao_bloqueia() {
    let verso = Usinagem::Furo {
        face: Face::Verso,
        x: mm(50.0),
        y: mm(60.0),
        diametro: mm(8.0),
        profundidade: mm(12.0),
        passante: false,
        escareado: false,
        origem: OrigemUsinagem::Manual,
    };
    let projeto = projeto_de_uma_peca(vec![verso], 200.0, 150.0, 18.0);
    let t = trajetoria(&projeto);
    assert!(
        t.verificacoes
            .iter()
            .any(|v| v.codigo == "FB019" && v.nivel == Nivel::Aviso),
        "{:?}",
        t.verificacoes
    );
    assert!(!t.chapas.is_empty(), "o aviso não bloqueia a trajetória");
}

#[test]
fn perfil_invalido_nao_gera_trajetoria() {
    let projeto = projeto_de_uma_peca(vec![furo(50.0, 60.0, 8.0, 12.0, false)], 200.0, 150.0, 18.0);
    let mut p = perfil();
    p.medidas.casas_decimais = 9;
    let t = trajetorias_do_projeto(&projeto, &p);
    assert!(erros(&t).contains(&"PF001"), "{:?}", t.verificacoes);
    assert!(t.chapas.is_empty());
    assert!(t.plano.is_none(), "o perfil inválido nem monta o plano");
}

#[test]
fn plano_de_serra_sem_nesting_nao_gera_trajetoria() {
    let projeto = projeto_de_uma_peca(vec![furo(50.0, 60.0, 8.0, 12.0, false)], 200.0, 150.0, 18.0);
    let mut p = perfil();
    p.plano.nesting = None;
    let t = trajetorias_do_projeto(&projeto, &p);
    assert_eq!(erros(&t), ["PF002"], "{:?}", t.verificacoes);
    assert!(t.chapas.is_empty());
}

/// Haltere: dois quadrados de 40 mm ligados por um gargalo de `gargalo` mm (no meio, na altura).
fn haltere(gargalo: f64) -> Vec<(f64, f64)> {
    let meio = 40.0;
    let (a, b) = (meio - gargalo / 2.0, meio + gargalo / 2.0);
    vec![
        (20.0, 20.0),
        (60.0, 20.0),
        (60.0, a + 20.0),
        (100.0, a + 20.0),
        (100.0, 20.0),
        (140.0, 20.0),
        (140.0, 60.0),
        (100.0, 60.0),
        (100.0, b + 20.0),
        (60.0, b + 20.0),
        (60.0, 60.0),
        (20.0, 60.0),
    ]
}

#[test]
fn rebaixo_em_haltere_com_gargalo_mais_estreito_que_a_fresa_e_fb021() {
    // Gargalo de 3 mm: a fresa de 8 mm (a única do rebaixo) não passa por ele.
    let projeto = projeto_de_uma_peca(vec![rebaixo(&haltere(3.0), 5.0)], 200.0, 150.0, 18.0);
    let t = trajetoria(&projeto);
    assert_eq!(erros(&t), ["FB021"], "{:?}", t.verificacoes);
    assert!(t.chapas.is_empty());
}

#[test]
fn rebaixo_em_haltere_passa_pela_proxima_fresa_do_uso_antes_de_recusar() {
    // Gargalo de 6 mm: a fresa de 8 mm não passa, mas uma de 4 mm do mesmo uso (depois dela no
    // cadastro) passa. A fresa é a de 4 mm, e não há FB021.
    let projeto = projeto_de_uma_peca(vec![rebaixo(&haltere(6.0), 5.0)], 200.0, 150.0, 18.0);
    let mut p = perfil();
    let maquina = p.maquina.as_mut().expect("maquina");
    maquina.ferramentas.push(Ferramenta {
        posicao: 6,
        nome: "Fresa 4 rebaixo".into(),
        tipo: TipoFerramenta::Fresa,
        diametro: mm(4.0),
        comprimento_util: mm(20.0),
        profundidade_por_passada: mm(5.0),
        avanco_de_entrada: 3_000,
        avanco_de_corte: 6_000,
        rotacao: 18_000,
        usos: vec![UsoDaFresa::Rebaixo],
    });
    let t = trajetorias_do_projeto(&projeto, &p);
    assert!(erros(&t).is_empty(), "{:?}", t.verificacoes);
    let rebaixos = do_tipo(&t, TipoDeOperacao::Rebaixo);
    assert_eq!(rebaixos.len(), 1);
    assert_eq!(rebaixos[0].ferramenta, 6, "a fresa de 4 mm é a que passa");
}

#[test]
fn rebaixo_em_l_comum_passa() {
    let l = [
        (20.0, 20.0),
        (120.0, 20.0),
        (120.0, 50.0),
        (50.0, 50.0),
        (50.0, 120.0),
        (20.0, 120.0),
    ];
    let projeto = projeto_de_uma_peca(vec![rebaixo(&l, 5.0)], 200.0, 150.0, 18.0);
    let t = trajetoria(&projeto);
    assert!(erros(&t).is_empty(), "{:?}", t.verificacoes);
    assert_eq!(do_tipo(&t, TipoDeOperacao::Rebaixo).len(), 1);
}

/// O perfil dos testes com uma só fresa de rasgo, de `diametro` mm (as outras fresas do uso saem do
/// cadastro, para o rasgo não cair numa fresa menor que a dele).
fn perfil_com_fresa_de_rasgo(diametro: f64) -> Perfil {
    let mut p = perfil();
    let maquina = p.maquina.as_mut().expect("maquina");
    maquina
        .ferramentas
        .retain(|f| !f.usos.contains(&UsoDaFresa::Rasgo));
    maquina.ferramentas.push(Ferramenta {
        posicao: 6,
        nome: format!("Fresa {diametro} rasgo"),
        tipo: TipoFerramenta::Fresa,
        diametro: mm(diametro),
        comprimento_util: mm(20.0),
        profundidade_por_passada: mm(5.0),
        avanco_de_entrada: 3_000,
        avanco_de_corte: 6_000,
        rotacao: 18_000,
        usos: vec![UsoDaFresa::Rasgo],
    });
    p
}

#[test]
fn rasgo_aberto_com_raio_maior_que_o_espaco_entre_pecas_e_fb021() {
    // O espaço entre peças é a fresa de contorno de 6 mm, sem folga: raio 7 mm passa dele na ponta
    // aberta, e a fresa atingiria a peça vizinha.
    let projeto = projeto_de_uma_peca(
        vec![rasgo((0.0, 75.0), (200.0, 75.0), 14.0, 5.0)],
        200.0,
        150.0,
        18.0,
    );
    let t = trajetorias_do_projeto(&projeto, &perfil_com_fresa_de_rasgo(14.0));
    assert_eq!(erros(&t), ["FB021"], "{:?}", t.verificacoes);
    assert!(t.chapas.is_empty());
}

#[test]
fn rasgo_aberto_com_raio_igual_ao_espaco_entre_pecas_passa_e_um_micrometro_a_mais_nao() {
    // Raio igual ao espaço (6 mm) é aceito; 1 µm a mais, não.
    let igual = projeto_de_uma_peca(
        vec![rasgo((0.0, 75.0), (200.0, 75.0), 12.0, 5.0)],
        200.0,
        150.0,
        18.0,
    );
    let t = trajetorias_do_projeto(&igual, &perfil_com_fresa_de_rasgo(12.0));
    assert!(erros(&t).is_empty(), "{:?}", t.verificacoes);
    assert_eq!(do_tipo(&t, TipoDeOperacao::Rasgo).len(), 1);
    let mais = projeto_de_uma_peca(
        vec![rasgo((0.0, 75.0), (200.0, 75.0), 12.002, 5.0)],
        200.0,
        150.0,
        18.0,
    );
    let t = trajetorias_do_projeto(&mais, &perfil_com_fresa_de_rasgo(12.002));
    assert_eq!(erros(&t), ["FB021"], "{:?}", t.verificacoes);
}

#[test]
fn folga_do_nesting_entra_no_espaco_e_o_limite_sobe() {
    // Com 1 mm de folga o espaço é 7 mm: a fresa de 14 (raio 7, exato) passa.
    let projeto = projeto_de_uma_peca(
        vec![rasgo((0.0, 75.0), (200.0, 75.0), 14.0, 5.0)],
        200.0,
        150.0,
        18.0,
    );
    let mut p = perfil_com_fresa_de_rasgo(14.0);
    p.plano.nesting = Some(ConfigNesting {
        diametro_da_fresa: None,
        folga: mm(1.0),
    });
    let t = trajetorias_do_projeto(&projeto, &p);
    assert!(erros(&t).is_empty(), "{:?}", t.verificacoes);
}

#[test]
fn rasgo_fechado_com_raio_maior_que_o_espaco_nao_e_fb021() {
    // Sem a ponta na borda, a fresa não atinge a peça vizinha: o limite é só para a ponta aberta.
    let projeto = projeto_de_uma_peca(
        vec![rasgo((50.0, 75.0), (150.0, 75.0), 14.0, 5.0)],
        200.0,
        150.0,
        18.0,
    );
    let t = trajetorias_do_projeto(&projeto, &perfil_com_fresa_de_rasgo(14.0));
    assert!(erros(&t).is_empty(), "{:?}", t.verificacoes);
}

#[test]
fn furos_da_mesma_ferramenta_seguem_o_vizinho_mais_proximo() {
    // Três brocas de 8 mm numa peça, pedidas fora de ordem de distância: cada furo sai no mais
    // próximo dos que faltam, a partir do canto do zero da chapa.
    let projeto = projeto_de_uma_peca(
        vec![
            furo(150.0, 20.0, 8.0, 10.0, false),
            furo(30.0, 130.0, 8.0, 10.0, false),
            furo(40.0, 30.0, 8.0, 10.0, false),
        ],
        200.0,
        150.0,
        18.0,
    );
    let t = trajetoria(&projeto);
    assert!(erros(&t).is_empty(), "{:?}", t.verificacoes);
    let ordem: Vec<(i64, i64)> = furos(&t).iter().map(|o| centro(o)).collect();
    assert_eq!(ordem.len(), 3);
    let d2 = |a: (i64, i64), b: (i64, i64)| -> i128 {
        let (dx, dy) = (i128::from(a.0 - b.0), i128::from(a.1 - b.1));
        dx * dx + dy * dy
    };
    let mut restantes = ordem.clone();
    let mut atual = (0, 0);
    for c in &ordem {
        let i = restantes
            .iter()
            .position(|p| p == c)
            .expect("o furo está entre os pendentes");
        restantes.remove(i);
        assert!(
            restantes.iter().all(|r| d2(*c, atual) <= d2(*r, atual)),
            "o furo {c:?} não é o mais perto de {atual:?} entre os que faltam: {ordem:?}"
        );
        atual = *c;
    }
}

/// Furo escareado na face principal (`escareado: true`).
fn furo_escareado(x: f64, y: f64) -> Usinagem {
    Usinagem::Furo {
        face: Face::Principal,
        x: mm(x),
        y: mm(y),
        diametro: mm(8.0),
        profundidade: mm(12.0),
        passante: false,
        escareado: true,
        origem: OrigemUsinagem::Manual,
    }
}

#[test]
fn furo_escareado_sai_reto_e_tem_um_aviso_fb024_por_peca() {
    // Peça A com dois escareados e um furo comum; peça B com um escareado. Um aviso por peça, com
    // a quantidade de escareados dela.
    let projeto = projeto_de_pecas_com_usinagens(
        vec![
            vec![
                furo_escareado(50.0, 60.0),
                furo_escareado(90.0, 60.0),
                furo(120.0, 60.0, 8.0, 12.0, false),
            ],
            vec![furo_escareado(50.0, 60.0)],
        ],
        200.0,
        150.0,
        18.0,
    );
    let t = trajetoria(&projeto);
    assert!(erros(&t).is_empty(), "{:?}", t.verificacoes);
    assert!(!t.chapas.is_empty(), "o aviso não bloqueia");
    let fb024: Vec<&str> = t
        .verificacoes
        .iter()
        .filter(|v| v.codigo == "FB024")
        .inspect(|v| assert_eq!(v.nivel, Nivel::Aviso))
        .map(|v| v.mensagem.as_str())
        .collect();
    assert_eq!(fb024.len(), 2, "{:?}", t.verificacoes);
    assert!(
        fb024.iter().any(|m| m.contains("2 furo(s) escareado(s)")),
        "{fb024:?}"
    );
    assert!(
        fb024.iter().any(|m| m.contains("1 furo(s) escareado(s)")),
        "{fb024:?}"
    );
    // Os escareados saem retos, como o furo comum: até o fundo pedido.
    for op in furos(&t) {
        assert_eq!(fundo_da_operacao(op), um(-12.0));
    }
}

#[test]
fn alivio_de_canto_tira_o_residuo_do_entalhe() {
    // O entalhe da prova do contorno, com o alívio ligado: o canto reentrante também é alcançado
    // pela fresa, e a faixa não tem resíduo além da folga da grade.
    let entalhe = recorte(&[
        (160.0, 100.0),
        (200.0, 100.0),
        (200.0, 150.0),
        (160.0, 150.0),
    ]);
    let projeto = projeto_de_uma_peca(vec![entalhe], 200.0, 150.0, 18.0);
    let mut com_alivio = perfil();
    com_alivio.usinagem.alivio_de_canto = Some(mm(6.0));
    let t = trajetorias_do_projeto(&projeto, &com_alivio);
    assert!(erros(&t).is_empty(), "{:?}", t.verificacoes);
    let op = operacoes(&t)[0];
    let linha = poligono_da_peca(
        &t,
        &[
            (0.0, 0.0),
            (200.0, 0.0),
            (200.0, 100.0),
            (160.0, 100.0),
            (160.0, 150.0),
            (0.0, 150.0),
        ],
    );
    let peca = retangulo_no_plano(&t);
    let mut g = Grade::janela(
        peca.0 - um(10.0),
        peca.1 - um(10.0),
        um(220.0),
        um(220.0),
        um(0.5),
    );
    g.executar(&op.movimentos, um(6.0));
    let faixa = |x: i64, y: i64| {
        let p = (x, y);
        !dentro_do_poligono(p, &linha) && dist_a_borda(p, &linha) <= um(2.25) as f64
    };
    let cantos = cantos_do_residuo(&linha, false, peca);
    provar_residuo(&g, faixa, um(-18.5), um(0.5), &cantos, 3.0, true);
}

#[test]
fn alivio_de_canto_tira_o_residuo_do_recorte_interno() {
    // O miolo de 20 x 20 mm pelo caminho (não pela varredura): com o alívio, os quatro cantos dele
    // são alcançados e não sobra resíduo além da folga da grade.
    let miolo_pontos = [(90.0, 65.0), (110.0, 65.0), (110.0, 85.0), (90.0, 85.0)];
    let projeto = projeto_de_uma_peca(vec![recorte(&miolo_pontos)], 200.0, 150.0, 18.0);
    let mut com_alivio = perfil();
    com_alivio.usinagem.alivio_de_canto = Some(mm(6.0));
    let t = trajetorias_do_projeto(&projeto, &com_alivio);
    assert!(erros(&t).is_empty(), "{:?}", t.verificacoes);
    let ops = do_tipo(&t, TipoDeOperacao::Recorte);
    assert_eq!(ops.len(), 1, "um recorte");
    let g = simular_na_peca(&t, ops[0], 6.0);
    let miolo = poligono_da_peca(&t, &miolo_pontos);
    let anel = |x: i64, y: i64| {
        let p = (x, y);
        dentro_do_poligono(p, &miolo) && dist_a_borda(p, &miolo) <= um(2.25) as f64
    };
    let cantos = cantos_do_residuo(&miolo, true, retangulo_no_plano(&t));
    provar_residuo(&g, anel, um(-18.5), um(0.5), &cantos, 3.0, true);
}

#[test]
fn nenhum_rapido_passa_dentro_de_material_em_toda_a_peca() {
    // Furo, rasgo, rebaixo e recorte numa peça só, na ordem da chapa, e depois o contorno: a chapa
    // vai sendo cortada operação por operação, e nenhum rápido passa dentro do material que sobrou.
    let projeto = projeto_de_uma_peca(
        vec![
            furo(20.0, 20.0, 8.0, 10.0, false),
            rasgo((30.0, 75.0), (90.0, 75.0), 10.0, 5.0),
            rebaixo(
                &[(110.0, 40.0), (150.0, 40.0), (150.0, 70.0), (110.0, 70.0)],
                5.0,
            ),
            recorte(&[(60.0, 110.0), (80.0, 110.0), (80.0, 130.0), (60.0, 130.0)]),
        ],
        200.0,
        150.0,
        18.0,
    );
    let t = trajetoria(&projeto);
    assert!(erros(&t).is_empty(), "{:?}", t.verificacoes);
    let ferramentas = perfil().maquina.expect("maquina").ferramentas;
    let r = retangulo_no_plano(&t);
    let m = um(10.0);
    let mut g = Grade::janela(
        r.0 - m,
        r.1 - m,
        r.2 - r.0 + 2 * m,
        r.3 - r.1 + 2 * m,
        um(0.5),
    );
    for op in operacoes(&t) {
        let f = ferramentas
            .iter()
            .find(|f| f.posicao == op.ferramenta)
            .expect("a ferramenta da operação está no cadastro");
        g.executar(&op.movimentos, i64::from(f.diametro.um()));
    }
    assert!(
        g.rapidos_em_material().is_empty(),
        "rápido dentro de material: {:?}",
        &g.rapidos_em_material()[..g.rapidos_em_material().len().min(5)]
    );
}
