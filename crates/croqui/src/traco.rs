//! Traço da caneta: simplificação (Ramer-Douglas-Peucker) e cantos.
//!
//! Tudo em mm. A simplificação é iterativa (sem recursão), para que um traço longo não estoure a
//! pilha do navegador.

use modelo::PontoPlanta;

/// Quantos pontos de entrada a simplificação aceita de uma vez. Acima disso, a entrada é
/// amostrada por igual antes de simplificar.
pub const MAX_PONTOS_DE_ENTRADA: usize = 20_000;

/// Traço já com cantos: os vértices e se a linha volta ao começo.
///
/// `descartado_inicio` e `descartado_fim` guardam, para cada ponta de traço aberto, a LISTA dos cantos
/// seguidos a menos de `minimo` dessa ponta, sem a outra ponta, na ordem do traço (a partir da ponta),
/// antes da junção de cantos próximos. Um ganchinho curto apaga parte desses cantos, e a ponta que sobra
/// fica no gancho: `retificar` usa o mais LONGE da ponta que encosta num nó ou parede, se a ponta não
/// encostar. Vazias se o traço fecha.
#[derive(Clone, Debug, PartialEq)]
pub struct Traco {
    pub cantos: Vec<PontoPlanta>,
    pub fechado: bool,
    pub descartado_inicio: Vec<PontoPlanta>,
    pub descartado_fim: Vec<PontoPlanta>,
}

/// Tolerância usável: finita e não negativa; o resto vira zero (sem simplificar além do exato).
fn tolerancia_valida(t: f64) -> f64 {
    if t.is_finite() && t > 0.0 { t } else { 0.0 }
}

fn distancia(a: PontoPlanta, b: PontoPlanta) -> f64 {
    (a.x - b.x).hypot(a.y - b.y)
}

/// Distância de `p` ao segmento `a`-`b` (até o ponto `a` se os dois coincidem).
fn distancia_ao_segmento(p: PontoPlanta, a: PontoPlanta, b: PontoPlanta) -> f64 {
    let (dx, dy) = (b.x - a.x, b.y - a.y);
    let comp2 = dx * dx + dy * dy;
    if comp2 <= 0.0 {
        return distancia(p, a);
    }
    let t = (((p.x - a.x) * dx + (p.y - a.y) * dy) / comp2).clamp(0.0, 1.0);
    distancia(p, PontoPlanta::novo(a.x + t * dx, a.y + t * dy))
}

/// Comprimento do caminho aberto (soma dos trechos).
fn caminho(pontos: &[PontoPlanta]) -> f64 {
    pontos.windows(2).map(|w| distancia(w[0], w[1])).sum()
}

/// Simplifica o traço com Ramer-Douglas-Peucker iterativo. Tira pontos não finitos e repetidos
/// (iguais ao anterior). Com mais de [`MAX_PONTOS_DE_ENTRADA`] pontos, amostra por igual antes.
pub fn simplificar(pontos: &[PontoPlanta], tolerancia: f64) -> Vec<PontoPlanta> {
    let tol = tolerancia_valida(tolerancia);
    let mut limpos: Vec<PontoPlanta> = Vec::with_capacity(pontos.len().min(MAX_PONTOS_DE_ENTRADA));
    for p in pontos.iter().filter(|p| p.e_finito()) {
        if limpos.last().is_none_or(|u| distancia(*u, *p) > 1e-9) {
            limpos.push(*p);
        }
    }
    // Amostragem por igual: índices distintos e crescentes, o primeiro e o último incluídos.
    if limpos.len() > MAX_PONTOS_DE_ENTRADA {
        let n = limpos.len();
        let k = MAX_PONTOS_DE_ENTRADA;
        limpos = (0..k).map(|i| limpos[i * (n - 1) / (k - 1)]).collect();
    }
    let n = limpos.len();
    if n <= 2 {
        return limpos;
    }

    let mut manter = vec![false; n];
    manter[0] = true;
    manter[n - 1] = true;
    let mut pilha = vec![(0usize, n - 1)];
    while let Some((a, b)) = pilha.pop() {
        if b <= a + 1 {
            continue;
        }
        let mut pior = (0.0f64, a);
        for (i, p) in limpos.iter().enumerate().take(b).skip(a + 1) {
            let d = distancia_ao_segmento(*p, limpos[a], limpos[b]);
            if d > pior.0 {
                pior = (d, i);
            }
        }
        if pior.0 > tol {
            manter[pior.1] = true;
            pilha.push((a, pior.1));
            pilha.push((pior.1, b));
        }
    }
    limpos
        .into_iter()
        .zip(manter)
        .filter_map(|(p, m)| m.then_some(p))
        .collect()
}

/// Os cantos seguidos a menos de `minimo` de cada ponta de traço aberto, sem a outra ponta, na ordem do
/// traço (a partir da ponta). Chamada antes da junção, que ainda não mexeu nos cantos (ver [`Traco`]).
fn vizinhos_das_pontas(c: &[PontoPlanta], minimo: f64) -> (Vec<PontoPlanta>, Vec<PontoPlanta>) {
    let n = c.len();
    let inicio = (1..n - 1)
        .take_while(|&k| distancia(c[k], c[0]) < minimo)
        .map(|k| c[k])
        .collect();
    let fim = (1..n - 1)
        .rev()
        .take_while(|&k| distancia(c[k], c[n - 1]) < minimo)
        .map(|k| c[k])
        .collect();
    (inicio, fim)
}

/// Junta cantos a menos de `minimo` (fica o ponto médio). As pontas de traço aberto ficam onde
/// estão; num traço fechado, o laço inteiro é tratado como cíclico. Repete até estabilizar.
fn juntar_cantos_proximos(c: &mut Vec<PontoPlanta>, minimo: f64, fechado: bool) {
    loop {
        let n = c.len();
        if (fechado && n <= 3) || (!fechado && n <= 2) {
            return;
        }
        let pares = if fechado { n } else { n - 1 };
        let Some(i) = (0..pares).find(|&i| distancia(c[i], c[(i + 1) % n]) < minimo) else {
            return;
        };
        let j = (i + 1) % n;
        let meio = PontoPlanta::novo((c[i].x + c[j].x) / 2.0, (c[i].y + c[j].y) / 2.0);
        if !fechado {
            if i == 0 {
                // Ponta de início fica: some o segundo canto.
                c.remove(1);
            } else if i + 1 == n - 1 {
                // Ponta de fim fica: some o penúltimo.
                c.remove(i);
            } else {
                c[i] = meio;
                c.remove(i + 1);
            }
        } else if j == 0 {
            c[0] = meio;
            c.pop();
        } else {
            c[i] = meio;
            c.remove(j);
        }
    }
}

/// Os cantos do traço: simplifica, junta cantos próximos e decide se o traço fecha.
///
/// Teto, em mm, da parte do limite que vem do comprimento do traço (ver [`cantos`]).
const TETO_DO_LIMITE_DE_FECHAMENTO: f64 = 300.0;

/// Fecha se há 3 ou mais cantos e o fim está a até o limite do início; então o último canto (o que
/// repete o começo) sai. O limite é `max(3 x tolerancia, min(5% do comprimento, 300 mm))`: sem o teto,
/// um U de 600 mm num traço de 13 m "fechava" sozinho (5% de 13 m são 660 mm). Caneta que passa um
/// pouco do ponto de partida ao fechar deixa um rabinho: se um canto perto do início vem seguido de um
/// caminho menor que esse limite até o fim, o rabinho é aparado.
///
/// `nunca_fecha`: as duas pontas encostam em paredes (ou nós) a 100 mm ou mais uma da outra (quem
/// chama confere na rede). Um traço assim é um U preso à parede: nunca vira contorno fechado, mesmo
/// com o fim perto do começo.
pub fn cantos(pontos: &[PontoPlanta], tolerancia: f64, nunca_fecha: bool) -> Traco {
    let tol = tolerancia_valida(tolerancia);
    let mut c = simplificar(pontos, tol);
    if c.len() < 2 {
        return Traco {
            cantos: c,
            fechado: false,
            descartado_inicio: Vec::new(),
            descartado_fim: Vec::new(),
        };
    }
    let limite = (3.0 * tol).max((0.05 * caminho(&c)).min(TETO_DO_LIMITE_DE_FECHAMENTO));
    let mut fechado = false;
    if nunca_fecha {
        // Sem fechamento: as pontas ficam como estão.
    } else if c.len() >= 3 && distancia(c[0], c[c.len() - 1]) <= limite {
        c.pop();
        fechado = true;
    } else {
        let n = c.len();
        for k in 1..n.saturating_sub(1) {
            if distancia(c[k], c[0]) <= limite && caminho(&c[k..]) < limite {
                c.truncate(k);
                fechado = true;
                break;
            }
        }
    }
    let minimo = (100.0f64).max(2.0 * tol);
    let (descartado_inicio, descartado_fim) = if fechado {
        (Vec::new(), Vec::new())
    } else {
        vizinhos_das_pontas(&c, minimo)
    };
    juntar_cantos_proximos(&mut c, minimo, fechado);
    let fechado = fechado && c.len() >= 3;
    Traco {
        cantos: c,
        fechado,
        descartado_inicio,
        descartado_fim,
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    fn pt(x: f64, y: f64) -> PontoPlanta {
        PontoPlanta::novo(x, y)
    }

    #[test]
    fn simplificar_tira_nao_finitos_e_repetidos() {
        let v = simplificar(
            &[pt(0.0, 0.0), pt(0.0, 0.0), pt(f64::NAN, 1.0), pt(10.0, 0.0)],
            1.0,
        );
        assert_eq!(v, vec![pt(0.0, 0.0), pt(10.0, 0.0)]);
    }

    #[test]
    fn simplificar_mantem_o_desvio_grande_e_some_o_pequeno() {
        let v = simplificar(
            &[
                pt(0.0, 0.0),
                pt(500.0, 0.5),
                pt(1000.0, 0.0),
                pt(1500.0, 200.0),
                pt(2000.0, 0.0),
            ],
            5.0,
        );
        assert!(v.contains(&pt(1500.0, 200.0)));
        assert!(!v.contains(&pt(500.0, 0.5)));
    }

    #[test]
    fn entrada_vazia_ou_com_um_ponto_nao_quebra() {
        assert!(simplificar(&[], 1.0).is_empty());
        assert_eq!(simplificar(&[pt(1.0, 1.0)], 1.0).len(), 1);
        assert!(cantos(&[], 1.0, false).cantos.is_empty());
    }

    #[test]
    fn um_milhao_de_pontos_e_amostrado_sem_estourar() {
        let entrada: Vec<PontoPlanta> = (0..1_000_000)
            .map(|i| pt(i as f64, (i as f64 * 0.001).sin() * 100.0))
            .collect();
        let v = simplificar(&entrada, 1.0);
        assert!(v.len() <= MAX_PONTOS_DE_ENTRADA);
        assert!(v.len() >= 2);
    }

    #[test]
    fn retangulo_desenhado_com_tremor_vira_quatro_cantos_fechados() {
        // Tremor de semente fixa, de no máximo 2 mm, em volta de um retângulo de 4 x 3 m. A tolerância
        // da simplificação (8 mm) é maior que o tremor somado nas duas pontas de cada lado.
        let mut semente: u64 = 42;
        let mut tremor = move || {
            semente = semente
                .wrapping_mul(6_364_136_223_846_793_005)
                .wrapping_add(1);
            ((semente >> 33) as f64 / (1u64 << 31) as f64 - 0.5) * 4.0
        };
        let mut pontos = Vec::new();
        for i in 0..=40 {
            pontos.push(pt(i as f64 * 100.0 + tremor(), tremor()));
        }
        for i in 0..=30 {
            pontos.push(pt(4000.0 + tremor(), i as f64 * 100.0 + tremor()));
        }
        for i in 0..=40 {
            pontos.push(pt(4000.0 - i as f64 * 100.0 + tremor(), 3000.0 + tremor()));
        }
        for i in 0..=30 {
            pontos.push(pt(tremor(), 3000.0 - i as f64 * 100.0 + tremor()));
        }
        let t = cantos(&pontos, 8.0, false);
        assert!(t.fechado);
        assert_eq!(t.cantos.len(), 4, "{:?}", t.cantos);
    }

    #[test]
    fn traco_aberto_mantem_as_pontas() {
        let t = cantos(
            &[pt(0.0, 0.0), pt(1000.0, 10.0), pt(2000.0, 0.0)],
            5.0,
            false,
        );
        assert!(!t.fechado);
        assert_eq!(t.cantos.first(), Some(&pt(0.0, 0.0)));
        assert_eq!(t.cantos.last(), Some(&pt(2000.0, 0.0)));
    }

    #[test]
    fn cantos_muito_juntos_viram_um_no_meio_e_as_pontas_ficam() {
        let t = cantos(
            &[pt(0.0, 0.0), pt(30.0, 1.0), pt(60.0, 0.0), pt(3000.0, 0.0)],
            1.0,
            false,
        );
        assert_eq!(t.cantos.len(), 2, "{:?}", t.cantos);
        assert_eq!(t.cantos[0], pt(0.0, 0.0));
        assert_eq!(t.cantos[1], pt(3000.0, 0.0));
    }

    #[test]
    fn ganchinho_guarda_o_canto_apagado_na_ponta() {
        // Gancho de 85 mm no fim: (0,0) é apagado para juntar com (60,60); a ponta guarda (0,0).
        let t = cantos(&[pt(0.0, 3000.0), pt(0.0, 0.0), pt(60.0, 60.0)], 5.0, false);
        assert_eq!(t.cantos, vec![pt(0.0, 3000.0), pt(60.0, 60.0)]);
        assert_eq!(t.descartado_fim, vec![pt(0.0, 0.0)]);
        assert!(t.descartado_inicio.is_empty());
        assert!(!t.fechado);
    }

    #[test]
    fn rabinho_depois_de_passar_do_comeco_e_aparado() {
        // Quadrado de 3 x 3 m que passa 40 mm do ponto de partida ao fechar.
        let t = cantos(
            &[
                pt(0.0, 0.0),
                pt(3000.0, 0.0),
                pt(3000.0, 3000.0),
                pt(0.0, 3000.0),
                pt(0.0, 0.0),
                pt(40.0, 0.0),
            ],
            2.0,
            false,
        );
        assert!(t.fechado, "{:?}", t.cantos);
        assert_eq!(t.cantos.len(), 4);
    }

    #[test]
    fn rabinho_longo_e_aparado_pelo_segundo_ramo_do_corte() {
        // Quadrado de 3 x 3 m que desce 200 mm pelo lado do começo e segue 280 mm para longe: o fim
        // (280, 200) está a 344 mm do começo, mais que o limite de 300 (o primeiro ramo não pega). O canto
        // (0, 200) está a 200 mm do começo e o caminho dele até o fim é de 280 mm, menor que o limite: o
        // segundo ramo corta ali.
        let t = cantos(
            &[
                pt(0.0, 0.0),
                pt(3000.0, 0.0),
                pt(3000.0, 3000.0),
                pt(0.0, 3000.0),
                pt(0.0, 200.0),
                pt(280.0, 200.0),
            ],
            2.0,
            false,
        );
        assert!(t.fechado, "{:?}", t.cantos);
        assert_eq!(t.cantos.len(), 4, "{:?}", t.cantos);
        assert!(!t.cantos.contains(&pt(280.0, 200.0)));
    }

    #[test]
    fn traco_que_nunca_fecha_mantem_as_pontas_mesmo_voltando_ao_comeco() {
        // U de 6000 / 250 / 6000: as pontas estão a 250 mm uma da outra, dentro do limite de fechamento
        // (300 mm, teto de 5% do comprimento). Com `nunca_fecha` (pontas presas a paredes longe uma da
        // outra), não fecha.
        let u = [
            pt(0.0, 0.0),
            pt(0.0, 6000.0),
            pt(250.0, 6000.0),
            pt(250.0, 0.0),
        ];
        let solto = cantos(&u, 3.0, false);
        assert!(solto.fechado, "sem a trava, o U fecha: {:?}", solto.cantos);
        let preso = cantos(&u, 3.0, true);
        assert!(!preso.fechado);
        assert_eq!(preso.cantos.len(), 4);
        assert_eq!(preso.cantos.last(), Some(&pt(250.0, 0.0)));
    }

    #[test]
    fn zigue_zague_de_cinco_mil_cantos_sai_depressa() {
        // 5 000 cantos de verdade: a simplificação não os junta (cada um fica a mais de 100 mm do vizinho).
        let mut pontos = Vec::new();
        for i in 0..5000 {
            pontos.push(pt(i as f64 * 200.0, if i % 2 == 0 { 0.0 } else { 1000.0 }));
        }
        let inicio = std::time::Instant::now();
        let t = cantos(&pontos, 3.0, false);
        assert!(t.cantos.len() > 200, "{}", t.cantos.len());
        assert!(inicio.elapsed().as_secs_f64() < 1.0, "demorou demais");
    }
}
