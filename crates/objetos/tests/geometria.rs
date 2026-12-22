//! Geometria dos eletrodomésticos gerados: a caixa é exatamente a medida, a malha é limpa (sólidos
//! fechados, para fora, sem faces no mesmo plano), o GLB volta igual e a inspeção não acusa nada.

use std::collections::HashMap;

use importador::cena::{Cena, Eixo};
use modelo::{AcabamentoDoObjeto, ObjetoParametrico, PortasDaGeladeira, TipoParametrico};
use proptest::prelude::*;

type P3 = [f64; 3];

const TOLERANCIA_MM: f64 = 0.01;

fn receita(tipo: TipoParametrico, medida: [f64; 3], folga: [f64; 3]) -> ObjetoParametrico {
    ObjetoParametrico {
        tipo,
        medida_mm: medida,
        folga_mm: folga,
        acabamento: AcabamentoDoObjeto::Inox,
    }
}

/// Todas as receitas de todas as variantes, nas medidas padrão.
fn todas_as_receitas_padrao() -> Vec<ObjetoParametrico> {
    objetos::todas_as_familias()
        .iter()
        .flat_map(objetos::variantes)
        .map(|t| objetos::padrao(&t))
        .collect()
}

/// Caixa (mínimo e máximo por eixo) de todos os triângulos da cena, em mm.
fn caixa_mm(cena: &Cena) -> ([f64; 3], [f64; 3]) {
    let mut min = [f64::INFINITY; 3];
    let mut max = [f64::NEG_INFINITY; 3];
    let escala = cena.mm_por_unidade;
    for malha in &cena.malhas {
        for t in &malha.triangulos {
            for p in t.posicoes {
                for k in 0..3 {
                    let v = p[k] * escala;
                    min[k] = min[k].min(v);
                    max[k] = max[k].max(v);
                }
            }
        }
    }
    (min, max)
}

fn confere_caixa(r: &ObjetoParametrico, cena: &Cena) -> Result<(), String> {
    let (min, max) = caixa_mm(cena);
    let [l, p, a] = r.medida_mm;
    let esperado_min = [-l / 2.0, -p / 2.0, 0.0];
    let esperado_max = [l / 2.0, p / 2.0, a];
    for k in 0..3 {
        if (min[k] - esperado_min[k]).abs() > TOLERANCIA_MM
            || (max[k] - esperado_max[k]).abs() > TOLERANCIA_MM
        {
            return Err(format!(
                "{:?}: eixo {k} vai de {} a {} e devia ir de {} a {}",
                r.tipo, min[k], max[k], esperado_min[k], esperado_max[k]
            ));
        }
    }
    Ok(())
}

fn triangulos_por_peca(cena: &Cena) -> Vec<(String, Vec<P3>)> {
    cena.malhas
        .iter()
        .map(|m| {
            let nome = m.nome.clone().unwrap_or_default();
            let tris = m
                .triangulos
                .iter()
                .flat_map(|t| {
                    t.posicoes.iter().map(|p| {
                        [
                            p[0] * cena.mm_por_unidade,
                            p[1] * cena.mm_por_unidade,
                            p[2] * cena.mm_por_unidade,
                        ]
                    })
                })
                .collect();
            (nome, tris)
        })
        .collect()
}

fn sub(a: P3, b: P3) -> P3 {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

fn cruz(a: P3, b: P3) -> P3 {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}

fn dot(a: P3, b: P3) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

fn quantizado(p: P3) -> (i64, i64, i64) {
    (
        (p[0] * 1e4).round() as i64,
        (p[1] * 1e4).round() as i64,
        (p[2] * 1e4).round() as i64,
    )
}

/// Cada peça é um sólido fechado: toda aresta aparece uma vez em cada sentido, o volume com sinal
/// é positivo (normais para fora) e não há triângulo degenerado.
fn confere_solido(nome: &str, tris: &[P3]) -> Result<(), String> {
    type Chave = (i64, i64, i64);
    let mut arestas: HashMap<(Chave, Chave), usize> = HashMap::new();
    let mut volume = 0.0;
    for t in tris.chunks(3) {
        let area2 = cruz(sub(t[1], t[0]), sub(t[2], t[0]));
        let area = (dot(area2, area2)).sqrt() / 2.0;
        if area < 1e-6 {
            return Err(format!("{nome}: triângulo degenerado"));
        }
        volume += dot(t[0], cruz(t[1], t[2])) / 6.0;
        for (a, b) in [(t[0], t[1]), (t[1], t[2]), (t[2], t[0])] {
            *arestas.entry((quantizado(a), quantizado(b))).or_insert(0) += 1;
        }
    }
    for (&(a, b), &n) in &arestas {
        if n != 1 {
            return Err(format!("{nome}: aresta repetida {n} vezes"));
        }
        if arestas.get(&(b, a)).copied().unwrap_or(0) != 1 {
            return Err(format!("{nome}: aresta sem par (malha aberta)"));
        }
    }
    if volume <= 0.0 {
        return Err(format!(
            "{nome}: volume {volume} não é positivo (normais para dentro)"
        ));
    }
    Ok(())
}

/// Faces coplanares, de peças diferentes, com a mesma normal e área sobreposta: z-fighting.
fn confere_sem_faces_coplanares(pecas: &[(String, Vec<P3>)]) -> Result<(), String> {
    struct Tri {
        peca: usize,
        normal: P3,
        d: f64,
        bbox: ([f64; 2], [f64; 2]),
    }
    let mut tris: Vec<Tri> = Vec::new();
    for (i, (_, pts)) in pecas.iter().enumerate() {
        for t in pts.chunks(3) {
            let n = cruz(sub(t[1], t[0]), sub(t[2], t[0]));
            let len = dot(n, n).sqrt();
            let u = [n[0] / len, n[1] / len, n[2] / len];
            // Projeção no plano perpendicular ao eixo dominante da normal.
            let eixo = (0..3)
                .max_by(|&a, &b| u[a].abs().total_cmp(&u[b].abs()))
                .unwrap();
            let (c1, c2) = match eixo {
                0 => (1, 2),
                1 => (0, 2),
                _ => (0, 1),
            };
            let xs = [t[0][c1], t[1][c1], t[2][c1]];
            let ys = [t[0][c2], t[1][c2], t[2][c2]];
            let bbox = (
                [
                    xs.iter().cloned().fold(f64::INFINITY, f64::min),
                    xs.iter().cloned().fold(f64::NEG_INFINITY, f64::max),
                ],
                [
                    ys.iter().cloned().fold(f64::INFINITY, f64::min),
                    ys.iter().cloned().fold(f64::NEG_INFINITY, f64::max),
                ],
            );
            tris.push(Tri {
                peca: i,
                normal: u,
                d: dot(u, t[0]),
                bbox: (bbox.0, bbox.1),
            });
        }
    }
    for i in 0..tris.len() {
        for j in (i + 1)..tris.len() {
            let (a, b) = (&tris[i], &tris[j]);
            if a.peca == b.peca || dot(a.normal, b.normal) < 1.0 - 1e-9 || (a.d - b.d).abs() > 1e-3
            {
                continue;
            }
            let ox = a.bbox.0[1].min(b.bbox.0[1]) - a.bbox.0[0].max(b.bbox.0[0]);
            let oy = a.bbox.1[1].min(b.bbox.1[1]) - a.bbox.1[0].max(b.bbox.1[0]);
            if ox > 1e-3 && oy > 1e-3 && ox * oy > 1.0 {
                return Err(format!(
                    "faces coplanares e sobrepostas: {} e {}",
                    pecas[a.peca].0, pecas[b.peca].0
                ));
            }
        }
    }
    Ok(())
}

fn confere_malha_limpa(r: &ObjetoParametrico) -> Result<(), String> {
    let cena = objetos::gerar(r).map_err(|e| e.to_string())?;
    let pecas = triangulos_por_peca(&cena);
    let total: usize = pecas.iter().map(|(_, t)| t.len() / 3).sum();
    if total > 6000 {
        return Err(format!("{:?}: {total} triângulos (máximo 6.000)", r.tipo));
    }
    for (nome, tris) in &pecas {
        confere_solido(nome, tris).map_err(|e| format!("{:?}: {e}", r.tipo))?;
    }
    confere_sem_faces_coplanares(&pecas).map_err(|e| format!("{:?}: {e}", r.tipo))?;
    Ok(())
}

#[test]
fn caixa_e_exatamente_a_medida_nas_medidas_padrao() {
    for r in todas_as_receitas_padrao() {
        let cena = objetos::gerar(&r).unwrap();
        confere_caixa(&r, &cena).unwrap();
    }
}

#[test]
fn caixa_e_exatamente_a_medida_nos_limites_do_tipo() {
    for r0 in todas_as_receitas_padrao() {
        let limites = objetos::limites(&r0.tipo);
        for pick in 0..8u32 {
            let mut medida = [0.0; 3];
            for k in 0..3 {
                let [min, max] = limites[k];
                medida[k] = if pick & (1 << k) == 0 { min } else { max };
            }
            for folga in [
                [-200.0, -200.0, -200.0],
                [500.0, 500.0, 500.0],
                [0.0, 0.0, 0.0],
            ] {
                let r = receita(r0.tipo, medida, folga);
                let cena =
                    objetos::gerar(&r).unwrap_or_else(|e| panic!("{:?} {medida:?}: {e}", r.tipo));
                confere_caixa(&r, &cena).unwrap();
            }
        }
    }
}

#[test]
fn malha_limpa_em_todas_as_variantes() {
    for r in todas_as_receitas_padrao() {
        confere_malha_limpa(&r).unwrap();
    }
    // Os limites também (menor e maior caso de cada tipo).
    for r0 in todas_as_receitas_padrao() {
        let limites = objetos::limites(&r0.tipo);
        for medida in [
            [limites[0][0], limites[1][0], limites[2][0]],
            [limites[0][1], limites[1][1], limites[2][1]],
        ] {
            confere_malha_limpa(&receita(r0.tipo, medida, r0.folga_mm)).unwrap();
        }
    }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(48))]

    #[test]
    fn caixa_exata_em_medidas_aleatorias(
        escolha in 0usize..64,
        f0 in 0.0f64..=1.0, f1 in 0.0f64..=1.0, f2 in 0.0f64..=1.0,
        g0 in -200.0f64..=600.0, g1 in -200.0f64..=600.0, g2 in -200.0f64..=600.0,
    ) {
        let tipos: Vec<TipoParametrico> = objetos::todas_as_familias().iter().flat_map(objetos::variantes).collect();
        let tipo = tipos[escolha % tipos.len()];
        let lim = objetos::limites(&tipo);
        let medida = [
            lim[0][0] + (lim[0][1] - lim[0][0]) * f0,
            lim[1][0] + (lim[1][1] - lim[1][0]) * f1,
            lim[2][0] + (lim[2][1] - lim[2][0]) * f2,
        ];
        let r = receita(tipo, medida, [g0, g1, g2]);
        let cena = objetos::gerar(&r).unwrap();
        confere_caixa(&r, &cena).map_err(TestCaseError::fail)?;
        confere_malha_limpa(&r).map_err(TestCaseError::fail)?;
    }
}

#[test]
fn mesma_receita_mesmos_bytes() {
    for r in todas_as_receitas_padrao() {
        let a = objetos::gerar_glb(&r).unwrap();
        let b = objetos::gerar_glb(&r).unwrap();
        assert_eq!(a, b, "{:?}", r.tipo);
    }
}

#[test]
fn glb_volta_com_a_mesma_caixa_e_a_mesma_orientacao() {
    use importador::cena::Opcoes;
    for r in todas_as_receitas_padrao() {
        let bytes = objetos::gerar_glb(&r).unwrap();
        let lida = importador::gltf::ler_glb(&bytes, &Opcoes::default()).unwrap();
        assert_eq!(lida.eixo_para_cima, Eixo::Z, "{:?}", r.tipo);
        confere_caixa(&r, &lida).unwrap();
    }
    // Frente em −Y: as portas e o painel de comando estão do lado de menor Y.
    let r = objetos::padrao(&TipoParametrico::Fogao { bocas: 4 });
    let lida =
        importador::gltf::ler_glb(&objetos::gerar_glb(&r).unwrap(), &Opcoes::default()).unwrap();
    let pecas = triangulos_por_peca(&lida);
    let centro_y = |nome: &str| {
        let (_, tris) = pecas.iter().find(|(n, _)| n == nome).unwrap();
        tris.iter().map(|p| p[1]).sum::<f64>() / tris.len() as f64
    };
    assert!(
        centro_y("Vidro do forno") < -100.0,
        "o vidro do forno deve estar na frente (−Y)"
    );
    let bocas: Vec<f64> = pecas
        .iter()
        .filter(|(n, _)| n == "Boca")
        .map(|(_, tris)| tris.iter().map(|p| p[1]).sum::<f64>() / tris.len() as f64)
        .collect();
    assert!(bocas.iter().any(|y| *y < -100.0), "há boca na frente (−Y)");
    assert!(bocas.iter().any(|y| *y > 100.0), "há boca atrás (+Y)");
}

#[test]
fn inspecao_nao_acusa_nada() {
    use importador::cena::Opcoes;
    let regras = inspecao::RegrasDeInspecao::padrao();
    for r in todas_as_receitas_padrao() {
        let bytes = objetos::gerar_glb(&r).unwrap();
        let lida = importador::gltf::ler_glb(&bytes, &Opcoes::default()).unwrap();
        let laudo = inspecao::inspecionar(&lida, &regras);
        assert!(
            laudo.achados.is_empty(),
            "{:?}: {:?}",
            r.tipo,
            laudo.achados
        );
    }
}

#[test]
fn nicho_e_base_e_padrao_seguem_a_tabela() {
    let geladeira = objetos::padrao(&TipoParametrico::Geladeira {
        portas: PortasDaGeladeira::Duplex,
    });
    assert_eq!(geladeira.medida_mm, [700.0, 700.0, 1850.0]);
    assert_eq!(geladeira.folga_mm, [100.0, 50.0, 100.0]);
    // Nicho mínimo de 800 × 1.950 × 750 mm (L × A × P) na tela, ou 800 × 750 × 1950 em X, Y, Z.
    assert_eq!(
        objetos::nicho_mm(&geladeira),
        [Some(800.0), Some(750.0), Some(1950.0)]
    );
    let fogao = objetos::padrao(&TipoParametrico::Fogao { bocas: 4 });
    assert_eq!(
        objetos::nicho_mm(&fogao)[2],
        None,
        "o fogão não tem nicho em altura"
    );
    assert_eq!(
        objetos::rotulo_do_nicho(&TipoParametrico::Forno),
        "Nicho de embutir"
    );
    assert_eq!(
        objetos::rotulo_do_nicho(&TipoParametrico::Cooktop {
            bocas: 4,
            inducao: false
        }),
        "Recorte no tampo"
    );
    assert_eq!(
        objetos::rotulo_do_nicho(&TipoParametrico::LavaLoucas),
        "Nicho mínimo"
    );
    assert_eq!(
        objetos::base_inicial_mm(&objetos::padrao(&TipoParametrico::Coifa { ilha: false })),
        1550.0
    );
    assert_eq!(
        objetos::base_inicial_mm(&objetos::padrao(&TipoParametrico::Forno)),
        800.0
    );
    assert_eq!(
        objetos::padrao(&TipoParametrico::Fogao { bocas: 6 }).medida_mm[0],
        760.0
    );
    assert_eq!(
        objetos::padrao(&TipoParametrico::Coifa { ilha: true }).medida_mm,
        [900.0, 600.0, 900.0]
    );
}

#[test]
fn receita_invalida_nao_gera() {
    let ruim = receita(TipoParametrico::Forno, [f64::NAN, 550.0, 595.0], [0.0; 3]);
    assert!(objetos::gerar(&ruim).is_err());
    assert!(objetos::gerar_glb(&ruim).is_err());
    let bocas = receita(
        TipoParametrico::Fogao { bocas: 3 },
        [510.0, 610.0, 880.0],
        [0.0; 3],
    );
    assert!(objetos::gerar(&bocas).is_err());
}

#[test]
fn nomes_das_partes_sao_os_esperados() {
    let r = objetos::padrao(&TipoParametrico::Geladeira {
        portas: PortasDaGeladeira::Duplex,
    });
    let cena = objetos::gerar(&r).unwrap();
    let nomes: Vec<&str> = cena
        .malhas
        .iter()
        .filter_map(|m| m.nome.as_deref())
        .collect();
    for esperado in [
        "Porta do freezer",
        "Porta da geladeira",
        "Puxador",
        "Pé",
        "Corpo",
    ] {
        assert!(nomes.contains(&esperado), "falta {esperado}");
    }
}

/// Caixa (mínimo e máximo por eixo) de uma peça, em mm.
fn caixa_de(pts: &[P3]) -> (P3, P3) {
    let mut min = [f64::INFINITY; 3];
    let mut max = [f64::NEG_INFINITY; 3];
    for p in pts {
        for k in 0..3 {
            min[k] = min[k].min(p[k]);
            max[k] = max[k].max(p[k]);
        }
    }
    (min, max)
}

/// Duas caixas se apoiam: ou se cruzam (sobreposição nos três eixos), ou encostam por uma face,
/// com área de contato (sobreposição positiva em dois eixos). Encostar só por uma aresta ou um
/// canto não conta: a peça ficaria pendurada.
fn encostam(a: (P3, P3), b: (P3, P3)) -> bool {
    let sobreposicao: Vec<f64> = (0..3)
        .map(|k| a.1[k].min(b.1[k]) - a.0[k].max(b.0[k]))
        .collect();
    if sobreposicao.iter().any(|&o| o < -TOLERANCIA_MM) {
        return false;
    }
    sobreposicao.iter().filter(|&&o| o > TOLERANCIA_MM).count() >= 2
}

/// Apoio: cada peça encosta em (ou penetra) pelo menos outra, e todas formam um corpo só ligado.
/// Confere pela caixa de cada peça, então é um critério de ligação (não de contato exato).
fn confere_apoio(r: &ObjetoParametrico) -> Result<(), String> {
    let cena = objetos::gerar(r).map_err(|e| e.to_string())?;
    let pecas = triangulos_por_peca(&cena);
    let caixas: Vec<(P3, P3)> = pecas.iter().map(|(_, pts)| caixa_de(pts)).collect();
    let n = caixas.len();
    let mut ligadas: Vec<Vec<usize>> = vec![Vec::new(); n];
    for i in 0..n {
        for j in (i + 1)..n {
            if encostam(caixas[i], caixas[j]) {
                ligadas[i].push(j);
                ligadas[j].push(i);
            }
        }
    }
    if let Some(i) = (0..n).find(|&i| ligadas[i].is_empty()) {
        return Err(format!(
            "{:?}: a peça {} não encosta em nenhuma outra",
            r.tipo, pecas[i].0
        ));
    }
    let mut visto = vec![false; n];
    let mut pilha = vec![0];
    visto[0] = true;
    while let Some(i) = pilha.pop() {
        for &j in &ligadas[i] {
            if !visto[j] {
                visto[j] = true;
                pilha.push(j);
            }
        }
    }
    if let Some(k) = visto.iter().position(|v| !v) {
        return Err(format!(
            "{:?}: a peça {} fica solta do resto do objeto",
            r.tipo, pecas[k].0
        ));
    }
    Ok(())
}

#[test]
fn apoio_entre_pecas_em_todas_as_variantes_e_nos_cantos_dos_limites() {
    for r0 in todas_as_receitas_padrao() {
        confere_apoio(&r0).unwrap();
        let limites = objetos::limites(&r0.tipo);
        for pick in 0..8u32 {
            let mut medida = [0.0; 3];
            for k in 0..3 {
                let [min, max] = limites[k];
                medida[k] = if pick & (1 << k) == 0 { min } else { max };
            }
            confere_apoio(&receita(r0.tipo, medida, r0.folga_mm))
                .unwrap_or_else(|e| panic!("canto {pick} de {medida:?}: {e}"));
        }
    }
}

/// Caixa (xy) das faces do topo de uma peça: os vértices na altura máxima dela.
fn topo_xy(pts: &[P3]) -> ([f64; 2], [f64; 2], f64) {
    let zmax = pts.iter().map(|p| p[2]).fold(f64::NEG_INFINITY, f64::max);
    let no_topo: Vec<P3> = pts
        .iter()
        .copied()
        .filter(|p| p[2] >= zmax - TOLERANCIA_MM)
        .collect();
    let (min, max) = caixa_de(&no_topo);
    ([min[0], max[0]], [min[1], max[1]], zmax)
}

#[test]
fn coifa_de_parede_encosta_na_parede_e_a_chamine_cabe_no_topo_da_saia() {
    // Parede e ilha, medida padrão e os cantos dos limites: a saia chega à parede (Y máximo igual
    // ao da caixa), e a base da chaminé cabe inteira no topo da saia, encostada nele.
    let mut casos = Vec::new();
    for ilha in [false, true] {
        let tipo = TipoParametrico::Coifa { ilha };
        casos.push(objetos::padrao(&tipo));
        let limites = objetos::limites(&tipo);
        for pick in 0..8u32 {
            let mut medida = [0.0; 3];
            for k in 0..3 {
                let [min, max] = limites[k];
                medida[k] = if pick & (1 << k) == 0 { min } else { max };
            }
            casos.push(receita(tipo, medida, [0.0; 3]));
        }
    }
    for r in casos {
        let cena = objetos::gerar(&r).unwrap();
        let pecas = triangulos_por_peca(&cena);
        let pedaco = |nome: &str| -> &Vec<P3> { &pecas.iter().find(|(n, _)| n == nome).unwrap().1 };
        let saia = pedaco("Saia");
        let chamine = pedaco("Chaminé");
        let (sx, sy, sz) = topo_xy(saia);
        let (cmin, cmax) = caixa_de(chamine);
        let hp = r.medida_mm[1] / 2.0;
        let (_, saia_max) = caixa_de(saia);
        assert!(
            (saia_max[1] - hp).abs() <= TOLERANCIA_MM,
            "{:?} {:?}: a saia não chega à parede",
            r.tipo,
            r.medida_mm
        );
        if matches!(r.tipo, TipoParametrico::Coifa { ilha: false }) {
            assert!(
                (cmax[1] - hp).abs() <= TOLERANCIA_MM,
                "chaminé encostada atrás"
            );
        }
        assert!(
            (cmin[2] - sz).abs() <= TOLERANCIA_MM,
            "{:?} {:?}: a chaminé não começa no topo da saia",
            r.tipo,
            r.medida_mm
        );
        assert!(
            cmin[0] >= sx[0] - TOLERANCIA_MM
                && cmax[0] <= sx[1] + TOLERANCIA_MM
                && cmin[1] >= sy[0] - TOLERANCIA_MM
                && cmax[1] <= sy[1] + TOLERANCIA_MM,
            "{:?} {:?}: a base da chaminé ({cmin:?}..{cmax:?}) não cabe no topo da saia ({sx:?}, {sy:?})",
            r.tipo,
            r.medida_mm
        );
    }
}

/// As peças de uma malha de nome `nome`, em mm.
fn pecas_chamadas(r: &ObjetoParametrico, nome: &str) -> Vec<Vec<P3>> {
    let cena = objetos::gerar(r).unwrap();
    triangulos_por_peca(&cena)
        .into_iter()
        .filter(|(n, _)| n == nome)
        .map(|(_, pts)| pts)
        .collect()
}

#[test]
fn cooktop_assenta_o_vidro_em_900_na_altura_padrao_e_em_outra() {
    // A parte de baixo do vidro fica em 900 mm do piso (tampo típico), com a base que a tela põe.
    let casos = [
        objetos::padrao(&TipoParametrico::Cooktop {
            bocas: 4,
            inducao: false,
        }),
        receita(
            TipoParametrico::Cooktop {
                bocas: 4,
                inducao: false,
            },
            [590.0, 510.0, 70.0],
            [-30.0, -20.0, 0.0],
        ),
        objetos::padrao(&TipoParametrico::Cooktop {
            bocas: 4,
            inducao: true,
        }),
        receita(
            TipoParametrico::Cooktop {
                bocas: 4,
                inducao: true,
            },
            [590.0, 510.0, 150.0],
            [-30.0, -20.0, 0.0],
        ),
    ];
    for r in casos {
        let base = objetos::base_inicial_mm(&r);
        let recuo = objetos::recuo_do_tampo_mm(&r);
        assert!(
            (base + recuo - 900.0).abs() < 1e-9,
            "{:?} {:?}: base {base} + vidro {recuo} não dá 900",
            r.tipo,
            r.medida_mm
        );
        // O desenho põe o vidro exatamente nessa altura.
        let vidro = pecas_chamadas(&r, "Vidro");
        let zmin = vidro[0].iter().map(|p| p[2]).fold(f64::INFINITY, f64::min);
        assert!(
            (zmin - recuo).abs() <= TOLERANCIA_MM,
            "{:?} {:?}: vidro começa em {zmin}, a função diz {recuo}",
            r.tipo,
            r.medida_mm
        );
    }
    assert_eq!(
        objetos::recuo_do_tampo_mm(&objetos::padrao(&TipoParametrico::Cooktop {
            bocas: 4,
            inducao: false
        })),
        50.0,
        "gás: o vidro a 50 mm na altura padrão"
    );
    assert!(objetos::base_inicial_mm(&objetos::padrao(&TipoParametrico::Forno)) > 0.0);
}

#[test]
fn cooktop_a_gas_deixa_45_mm_do_vidro_ao_topo_em_qualquer_altura() {
    // Gás: 45 mm do lado de baixo do vidro ao topo das grelhas, com a altura que for. A sobra da
    // altura vai para o corpo embaixo do tampo, então o topo no mundo (base + altura) fica em 945.
    for altura in [60.0, 70.0, 95.0, 120.0, 200.0] {
        let r = receita(
            TipoParametrico::Cooktop {
                bocas: 4,
                inducao: false,
            },
            [590.0, 510.0, altura],
            [-30.0, -20.0, 0.0],
        );
        let base = objetos::base_inicial_mm(&r);
        let recuo = objetos::recuo_do_tampo_mm(&r);
        assert!(
            (altura - recuo - 45.0).abs() < 1e-9,
            "altura {altura}: vidro a {recuo} mm, o topo fica a {} mm dele",
            altura - recuo
        );
        assert!(
            (base + altura - 945.0).abs() < 1e-9,
            "altura {altura}: topo no mundo em {} mm, deveria ficar em 945",
            base + altura
        );
        let vidro = pecas_chamadas(&r, "Vidro");
        let zmin = vidro[0].iter().map(|p| p[2]).fold(f64::INFINITY, f64::min);
        assert!(
            (zmin - recuo).abs() <= TOLERANCIA_MM,
            "altura {altura}: vidro começa em {zmin}, a função diz {recuo}"
        );
    }
}

#[test]
fn cooktop_a_gas_tem_botoes_sobre_o_vidro_e_o_de_inducao_tem_faixa_de_toque() {
    let gas = objetos::padrao(&TipoParametrico::Cooktop {
        bocas: 4,
        inducao: false,
    });
    let topo_do_vidro = objetos::recuo_do_tampo_mm(&gas) + 6.0;
    let botoes = pecas_chamadas(&gas, "Botão");
    assert_eq!(botoes.len(), 4, "um botão por boca");
    for b in &botoes {
        let zmin = b.iter().map(|p| p[2]).fold(f64::INFINITY, f64::min);
        let ymax = b.iter().map(|p| p[1]).fold(f64::NEG_INFINITY, f64::max);
        assert!(
            (zmin - topo_do_vidro).abs() <= TOLERANCIA_MM,
            "botão a {zmin}, o vidro acaba em {topo_do_vidro}"
        );
        assert!(ymax < 0.0, "botão na faixa da frente (Y {ymax})");
    }

    let inducao = objetos::padrao(&TipoParametrico::Cooktop {
        bocas: 4,
        inducao: true,
    });
    assert!(
        pecas_chamadas(&inducao, "Botão").is_empty(),
        "na indução não há botão no corpo embutido"
    );
    let toque = pecas_chamadas(&inducao, "Faixa de toque");
    assert_eq!(toque.len(), 1);
    let (min, max) = caixa_de(&toque[0]);
    assert!(
        max[2] - min[2] >= 1.0 - 1e-9,
        "faixa de toque de pelo menos 1 mm"
    );
}

#[test]
fn rodape_da_lava_loucas_fica_36_mm_atras_da_porta() {
    // O rodapé recua 36 mm a partir da face da porta (que já recua pelo puxador), não a partir do
    // fundo da caixa: assim vale para qualquer profundidade.
    for r in [
        objetos::padrao(&TipoParametrico::LavaLoucas),
        receita(TipoParametrico::LavaLoucas, [600.0, 760.0, 820.0], [0.0; 3]),
    ] {
        let porta = pecas_chamadas(&r, "Porta");
        let rodape = pecas_chamadas(&r, "Rodapé");
        assert_eq!(porta.len(), 1);
        assert_eq!(rodape.len(), 1);
        let face_da_porta = caixa_de(&porta[0]).0[1];
        let frente_do_rodape = caixa_de(&rodape[0]).0[1];
        assert!(
            (frente_do_rodape - face_da_porta - 36.0).abs() <= TOLERANCIA_MM,
            "P {}: rodapé a {} mm atrás da porta, deveria ser 36",
            r.medida_mm[1],
            frente_do_rodape - face_da_porta
        );
    }
}

#[test]
fn puxador_em_barra_sai_entre_25_e_35_mm_da_porta() {
    // Forno, fogão, micro-ondas e lava-louças: o puxador fica entre 25 e 35 mm à frente da porta.
    let casos = [
        (
            objetos::padrao(&TipoParametrico::Fogao { bocas: 4 }),
            "Porta do forno",
            "Puxador do forno",
        ),
        (
            objetos::padrao(&TipoParametrico::Forno),
            "Porta do forno",
            "Puxador",
        ),
        (
            objetos::padrao(&TipoParametrico::MicroOndas),
            "Porta",
            "Puxador",
        ),
        (
            objetos::padrao(&TipoParametrico::LavaLoucas),
            "Porta",
            "Puxador",
        ),
    ];
    for (r, porta, puxador) in casos {
        let porta_y = pecas_chamadas(&r, porta);
        let puxador_y = pecas_chamadas(&r, puxador);
        let face = porta_y[0]
            .iter()
            .map(|p| p[1])
            .fold(f64::INFINITY, f64::min);
        let frente_do_puxador = puxador_y[0]
            .iter()
            .map(|p| p[1])
            .fold(f64::INFINITY, f64::min);
        let saida = face - frente_do_puxador;
        assert!(
            (25.0..=35.0).contains(&saida),
            "{:?}: o puxador sai {saida} mm da porta",
            r.tipo
        );
        assert!(
            (frente_do_puxador + r.medida_mm[1] / 2.0).abs() <= TOLERANCIA_MM,
            "{:?}: o puxador não fica na frente da caixa",
            r.tipo
        );
    }
}

/// Agrupa as caixas que se encostam (a ligação de `encostam`): cada grupo é um conjunto de peças.
fn grupos_ligados(caixas: &[(P3, P3)]) -> Vec<Vec<usize>> {
    let n = caixas.len();
    let mut grupo = vec![usize::MAX; n];
    let mut grupos: Vec<Vec<usize>> = Vec::new();
    for i in 0..n {
        if grupo[i] != usize::MAX {
            continue;
        }
        let id = grupos.len();
        grupo[i] = id;
        let mut membros = vec![i];
        let mut k = 0;
        while k < membros.len() {
            let a = membros[k];
            k += 1;
            for j in 0..n {
                if grupo[j] == usize::MAX && encostam(caixas[a], caixas[j]) {
                    grupo[j] = id;
                    membros.push(j);
                }
            }
        }
        grupos.push(membros);
    }
    grupos
}

#[test]
fn grelhas_sao_quadradas_de_tamanho_real_e_nao_se_tocam() {
    let casos = [
        (
            objetos::padrao(&TipoParametrico::Fogao { bocas: 4 }),
            4usize,
        ),
        (
            objetos::padrao(&TipoParametrico::Cooktop {
                bocas: 4,
                inducao: false,
            }),
            4,
        ),
        (
            objetos::padrao(&TipoParametrico::Cooktop {
                bocas: 2,
                inducao: false,
            }),
            2,
        ),
    ];
    for (r, bocas) in casos {
        // Cada grelha é o grupo de barras que se encostam (moldura e cruz).
        let barras: Vec<(P3, P3)> = pecas_chamadas(&r, "Grelha")
            .iter()
            .map(|g| caixa_de(g))
            .collect();
        let grupos = grupos_ligados(&barras);
        assert_eq!(grupos.len(), bocas, "{:?}: uma grelha por boca", r.tipo);
        let mut caixas_das_grelhas = Vec::new();
        for g in &grupos {
            let min = (0..3)
                .map(|k| {
                    g.iter()
                        .map(|&i| barras[i].0[k])
                        .fold(f64::INFINITY, f64::min)
                })
                .collect::<Vec<f64>>();
            let max = (0..3)
                .map(|k| {
                    g.iter()
                        .map(|&i| barras[i].1[k])
                        .fold(f64::NEG_INFINITY, f64::max)
                })
                .collect::<Vec<f64>>();
            let (lx, ly) = (max[0] - min[0], max[1] - min[1]);
            assert!((lx - ly).abs() <= TOLERANCIA_MM, "grelha não é quadrada");
            assert!(
                (200.0..=230.0).contains(&lx),
                "{:?}: grelha de {lx} mm",
                r.tipo
            );
            caixas_das_grelhas.push(([min[0], min[1], min[2]], [max[0], max[1], max[2]]));
        }
        for i in 0..caixas_das_grelhas.len() {
            for j in (i + 1)..caixas_das_grelhas.len() {
                let (a, b) = (caixas_das_grelhas[i], caixas_das_grelhas[j]);
                let ox = a.1[0].min(b.1[0]) - a.0[0].max(b.0[0]);
                let oy = a.1[1].min(b.1[1]) - a.0[1].max(b.0[1]);
                assert!(
                    ox <= TOLERANCIA_MM || oy <= TOLERANCIA_MM,
                    "{:?}: duas grelhas se tocam",
                    r.tipo
                );
            }
        }
    }
}

#[test]
fn botoes_do_micro_ondas_ficam_dentro_do_painel_de_comando() {
    // O botão de baixo não sai para fora do painel (menor 4 da revisão).
    for altura in [150.0, 300.0, 500.0] {
        let r = receita(
            TipoParametrico::MicroOndas,
            [500.0, 390.0, altura],
            [100.0, 50.0, 100.0],
        );
        let painel = pecas_chamadas(&r, "Painel de comando");
        let (pmin, pmax) = caixa_de(&painel[0]);
        let botoes = pecas_chamadas(&r, "Botão");
        assert_eq!(botoes.len(), 3);
        for b in &botoes {
            let (min, max) = caixa_de(b);
            assert!(
                min[2] >= pmin[2] - TOLERANCIA_MM && max[2] <= pmax[2] + TOLERANCIA_MM,
                "botão de {} a {} fora do painel de {} a {} (altura {altura})",
                min[2],
                max[2],
                pmin[2],
                pmax[2]
            );
        }
    }
}
