//! Os recortes da chapa (etapa 4a do virar chapa): a peça que não é retângulo vira o retângulo que a envolve, com um
//! recorte para cada sobra entre ele e o contorno de fora, e um para cada furo. Só a conta, em micrômetros inteiros
//! (`i64`, e `i128` nas somas de área), no plano da chapa: x ao longo do comprimento, y ao longo da largura. Sem tela,
//! sem modelo e sem `f64`.

/// Ponto no plano da chapa, em µm: x ao longo do comprimento, y ao longo da largura.
pub type PontoUm = [i64; 2];

/// Distância (µm) até um lado do retângulo abaixo da qual o ponto vai para o lado.
const ENCOSTE_UM: i64 = 20;
/// Desvio (µm) abaixo do qual um ponto está na reta dos vizinhos e sai do contorno.
const RETA_UM: i64 = 1;

/// Os recortes que transformam o retângulo `comprimento × largura` (µm) na peça: as sobras entre o retângulo e o
/// contorno `fora`, na ordem em que aparecem, e depois os `furos`. Cada polígono sai anti-horário. `None` se a conta de
/// área não fecha, se o contorno não toca os quatro lados, ou se um furo toca a beira, o contorno ou outro furo, ou
/// está fora do contorno.
pub fn recortes_da_placa(
    comprimento: i64,
    largura: i64,
    fora: &[PontoUm],
    furos: &[Vec<PontoUm>],
) -> Option<Vec<Vec<PontoUm>>> {
    if comprimento <= 0 || largura <= 0 {
        return None;
    }
    let (c, l) = (comprimento, largura);
    let fora = anti_horario(arrumar(c, l, fora)?)?;
    if !toca_os_quatro_lados(c, l, &fora) || cruza_si(&fora) {
        return None;
    }
    let mut saida = sobras(c, l, &fora)?;
    let mut furos_arrumados = Vec::with_capacity(furos.len());
    for furo in furos {
        let furo = anti_horario(arrumar(c, l, furo)?)?;
        if furo.iter().any(|p| beira_s(c, l, *p).is_some())
            || toca_contorno(&fora, &furo)
            || cruza_si(&furo)
        {
            return None;
        }
        furos_arrumados.push(furo);
    }
    // Cada furo está dentro do de fora (um ponto basta: nenhum lado cruza, conferido acima) e fora dos outros furos.
    for (i, furo) in furos_arrumados.iter().enumerate() {
        if !dentro(&fora, furo[0]) {
            return None;
        }
        let outros = furos_arrumados
            .iter()
            .enumerate()
            .filter(|(k, _)| *k != i)
            .map(|(_, o)| o);
        for outro in outros {
            if toca_contorno(outro, furo) || dentro(outro, furo[0]) {
                return None;
            }
        }
    }
    if !areas_conferem(c, l, &fora, &saida, &furos_arrumados) {
        return None;
    }
    saida.extend(furos_arrumados);
    Some(saida)
}

/// Conferência de área, em dobro e em i128: sobras + de fora = retângulo; a peça (de fora menos furos) e cada sobra
/// têm área maior que zero. Pela identidade da soma, um contorno fechado sempre passa na primeira parte; a guarda
/// pega o que a identidade não pega (sobra com sinal trocado).
fn areas_conferem(
    c: i64,
    l: i64,
    fora: &[PontoUm],
    sobras: &[Vec<PontoUm>],
    furos: &[Vec<PontoUm>],
) -> bool {
    let soma_sobras: i128 = sobras.iter().map(|s| area2(s)).sum();
    let area_fora = area2(fora);
    let area_furos: i128 = furos.iter().map(|f| area2(f)).sum();
    let retangulo2 = 2 * c as i128 * l as i128;
    soma_sobras + area_fora == retangulo2
        && area_fora - area_furos > 0
        && sobras.iter().all(|s| area2(s) > 0)
}

/// As sobras entre o retângulo e o contorno `fora` (anti-horário), na ordem em que aparecem no contorno. Entre dois
/// pontos da beira consecutivos (P, Q), a sobra vai de P até Q pela beira no sentido anti-horário, com os cantos que
/// estão no caminho, e volta pelo contorno. Dois pontos seguidos num mesmo lado do retângulo não geram sobra.
fn sobras(c: i64, l: i64, fora: &[PontoUm]) -> Option<Vec<Vec<PontoUm>>> {
    let per = 2 * (c + l);
    let cantos = [
        ([0, 0], 0),
        ([c, 0], c),
        ([c, l], c + l),
        ([0, l], 2 * c + l),
    ];
    let beira: Vec<Option<i64>> = fora.iter().map(|p| beira_s(c, l, *p)).collect();
    let n = fora.len();
    let mut saida = Vec::new();
    for (i, s_p) in beira.iter().enumerate() {
        let Some(s_p) = *s_p else {
            continue;
        };
        let mut interior = Vec::new();
        let mut j = (i + 1) % n;
        while beira[j].is_none() {
            interior.push(fora[j]);
            j = (j + 1) % n;
        }
        let (p, q) = (fora[i], fora[j]);
        if interior.is_empty() && mesmo_lado(c, l, p, q) {
            continue;
        }
        let s_q = beira[j]?;
        let d = (s_q - s_p).rem_euclid(per);
        let mut passos: Vec<(i64, PontoUm)> = cantos
            .iter()
            .map(|(ponto, s)| ((s - s_p).rem_euclid(per), *ponto))
            .filter(|(off, _)| *off > 0 && *off < d)
            .collect();
        passos.sort_by_key(|(off, _)| *off);
        let mut poligono = vec![p];
        poligono.extend(passos.into_iter().map(|(_, ponto)| ponto));
        poligono.push(q);
        poligono.extend(interior.into_iter().rev());
        saida.push(poligono);
    }
    Some(saida)
}

/// A posição de um ponto da beira ao longo do perímetro, no sentido anti-horário a partir do canto (0, 0). `None` se o
/// ponto não está na beira.
fn beira_s(c: i64, l: i64, p: PontoUm) -> Option<i64> {
    let [x, y] = p;
    if y == 0 {
        Some(x)
    } else if x == c {
        Some(c + y)
    } else if y == l {
        Some(c + l + (c - x))
    } else if x == 0 {
        Some(2 * (c + l) - y)
    } else {
        None
    }
}

/// Os dois pontos estão em um mesmo lado do retângulo.
fn mesmo_lado(c: i64, l: i64, p: PontoUm, q: PontoUm) -> bool {
    (p[1] == 0 && q[1] == 0)
        || (p[1] == l && q[1] == l)
        || (p[0] == 0 && q[0] == 0)
        || (p[0] == c && q[0] == c)
}

fn toca_os_quatro_lados(c: i64, l: i64, pts: &[PontoUm]) -> bool {
    pts.iter().any(|p| p[0] == 0)
        && pts.iter().any(|p| p[0] == c)
        && pts.iter().any(|p| p[1] == 0)
        && pts.iter().any(|p| p[1] == l)
}

/// O contorno pronto para a conta: encostado nos lados, sem repetidos e sem pontos na reta dos vizinhos. `None` se
/// algum ponto sai do retângulo ou se sobram menos de três pontos.
fn arrumar(c: i64, l: i64, pts: &[PontoUm]) -> Option<Vec<PontoUm>> {
    let mut v: Vec<PontoUm> = pts
        .iter()
        .map(|p| [encosta(p[0], c), encosta(p[1], l)])
        .collect();
    if v.iter()
        .any(|p| p[0] < 0 || p[0] > c || p[1] < 0 || p[1] > l)
    {
        return None;
    }
    v.dedup();
    while v.len() > 1 && v.first() == v.last() {
        v.pop();
    }
    loop {
        let n = v.len();
        if n < 3 {
            return None;
        }
        match (0..n).find(|&i| na_reta(v[(i + n - 1) % n], v[i], v[(i + 1) % n])) {
            Some(i) => {
                v.remove(i);
            }
            None => return Some(v),
        }
    }
}

/// O valor encostado no lado (0 ou `lado`) se está a até `ENCOSTE_UM` dele; senão, o próprio valor.
fn encosta(v: i64, lado: i64) -> i64 {
    if v.abs() <= ENCOSTE_UM {
        0
    } else if (v - lado).abs() <= ENCOSTE_UM {
        lado
    } else {
        v
    }
}

/// `b` está na reta de `a` até `c`, a até `RETA_UM` µm, e segue na mesma direção (não é espícula).
fn na_reta(a: PontoUm, b: PontoUm, c: PontoUm) -> bool {
    let ac = [c[0] - a[0], c[1] - a[1]];
    let ab = [b[0] - a[0], b[1] - a[1]];
    let bc = [c[0] - b[0], c[1] - b[1]];
    let cruz = ab[0] as i128 * ac[1] as i128 - ab[1] as i128 * ac[0] as i128;
    let avanca = ab[0] as i128 * bc[0] as i128 + ab[1] as i128 * bc[1] as i128 > 0;
    let len2 = ac[0] as i128 * ac[0] as i128 + ac[1] as i128 * ac[1] as i128;
    avanca && cruz * cruz <= (RETA_UM as i128) * (RETA_UM as i128) * len2
}

/// Área em dobro (shoelace, com sinal): positiva no sentido anti-horário.
fn area2(pts: &[PontoUm]) -> i128 {
    let n = pts.len();
    (0..n)
        .map(|i| {
            let (a, b) = (pts[i], pts[(i + 1) % n]);
            a[0] as i128 * b[1] as i128 - b[0] as i128 * a[1] as i128
        })
        .sum()
}

/// O contorno no sentido anti-horário. `None` se a área é zero.
fn anti_horario(mut pts: Vec<PontoUm>) -> Option<Vec<PontoUm>> {
    match area2(&pts).signum() {
        0 => None,
        s if s < 0 => {
            pts.reverse();
            Some(pts)
        }
        _ => Some(pts),
    }
}

/// As arestas de um laço fechado, na ordem.
fn arestas(pts: &[PontoUm]) -> impl Iterator<Item = (PontoUm, PontoUm)> + '_ {
    pts.iter().copied().zip(pts.iter().copied().cycle().skip(1))
}

/// Alguma aresta de `a` toca ou cruza alguma aresta de `b` (encostar num ponto também conta).
fn toca_contorno(a: &[PontoUm], b: &[PontoUm]) -> bool {
    arestas(a).any(|(p1, p2)| arestas(b).any(|(q1, q2)| se_cruzam(p1, p2, q1, q2)))
}

/// Algum lado do laço toca ou cruza outro que não é vizinho dele (contorno em 8, ou que se encontra consigo mesmo).
fn cruza_si(pts: &[PontoUm]) -> bool {
    let lados: Vec<(PontoUm, PontoUm)> = arestas(pts).collect();
    let n = lados.len();
    (0..n).any(|i| {
        (i + 1..n)
            .filter(|&j| j != i + 1 && !(i == 0 && j == n - 1))
            .any(|j| se_cruzam(lados[i].0, lados[i].1, lados[j].0, lados[j].1))
    })
}

/// Orientação de `c` em relação à reta `a`→`b`: positiva à esquerda, negativa à direita, zero na reta.
fn orientacao(a: PontoUm, b: PontoUm, c: PontoUm) -> i128 {
    (b[0] - a[0]) as i128 * (c[1] - a[1]) as i128 - (b[1] - a[1]) as i128 * (c[0] - a[0]) as i128
}

/// `p` está no segmento `a`–`b`, sabendo que está na reta dele.
fn sobre(a: PontoUm, b: PontoUm, p: PontoUm) -> bool {
    p[0] >= a[0].min(b[0])
        && p[0] <= a[0].max(b[0])
        && p[1] >= a[1].min(b[1])
        && p[1] <= a[1].max(b[1])
}

/// Os segmentos `p1`–`p2` e `q1`–`q2` se cruzam ou se tocam.
fn se_cruzam(p1: PontoUm, p2: PontoUm, q1: PontoUm, q2: PontoUm) -> bool {
    let d1 = orientacao(q1, q2, p1);
    let d2 = orientacao(q1, q2, p2);
    let d3 = orientacao(p1, p2, q1);
    let d4 = orientacao(p1, p2, q2);
    if ((d1 > 0 && d2 < 0) || (d1 < 0 && d2 > 0)) && ((d3 > 0 && d4 < 0) || (d3 < 0 && d4 > 0)) {
        return true;
    }
    (d1 == 0 && sobre(q1, q2, p1))
        || (d2 == 0 && sobre(q1, q2, p2))
        || (d3 == 0 && sobre(p1, p2, q1))
        || (d4 == 0 && sobre(p1, p2, q2))
}

/// `p` está dentro do polígono (regra do raio, com contas inteiras). Ponto na borda não é tratado aqui: quem chama
/// já recusou o toque.
fn dentro(pts: &[PontoUm], p: PontoUm) -> bool {
    arestas(pts).fold(false, |dentro, ([ax, ay], [bx, by])| {
        if (ay > p[1]) != (by > p[1]) {
            // Sinal de (x da aresta no y de p) − p.x, multiplicado por (by − ay): o raio vai para a direita se é positivo.
            let den = (by - ay) as i128;
            let num = (bx - ax) as i128 * (p[1] - ay) as i128;
            let d = num + (ax - p[0]) as i128 * den;
            if (den > 0 && d > 0) || (den < 0 && d < 0) {
                return !dentro;
            }
        }
        dentro
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn guarda_de_area_aceita_as_sobras_certas_e_recusa_sinal_trocado_ou_sobra_faltando() {
        // L de 600 × 400 mm (em µm) com a sobra 200 × 150 mm no canto (600, 400).
        let fora = [
            [0, 0],
            [600_000, 0],
            [600_000, 250_000],
            [400_000, 250_000],
            [400_000, 400_000],
            [0, 400_000],
        ];
        let sobra = vec![
            [600_000, 250_000],
            [600_000, 400_000],
            [400_000, 400_000],
            [400_000, 250_000],
        ];
        assert!(areas_conferem(
            600_000,
            400_000,
            &fora,
            std::slice::from_ref(&sobra),
            &[]
        ));
        // Sobra com o sentido trocado: área negativa, a guarda recusa.
        let trocada: Vec<PontoUm> = sobra.iter().rev().copied().collect();
        assert!(!areas_conferem(600_000, 400_000, &fora, &[trocada], &[]));
        // Sobra faltando: a soma não fecha com o retângulo.
        assert!(!areas_conferem(600_000, 400_000, &fora, &[], &[]));
    }

    #[test]
    fn beira_anda_anti_horario_a_partir_do_canto() {
        assert_eq!(beira_s(600, 400, [0, 0]), Some(0));
        assert_eq!(beira_s(600, 400, [600, 0]), Some(600));
        assert_eq!(beira_s(600, 400, [600, 400]), Some(1000));
        assert_eq!(beira_s(600, 400, [0, 400]), Some(1600));
        assert_eq!(beira_s(600, 400, [0, 300]), Some(1700));
        assert_eq!(beira_s(600, 400, [300, 200]), None);
    }

    #[test]
    fn area_em_dobro_e_positiva_no_anti_horario() {
        assert_eq!(area2(&[[0, 0], [600, 0], [600, 400], [0, 400]]), 480_000);
        assert_eq!(area2(&[[0, 0], [0, 400], [600, 400], [600, 0]]), -480_000);
    }
}
