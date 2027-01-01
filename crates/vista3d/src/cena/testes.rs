use super::*;

#[test]
fn ponta_arredondada_na_juncao_conta_como_sobre_a_aresta_do_chanfro() {
    // Hipotenusa de (0, 0) a (322000, 322000) µm; a junção arredondada cai 1 µm fora da reta.
    let (a, b) = ([0, 0], [322_000, 322_000]);
    let v = [150_000, 150_001];
    assert!(!sobre_o_trecho(v, a, b), "o teste exato recusa");
    assert!(sobre_o_trecho_com_folga(v, a, b), "a folga de 2 µm aceita");
    assert!(sobre_o_trecho_com_folga(b, a, b));
    assert!(
        !sobre_o_trecho_com_folga([150_000, 150_010], a, b),
        "10 µm fora não é sobre"
    );
    assert!(
        !sobre_o_trecho_com_folga([322_010, 322_010], a, b),
        "depois da ponta não é sobre"
    );
}
use crate::realista::texturas::FonteTextura;

#[test]
fn malha_montada_nao_guarda_folga_de_memoria() {
    // 100 triângulos sem vértice repetido: 300 posições e 100 triângulos.
    let sopa: Vec<_> = (0..100)
        .map(|i| {
            let x = i as f64;
            (
                [[x, 0.0, 0.0], [x, 1.0, 0.0], [x, 0.0, 1.0]],
                [255, 255, 255, 255],
                0,
            )
        })
        .collect();
    let m = MalhaMundo::de_sopa_com_aparencia(sopa);
    assert_eq!(m.triangulos.len(), 100);
    assert_eq!(m.posicoes.capacity(), m.posicoes.len());
    assert_eq!(m.triangulos.capacity(), m.triangulos.len());
}

/// A forma de antes, para provar que a nova dá o mesmo: junta a sopa numa lista, alinha a lista
/// de UV e só depois solda. É a cópia do `de_sopa_com_uvs` e do `de_sopa_alinhada` de antes.
fn montagem_antiga(sopa: Vec<TrianguloDeSopa>) -> MalhaMundo {
    let mut lista: Vec<([V3; 3], [u8; 4], IdAparencia)> = Vec::new();
    let mut uvs: Option<Vec<[[f32; 2]; 3]>> = None;
    for (tri, cor, aparencia, uv) in sopa {
        if uv.is_some() {
            uvs.get_or_insert_with(|| vec![[[0.0; 2]; 3]; lista.len()]);
        }
        if let Some(l) = uvs.as_mut() {
            l.push(uv.unwrap_or([[0.0; 2]; 3]));
        }
        lista.push((tri, cor, aparencia));
    }
    let mut m = MalhaMundo::default();
    let mut indice: HashMap<[i64; 3], u32> = HashMap::new();
    let mut normais: Vec<V3> = Vec::new();
    for (i, (tri, cor, aparencia)) in lista.into_iter().enumerate() {
        if tri.iter().any(|p| p.iter().any(|c| !c.is_finite())) {
            continue;
        }
        let n = cruz(subtrair(tri[1], tri[0]), subtrair(tri[2], tri[0]));
        if dot(n, n) < 1e-12 {
            continue;
        }
        let mut ids = [0u32; 3];
        for (k, p) in tri.iter().enumerate() {
            let chave = [
                (p[0] * 1000.0).round() as i64,
                (p[1] * 1000.0).round() as i64,
                (p[2] * 1000.0).round() as i64,
            ];
            ids[k] = *indice.entry(chave).or_insert_with(|| {
                m.posicoes.push(*p);
                (m.posicoes.len() - 1) as u32
            });
        }
        if ids[0] == ids[1] || ids[1] == ids[2] || ids[0] == ids[2] {
            continue;
        }
        m.triangulos.push(ids);
        m.cores.push(cor);
        m.aparencias.push(aparencia);
        if let Some(l) = uvs.as_ref() {
            m.uvs.push(l.get(i).copied().unwrap_or([[0.0; 2]; 3]));
        }
        normais.push(normalizar(n));
    }
    if m.aparencias.iter().all(|a| *a == 0) {
        m.aparencias.clear();
    }
    m.arestas = arestas_de(&m.triangulos, &normais);
    m.enxugar();
    m
}

/// Confere que a montagem nova dá a mesma malha da forma de antes, inteira (`==`), e devolve a
/// malha nova para o teste olhar o resto.
fn igual_a_montagem_antiga(sopa: Vec<TrianguloDeSopa>) -> MalhaMundo {
    let antiga = montagem_antiga(sopa.clone());
    let nova = MalhaMundo::de_sopa_com_uvs(sopa);
    assert_eq!(nova, antiga);
    nova
}

const COR_DO_TESTE: [u8; 4] = [200, 100, 50, 255];
const UV_DO_TESTE: [[f32; 2]; 3] = [[0.0, 0.0], [1.0, 0.0], [0.0, 1.0]];
const ZEROS_UV: [[f32; 2]; 3] = [[0.0; 2]; 3];

#[test]
fn montador_conta_so_os_triangulos_aceitos() {
    let mut montador = MontadorDeMalha {
        malha: MalhaMundo::default(),
        indice: HashMap::new(),
        normais: Vec::new(),
        com_uvs: false,
    };
    let bom = [[0.0, 0.0, 0.0], [10.0, 0.0, 0.0], [0.0, 10.0, 0.0]];
    let degenerado = [[0.0, 0.0, 0.0], [0.0, 0.0, 0.0], [1.0, 0.0, 0.0]];
    montador.empurrar(bom, COR_DO_TESTE, 0, None);
    montador.empurrar(degenerado, COR_DO_TESTE, 0, Some(UV_DO_TESTE));
    assert_eq!(montador.triangulos(), 1, "o degenerado cai e não conta");
    let outro = [[20.0, 0.0, 0.0], [30.0, 0.0, 0.0], [20.0, 10.0, 0.0]];
    montador.empurrar(outro, COR_DO_TESTE, 0, None);
    assert_eq!(montador.triangulos(), 2);
}

#[test]
fn montagem_igual_a_antiga_na_sopa_vazia() {
    let m = igual_a_montagem_antiga(Vec::new());
    assert!(m.triangulos.is_empty());
    assert!(m.uvs.is_empty());
}

#[test]
fn montagem_igual_a_antiga_com_um_triangulo_sem_uv() {
    let t = [[0.0, 0.0, 0.0], [10.0, 0.0, 0.0], [0.0, 10.0, 0.0]];
    let m = igual_a_montagem_antiga(vec![(t, COR_DO_TESTE, 0, None)]);
    assert_eq!(m.triangulos.len(), 1);
    assert!(
        m.uvs.is_empty(),
        "sem nenhum UV, a malha não tem lista de UV"
    );
}

#[test]
fn montagem_igual_a_antiga_so_o_segundo_com_uv() {
    let t = [[0.0, 0.0, 0.0], [10.0, 0.0, 0.0], [0.0, 10.0, 0.0]];
    let u = [[0.0, 0.0, 5.0], [10.0, 0.0, 5.0], [0.0, 10.0, 5.0]];
    let m = igual_a_montagem_antiga(vec![
        (t, COR_DO_TESTE, 0, None),
        (u, COR_DO_TESTE, 0, Some(UV_DO_TESTE)),
    ]);
    assert_eq!(m.uvs, vec![ZEROS_UV, UV_DO_TESTE]);
}

#[test]
fn montagem_igual_a_antiga_primeiro_com_uv_e_segundo_sem() {
    let t = [[0.0, 0.0, 0.0], [10.0, 0.0, 0.0], [0.0, 10.0, 0.0]];
    let u = [[0.0, 0.0, 5.0], [10.0, 0.0, 5.0], [0.0, 10.0, 5.0]];
    let m = igual_a_montagem_antiga(vec![
        (t, COR_DO_TESTE, 0, Some(UV_DO_TESTE)),
        (u, COR_DO_TESTE, 0, None),
    ]);
    assert_eq!(m.uvs, vec![UV_DO_TESTE, ZEROS_UV]);
}

#[test]
fn montagem_igual_a_antiga_degenerado_com_uv_antes_de_um_bom_sem_uv() {
    // O degenerado (dois pontos iguais) tem UV e é descartado. A malha continua com lista de UV
    // (um zero para o triângulo bom), como antes: o UV conta mesmo quando o triângulo cai.
    let degenerado = [[0.0, 0.0, 0.0], [0.0, 0.0, 0.0], [1.0, 0.0, 0.0]];
    let bom = [[0.0, 0.0, 0.0], [10.0, 0.0, 0.0], [0.0, 10.0, 0.0]];
    let m = igual_a_montagem_antiga(vec![
        (degenerado, COR_DO_TESTE, 0, Some(UV_DO_TESTE)),
        (bom, COR_DO_TESTE, 0, None),
    ]);
    assert_eq!(m.triangulos.len(), 1);
    assert_eq!(m.uvs, vec![ZEROS_UV]);
}

#[test]
fn montagem_igual_a_antiga_com_ponto_nan_no_meio() {
    let bom = [[0.0, 0.0, 0.0], [10.0, 0.0, 0.0], [0.0, 10.0, 0.0]];
    let nan = [[0.0, 0.0, 0.0], [f64::NAN, 0.0, 0.0], [0.0, 1.0, 0.0]];
    let outro = [[20.0, 0.0, 0.0], [30.0, 0.0, 0.0], [20.0, 10.0, 0.0]];
    let m = igual_a_montagem_antiga(vec![
        (bom, COR_DO_TESTE, 0, None),
        (nan, COR_DO_TESTE, 0, Some(UV_DO_TESTE)),
        (outro, COR_DO_TESTE, 0, None),
    ]);
    assert_eq!(m.triangulos.len(), 2);
    assert_eq!(m.uvs, vec![ZEROS_UV, ZEROS_UV]);
}

#[test]
fn montagem_canto_soldado_descartado_mantem_pontos_e_uv_zerado() {
    // O primeiro triângulo tem um canto a 0,0004 mm da origem: ele solda no mesmo ponto, vira
    // degenerado e cai. Os pontos que ele já pôs em `posicoes` ficam, e o UV dele conta.
    let caido = [[0.0, 0.0, 0.0], [0.0004, 0.0, 0.0], [0.0, 100.0, 0.0]];
    let bom = [[20.0, 0.0, 0.0], [30.0, 0.0, 0.0], [20.0, 10.0, 0.0]];
    let m = igual_a_montagem_antiga(vec![
        (caido, COR_DO_TESTE, 0, Some(UV_DO_TESTE)),
        (bom, COR_DO_TESTE, 0, None),
    ]);
    assert_eq!(m.triangulos.len(), 1);
    assert_eq!(m.uvs, vec![ZEROS_UV]);
    assert_eq!(
        &m.posicoes[..2],
        &[[0.0, 0.0, 0.0], [0.0, 100.0, 0.0]],
        "os pontos do descartado continuam em posicoes"
    );
    assert_eq!(m.posicoes.len(), 5);
}

#[test]
fn montagem_solda_pontos_a_0_0004_mm_e_nao_solda_a_0_002_mm() {
    let a = [[0.0, 0.0, 0.0], [10.0, 0.0, 0.0], [0.0, 10.0, 0.0]];
    let b_perto = [[0.0004, 0.0, 0.0], [0.0, 10.0, 1.0], [10.0, 0.0, 1.0]];
    let b_longe = [[0.002, 0.0, 0.0], [0.0, 10.0, 1.0], [10.0, 0.0, 1.0]];

    let soldada = igual_a_montagem_antiga(vec![
        (a, COR_DO_TESTE, 0, None),
        (b_perto, COR_DO_TESTE, 0, None),
    ]);
    assert_eq!(soldada.triangulos.len(), 2);
    assert_eq!(
        soldada.posicoes.len(),
        5,
        "0,0004 mm solda com o ponto da origem"
    );

    let separada = igual_a_montagem_antiga(vec![
        (a, COR_DO_TESTE, 0, None),
        (b_longe, COR_DO_TESTE, 0, None),
    ]);
    assert_eq!(separada.posicoes.len(), 6, "0,002 mm não solda");
}

#[test]
fn montagem_igual_a_antiga_numa_grade_com_repetidos_degenerados_cor_aparencia_e_uv() {
    // Xorshift de semente fixa: cada coordenada é um inteiro de 0 a 9 mm, então há muitos pontos
    // repetidos e triângulos degenerados. Um em cada três leva UV.
    fn sorteio(estado: &mut u64) -> u64 {
        let mut x = *estado;
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        *estado = x;
        x
    }
    let mut estado: u64 = 0x2545_F491_4F6C_DD1D;
    let mut sopa: Vec<TrianguloDeSopa> = Vec::new();
    for i in 0..500 {
        let mut t = [[0.0f64; 3]; 3];
        for p in t.iter_mut() {
            for c in p.iter_mut() {
                *c = (sorteio(&mut estado) % 10) as f64;
            }
        }
        let cor = [0; 4].map(|_| sorteio(&mut estado) as u8);
        let aparencia = (sorteio(&mut estado) % 4) as IdAparencia;
        let uv = if i % 3 == 0 {
            let mut u = [[0.0f32; 2]; 3];
            for p in u.iter_mut() {
                for c in p.iter_mut() {
                    *c = (sorteio(&mut estado) % 1000) as f32 / 1000.0;
                }
            }
            Some(u)
        } else {
            None
        };
        sopa.push((t, cor, aparencia, uv));
    }
    let m = igual_a_montagem_antiga(sopa);
    assert!(
        m.triangulos.len() > 100,
        "sobrou pouco triângulo: {}",
        m.triangulos.len()
    );
    assert_eq!(m.uvs.len(), m.triangulos.len());
}

#[test]
fn aco_casa_como_palavra_inteira_no_meio_e_no_fim_do_nome() {
    let metal = |nome: &str| {
        matches!(
            padrao_pelo_nome(nome, [128; 3]),
            Some((PadraoMaterial::MetalEscovado { .. }, true))
        )
    };
    assert!(metal("Aço"));
    assert!(metal("Puxador Aço"));
    assert!(metal("Aço escovado 2 mm"));
    assert!(metal("Chapa de aço-carbono"));
    // Sem a palavra inteira, "aço" dentro de outra não vira metal.
    assert!(!metal("Espaço vazio"));
    assert!(!metal("Braço"));
}

#[test]
fn caixa_tem_oito_vertices_doze_triangulos_doze_arestas() {
    let m = MalhaMundo::caixa_orientada(
        &Transformacao::identidade(),
        100.0,
        50.0,
        18.0,
        [1, 2, 3, 255],
    );
    assert_eq!(m.posicoes.len(), 8);
    assert_eq!(m.triangulos.len(), 12);
    assert_eq!(m.arestas.len(), 12);
    let c = m.caixa();
    assert_eq!(c.min, [0.0, 0.0, 0.0]);
    assert_eq!(c.max, [100.0, 50.0, 18.0]);
}

#[test]
fn caixa_respeita_a_transformacao() {
    let t = Transformacao::rotacao_z(90.0).com_translacao(1000.0, 0.0, 0.0);
    let m = MalhaMundo::caixa_orientada(&t, 100.0, 50.0, 18.0, [0, 0, 0, 255]);
    let c = m.caixa();
    // Rotação de 90° em Z: x local vira y do mundo, y local vira -x.
    assert!((c.min[0] - 950.0).abs() < 1e-9 && (c.max[0] - 1000.0).abs() < 1e-9);
    assert!((c.max[1] - 100.0).abs() < 1e-9);
}

#[test]
fn normais_da_caixa_apontam_para_fora_ou_dentro_de_forma_consistente() {
    let m = MalhaMundo::caixa_orientada(&Transformacao::identidade(), 10.0, 10.0, 10.0, [0; 4]);
    let centro = [5.0, 5.0, 5.0];
    let sinais: Vec<bool> = (0..12)
        .map(|i| {
            let v = m.vertices_do_triangulo(i);
            dot(m.normal_do_triangulo(i), subtrair(v[0], centro)) > 0.0
        })
        .collect();
    assert!(sinais.iter().all(|s| *s), "todas para fora: {sinais:?}");
}

#[test]
fn sopa_de_um_cubo_acha_so_as_doze_arestas() {
    let c = MalhaMundo::caixa_orientada(&Transformacao::identidade(), 10.0, 10.0, 10.0, [9; 4]);
    let sopa: Vec<_> = (0..12)
        .map(|i| (c.vertices_do_triangulo(i), [9; 4]))
        .collect();
    let m = MalhaMundo::de_sopa(sopa);
    assert_eq!(m.posicoes.len(), 8);
    assert_eq!(m.triangulos.len(), 12);
    // As diagonais das faces são planas (não aparecem); sobram as 12 arestas do cubo.
    assert_eq!(m.arestas.len(), 12);
}

#[test]
fn sopa_ignora_triangulo_degenerado() {
    let m = MalhaMundo::de_sopa([
        ([[0.0; 3], [1.0, 0.0, 0.0], [2.0, 0.0, 0.0]], [0; 4]),
        ([[0.0; 3], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0]], [0; 4]),
    ]);
    assert_eq!(m.triangulos.len(), 1);
    // Triângulo solto: as três arestas são de contorno.
    assert_eq!(m.arestas.len(), 3);
}

#[test]
fn ids_comecam_em_um_e_zero_e_nada() {
    let mut cena = CenaVista::vazia();
    let r = ReferenciaObjeto::Decoracao { malha: Id::novo() };
    let id = cena.adicionar(r, "a".into(), MalhaMundo::default());
    assert_eq!(id, 1);
    assert!(cena.objeto(0).is_none());
    assert!(cena.objeto(1).is_some());
    assert!(cena.objeto(2).is_none());
    assert_eq!(cena.id_de(r), Some(1));
}

/// Duas caixas soltas (2 corpos) num OBJ só, em centímetros: uma de 10 × 10 × 2 cm em x 0 a
/// 10 e outra de 10 × 10 × 2 cm em x 20 a 30.
const DOIS_CORPOS_OBJ: &str = "o par\n\
v 0 0 0\nv 10 0 0\nv 10 10 0\nv 0 10 0\nv 0 0 2\nv 10 0 2\nv 10 10 2\nv 0 10 2\n\
v 20 0 0\nv 30 0 0\nv 30 10 0\nv 20 10 0\nv 20 0 2\nv 30 0 2\nv 30 10 2\nv 20 10 2\n\
f 1 3 2\nf 1 4 3\nf 5 6 7\nf 5 7 8\nf 1 2 6\nf 1 6 5\nf 4 7 3\nf 4 8 7\nf 1 5 8\nf 1 8 4\nf 2 3 7\nf 2 7 6\n\
f 9 11 10\nf 9 12 11\nf 13 14 15\nf 13 15 16\nf 9 10 14\nf 9 14 13\nf 12 15 11\nf 12 16 15\nf 9 13 16\nf 9 16 12\nf 10 11 15\nf 10 15 14\n";

fn cena_de_dois_corpos(mm_por_unidade: f64) -> CenaImportada {
    use importador::recursos::SemRecursos;
    use importador::{Formato, Opcoes, ler_bytes};
    let opcoes = Opcoes {
        mm_por_unidade_padrao: mm_por_unidade,
        ..Opcoes::default()
    };
    ler_bytes(
        Formato::Obj,
        DOIS_CORPOS_OBJ.as_bytes(),
        &SemRecursos,
        &opcoes,
    )
    .unwrap()
}

/// Matriz afim coluna-maior (como as do importador): parte linear por linhas e translação.
fn afim(linear: [[f64; 3]; 3], t: [f64; 3]) -> [f64; 16] {
    let mut m = [0.0; 16];
    for r in 0..3 {
        for c in 0..3 {
            m[c * 4 + r] = linear[r][c];
        }
        m[12 + r] = t[r];
    }
    m[15] = 1.0;
    m
}

/// O modelo de dois corpos de `cena_de_dois_corpos`, repetido em um nó por matriz (mm, sem escala).
fn cena_com_nos(matrizes: &[[f64; 16]]) -> CenaImportada {
    let mut cena = cena_de_dois_corpos(1.0);
    let modelo = cena.nos[0].clone();
    cena.nos.clear();
    for m in matrizes {
        let mut no = modelo.clone();
        no.matriz_global = *m;
        cena.nos.push(no);
    }
    cena
}

const IDENTIDADE_3X3: [[f64; 3]; 3] = [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]];
const GIRO_90_Z: [[f64; 3]; 3] = [[0.0, -1.0, 0.0], [1.0, 0.0, 0.0], [0.0, 0.0, 1.0]];
const ESPELHO_X: [[f64; 3]; 3] = [[-1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]];
const ESCALA_2: [[f64; 3]; 3] = [[2.0, 0.0, 0.0], [0.0, 2.0, 0.0], [0.0, 0.0, 2.0]];

#[test]
fn grupos_achan_a_copia_rigida_e_deixam_de_fora_espelho_escala_e_oculto() {
    let cena = cena_com_nos(&[
        afim(IDENTIDADE_3X3, [0.0; 3]),
        afim(GIRO_90_Z, [1000.0, 0.0, 0.0]),
        afim(ESPELHO_X, [0.0; 3]),
        afim(ESCALA_2, [0.0; 3]),
        afim(IDENTIDADE_3X3, [0.0, 500.0, 0.0]),
    ]);
    let posicao = Transformacao::rotacao_z(30.0).com_translacao(200.0, -50.0, 0.0);
    let ocultas = [ParteDaMalha {
        no: 4,
        corpo: Some(0),
    }];
    let (malha, trechos) = malha_da_decoracao(&cena, &posicao, &ocultas, &mut |_, _, _| (0, false));
    assert_eq!(trechos.len(), 5);
    let grupos = grupos_internos(&trechos, &posicao);
    assert_eq!(grupos.len(), 1);
    let grupo = &grupos[0];
    assert_eq!(grupo.base, trechos[0].triangulos);
    assert_eq!(grupo.copias.len(), 1);
    let (faixa, para_a_copia) = &grupo.copias[0];
    assert_eq!(*faixa, trechos[1].triangulos);
    for k in 0..(grupo.base.end - grupo.base.start) {
        let da_base = malha.vertices_do_triangulo((grupo.base.start + k) as usize);
        let da_copia = malha.vertices_do_triangulo((faixa.start + k) as usize);
        for (canto, ponto) in da_base.iter().enumerate() {
            let previsto = para_a_copia.aplicar(*ponto);
            for eixo in 0..3 {
                assert!(
                    (previsto[eixo] - da_copia[canto][eixo]).abs() < 0.001,
                    "triângulo {k}, canto {canto}, eixo {eixo}: previsto {previsto:?}, na malha {:?}",
                    da_copia[canto]
                );
            }
        }
    }
}

#[test]
fn escala_uniforme_no_modelo_inteiro_nao_tira_o_grupo() {
    let k = 25.4;
    let escalada = |linear: [[f64; 3]; 3], t: [f64; 3]| {
        afim(linear.map(|l| l.map(|v| v * k)), t.map(|v| v * k))
    };
    let cena = cena_com_nos(&[
        escalada(IDENTIDADE_3X3, [0.0; 3]),
        escalada(GIRO_90_Z, [1000.0, 0.0, 0.0]),
    ]);
    let id = Transformacao::identidade();
    let (_, trechos) = malha_da_decoracao(&cena, &id, &[], &mut |_, _, _| (0, false));
    let grupos = grupos_internos(&trechos, &id);
    assert_eq!(grupos.len(), 1);
    assert_eq!(grupos[0].copias.len(), 1);
}

#[test]
fn no_totalmente_oculto_nao_quebra_a_conta_dos_trechos() {
    let cena = cena_com_nos(&[
        afim(IDENTIDADE_3X3, [0.0; 3]),
        afim(IDENTIDADE_3X3, [0.0, 300.0, 0.0]),
        afim(GIRO_90_Z, [1000.0, 0.0, 0.0]),
    ]);
    let id = Transformacao::identidade();
    let ocultas = [ParteDaMalha { no: 1, corpo: None }];
    let (_, trechos) = malha_da_decoracao(&cena, &id, &ocultas, &mut |_, _, _| (0, false));
    assert_eq!(trechos.len(), 2);
    assert_eq!(trechos[1].triangulos, 24..48);
    let grupos = grupos_internos(&trechos, &id);
    assert_eq!(grupos.len(), 1);
    assert_eq!(grupos[0].copias[0].0, 24..48);
}

/// Trecho sintético da malha 0, com 24 triângulos (como a cena de dois corpos) e a matriz dada.
fn trecho_sintetico(i: usize, matriz: [f64; 16]) -> TrechoDeNo {
    let inicio = (i * 24) as u32;
    TrechoDeNo {
        triangulos: inicio..inicio + 24,
        no: i,
        malha: 0,
        corpos_ocultos: Vec::new(),
        matriz,
    }
}

#[test]
fn copias_de_escalas_diferentes_nao_se_comparam() {
    // 20.000 trechos da mesma malha, cada um com escala 1 + i * 0.001: nenhum grupo e poucos pares.
    let trechos: Vec<TrechoDeNo> = (0..20_000)
        .map(|i| {
            let escala = 1.0 + i as f64 * 0.001;
            let linear = IDENTIDADE_3X3.map(|l| l.map(|v| v * escala));
            trecho_sintetico(i, afim(linear, [0.0; 3]))
        })
        .collect();
    let (grupos, pares) = grupos_internos_e_pares(&trechos, &Transformacao::identidade());
    assert!(grupos.is_empty());
    assert!(pares < 50_000, "pares comparados: {pares}");
}

#[test]
fn copias_rigidas_de_20_mil_formam_um_grupo_so() {
    // Base na identidade; cada cópia gira em z por um ângulo diferente e anda no plano.
    let trechos: Vec<TrechoDeNo> = (0..20_000)
        .map(|i| {
            let a = i as f64 * 0.37;
            let (c, s) = (a.cos(), a.sin());
            let linear = [[c, -s, 0.0], [s, c, 0.0], [0.0, 0.0, 1.0]];
            let t = [(i % 100) as f64 * 50.0, (i / 100) as f64 * 50.0, 0.0];
            trecho_sintetico(i, afim(linear, t))
        })
        .collect();
    let (grupos, pares) = grupos_internos_e_pares(&trechos, &Transformacao::identidade());
    assert_eq!(grupos.len(), 1);
    assert_eq!(grupos[0].base, trechos[0].triangulos);
    assert_eq!(grupos[0].copias.len(), 19_999);
    assert!(pares < 200_000, "pares comparados: {pares}");
}

#[test]
fn espelhadas_iguais_formam_grupo_proprio_na_ordem_da_base() {
    let trechos = vec![
        trecho_sintetico(0, afim(ESPELHO_X, [0.0; 3])),
        trecho_sintetico(1, afim(IDENTIDADE_3X3, [0.0; 3])),
        trecho_sintetico(2, afim(ESPELHO_X, [1000.0, 0.0, 0.0])),
        trecho_sintetico(3, afim(IDENTIDADE_3X3, [0.0, 500.0, 0.0])),
    ];
    let grupos = grupos_internos(&trechos, &Transformacao::identidade());
    assert_eq!(grupos.len(), 2);
    assert_eq!(grupos[0].base, trechos[0].triangulos);
    assert_eq!(grupos[0].copias.len(), 1);
    assert_eq!(grupos[0].copias[0].0, trechos[2].triangulos);
    assert_eq!(grupos[1].base, trechos[1].triangulos);
    assert_eq!(grupos[1].copias.len(), 1);
    assert_eq!(grupos[1].copias[0].0, trechos[3].triangulos);
}

#[test]
fn escala_25_4_com_50_giros_forma_um_grupo_de_49_copias() {
    // 50 trechos da mesma malha na escala 25,4, cada um com um giro diferente em z.
    let k = 25.4;
    let trechos: Vec<TrechoDeNo> = (0..50)
        .map(|i| {
            let a = i as f64 * 0.1;
            let (c, s) = (a.cos(), a.sin());
            let linear = [[c, -s, 0.0], [s, c, 0.0], [0.0, 0.0, 1.0]].map(|l| l.map(|v| v * k));
            trecho_sintetico(i, afim(linear, [i as f64 * 1000.0, 0.0, 0.0]))
        })
        .collect();
    let grupos = grupos_internos(&trechos, &Transformacao::identidade());
    assert_eq!(grupos.len(), 1);
    assert_eq!(grupos[0].copias.len(), 49);
}

/// Projeto com uma decoração por posição dada, todas do mesmo recurso (1 mm por unidade), e o id dele.
fn projeto_de_decoracoes(posicoes: &[Transformacao]) -> (Projeto, Id<Recurso>) {
    use modelo::Ambiente;
    let mut projeto = Projeto::novo("p");
    let recurso = projeto
        .transacao("decoracoes", |tx| {
            let recurso = tx.inserir(Recurso {
                hash: "h".into(),
                extensao: "obj".into(),
                nome_original: "par.obj".into(),
            });
            let ambiente = tx.inserir(Ambiente {
                codigo: 0,
                nome: "A".into(),
                pe_direito: 2700.0,
                ordem: 0,
                nivel: None,
                etiquetas: vec![],
            });
            for posicao in posicoes {
                tx.inserir(ObjetoMalha {
                    credito: None,
                    parametrico: None,
                    ambiente,
                    recurso,
                    nome: "par".into(),
                    posicao: *posicao,
                    dicas: None,
                    etiquetas: vec![],
                    partes_ocultas: vec![],
                    mm_por_unidade: Some(1.0),
                    impressoes_das_partes: vec![],
                    quarentena: None,
                    partes_em_quarentena: Vec::new(),
                    impressoes_das_partes_em_quarentena: Vec::new(),
                    liberado_pela_pessoa: false,
                    recurso_original: None,
                    arquivo_original: None,
                    laudo: None,
                });
            }
            Ok(recurso)
        })
        .unwrap()
        .0;
    (projeto, recurso)
}

/// As cenas importadas de um recurso, em 1 mm por unidade.
fn cenas_do_recurso(recurso: Id<Recurso>, importada: CenaImportada) -> CenasImportadas {
    let mut cenas = CenasImportadas::new();
    cenas.insert(ChaveCena::nova(recurso, Some(1.0)), Arc::new(importada));
    cenas
}

/// Modelo de dois nós da mesma malha: a identidade e o giro de 90° em z com translação de 1000 mm.
fn cena_de_dois_nos() -> CenaImportada {
    cena_com_nos(&[
        afim(IDENTIDADE_3X3, [0.0; 3]),
        afim(GIRO_90_Z, [1000.0, 0.0, 0.0]),
    ])
}

#[test]
fn uma_decoracao_com_copia_interna_tem_grupo_no_caminho_completo() {
    // Decoração girada 30° e deslocada: a cópia (nó 1, triângulos 24..48) é a base (nó 0) girada 90° em z.
    let posicao = Transformacao::rotacao_z(30.0).com_translacao(200.0, -50.0, 0.0);
    let (projeto, recurso) = projeto_de_decoracoes(&[posicao]);
    let cena = CenaVista::montar(&projeto, &cenas_do_recurso(recurso, cena_de_dois_nos()));
    assert_eq!(cena.objetos.len(), 1);
    let objeto = &cena.objetos[0];
    assert_eq!(objeto.grupos_internos.len(), 1);
    let grupo = &objeto.grupos_internos[0];
    assert_eq!(grupo.base, 0..24);
    assert_eq!(grupo.copias.len(), 1);
    let (faixa, para_a_copia) = &grupo.copias[0];
    assert_eq!(*faixa, 24..48);
    for k in 0..24 {
        let da_base = objeto.malha.vertices_do_triangulo(k);
        let da_copia = objeto.malha.vertices_do_triangulo(24 + k);
        for (canto, ponto) in da_base.iter().enumerate() {
            let previsto = para_a_copia.aplicar(*ponto);
            for eixo in 0..3 {
                assert!(
                    (previsto[eixo] - da_copia[canto][eixo]).abs() < 0.001,
                    "triângulo {k}, canto {canto}, eixo {eixo}: previsto {previsto:?}, na malha {:?}",
                    da_copia[canto]
                );
            }
        }
    }
}

#[test]
fn duas_decoracoes_do_mesmo_modelo_nao_tem_grupos_internos() {
    let posicoes = [
        Transformacao::translacao(0.0, 0.0, 0.0),
        Transformacao::translacao(1000.0, 0.0, 0.0),
    ];
    let (projeto, recurso) = projeto_de_decoracoes(&posicoes);
    let cena = CenaVista::montar(&projeto, &cenas_do_recurso(recurso, cena_de_dois_nos()));
    assert_eq!(cena.objetos.len(), 2);
    assert!(cena.objetos.iter().all(|o| o.grupos_internos.is_empty()));
}

#[test]
fn decoracao_unica_com_dois_nos_tem_duas_pecas_na_ordem_dos_nos() {
    let (projeto, recurso) = projeto_de_decoracoes(&[Transformacao::identidade()]);
    let cena = CenaVista::montar(&projeto, &cenas_do_recurso(recurso, cena_de_dois_nos()));
    assert_eq!(cena.objetos.len(), 1);
    let faixas: Vec<Range<u32>> = cena.objetos[0]
        .pecas
        .iter()
        .map(|p| p.triangulos.clone())
        .collect();
    assert_eq!(faixas, vec![0..24, 24..48]);
}

#[test]
fn duas_copias_do_mesmo_modelo_dividem_a_mesma_lista_de_pecas() {
    let posicoes = [
        Transformacao::translacao(0.0, 0.0, 0.0),
        Transformacao::translacao(1000.0, 0.0, 0.0),
    ];
    let (projeto, recurso) = projeto_de_decoracoes(&posicoes);
    let cena = CenaVista::montar(&projeto, &cenas_do_recurso(recurso, cena_de_dois_nos()));
    assert_eq!(cena.objetos.len(), 2);
    assert_eq!(cena.objetos[0].pecas.len(), 2);
    assert!(Arc::ptr_eq(&cena.objetos[0].pecas, &cena.objetos[1].pecas));
}

#[test]
fn nome_da_peca_sobe_pelo_pai_e_termina_com_ciclo_de_pais() {
    let mut c = cena_com_nos(&[
        afim(IDENTIDADE_3X3, [0.0; 3]),
        afim(IDENTIDADE_3X3, [0.0; 3]),
    ]);
    c.nos[0].nome = Some(" Casa ".into());
    c.nos[1].nome = None;
    c.nos[1].pai = Some(0);
    assert_eq!(nome_da_peca(&c, 1), "Casa");
    // Nome só com espaços não conta: sobe pelo pai.
    c.nos[1].nome = Some("  ".into());
    assert_eq!(nome_da_peca(&c, 1), "Casa");
    c.nos[1].nome = Some("Cortina".into());
    assert_eq!(nome_da_peca(&c, 1), "Cortina");
    // Ciclo de pais sem nome: vazio, e a função termina.
    c.nos[0].nome = None;
    c.nos[0].pai = Some(1);
    c.nos[1].nome = None;
    assert_eq!(nome_da_peca(&c, 1), "");
    // Índice que não existe: vazio.
    assert_eq!(nome_da_peca(&c, 99), "");
}

#[test]
fn mesmo_traco_e_sinal_com_forma_diferente_nao_se_comparam() {
    // 20.000 escalas não uniformes diag(√(1+d), √(1-d), 1), com d = i * 0.00004: o traço de G é
    // sempre 3 e o sinal do determinante é o mesmo; só a forma muda. Nenhum grupo, e poucos pares.
    let trechos: Vec<TrechoDeNo> = (0..20_000)
        .map(|i| {
            let d = i as f64 * 0.00004;
            let linear = [
                [(1.0 + d).sqrt(), 0.0, 0.0],
                [0.0, (1.0 - d).sqrt(), 0.0],
                [0.0, 0.0, 1.0],
            ];
            trecho_sintetico(i, afim(linear, [0.0; 3]))
        })
        .collect();
    let (grupos, pares) = grupos_internos_e_pares(&trechos, &Transformacao::identidade());
    assert!(grupos.is_empty());
    assert!(pares < 50_000, "pares comparados: {pares}");
}

#[test]
fn transformada_e_deslocar_tiram_os_grupos_internos() {
    let sopa = MalhaMundo::de_sopa(vec![
        (
            [[0.0, 0.0, 0.0], [10.0, 0.0, 0.0], [0.0, 10.0, 0.0]],
            [200, 100, 50, 255],
        ),
        (
            [[20.0, 0.0, 0.0], [30.0, 0.0, 0.0], [20.0, 10.0, 0.0]],
            [200, 100, 50, 255],
        ),
    ]);
    let grupo = GrupoInterno {
        base: 0..1,
        copias: vec![(1..2, Transformacao::translacao(20.0, 0.0, 0.0))],
    };
    let mut cena = CenaVista::vazia();
    cena.adicionar_decoracao_unica(
        ReferenciaObjeto::Decoracao { malha: Id::novo() },
        "Peça".to_string(),
        sopa,
        &Transformacao::identidade(),
        vec![grupo.clone()],
    );
    assert_eq!(cena.objetos[0].grupos_internos, vec![grupo]);
    let nova = cena.transformada(&Transformacao::translacao(1.0, 0.0, 0.0));
    assert!(nova.objetos[0].grupos_internos.is_empty());
    cena.deslocar_objetos(&[1], [1.0, 0.0, 0.0]);
    assert!(cena.objetos[0].grupos_internos.is_empty());
}

#[test]
fn partes_ocultas_tiram_so_o_corpo_ou_o_no() {
    let cena = cena_de_dois_corpos(10.0);
    assert_eq!(cena.nos.len(), 1);
    assert_eq!(cena.nos[0].corpos.len(), 2);
    let id = Transformacao::identidade();
    let (inteira, _) = malha_da_decoracao(&cena, &id, &[], &mut |_, _, _| (0, false));
    assert_eq!(inteira.triangulos.len(), 24);
    // OBJ é Y para cima: o y do arquivo vira z, e o z do arquivo vira -y.
    assert_eq!(inteira.caixa().max, [300.0, 0.0, 100.0]);

    let (sem_o_primeiro, _) = malha_da_decoracao(
        &cena,
        &id,
        &[ParteDaMalha {
            no: 0,
            corpo: Some(0),
        }],
        &mut |_, _, _| (0, false),
    );
    assert_eq!(sem_o_primeiro.triangulos.len(), 12);
    // A caixa (e portanto a seleção e a fita) só enxerga o corpo que sobrou.
    assert_eq!(sem_o_primeiro.caixa().min, [200.0, -20.0, 0.0]);

    let (sem_o_no, _) = malha_da_decoracao(
        &cena,
        &id,
        &[ParteDaMalha { no: 0, corpo: None }],
        &mut |_, _, _| (0, false),
    );
    assert!(sem_o_no.triangulos.is_empty());

    // Índices que não existem não escondem nada.
    let (sem_efeito, _) = malha_da_decoracao(
        &cena,
        &id,
        &[
            ParteDaMalha { no: 9, corpo: None },
            ParteDaMalha {
                no: 0,
                corpo: Some(7),
            },
        ],
        &mut |_, _, _| (0, false),
    );
    assert_eq!(sem_efeito.triangulos.len(), 24);
}

#[test]
fn montar_usa_a_cena_da_unidade_do_objeto_e_as_partes_ocultas() {
    use modelo::{Ambiente, Recurso};
    let mut projeto = Projeto::novo("p");
    let (malha, recurso) = projeto
        .transacao("malha", |tx| {
            let recurso = tx.inserir(Recurso {
                hash: "h".into(),
                extensao: "obj".into(),
                nome_original: "par.obj".into(),
            });
            let ambiente = tx.inserir(Ambiente {
                codigo: 0,
                nome: "A".into(),
                pe_direito: 2700.0,
                ordem: 0,
                nivel: None,
                etiquetas: vec![],
            });
            let malha = tx.inserir(ObjetoMalha {
                credito: None,
                parametrico: None,
                ambiente,
                recurso,
                nome: "par".into(),
                posicao: Transformacao::identidade(),
                dicas: None,
                etiquetas: vec![],
                partes_ocultas: vec![ParteDaMalha {
                    no: 0,
                    corpo: Some(1),
                }],
                mm_por_unidade: Some(25.4),
                impressoes_das_partes: vec![],
                quarentena: None,
                partes_em_quarentena: Vec::new(),
                impressoes_das_partes_em_quarentena: Vec::new(),
                liberado_pela_pessoa: false,
                recurso_original: None,
                arquivo_original: None,
                laudo: None,
            });
            Ok((malha, recurso))
        })
        .unwrap()
        .0;
    let mut cenas = CenasImportadas::new();
    // Só existe a cena de outra unidade: o objeto não a usa.
    cenas.insert(
        ChaveCena::nova(recurso, None),
        Arc::new(cena_de_dois_corpos(10.0)),
    );
    assert!(CenaVista::montar(&projeto, &cenas).objetos.is_empty());
    cenas.insert(
        ChaveCena::nova(recurso, Some(25.4)),
        Arc::new(cena_de_dois_corpos(25.4)),
    );
    let cena = CenaVista::montar(&projeto, &cenas);
    assert_eq!(cena.objetos.len(), 1);
    assert_eq!(
        cena.objetos[0].referencia,
        ReferenciaObjeto::Decoracao { malha }
    );
    // Polegadas: o corpo 0 tem 10 pol = 254 mm; o corpo 1 está oculto.
    assert_eq!(cena.objetos[0].malha.triangulos.len(), 12);
    assert!((cena.objetos[0].caixa.max[0] - 254.0).abs() < 1e-9);
    // A decoração também entra na tabela de aparências, com um índice por triângulo que
    // sobrou (o corpo oculto não deixa índice para trás).
    assert_eq!(cena.aparencias.len(), 1);
    assert_eq!(cena.aparencias[0].nome, "Decoração");
    assert_eq!(cena.objetos[0].malha.aparencias, vec![1; 12]);
}

/// Monta um projeto com um objeto de malha que esconde o corpo 1 da cena de dois corpos (em
/// cm), com as impressões dadas, e devolve quantos triângulos a decoração mostra.
fn triangulos_mostrados(impressoes: Vec<ImpressaoDaParte>) -> usize {
    use modelo::{Ambiente, Recurso};
    let mut projeto = Projeto::novo("p");
    let recurso = projeto
        .transacao("malha", |tx| {
            let recurso = tx.inserir(Recurso {
                hash: "h".into(),
                extensao: "obj".into(),
                nome_original: "par.obj".into(),
            });
            let ambiente = tx.inserir(Ambiente {
                codigo: 0,
                nome: "A".into(),
                pe_direito: 2700.0,
                ordem: 0,
                nivel: None,
                etiquetas: vec![],
            });
            tx.inserir(ObjetoMalha {
                credito: None,
                parametrico: None,
                ambiente,
                recurso,
                nome: "par".into(),
                posicao: Transformacao::identidade(),
                dicas: None,
                etiquetas: vec![],
                partes_ocultas: vec![ParteDaMalha {
                    no: 0,
                    corpo: Some(1),
                }],
                mm_por_unidade: Some(10.0),
                impressoes_das_partes: impressoes,
                quarentena: None,
                partes_em_quarentena: Vec::new(),
                impressoes_das_partes_em_quarentena: Vec::new(),
                liberado_pela_pessoa: false,
                recurso_original: None,
                arquivo_original: None,
                laudo: None,
            });
            Ok(recurso)
        })
        .unwrap()
        .0;
    let mut cenas = CenasImportadas::new();
    cenas.insert(
        ChaveCena::nova(recurso, Some(10.0)),
        Arc::new(cena_de_dois_corpos(10.0)),
    );
    CenaVista::montar(&projeto, &cenas).objetos[0]
        .malha
        .triangulos
        .len()
}

/// R3: a impressão da parte (triângulos e caixa) dá a prova de que o índice gravado ainda
/// aponta para a mesma peça. Se não bate, a parte NÃO se esconde (melhor mostrar duplicado
/// do que sumir com outra peça).
#[test]
fn parte_oculta_com_impressao_que_nao_bate_fica_a_mostra() {
    let cena = cena_de_dois_corpos(10.0);
    let parte = ParteDaMalha {
        no: 0,
        corpo: Some(1),
    };
    let boa = impressao_da_parte(&cena, parte).unwrap();
    assert_eq!(boa.triangulos, 12);
    // O corpo 1 vai de x = 200 a 300 mm (y do arquivo para cima: z de 0 a 100).
    assert_eq!(
        boa.caixa,
        Some([2000, -200, 0, 3000, 0, 1000]),
        "décimos de mm: x 200 a 300, y -20 a 0, z 0 a 100"
    );
    assert!(impressao_confere(&cena, &boa));
    // Sem impressão (projeto antigo): esconde como sempre.
    assert_eq!(triangulos_mostrados(vec![]), 12);
    // Com a impressão certa: esconde.
    assert_eq!(triangulos_mostrados(vec![boa.clone()]), 12);
    // Número de triângulos diferente: o índice pode apontar para outra peça.
    let outra_contagem = ImpressaoDaParte {
        triangulos: 11,
        ..boa.clone()
    };
    assert!(!impressao_confere(&cena, &outra_contagem));
    assert_eq!(triangulos_mostrados(vec![outra_contagem]), 24);
    // Mesma contagem, caixa em outro lugar (2 mm): também não bate.
    let caixa_deslocada = ImpressaoDaParte {
        caixa: boa.caixa.map(|c| c.map(|v| v + 20)),
        ..boa.clone()
    };
    assert_eq!(triangulos_mostrados(vec![caixa_deslocada]), 24);
    // Folga de um décimo de mm, para o arredondamento.
    let arredondada = ImpressaoDaParte {
        caixa: boa.caixa.map(|c| c.map(|v| v + 1)),
        ..boa.clone()
    };
    assert_eq!(triangulos_mostrados(vec![arredondada]), 12);
    // Impressão de uma parte que nem existe mais.
    let parte_sumida = ImpressaoDaParte {
        parte: ParteDaMalha {
            no: 0,
            corpo: Some(9),
        },
        ..boa
    };
    assert!(!impressao_confere(&cena, &parte_sumida));
}

#[test]
fn partes_ocultas_validas_separa_as_que_conferem() {
    let cena = cena_de_dois_corpos(10.0);
    let corpo = |c| ParteDaMalha {
        no: 0,
        corpo: Some(c),
    };
    let objeto = |impressoes: Vec<ImpressaoDaParte>| ObjetoMalha {
        credito: None,
        parametrico: None,
        ambiente: Id::novo(),
        recurso: Id::novo(),
        nome: "x".into(),
        posicao: Transformacao::identidade(),
        dicas: None,
        etiquetas: vec![],
        partes_ocultas: vec![corpo(0), corpo(1)],
        mm_por_unidade: Some(10.0),
        impressoes_das_partes: impressoes,
        quarentena: None,
        partes_em_quarentena: Vec::new(),
        impressoes_das_partes_em_quarentena: Vec::new(),
        liberado_pela_pessoa: false,
        recurso_original: None,
        arquivo_original: None,
        laudo: None,
    };
    let boa0 = impressao_da_parte(&cena, corpo(0)).unwrap();
    let adulterada1 = ImpressaoDaParte {
        triangulos: 99,
        ..impressao_da_parte(&cena, corpo(1)).unwrap()
    };
    let p = partes_ocultas_validas(&cena, &objeto(vec![boa0, adulterada1]));
    assert_eq!(p.validas, vec![corpo(0)]);
    assert_eq!(p.que_nao_conferem, vec![corpo(1)]);
    // Sem impressões: nenhuma é suspeita.
    let p = partes_ocultas_validas(&cena, &objeto(vec![]));
    assert_eq!(p.validas.len(), 2);
    assert!(p.que_nao_conferem.is_empty());
}

#[test]
fn chave_de_cena_distingue_unidades() {
    let r = Id::<Recurso>::novo();
    assert_eq!(ChaveCena::nova(r, None), ChaveCena::nova(r, None));
    assert_ne!(ChaveCena::nova(r, None), ChaveCena::nova(r, Some(10.0)));
    assert_ne!(
        ChaveCena::nova(r, Some(10.0)),
        ChaveCena::nova(r, Some(25.4))
    );
    assert_eq!(ChaveCena::nova(r, Some(25.4)).mm_por_unidade(), Some(25.4));
}

#[test]
fn partes_da_importada_separa_os_corpos_e_a_rotacao_do_eixo_tem_determinante_um() {
    let cena = cena_de_dois_corpos(10.0);
    let partes = partes_da_importada(&cena);
    assert_eq!(partes.len(), 2);
    assert_eq!(
        partes[1].parte,
        ParteDaMalha {
            no: 0,
            corpo: Some(1)
        }
    );
    assert_eq!(partes[1].malha.caixa().min, [200.0, -20.0, 0.0]);
    // OBJ é Y para cima: a rotação leva (x, y, z) a (x, -z, y).
    let r = rotacao_do_eixo_para_cima(&cena);
    let t = Transformacao {
        translacao: [0.0; 3],
        rotacao: r,
    };
    assert!(t.e_rotacao());
    assert_eq!(t.aplicar_vetor([0.0, 1.0, 0.0]), [0.0, 0.0, 1.0]);
    assert_eq!(t.aplicar_vetor([0.0, 0.0, 1.0]), [0.0, -1.0, 0.0]);
}

#[test]
fn malha_sem_aparencias_vale_zero_e_com_aparencia_marca_todos_os_triangulos() {
    let m = MalhaMundo::caixa_orientada(&Transformacao::identidade(), 1.0, 1.0, 1.0, [0; 4]);
    assert!(m.aparencias.is_empty());
    assert_eq!(m.aparencia_do_triangulo(5), 0);
    let m = m.com_aparencia(3);
    assert_eq!(m.aparencias, vec![3; 12]);
    assert_eq!(m.aparencia_do_triangulo(11), 3);
    assert_eq!(m.aparencia_do_triangulo(12), 0);
}

#[test]
fn tabela_de_aparencias_comeca_em_um_e_zero_e_nada() {
    let mut cena = CenaVista::vazia();
    assert!(cena.aparencia(0).is_none());
    let a = cena.adicionar_aparencia(Aparencia::opaca("inox", [180, 180, 185], 0.3, 1.0));
    let b = cena.adicionar_aparencia(Aparencia::opaca("mdf", [240, 240, 235], 0.55, 0.0));
    assert_eq!((a, b), (1, 2));
    assert_eq!(cena.aparencia(1).map(|x| x.metalico), Some(1.0));
    assert_eq!(cena.aparencia(2).map(|x| x.nome.as_str()), Some("mdf"));
    assert!(cena.aparencia(3).is_none());
}

#[test]
fn aparencia_opaca_limita_rugosidade_e_metalico() {
    let a = Aparencia::opaca("x", [1, 2, 3], 1.7, -0.5);
    assert_eq!((a.rugosidade, a.metalico), (1.0, 0.0));
    assert_eq!(a.cor_base, [1, 2, 3, 255]);
    assert!(a.textura_cor.is_none() && a.veio.is_none());
}

#[test]
fn sopa_guarda_a_aparencia_por_triangulo_e_descarta_a_lista_quando_tudo_e_zero() {
    let tri_a = [[0.0; 3], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0]];
    let tri_b = [[0.0; 3], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]];
    let m = MalhaMundo::de_sopa_com_aparencia([(tri_a, [1; 4], 2), (tri_b, [1; 4], 0)]);
    assert_eq!(m.aparencias, vec![2, 0]);
    let m = MalhaMundo::de_sopa_com_aparencia([(tri_a, [1; 4], 0), (tri_b, [1; 4], 0)]);
    assert!(m.aparencias.is_empty());
}

fn projeto_de_duas_chapas() -> Projeto {
    use modelo::{Ambiente, Fitas, Medida, Movel, Origem, Papel, Projeto, TipoMaterial, Veio};
    let mm = |v: i32| Medida::de_decimos(v * 10);
    let mut projeto = Projeto::novo("Teste");
    projeto
        .transacao("Montar", |tx| {
            let material = tx.inserir(Material {
                nome: "MDF".into(),
                codigo: "MDF".into(),
                revisao: 1,
                codigos_externos: Default::default(),
                tipo: TipoMaterial::Chapa {
                    espessura: mm(18),
                    comprimento: mm(2750),
                    largura: mm(1850),
                    tem_veio: false,
                    refilo: mm(0),
                },
                cor: Some([200, 160, 110]),
                textura: None,
                aparencia: None,
            });
            let ambiente = tx.inserir(Ambiente {
                codigo: 0,
                nome: "Sala".into(),
                pe_direito: 2700.0,
                ordem: 0,
                nivel: None,
                etiquetas: vec![],
            });
            let movel = tx.inserir(Movel {
                proximo_numero_peca: 1,
                ambiente,
                nome: "Móvel".into(),
                posicao: Transformacao::identidade(),
                receita: None,
                ajustes: vec![],
                encostado_em: None,
                etiquetas: vec![],
                numero: 0,
                bancada: None,
            });
            for _ in 0..2 {
                tx.inserir(Chapa {
                    numero: 0,
                    movel,
                    nome: None,
                    origem: Origem::Manual,
                    papel: Papel::Outro("Teste".into()),
                    comprimento: mm(800),
                    largura: mm(500),
                    espessura: mm(18),
                    material,
                    veio: Veio::Indiferente,
                    fitas: Fitas::default(),
                    usinagens: vec![],
                    posicao: Transformacao::identidade(),
                    etiquetas: vec![],
                });
            }
            Ok(())
        })
        .expect("montar");
    projeto
}

#[test]
fn chapas_do_mesmo_material_dividem_uma_aparencia_com_a_cor_e_a_rugosidade_do_mdf() {
    let cena = CenaVista::montar(&projeto_de_duas_chapas(), &CenasImportadas::new());
    assert_eq!(cena.objetos.len(), 2);
    assert_eq!(cena.aparencias.len(), 1);
    let a = &cena.aparencias[0];
    assert_eq!(a.nome, "MDF");
    assert_eq!(a.cor_base, [200, 160, 110, 255]);
    assert_eq!((a.rugosidade, a.metalico), (RUGOSIDADE_PADRAO_CHAPA, 0.0));
    for o in &cena.objetos {
        assert_eq!(o.malha.aparencias, vec![1; 12]);
        // A cor por triângulo continua a mesma de antes (os outros modos não mudam).
        assert!(o.malha.cores.iter().all(|c| *c == [200, 160, 110, 255]));
    }
}

/// Uma chapa de 800 x 500 x 18 mm (veio `veio`, fita `fita` nas quatro bordas) de um material
/// com o nome e a aparência dados. Devolve o projeto e o id do recurso de textura do material
/// (para a foto do catálogo).
fn projeto_de_uma_chapa(
    veio: Veio,
    nome: &str,
    aparencia: Option<modelo::AparenciaMaterial>,
    com_foto: bool,
    fita: Option<&str>,
) -> (Projeto, Id<Recurso>) {
    use modelo::{Ambiente, Fitas, Medida, Movel, Origem, Papel};
    let mm = |v: i32| Medida::de_decimos(v * 10);
    let mut recurso_id = None;
    let mut projeto = Projeto::novo("Teste");
    projeto
        .transacao("Montar", |tx| {
            let recurso = com_foto.then(|| {
                tx.inserir(Recurso {
                    hash: "ab".repeat(32),
                    extensao: "png".into(),
                    nome_original: "chapa.png".into(),
                })
            });
            recurso_id = recurso;
            let material = tx.inserir(Material {
                nome: nome.into(),
                codigo: "M".into(),
                revisao: 1,
                codigos_externos: Default::default(),
                tipo: TipoMaterial::Chapa {
                    espessura: mm(18),
                    comprimento: mm(2750),
                    largura: mm(1850),
                    tem_veio: true,
                    refilo: mm(0),
                },
                cor: Some([200, 160, 110]),
                textura: recurso,
                aparencia,
            });
            let fita = fita.map(|n| {
                tx.inserir(Material {
                    nome: n.into(),
                    codigo: "F".into(),
                    revisao: 1,
                    codigos_externos: Default::default(),
                    tipo: TipoMaterial::Fita {
                        largura: mm(22),
                        espessura: mm(1),
                        combina_com: None,
                    },
                    cor: Some([20, 30, 40]),
                    textura: None,
                    aparencia: None,
                })
            });
            let ambiente = tx.inserir(Ambiente {
                nome: "Sala".into(),
                pe_direito: 2700.0,
                ordem: 0,
                nivel: None,
                etiquetas: vec![],
                codigo: 0,
            });
            let movel = tx.inserir(Movel {
                ambiente,
                nome: "Móvel".into(),
                posicao: Transformacao::identidade(),
                receita: None,
                ajustes: vec![],
                encostado_em: None,
                etiquetas: vec![],
                numero: 0,
                proximo_numero_peca: 0,
                bancada: None,
            });
            tx.inserir(Chapa {
                movel,
                nome: None,
                origem: Origem::Manual,
                papel: Papel::Outro("Teste".into()),
                comprimento: mm(800),
                largura: mm(500),
                espessura: mm(18),
                material,
                veio,
                fitas: Fitas::todas(fita),
                usinagens: vec![],
                posicao: Transformacao::identidade(),
                etiquetas: vec![],
                numero: 0,
            });
            Ok(())
        })
        .expect("montar");
    (projeto, recurso_id.unwrap_or_else(Id::novo))
}

/// O caminho do app (`CenaVista::montar`): um móvel "Balcão" e três malhas importadas, duas
/// "Cadeira" e uma "Balcão". Os rótulos dos papéis são únicos ("Balcão", "Balcão (2)",
/// "Cadeira", "Cadeira (2)") e cada decoração é um grupo próprio, nunca o do móvel de mesmo
/// nome. Se o rótulo voltar a ser o nome, as duas cadeiras viram um grupo só (e a decoração
/// "Balcão" cai no grupo do móvel).
#[test]
fn montar_da_rotulos_unicos_as_decoracoes_de_mesmo_nome() {
    use crate::exportacao::medidas::agrupar;
    use modelo::{Ambiente, Fitas, Medida, Movel, Origem, Papel, Recurso};
    let mm = |v: i32| Medida::de_decimos(v * 10);
    let mut projeto = Projeto::novo("p");
    let recurso = projeto
        .transacao("montar", |tx| {
            let recurso = tx.inserir(Recurso {
                hash: "h".into(),
                extensao: "obj".into(),
                nome_original: "par.obj".into(),
            });
            let material = tx.inserir(Material {
                nome: "MDF".into(),
                codigo: "M".into(),
                revisao: 1,
                codigos_externos: Default::default(),
                tipo: TipoMaterial::Chapa {
                    espessura: mm(18),
                    comprimento: mm(2750),
                    largura: mm(1850),
                    tem_veio: false,
                    refilo: mm(0),
                },
                cor: Some([200, 160, 110]),
                textura: None,
                aparencia: None,
            });
            let ambiente = tx.inserir(Ambiente {
                codigo: 0,
                nome: "Sala".into(),
                pe_direito: 2700.0,
                ordem: 0,
                nivel: None,
                etiquetas: vec![],
            });
            let movel = tx.inserir(Movel {
                ambiente,
                nome: "Balcão".into(),
                posicao: Transformacao::identidade(),
                receita: None,
                ajustes: vec![],
                encostado_em: None,
                etiquetas: vec![],
                numero: 0,
                proximo_numero_peca: 0,
                bancada: None,
            });
            tx.inserir(Chapa {
                movel,
                nome: None,
                origem: Origem::Manual,
                papel: Papel::Outro("Teste".into()),
                comprimento: mm(800),
                largura: mm(500),
                espessura: mm(18),
                material,
                veio: Veio::Indiferente,
                fitas: Fitas::default(),
                usinagens: vec![],
                posicao: Transformacao::identidade(),
                etiquetas: vec![],
                numero: 0,
            });
            for (nome, x) in [("Cadeira", 0.0), ("Cadeira", 1000.0), ("Balcão", 2000.0)] {
                tx.inserir(ObjetoMalha {
                    credito: None,
                    parametrico: None,
                    ambiente,
                    recurso,
                    nome: nome.into(),
                    posicao: Transformacao::translacao(x, -2000.0, 0.0),
                    dicas: None,
                    etiquetas: vec![],
                    partes_ocultas: vec![],
                    mm_por_unidade: Some(10.0),
                    impressoes_das_partes: vec![],
                    quarentena: None,
                    partes_em_quarentena: Vec::new(),
                    impressoes_das_partes_em_quarentena: Vec::new(),
                    liberado_pela_pessoa: false,
                    recurso_original: None,
                    arquivo_original: None,
                    laudo: None,
                });
            }
            Ok(recurso)
        })
        .unwrap()
        .0;
    let mut cenas = CenasImportadas::new();
    cenas.insert(
        ChaveCena::nova(recurso, Some(10.0)),
        Arc::new(cena_de_dois_corpos(10.0)),
    );
    let cena = CenaVista::montar(&projeto, &cenas);
    let rotulos: Vec<(&str, String)> = cena
        .objetos
        .iter()
        .map(|o| {
            let papel = o.papel.as_ref().expect("todo objeto do app tem papel");
            (o.nome.as_str(), papel.grupo.clone())
        })
        .collect();
    let mut so_rotulos: Vec<&str> = rotulos.iter().map(|(_, r)| r.as_str()).collect();
    so_rotulos.sort();
    assert_eq!(
        so_rotulos,
        ["Balcão", "Balcão (2)", "Cadeira", "Cadeira (2)"],
        "{rotulos:?}"
    );
    // O móvel fica com "Balcão"; a decoração de mesmo nome com "Balcão (2)".
    let do_movel = cena
        .objetos
        .iter()
        .find(|o| matches!(o.referencia, ReferenciaObjeto::Chapa { .. }))
        .unwrap();
    assert_eq!(do_movel.papel.as_ref().unwrap().grupo, "Balcão");
    // Os grupos: o móvel e três decorações, cada uma com a sua caixa (300 mm de largura).
    let (grupos, grupo_do_id) = agrupar(&cena, &[]);
    assert_eq!(grupos.len(), 4, "{grupos:?}");
    let mut nomes: Vec<&str> = grupos.iter().map(|g| g.nome.as_str()).collect();
    nomes.sort();
    assert_eq!(nomes, ["Balcão", "Balcão (2)", "Cadeira", "Cadeira (2)"]);
    for g in grupos.iter().filter(|g| g.nome != "Balcão") {
        let mut caixa = Caixa3::VAZIA;
        for o in cena
            .objetos
            .iter()
            .filter(|o| grupo_do_id[o.id as usize] == g.indice)
        {
            caixa = caixa.uniao(o.caixa);
        }
        assert!(
            (caixa.max[0] - caixa.min[0] - 300.0).abs() < 1e-6,
            "{}: {:?}",
            g.nome,
            caixa
        );
    }
}

/// Intervalo `(mín, máx)` de `u` e de `v` dos triângulos `[a, b]` da malha.
fn faixa_uv(m: &MalhaMundo, tris: [usize; 2]) -> ([f32; 2], [f32; 2]) {
    let mut u = [f32::MAX, f32::MIN];
    let mut v = [f32::MAX, f32::MIN];
    for t in tris {
        for p in m.uvs[t] {
            u = [u[0].min(p[0]), u[1].max(p[0])];
            v = [v[0].min(p[1]), v[1].max(p[1])];
        }
    }
    (u, v)
}

#[test]
fn o_veio_da_chapa_gira_os_uv_das_faces_e_das_bordas() {
    let uv_de = |veio| {
        let (p, _) = projeto_de_uma_chapa(veio, "MDF", None, false, None);
        CenaVista::montar(&p, &CenasImportadas::new())
            .objetos
            .remove(0)
            .malha
    };
    // Comprimento (e Indiferente, por convenção): U corre ao longo de X (800 mm), V em Y (500).
    for veio in [Veio::Comprimento, Veio::Indiferente] {
        let m = uv_de(veio);
        assert_eq!(m.uvs.len(), 12);
        let (u, v) = faixa_uv(&m, [2, 3]); // face de cima (z = 18)
        assert_eq!((u, v), ([0.0, 800.0], [0.0, 500.0]), "{veio:?}");
        // A borda y = 0 (C1) segue o veio: u ao longo de X, v na espessura.
        let (u, v) = faixa_uv(&m, [4, 5]);
        assert_eq!((u, v), ([0.0, 800.0], [0.0, 18.0]));
    }
    // Largura: U corre ao longo de Y (500 mm), V em X (800): o padrão gira 90 graus.
    let m = uv_de(Veio::Largura);
    let (u, v) = faixa_uv(&m, [2, 3]);
    assert_eq!((u, v), ([0.0, 500.0], [0.0, 800.0]));
    // Borda x = 0 (L1): o veio (Y) está no plano da face: u em Y.
    let (u, v) = faixa_uv(&m, [8, 9]);
    assert_eq!((u, v), ([0.0, 500.0], [0.0, 18.0]));
    // Borda y = 0 (C1): é a face de corte do veio (Y é a normal): u no eixo mais longo (X).
    let (u, v) = faixa_uv(&m, [4, 5]);
    assert_eq!((u, v), ([0.0, 800.0], [0.0, 18.0]));
}

#[test]
fn o_uv_nao_depende_da_posicao_da_chapa() {
    // O UV é local à peça: girar e mover a chapa não muda o padrão sobre ela.
    let a = MalhaMundo::caixa_orientada_veio(
        &Transformacao::identidade(),
        800.0,
        500.0,
        18.0,
        [1; 4],
        EixoLocal::X,
    );
    let t = Transformacao::rotacao_z(90.0).com_translacao(1.0e6, -3.0e5, 700.0);
    let b = MalhaMundo::caixa_orientada_veio(&t, 800.0, 500.0, 18.0, [1; 4], EixoLocal::X);
    assert_eq!(a.uvs, b.uvs);
}

#[test]
fn projecao_por_caixa_usa_o_eixo_dominante_da_normal() {
    let tri = [
        [100.0, 200.0, 5.0],
        [110.0, 200.0, 5.0],
        [100.0, 230.0, 5.0],
    ];
    let uv = projecao_por_caixa(tri, [0.0, 0.0, 1.0], [100.0, 200.0, 0.0]);
    assert_eq!(uv, [[0.0, 0.0], [10.0, 0.0], [0.0, 30.0]]);
    // Normal em Y: (x, z); em X: (y, z).
    let uv = projecao_por_caixa(tri, [0.0, 1.0, 0.0], [0.0; 3]);
    assert_eq!(uv[1], [110.0, 5.0]);
    let uv = projecao_por_caixa(tri, [1.0, 0.0, 0.0], [0.0; 3]);
    assert_eq!(uv[2], [230.0, 5.0]);
    // Malha sem UV usa a projeção na origem da caixa do objeto.
    let m = MalhaMundo::caixa_orientada(&Transformacao::identidade(), 10.0, 10.0, 10.0, [1; 4]);
    assert!(m.uvs.is_empty());
    assert_eq!(m.uv_do_triangulo(2, [0.0; 3]).len(), 3);
}

/// A chapa de [`projeto_de_uma_chapa`] (800 × 500 × 18, identidade) com os recortes retangulares
/// `[x0, y0, x1, y1]` (mm, sistema da chapa) na face principal.
fn projeto_com_recortes(recortes: &[[f64; 4]], fita: Option<&str>) -> Projeto {
    use modelo::{Medida, OrigemUsinagem, Ponto2, Usinagem};
    let (mut projeto, _) = projeto_de_uma_chapa(Veio::Comprimento, "MDF", None, false, fita);
    let id = projeto
        .chapas()
        .iter()
        .next()
        .map(|(id, _)| id)
        .expect("uma chapa");
    let mm = |v: f64| Medida::de_mm(v).expect("medida");
    let usinagens: Vec<Usinagem> = recortes
        .iter()
        .map(|&[x0, y0, x1, y1]| Usinagem::Recorte {
            contorno: vec![
                Ponto2::novo(mm(x0), mm(y0)),
                Ponto2::novo(mm(x1), mm(y0)),
                Ponto2::novo(mm(x1), mm(y1)),
                Ponto2::novo(mm(x0), mm(y1)),
            ],
            origem: OrigemUsinagem::Receita,
            fita: None,
        })
        .collect();
    projeto
        .transacao("recortes", |tx| {
            tx.alterar(id, move |c| c.usinagens = usinagens)?;
            Ok(())
        })
        .expect("recortes");
    projeto
}

/// Nenhum vértice da malha está **dentro** (estritamente) de um dos recortes.
fn sem_vertice_dentro(m: &MalhaMundo, recortes: &[[f64; 4]]) -> bool {
    m.posicoes.iter().all(|p| {
        recortes
            .iter()
            .all(|&[x0, y0, x1, y1]| !(x0 < p[0] && p[0] < x1 && y0 < p[1] && p[1] < y1))
    })
}

/// Uma aresta com as duas pontas no mesmo par de vértices, em qualquer ordem.
fn chaves_das_arestas(arestas: &[[u32; 2]]) -> Vec<[u32; 2]> {
    let mut r: Vec<[u32; 2]> = arestas
        .iter()
        .map(|a| [a[0].min(a[1]), a[0].max(a[1])])
        .collect();
    r.sort_unstable();
    r
}

#[test]
fn caixa_de_partes_com_uma_parte_inteira_e_a_caixa_de_sempre() {
    let t = Transformacao::rotacao_z(30.0).com_translacao(1000.0, -500.0, 200.0);
    let inteira = MalhaMundo::caixa_orientada_veio(&t, 800.0, 500.0, 18.0, [1; 4], EixoLocal::Y);
    let partes = MalhaMundo::caixa_de_partes_veio(
        &t,
        800.0,
        500.0,
        18.0,
        &[[0.0, 800.0, 0.0, 500.0]],
        [1; 4],
        EixoLocal::Y,
    );
    assert_eq!(partes.posicoes, inteira.posicoes);
    assert_eq!(partes.triangulos, inteira.triangulos);
    assert_eq!(partes.uvs, inteira.uvs);
    assert_eq!(partes.cores, inteira.cores);
    assert_eq!(
        chaves_das_arestas(&partes.arestas),
        chaves_das_arestas(&inteira.arestas)
    );
}

#[test]
fn prateleira_de_canto_tem_uma_caixa_por_parte_sem_vertice_no_recorte() {
    let recorte = [600.0, 300.0, 800.0, 500.0];
    let projeto = projeto_com_recortes(&[recorte], None);
    let cena = CenaVista::montar(&projeto, &CenasImportadas::new());
    // Um objeto só. Duas partes dão 4 triângulos de cima e de baixo cada (8); o contorno tem 6
    // lados inteiros, 2 triângulos cada (12): 20. Nenhuma face interna.
    assert_eq!(cena.objetos.len(), 1);
    let m = &cena.objetos[0].malha;
    assert_eq!(m.triangulos.len(), 20);
    assert!(sem_vertice_dentro(m, &[recorte]));
    assert!(centros_fora_dos_recortes(m, &[recorte]));
    assert!(todo_vertice_usado(m));
    // O L tem 6 lados inteiros: 6 em cima, 6 em baixo e 6 verticais (uma por quina) = 18. A
    // junção das duas partes (y = 300, de x = 0 a 600) não é aresta.
    assert_eq!(m.arestas.len(), 18);
    // Um trecho horizontal (x diferente nas pontas) sobre y = 300 com x até 600 é a junção.
    let junta = m.arestas.iter().any(|a| {
        let (p, q) = (m.posicoes[a[0] as usize], m.posicoes[a[1] as usize]);
        (p[1] - 300.0).abs() < 1e-9
            && (q[1] - 300.0).abs() < 1e-9
            && (p[0] - q[0]).abs() > 1e-9
            && p[0].max(q[0]) <= 600.0 + 1e-9
    });
    assert!(!junta, "a junção entre as partes não é aresta");
    // A caixa inteira da chapa não muda: as dimensões são as da chapa (800 × 500 × 18).
    assert_eq!(cena.objetos[0].dimensoes_mm, Some([800.0, 500.0, 18.0]));
}

#[test]
fn dois_recortes_dao_as_partes_de_partes_retangulares_e_nenhum_vertice_dentro() {
    let recortes = [[600.0, 300.0, 800.0, 500.0], [0.0, 0.0, 100.0, 100.0]];
    let projeto = projeto_com_recortes(&recortes, None);
    let chapa = projeto
        .chapas()
        .iter()
        .next()
        .map(|(_, c)| c.clone())
        .expect("chapa");
    let partes = chapa.partes_retangulares();
    // As partes cobrem a chapa menos os recortes: 800 × 500 − 200 × 200 − 100 × 100.
    let area: f64 = partes
        .iter()
        .map(|p| (p[1].mm() - p[0].mm()) * (p[3].mm() - p[2].mm()))
        .sum();
    assert_eq!(area, 800.0 * 500.0 - 200.0 * 200.0 - 100.0 * 100.0);
    let cena = CenaVista::montar(&projeto, &CenasImportadas::new());
    assert_eq!(cena.objetos.len(), 1);
    let m = &cena.objetos[0].malha;
    // Dois recortes (um de canto e um no canto oposto) deixam 3 partes: 700 × 100, 800 × 200 e
    // 600 × 200 mm. Cada parte, 4 triângulos de cima e de baixo (12); o contorno tem 8 lados
    // inteiros, 2 triângulos cada (16): 28. O contorno tem 8 lados, então 8 em cima, 8 em
    // baixo e 8 verticais: 24 arestas.
    assert_eq!(partes.len(), 3);
    assert_eq!(m.triangulos.len(), 28);
    assert_eq!(m.arestas.len(), 24);
    assert!(todo_vertice_usado(m));
    assert!(sem_vertice_dentro(m, &recortes));
    assert!(centros_fora_dos_recortes(m, &recortes));
}

/// O centro de cada triângulo da malha está fora (estritamente) de todo recorte: a malha não
/// cobre um recorte, nem por uma face nem por uma caixa.
fn centros_fora_dos_recortes(m: &MalhaMundo, recortes: &[[f64; 4]]) -> bool {
    (0..m.triangulos.len()).all(|i| {
        let v = m.vertices_do_triangulo(i);
        let centro = [0, 1, 2].map(|k| (v[0][k] + v[1][k] + v[2][k]) / 3.0);
        recortes.iter().all(|&[x0, y0, x1, y1]| {
            !(x0 < centro[0] && centro[0] < x1 && y0 < centro[1] && centro[1] < y1)
        })
    })
}

/// Os recortes do L (um canto cortado) e do L de dois recortes (cantos opostos), e as partes de
/// cada um (`[x0, x1, y0, y1]` em mm, a região da chapa menos os recortes).
const L_UM_RECORTE: [[f64; 4]; 1] = [[600.0, 300.0, 800.0, 500.0]];
const L_DOIS_RECORTES: [[f64; 4]; 2] = [[600.0, 300.0, 800.0, 500.0], [0.0, 0.0, 100.0, 100.0]];
const PARTES_DO_L: [[f64; 4]; 2] = [[0.0, 800.0, 0.0, 300.0], [0.0, 600.0, 300.0, 500.0]];
const PARTES_DO_L_DOIS: [[f64; 4]; 3] = [
    [100.0, 800.0, 0.0, 100.0],
    [0.0, 800.0, 100.0, 300.0],
    [0.0, 600.0, 300.0, 500.0],
];

/// A malha da chapa de [`projeto_com_recortes`] com os recortes dados (sem fita).
fn malha_com_recortes(recortes: &[[f64; 4]]) -> MalhaMundo {
    let projeto = projeto_com_recortes(recortes, None);
    let mut cena = CenaVista::montar(&projeto, &CenasImportadas::new());
    cena.objetos.remove(0).malha
}

/// Todo vértice de `posicoes` é usado por algum triângulo.
fn todo_vertice_usado(m: &MalhaMundo) -> bool {
    let mut usado = vec![false; m.posicoes.len()];
    for tri in &m.triangulos {
        for &i in tri {
            usado[i as usize] = true;
        }
    }
    usado.iter().all(|&u| u)
}

/// Interseção da reta `origem + t·dir`, com `t > 0`, com o triângulo `tri` (Möller–Trumbore).
fn reta_acerta(tri: [V3; 3], origem: V3, dir: V3) -> bool {
    let (e1, e2) = (subtrair(tri[1], tri[0]), subtrair(tri[2], tri[0]));
    let p = cruz(dir, e2);
    let det = dot(e1, p);
    if det.abs() < 1e-12 {
        return false;
    }
    let s = subtrair(origem, tri[0]);
    let u = dot(s, p) / det;
    let q = cruz(s, e1);
    let v = dot(dir, q) / det;
    let t = dot(e2, q) / det;
    (0.0..=1.0).contains(&u) && v >= 0.0 && u + v <= 1.0 && t > 1e-9
}

/// `p` está dentro (estritamente) de alguma parte, entre z = 0 e z = `e`.
fn dentro_da_chapa(p: V3, partes: &[[f64; 4]], e: f64) -> bool {
    partes.iter().any(|&[x0, x1, y0, y1]| {
        x0 < p[0] && p[0] < x1 && y0 < p[1] && p[1] < y1 && 0.0 < p[2] && p[2] < e
    })
}

#[test]
fn nenhuma_face_interna_na_juncao_das_partes() {
    // De um ponto dentro da chapa, cada reta sai por uma face só. Uma face interna na junção
    // das partes (y = 300 no L) daria uma saída a mais para as retas que a cruzam.
    let pontos = [
        [301.3, 297.7, 9.1],
        [301.3, 250.2, 9.1],
        [100.4, 400.6, 4.3],
        [650.2, 150.7, 13.9],
    ];
    let direcoes = [
        [1.0, 0.0, 0.0],
        [-1.0, 0.0, 0.0],
        [0.0, 1.0, 0.0],
        [0.0, -1.0, 0.0],
        [0.0, 0.0, 1.0],
        [0.0, 0.0, -1.0],
    ];
    for recortes in [&L_UM_RECORTE[..], &L_DOIS_RECORTES[..]] {
        let m = malha_com_recortes(recortes);
        for p in pontos {
            for d in direcoes {
                let saidas = (0..m.triangulos.len())
                    .filter(|&i| reta_acerta(m.vertices_do_triangulo(i), p, d))
                    .count();
                assert_eq!(saidas, 1, "reta de {p:?} na direção {d:?}");
            }
        }
    }
}

#[test]
fn faces_apontam_para_fora_e_o_volume_e_a_area_das_partes() {
    const E: f64 = 18.0;
    for (recortes, partes) in [
        (&L_UM_RECORTE[..], &PARTES_DO_L[..]),
        (&L_DOIS_RECORTES[..], &PARTES_DO_L_DOIS[..]),
    ] {
        let m = malha_com_recortes(recortes);
        // Com os triângulos virados para fora, o volume com sinal é a área das partes × e.
        let area: f64 = partes
            .iter()
            .map(|&[x0, x1, y0, y1]| (x1 - x0) * (y1 - y0))
            .sum();
        let volume: f64 = (0..m.triangulos.len())
            .map(|i| {
                let [a, b, c] = m.vertices_do_triangulo(i);
                dot(a, cruz(b, c)) / 6.0
            })
            .sum();
        assert!(
            (volume - area * E).abs() < 1e-6 * area * E,
            "volume {volume}"
        );
        // Logo à frente de cada face, na normal, já não há matéria da chapa.
        for i in 0..m.triangulos.len() {
            let v = m.vertices_do_triangulo(i);
            let centro = [0, 1, 2].map(|k| (v[0][k] + v[1][k] + v[2][k]) / 3.0);
            let n = m.normal_do_triangulo(i);
            let logo_a_frente = [0, 1, 2].map(|k| centro[k] + 1e-3 * n[k]);
            assert!(
                !dentro_da_chapa(logo_a_frente, partes, E),
                "triângulo {i} aponta para dentro"
            );
        }
    }
}

#[test]
fn todo_vertice_e_usado_por_algum_triangulo() {
    // Antes, as arestas partidas no contorno criavam vértices que nenhum triângulo usava.
    for recortes in [&L_UM_RECORTE[..], &L_DOIS_RECORTES[..]] {
        let m = malha_com_recortes(recortes);
        assert!(todo_vertice_usado(&m));
    }
}

#[test]
fn chapa_sem_recorte_e_a_malha_de_antes() {
    // Sem recorte, `montar` não passa pela malha por partes: a malha do objeto é, ponto por
    // ponto, a de `caixa_orientada_veio` com a transformação do móvel levada à chapa.
    let projeto = projeto_de_uma_chapa(Veio::Comprimento, "MDF", None, false, None).0;
    let chapa = projeto
        .chapas()
        .iter()
        .next()
        .map(|(_, c)| c.clone())
        .expect("chapa");
    let movel = projeto.obter(chapa.movel).expect("móvel");
    let t = movel.posicao.compor(&chapa.posicao);
    let antiga = MalhaMundo::caixa_orientada_veio(
        &t,
        chapa.comprimento.mm(),
        chapa.largura.mm(),
        chapa.espessura.mm(),
        cor_na_cena(
            projeto.obter(chapa.material),
            &ImagensDoCatalogo::new(),
            &mut ChavesDasTexturas::new(),
        ),
        EixoLocal::do_veio(chapa.veio),
    );
    let cena = CenaVista::montar(&projeto, &CenasImportadas::new());
    assert_eq!(cena.objetos.len(), 1);
    let m = &cena.objetos[0].malha;
    assert_eq!(m.posicoes, antiga.posicoes);
    assert_eq!(m.triangulos, antiga.triangulos);
    assert_eq!(m.uvs, antiga.uvs);
    assert_eq!(m.cores, antiga.cores);
    assert_eq!(m.arestas, antiga.arestas);
    assert_eq!(m.triangulos.len(), 12);
}

#[test]
fn fita_so_nas_faces_que_estao_sobre_a_borda_da_chapa() {
    let recorte = [600.0, 300.0, 800.0, 500.0];
    let projeto = projeto_com_recortes(&[recorte], Some("Fita preta"));
    let cena = CenaVista::montar(&projeto, &CenasImportadas::new());
    let m = &cena.objetos[0].malha;
    assert_eq!(cena.aparencias[1].nome, "Fita preta");
    // Triângulo cujos três vértices estão numa mesma borda da chapa (x = 0, x = 800, y = 0 ou
    // y = 500): a face está sobre a borda. Uma face de corte ou a junção não estão.
    let sobre_a_borda = |i: usize| {
        let v = m.vertices_do_triangulo(i);
        [(0, 0.0), (0, 800.0), (1, 0.0), (1, 500.0)]
            .iter()
            .any(|&(eixo, valor)| v.iter().all(|p| (p[eixo] - valor).abs() < 1e-9))
    };
    let com_fita: Vec<usize> = (0..m.triangulos.len())
        .filter(|&i| m.aparencia_do_triangulo(i) == 2)
        .collect();
    let na_borda: Vec<usize> = (0..m.triangulos.len())
        .filter(|&i| sobre_a_borda(i))
        .collect();
    // O contorno do L tem quatro lados sobre a borda da chapa: C1 (y = 0), L2 (x = 800), C2
    // (y = 500) e L1 (x = 0), com 2 triângulos cada (8). O corte e a junção ficam com o MDF.
    assert_eq!(na_borda.len(), 8);
    assert_eq!(com_fita, na_borda);
}

#[test]
fn o_veio_continua_pelas_partes_no_uv_da_face_de_cima() {
    let recorte = [600.0, 300.0, 800.0, 500.0];
    let projeto = projeto_com_recortes(&[recorte], None);
    let cena = CenaVista::montar(&projeto, &CenasImportadas::new());
    let m = &cena.objetos[0].malha;
    // Veio ao longo do comprimento: na face de cima (z = 18) o UV é (x, y) da chapa, também na
    // parte de cima (x de 0 a 600, y de 300 a 500) e na de baixo.
    let mut conferidos = 0;
    for i in 0..m.triangulos.len() {
        let v = m.vertices_do_triangulo(i);
        if v.iter().all(|p| (p[2] - 18.0).abs() < 1e-9) {
            for (j, p) in v.iter().enumerate() {
                let uv = m.uvs[i][j];
                assert!((uv[0] - p[0] as f32).abs() < 1e-3 && (uv[1] - p[1] as f32).abs() < 1e-3);
                conferidos += 1;
            }
        }
    }
    assert_eq!(conferidos, 12);
}

#[test]
fn material_com_padrao_gerado_ganha_textura_e_precedencia_da_foto() {
    use modelo::AparenciaMaterial;
    let padrao = PadraoMaterial::Concreto {
        cor: [100; 3],
        semente: 4,
    };
    let ap = AparenciaMaterial {
        padrao: Some(padrao.clone()),
        tamanho_mm: Some([500.0, 400.0]),
        rugosidade: Some(0.2),
        metalico: Some(0.5),
        ..AparenciaMaterial::default()
    };
    let (p, recurso) =
        projeto_de_uma_chapa(Veio::Comprimento, "MDF", Some(ap.clone()), false, None);
    let cena = CenaVista::montar(&p, &CenasImportadas::new());
    let a = &cena.aparencias[0];
    assert_eq!(a.textura_cor, Some(0));
    assert_eq!((a.rugosidade, a.metalico), (0.2, 0.5));
    assert_eq!(cena.texturas.len(), 1);
    assert_eq!(cena.texturas[0].tamanho_mm, [500.0, 400.0]);
    assert_eq!(cena.texturas[0].fonte, FonteTextura::Gerada(padrao));
    // Com a foto do catálogo entre as imagens, ela vale mais que o padrão e cobre a chapa
    // inteira (2750 x 1850 mm) quando o tamanho não foi dado.
    let (p, recurso2) = projeto_de_uma_chapa(
        Veio::Comprimento,
        "MDF",
        Some(AparenciaMaterial {
            tamanho_mm: None,
            ..ap
        }),
        true,
        None,
    );
    let _ = recurso;
    let mut imagens = ImagensDoCatalogo::new();
    imagens.insert(recurso2, Arc::from(vec![1u8, 2, 3]));
    let cena = CenaVista::montar_com_imagens(&p, &CenasImportadas::new(), &imagens);
    assert!(matches!(cena.texturas[0].fonte, FonteTextura::Imagem(_)));
    assert_eq!(cena.texturas[0].tamanho_mm, [2750.0, 1850.0]);
    // Sem os bytes da foto (recurso fora de `imagens`), cai no padrão gerado.
    let cena = CenaVista::montar(&p, &CenasImportadas::new());
    assert!(matches!(cena.texturas[0].fonte, FonteTextura::Gerada(_)));
}

#[test]
fn a_foto_do_material_leva_o_relevo_e_a_rugosidade_do_catalogo() {
    use modelo::{AparenciaMaterial, MapasMaterial};
    // `mapas_da_foto` é a parte que lê os mapas: os ids são os do material (o projeto que os
    // cita é o do app; aqui basta a tabela de bytes).
    let relevo = Id::novo();
    let rugosidade = Id::novo();
    let ap = AparenciaMaterial {
        rugosidade: Some(0.4),
        mapas: Some(MapasMaterial {
            relevo: Some(relevo),
            rugosidade: Some(rugosidade),
        }),
        ..AparenciaMaterial::default()
    };
    let mut imagens = ImagensDoCatalogo::new();
    imagens.insert(relevo, Arc::from(b"relevo".to_vec()));
    imagens.insert(rugosidade, Arc::from(b"rugosidade".to_vec()));
    let mapas = mapas_da_foto(Some(&ap), &imagens, &mut ChavesDasTexturas::new());
    let r = mapas.relevo.as_ref().expect("relevo");
    assert_eq!(&*r.bytes, b"relevo");
    let m = mapas.rugosidade.as_ref().expect("rugosidade");
    assert_eq!(&*m.imagem.bytes, b"rugosidade");
    // A rugosidade da aparência (0,4 aqui) não vai para a foto: o mapa é a rugosidade dela.
    // Mapa sem os bytes no catálogo fica de fora; o outro segue.
    imagens.remove(&relevo);
    let mapas = mapas_da_foto(Some(&ap), &imagens, &mut ChavesDasTexturas::new());
    assert!(mapas.relevo.is_none());
    assert!(mapas.rugosidade.is_some());
    // Sem mapas, nada.
    assert!(mapas_da_foto(None, &imagens, &mut ChavesDasTexturas::new()).e_vazio());
    assert!(
        mapas_da_foto(
            Some(&AparenciaMaterial::default()),
            &imagens,
            &mut ChavesDasTexturas::new()
        )
        .e_vazio()
    );
}

#[test]
fn a_regra_pelo_nome_da_madeira_pedra_e_metal_e_o_mdf_branco_fica_liso() {
    let montar = |nome: &str| {
        let (p, _) = projeto_de_uma_chapa(Veio::Comprimento, nome, None, false, None);
        CenaVista::montar(&p, &CenasImportadas::new())
    };
    let c = montar("MDF Carvalho Hanover");
    assert_eq!(c.aparencias[0].textura_cor, Some(0));
    let FonteTextura::Gerada(PadraoMaterial::Madeira {
        cor_clara,
        cor_escura,
        ..
    }) = &c.texturas[0].fonte
    else {
        panic!("{:?}", c.texturas);
    };
    // A cor do material (200, 160, 110) fica entre a clara e a escura.
    assert!(cor_clara[0] > 200 && cor_escura[0] < 200);
    assert!(matches!(
        montar("Granito Preto São Gabriel").texturas[0].fonte,
        FonteTextura::Gerada(PadraoMaterial::Pedra { .. })
    ));
    assert!(matches!(
        montar("Porcelanato 60x60").texturas[0].fonte,
        FonteTextura::Gerada(PadraoMaterial::Azulejo { .. })
    ));
    let inox = montar("Inox escovado");
    assert!(matches!(
        inox.texturas[0].fonte,
        FonteTextura::Gerada(PadraoMaterial::MetalEscovado { .. })
    ));
    assert_eq!(inox.aparencias[0].metalico, 1.0);
    // Sem palavra-chave: liso, só a cor.
    let c = montar("MDF Branco TX");
    assert!(c.texturas.is_empty() && c.aparencias[0].textura_cor.is_none());
}

#[test]
fn as_bordas_com_fita_levam_a_aparencia_da_fita() {
    let (p, _) = projeto_de_uma_chapa(Veio::Comprimento, "MDF", None, false, Some("Fita preta"));
    let c = CenaVista::montar(&p, &CenasImportadas::new());
    assert_eq!(c.aparencias.len(), 2);
    assert_eq!(c.aparencias[1].nome, "Fita preta");
    // A COR é a da fita ([20, 30, 40]) e não a da chapa ([200, 160, 110]).
    assert_eq!(c.aparencias[0].cor_base[..3], [200, 160, 110]);
    assert_eq!(c.aparencias[1].cor_base[..3], [20, 30, 40]);
    let m = &c.objetos[0].malha;
    // As faces largas ficam com o MDF (1); as 4 bordas (triângulos 4 a 11) com a fita (2).
    assert_eq!(m.aparencias, vec![1, 1, 1, 1, 2, 2, 2, 2, 2, 2, 2, 2]);
    // Sem fita, tudo é o MDF.
    let (p, _) = projeto_de_uma_chapa(Veio::Comprimento, "MDF", None, false, None);
    let c = CenaVista::montar(&p, &CenasImportadas::new());
    assert_eq!(c.objetos[0].malha.aparencias, vec![1; 12]);
}

#[test]
fn a_fita_de_madeira_gera_o_padrao_com_a_cor_da_fita_e_nao_da_chapa() {
    // Fita "Carvalho" escura numa chapa clara: a madeira gerada parte da cor da fita.
    let (p, _) = projeto_de_uma_chapa(Veio::Comprimento, "MDF", None, false, Some("Fita Carvalho"));
    let c = CenaVista::montar(&p, &CenasImportadas::new());
    let ft = c.aparencias[1].textura_cor.expect("a fita tem textura");
    let FonteTextura::Gerada(PadraoMaterial::Madeira {
        cor_clara,
        cor_escura,
        ..
    }) = &c.texturas[ft as usize].fonte
    else {
        panic!("esperava madeira gerada");
    };
    // [20, 30, 40] x 1,18 e x 0,72 (e não [200, 160, 110] x 1,18 / x 0,72).
    assert_eq!(*cor_clara, [24, 35, 47]);
    assert_eq!(*cor_escura, [14, 22, 29]);
}

/// Uma cena de três caixas (ids 1 a 3), a segunda e a terceira de grupos diferentes.
fn cena_de_tres_caixas() -> CenaVista {
    let mut c = CenaVista::vazia();
    for (i, grupo) in ["A", "B", "C"].into_iter().enumerate() {
        let t = Transformacao::translacao(100.0 * i as f64, 0.0, 0.0);
        let id = c.adicionar(
            ReferenciaObjeto::Decoracao {
                malha: Id::de_uuid(modelo::Uuid::from_u128(i as u128 + 1)),
            },
            format!("caixa {i}"),
            MalhaMundo::caixa_orientada(&t, 10.0, 10.0, 10.0, [1, 2, 3, 255]),
        );
        c.definir_papel(
            id,
            PapelIa {
                grupo: grupo.into(),
                tipo: TipoIa::Chapa,
            },
        );
    }
    c.dimensoes_dos_grupos.insert("A".into(), [1.0, 2.0, 3.0]);
    c.dimensoes_dos_grupos.insert("C".into(), [4.0, 5.0, 6.0]);
    c
}

#[test]
fn sem_decoracoes_e_sem_objetos_ids_renumeram_os_ids_e_a_lista_de_grupos_nao_quebra() {
    // Sem o suspeito (ou sem os pontos técnicos) a cena fica com ids 1..n. A lista de grupos
    // (`grupos_da_cena`) indexa pelo id: com os ids antigos (1 e 3, sem o 2) dava pânico.
    let c = cena_de_tres_caixas();
    let excl: BTreeSet<Id<ObjetoMalha>> = BTreeSet::from([Id::de_uuid(modelo::Uuid::from_u128(2))]);
    let sem_deco = c.sem_decoracoes(&excl);
    assert_eq!(
        sem_deco.objetos.iter().map(|o| o.id).collect::<Vec<_>>(),
        vec![1, 2]
    );
    assert_eq!(sem_deco.objeto(2).unwrap().nome, "caixa 2");
    let grupos = crate::maquete::grupos_da_cena(&sem_deco);
    assert_eq!(grupos.len(), sem_deco.objetos.len() + 1);
    assert!(grupos[1] != 0 && grupos[2] != 0);

    let sem_id = c.sem_objetos_ids(&BTreeSet::from([2u32]));
    assert_eq!(
        sem_id.objetos.iter().map(|o| o.id).collect::<Vec<_>>(),
        vec![1, 2]
    );
    assert_eq!(sem_id.objeto(2).unwrap().nome, "caixa 2");
    let grupos = crate::maquete::grupos_da_cena(&sem_id);
    assert_eq!(grupos.len(), sem_id.objetos.len() + 1);
}

#[test]
fn filtrada_renumera_os_ids_e_so_guarda_os_grupos_que_ficam() {
    let c = cena_de_tres_caixas();
    let f = c.filtrada(|o| o.id != 2);
    assert_eq!(f.objetos.len(), 2);
    assert_eq!(
        f.objetos.iter().map(|o| o.id).collect::<Vec<_>>(),
        vec![1, 2]
    );
    assert_eq!(f.objetos[1].nome, "caixa 2");
    assert_eq!(f.objeto(2).unwrap().nome, "caixa 2");
    assert_eq!(f.caixa().max[0], 210.0);
    assert!(f.dimensoes_dos_grupos.contains_key("A"));
    assert!(f.dimensoes_dos_grupos.contains_key("C"));
    // A original não muda.
    assert_eq!(c.objetos.len(), 3);
    assert!(c.filtrada(|_| false).objetos.is_empty());
}

#[test]
fn transformada_leva_as_malhas_e_refaz_as_caixas() {
    let c = cena_de_tres_caixas();
    let t = Transformacao::translacao(5.0, -20.0, 7.0);
    let n = c.transformada(&t);
    assert_eq!(n.objetos[0].caixa.min, [5.0, -20.0, 7.0]);
    assert_eq!(n.objetos[2].caixa.max, [215.0, -10.0, 17.0]);
    // Ida e volta pela inversa devolve a cena.
    let volta = n.transformada(&t.inversa());
    for (a, b) in volta.objetos.iter().zip(&c.objetos) {
        for (p, q) in a.malha.posicoes.iter().zip(&b.malha.posicoes) {
            for k in 0..3 {
                assert!((p[k] - q[k]).abs() < 1e-9);
            }
        }
    }
}

#[test]
fn deslocar_objetos_so_move_os_pedidos() {
    let mut c = cena_de_tres_caixas();
    c.deslocar_objetos(&[2, 99], [0.0, -30.0, 0.0]);
    assert_eq!(c.objetos[0].caixa.min[1], 0.0);
    assert_eq!(c.objetos[1].caixa.min[1], -30.0);
    assert_eq!(c.objetos[1].caixa.max[1], -20.0);
    assert_eq!(c.objetos[1].malha.posicoes[0][1], -30.0);
    assert_eq!(c.objetos[2].caixa.min[1], 0.0);
}

#[test]
fn cor_de_nome_e_estavel() {
    assert_eq!(cor_de_nome("MDF Branco"), cor_de_nome("MDF Branco"));
    assert_eq!(cor_de_nome(""), COR_PADRAO_CHAPA);
}

/// Uma chapa `c × l` com os recortes dados (contorno em mm, e se o recorte leva fita). A fita
/// vai só nas arestas dos recortes; as bordas da chapa ficam sem fita, salvo se `bordas_com_fita`.
fn projeto_com_chanfros(
    c: f64,
    l: f64,
    recortes: &[(Vec<(f64, f64)>, bool)],
    bordas_com_fita: bool,
) -> Projeto {
    use modelo::{Fitas, Medida, OrigemUsinagem, Ponto2, Usinagem};
    let (mut projeto, _) =
        projeto_de_uma_chapa(Veio::Comprimento, "MDF", None, false, Some("Fita preta"));
    let id_chapa = projeto
        .chapas()
        .iter()
        .next()
        .map(|(id, _)| id)
        .expect("uma chapa");
    let fita = projeto
        .materiais()
        .iter()
        .find(|(_, m)| matches!(m.tipo, TipoMaterial::Fita { .. }))
        .map(|(id, _)| id)
        .expect("uma fita");
    let mm = |v: f64| Medida::de_mm(v).expect("medida");
    let usinagens: Vec<Usinagem> = recortes
        .iter()
        .map(|(contorno, com_fita)| Usinagem::Recorte {
            contorno: contorno
                .iter()
                .map(|&(x, y)| Ponto2::novo(mm(x), mm(y)))
                .collect(),
            origem: OrigemUsinagem::Receita,
            fita: com_fita.then_some(fita),
        })
        .collect();
    let fitas = if bordas_com_fita {
        Fitas::todas(Some(fita))
    } else {
        Fitas::default()
    };
    projeto
        .transacao("chanfros", move |tx| {
            tx.alterar(id_chapa, move |ch| {
                ch.comprimento = mm(c);
                ch.largura = mm(l);
                ch.fitas = fitas;
                ch.usinagens = usinagens;
            })
        })
        .expect("chanfros");
    projeto
}

/// O contorno do trapézio da base de B: o triângulo de canto (0,0), (322,0), (322,322) tirado de
/// uma chapa de 322 × 900. A hipotenusa vai de (0,0) a (322,322).
fn trapezio() -> Projeto {
    projeto_com_chanfros(
        322.0,
        900.0,
        &[(vec![(0.0, 0.0), (322.0, 0.0), (322.0, 322.0)], true)],
        false,
    )
}

/// Dá a aparência de nome `nome` (o índice na tabela da cena).
fn aparencia_com_nome(cena: &CenaVista, nome: &str) -> IdAparencia {
    (1..=cena.aparencias.len() as IdAparencia)
        .find(|&i| cena.aparencia(i).is_some_and(|a| a.nome == nome))
        .expect("aparência da fita")
}

/// Malha fechada: cada aresta de triângulo (pelos índices dos vértices) é de exatamente dois
/// triângulos. Uma face que falta, ou uma sobrando, quebra isso.
fn fechada(m: &MalhaMundo) -> bool {
    let mut contagem: HashMap<(u32, u32), u32> = HashMap::new();
    for t in &m.triangulos {
        for k in 0..3 {
            let (a, b) = (t[k], t[(k + 1) % 3]);
            *contagem.entry((a.min(b), a.max(b))).or_insert(0) += 1;
        }
    }
    contagem.values().all(|&n| n == 2)
}

/// Triângulos de face lateral (normal sem componente em z).
fn laterais(m: &MalhaMundo) -> Vec<usize> {
    (0..m.triangulos.len())
        .filter(|&i| m.normal_do_triangulo(i)[2].abs() < 1e-9)
        .collect()
}

#[test]
fn trapezio_tem_doze_triangulos_e_so_faces_do_contorno() {
    let cena = CenaVista::montar(&trapezio(), &CenasImportadas::new());
    assert_eq!(cena.objetos.len(), 1);
    let m = &cena.objetos[0].malha;
    // Quatro lados de contorno (a hipotenusa e três bordas), 2 triângulos cada (8); a parte, em
    // cima e embaixo, em leque de 2 triângulos cada (4). Doze, como um retângulo.
    assert_eq!(m.triangulos.len(), 12);
    assert_eq!(laterais(m).len(), 8);
    assert!(fechada(m));
    // Nenhuma face lateral passa por dentro do trapézio: cada uma está sobre o contorno, que é
    // x = 0, x = 322, y = 900 ou a hipotenusa y = x.
    let sobre_o_contorno = |p: V3| {
        p[0].abs() < 1e-9
            || (p[0] - 322.0).abs() < 1e-9
            || (p[1] - 900.0).abs() < 1e-9
            || (p[0] - p[1]).abs() < 1e-9
    };
    for i in laterais(m) {
        let v = m.vertices_do_triangulo(i);
        assert!(
            v.iter().all(|p| sobre_o_contorno(*p)),
            "lateral fora do contorno: {v:?}"
        );
    }
    assert!(todo_vertice_usado(m));
}

#[test]
fn normal_da_face_inclinada_do_trapezio_e_um_sobre_raiz_de_dois() {
    let cena = CenaVista::montar(&trapezio(), &CenasImportadas::new());
    let m = &cena.objetos[0].malha;
    let inclinadas: Vec<usize> = laterais(m)
        .into_iter()
        .filter(|&i| {
            m.vertices_do_triangulo(i)
                .iter()
                .all(|p| (p[0] - p[1]).abs() < 1e-9)
        })
        .collect();
    // A hipotenusa tem dois triângulos, e a normal aponta para fora da matéria: (1, −1)/√2.
    assert_eq!(inclinadas.len(), 2);
    let raiz = std::f64::consts::FRAC_1_SQRT_2;
    for i in inclinadas {
        let n = m.normal_do_triangulo(i);
        assert!(
            (n[0] - raiz).abs() < 1e-9 && (n[1] + raiz).abs() < 1e-9,
            "{n:?}"
        );
    }
}

#[test]
fn face_inclinada_do_trapezio_leva_a_aparencia_da_fita() {
    let cena = CenaVista::montar(&trapezio(), &CenasImportadas::new());
    let m = &cena.objetos[0].malha;
    let fita = aparencia_com_nome(&cena, "Fita preta");
    // A fita do recorte: só os dois triângulos da hipotenusa, e nenhuma outra face lateral.
    let com_fita: Vec<usize> = laterais(m)
        .into_iter()
        .filter(|&i| m.aparencia_do_triangulo(i) == fita)
        .collect();
    assert_eq!(com_fita.len(), 2);
    assert!(com_fita.iter().all(|&i| {
        m.vertices_do_triangulo(i)
            .iter()
            .all(|p| (p[0] - p[1]).abs() < 1e-9)
    }));
}

#[test]
fn prateleira_de_canto_com_chanfro_soma_as_areas_e_nao_tem_face_interna() {
    // Retângulo de fora (canto de 100 × 150, sem fita) e chanfro de 200 × 200 no canto oposto:
    // 240 000 − 15 000 − 20 000 = 205 000 mm² em duas partes, com a junção desencontrada.
    let retangulo = vec![(0.0, 0.0), (100.0, 0.0), (100.0, 150.0), (0.0, 150.0)];
    let chanfro = vec![(600.0, 0.0), (600.0, 200.0), (400.0, 0.0)];
    let projeto = projeto_com_chanfros(600.0, 400.0, &[(retangulo, false), (chanfro, true)], false);
    let cena = CenaVista::montar(&projeto, &CenasImportadas::new());
    let m = &cena.objetos[0].malha;
    // Área da face de cima (normal +z): a área da peça.
    let area: f64 = (0..m.triangulos.len())
        .filter(|&i| m.normal_do_triangulo(i)[2] > 0.5)
        .map(|i| {
            let v = m.vertices_do_triangulo(i);
            let (u, w) = (
                [v[1][0] - v[0][0], v[1][1] - v[0][1]],
                [v[2][0] - v[0][0], v[2][1] - v[0][1]],
            );
            (u[0] * w[1] - u[1] * w[0]).abs() / 2.0
        })
        .sum();
    assert!((area - 205_000.0).abs() < 1e-3, "área {area}");
    // Nenhuma face lateral com o centro dentro de uma parte (uma face interna cairia ali).
    let partes = projeto
        .chapas()
        .iter()
        .next()
        .map(|(_, ch)| ch.partes_poligonais())
        .expect("chapa");
    for i in laterais(m) {
        let v = m.vertices_do_triangulo(i);
        let centro = [0, 1].map(|k| (v[0][k] + v[1][k] + v[2][k]) / 3.0);
        for parte in &partes {
            let q: Vec<[f64; 2]> = parte.iter().map(|p| [p.x.mm(), p.y.mm()]).collect();
            let dentro = (0..q.len()).all(|k| {
                let (a, b) = (q[k], q[(k + 1) % q.len()]);
                (b[0] - a[0]) * (centro[1] - a[1]) - (b[1] - a[1]) * (centro[0] - a[0]) > 1e-6
            });
            assert!(!dentro, "face lateral dentro da parte: {v:?}");
        }
    }
    assert!(todo_vertice_usado(m));
    // A junção desencontrada (a parte de cima termina em x = 550 e a de baixo vai até 600): o
    // trecho de 550 a 600 de y = 150 é contorno, e a malha fecha sem falta nem sobra de face.
    assert!(fechada(m));
}

#[test]
fn borda_com_fita_so_no_trecho_que_sobra_do_contorno() {
    // Todas as bordas com fita e o chanfro com fita: o lado C1 (y = 0) foi tomado pelo triângulo,
    // então sobram as bordas L1, C2 e L2 e a hipotenusa. Quatro lados, cada um com fita.
    let projeto = projeto_com_chanfros(
        322.0,
        900.0,
        &[(vec![(0.0, 0.0), (322.0, 0.0), (322.0, 322.0)], true)],
        true,
    );
    let cena = CenaVista::montar(&projeto, &CenasImportadas::new());
    let m = &cena.objetos[0].malha;
    let fita = aparencia_com_nome(&cena, "Fita preta");
    let com_fita: Vec<usize> = laterais(m)
        .into_iter()
        .filter(|&i| m.aparencia_do_triangulo(i) == fita)
        .collect();
    assert_eq!(com_fita.len(), 8, "{com_fita:?}");
    // Nenhuma face com fita fica em y = 0 (a borda C1 foi tomada).
    assert!(
        com_fita
            .iter()
            .all(|&i| { m.vertices_do_triangulo(i).iter().any(|p| p[1].abs() > 1e-9) })
    );
}

#[test]
fn chapa_com_recorte_retangular_e_a_malha_por_partes_de_antes() {
    // Recorte de canto retangular, sem chanfro: a malha sai pelo caminho de antes, ponto por
    // ponto, como `caixa_de_partes_veio` com as partes retangulares.
    let retangulo = vec![(0.0, 0.0), (100.0, 0.0), (100.0, 150.0), (0.0, 150.0)];
    let projeto = projeto_com_chanfros(600.0, 400.0, &[(retangulo, false)], false);
    let chapa = projeto
        .chapas()
        .iter()
        .next()
        .map(|(_, c)| c.clone())
        .expect("chapa");
    let movel = projeto.obter(chapa.movel).expect("móvel");
    let t = movel.posicao.compor(&chapa.posicao);
    let partes: Vec<[f64; 4]> = chapa
        .partes_retangulares()
        .iter()
        .map(|p| p.map(|m| m.mm()))
        .collect();
    let antiga = MalhaMundo::caixa_de_partes_veio(
        &t,
        chapa.comprimento.mm(),
        chapa.largura.mm(),
        chapa.espessura.mm(),
        &partes,
        cor_na_cena(
            projeto.obter(chapa.material),
            &ImagensDoCatalogo::new(),
            &mut ChavesDasTexturas::new(),
        ),
        EixoLocal::do_veio(chapa.veio),
    );
    let cena = CenaVista::montar(&projeto, &CenasImportadas::new());
    let m = &cena.objetos[0].malha;
    assert_eq!(m.posicoes, antiga.posicoes);
    assert_eq!(m.triangulos, antiga.triangulos);
}

/// Os quatro cantos de um disco de raio 400 mm no centro (400, 400) de uma chapa 800 × 800. O canto
/// (0, 0) é (0, 0), (400, 0), o arco de 54 segmentos até (0, 400) e volta; 216 segmentos no total.
/// Os outros três são espelhos. Com `com_fita`, todos os recortes levam fita.
fn cantos_do_disco(com_fita: bool) -> Vec<(Vec<(f64, f64)>, bool)> {
    let mut canto = vec![(0.0, 0.0)];
    for k in 0..=54 {
        let t = (-90.0 - 90.0 * f64::from(k) / 54.0).to_radians();
        canto.push((400.0 + 400.0 * t.cos(), 400.0 + 400.0 * t.sin()));
    }
    let espelho_x: Vec<(f64, f64)> = canto.iter().map(|&(x, y)| (800.0 - x, y)).collect();
    let espelho_y: Vec<(f64, f64)> = canto.iter().map(|&(x, y)| (x, 800.0 - y)).collect();
    let espelho_xy: Vec<(f64, f64)> = canto.iter().map(|&(x, y)| (800.0 - x, 800.0 - y)).collect();
    [canto, espelho_x, espelho_y, espelho_xy]
        .into_iter()
        .map(|c| (c, com_fita))
        .collect()
}

/// `n` pontos de um círculo de raio `r` (mm) em volta de (`cx`, `cy`), anti-horários.
fn circulo_mm(cx: f64, cy: f64, r: f64, n: usize) -> Vec<(f64, f64)> {
    (0..n)
        .map(|k| {
            let t = 2.0 * std::f64::consts::PI * k as f64 / n as f64;
            (cx + r * t.cos(), cy + r * t.sin())
        })
        .collect()
}

/// Área (mm²) de um polígono regular de `n` lados inscrito no raio `r`: (n / 2) r² sen(2π / n).
fn area_poligono_regular(n: usize, r: f64) -> f64 {
    (n as f64 / 2.0) * r * r * (2.0 * std::f64::consts::PI / n as f64).sin()
}

/// Área (mm²) das faces de cima (normal +z) da malha.
fn area_de_cima(m: &MalhaMundo) -> f64 {
    (0..m.triangulos.len())
        .filter(|&i| m.normal_do_triangulo(i)[2] > 0.5)
        .map(|i| {
            let [a, b, c] = m.vertices_do_triangulo(i);
            let (u, w) = ([b[0] - a[0], b[1] - a[1]], [c[0] - a[0], c[1] - a[1]]);
            (u[0] * w[1] - u[1] * w[0]).abs() / 2.0
        })
        .sum()
}

/// Volume (mm³) da malha pelo teorema do divergente: soma dos tetraedros com a origem.
fn volume_da_malha(m: &MalhaMundo) -> f64 {
    (0..m.triangulos.len())
        .map(|i| {
            let [a, b, c] = m.vertices_do_triangulo(i);
            a[0] * (b[1] * c[2] - b[2] * c[1]) - a[1] * (b[0] * c[2] - b[2] * c[0])
                + a[2] * (b[0] * c[1] - b[1] * c[0])
        })
        .sum::<f64>()
        .abs()
        / 6.0
}

/// Arestas verticais da malha (as duas pontas com o mesmo x e y): são as linhas de quina.
fn arestas_verticais(m: &MalhaMundo) -> usize {
    m.arestas
        .iter()
        .filter(|a| {
            let (p, q) = (m.posicoes[a[0] as usize], m.posicoes[a[1] as usize]);
            (p[0] - q[0]).abs() < 1e-9 && (p[1] - q[1]).abs() < 1e-9 && (p[2] - q[2]).abs() > 1e-9
        })
        .count()
}

/// Distância (mm) de um ponto da malha ao centro (400, 400) do disco.
fn distancia_do_centro(p: V3) -> f64 {
    (p[0] - 400.0).hypot(p[1] - 400.0)
}

#[test]
fn disco_de_800_com_quatro_cantos_tem_uma_parte_fechada_e_sem_linha_vertical() {
    let projeto = projeto_com_chanfros(800.0, 800.0, &cantos_do_disco(false), false);
    let cena = CenaVista::montar(&projeto, &CenasImportadas::new());
    assert_eq!(cena.objetos.len(), 1);
    let objeto = &cena.objetos[0];
    let m = &objeto.malha;
    assert_eq!(objeto.dimensoes_mm, Some([800.0, 800.0, 18.0]));
    assert!(fechada(m));
    assert!(todo_vertice_usado(m));
    // Em cada ponto do arco o contorno gira 360 / 216 = 1,67 grau: nenhum vértice é quina.
    assert_eq!(arestas_verticais(m), 0);
    // A área é a do polígono de 216 lados inscrito no raio 400; o volume é a área × 18 mm.
    let area = area_poligono_regular(216, 400.0);
    assert!((area_de_cima(m) - area).abs() <= area * 1e-4);
    assert!((volume_da_malha(m) - area * 18.0).abs() <= area * 18.0 * 1e-4);
    assert!(
        m.posicoes
            .iter()
            .all(|p| distancia_do_centro(*p) <= 400.002)
    );
}

#[test]
fn disco_com_furo_de_100_mm_tem_malha_fechada_e_area_do_disco_menos_o_furo() {
    let mut recortes = cantos_do_disco(false);
    recortes.push((circulo_mm(400.0, 400.0, 50.0, 72), false));
    let projeto = projeto_com_chanfros(800.0, 800.0, &recortes, false);
    let cena = CenaVista::montar(&projeto, &CenasImportadas::new());
    assert_eq!(cena.objetos.len(), 1);
    let m = &cena.objetos[0].malha;
    assert!(fechada(m));
    assert!(todo_vertice_usado(m));
    assert_eq!(arestas_verticais(m), 0);
    let esperada = area_poligono_regular(216, 400.0) - area_poligono_regular(72, 50.0);
    assert!((area_de_cima(m) - esperada).abs() <= esperada * 1e-4);
    assert!((volume_da_malha(m) - esperada * 18.0).abs() <= esperada * 18.0 * 1e-4);
    // Nenhum ponto fora do disco, e nenhum dentro do furo (o meio do lado de 72 lados fica a
    // 49,95 mm do centro).
    assert!(m.posicoes.iter().all(|p| {
        let r = distancia_do_centro(*p);
        (49.9..=400.002).contains(&r)
    }));
}

#[test]
fn recorte_em_l_de_seis_pontos_deixa_o_bloco_de_600_com_quatro_quinas() {
    // O L tirado do canto de baixo e da esquerda: sobra o bloco de (200, 200) a (800, 800).
    let l = vec![
        (0.0, 0.0),
        (800.0, 0.0),
        (800.0, 200.0),
        (200.0, 200.0),
        (200.0, 800.0),
        (0.0, 800.0),
    ];
    let projeto = projeto_com_chanfros(800.0, 800.0, &[(l, false)], false);
    let cena = CenaVista::montar(&projeto, &CenasImportadas::new());
    assert_eq!(cena.objetos.len(), 1);
    let m = &cena.objetos[0].malha;
    assert!(fechada(m));
    assert!(todo_vertice_usado(m));
    // Bloco de 600 × 600 mm = 360 000 mm². Os quatro cantos do bloco são quinas de 90 graus.
    assert!((area_de_cima(m) - 360_000.0).abs() < 1e-3);
    assert_eq!(arestas_verticais(m), 4);
}

#[test]
fn losango_no_meio_tem_malha_fechada_e_oito_linhas_verticais() {
    // Losango de meia diagonal 150 mm no centro da chapa 800 × 800: área 2 × 150 × 150 = 45 000.
    let losango = vec![
        (400.0, 250.0),
        (550.0, 400.0),
        (400.0, 550.0),
        (250.0, 400.0),
    ];
    let projeto = projeto_com_chanfros(800.0, 800.0, &[(losango, false)], false);
    let cena = CenaVista::montar(&projeto, &CenasImportadas::new());
    assert_eq!(cena.objetos.len(), 1);
    let m = &cena.objetos[0].malha;
    assert!(fechada(m));
    assert!(todo_vertice_usado(m));
    assert!((area_de_cima(m) - (640_000.0 - 45_000.0)).abs() < 1e-3);
    // Quatro quinas da chapa e quatro do losango, de 90 graus cada.
    assert_eq!(arestas_verticais(m), 8);
}

#[test]
fn disco_com_fita_nos_recortes_pinta_todas_as_laterais_do_arco() {
    let projeto = projeto_com_chanfros(800.0, 800.0, &cantos_do_disco(true), false);
    let cena = CenaVista::montar(&projeto, &CenasImportadas::new());
    let m = &cena.objetos[0].malha;
    let fita = aparencia_com_nome(&cena, "Fita preta");
    // 216 segmentos de arco, dois triângulos cada; todos com a fita do recorte.
    let laterais_do_arco = laterais(m);
    assert_eq!(laterais_do_arco.len(), 432);
    assert!(
        laterais_do_arco
            .iter()
            .all(|&i| m.aparencia_do_triangulo(i) == fita)
    );
}

#[test]
fn quina_so_quando_o_contorno_gira_dez_graus_ou_mais() {
    use super::contorno::quinas_do_contorno;
    // Cadeia A-B-C-D. Em B o contorno gira 5 graus (não é quina); em C gira 15 graus (é). A e D
    // são as pontas da cadeia, e pontas sempre são quina.
    let (a, b) = ([0, 0], [1_000_000, 0]);
    let c = [1_996_195, 87_156];
    let d = [2_935_888, 429_176];
    let contorno = vec![(a, b, [0.0, 0.0]), (b, c, [0.0, 0.0]), (c, d, [0.0, 0.0])];
    assert_eq!(quinas_do_contorno(&contorno, true), vec![a, c, d]);
}

#[test]
fn quina_de_9_5_graus_so_some_no_contorno_livre() {
    use super::contorno::quinas_do_contorno;
    // Quadrilátero convexo A-B-C-D, em µm, anti-horário. Em B o contorno gira 9,5 graus (BC tem
    // ângulo de 9,5 graus com AB); em A, C e D gira mais de 90 graus. Fora do contorno livre, todo
    // vértice que não está numa reta é quina, então B também é. No contorno livre só vale giro de
    // 10 graus ou mais, e B deixa de ser quina.
    let (a, b, c, d) = ([0, 0], [1_000_000, 0], [1_986_286, 165_048], [0, 1_000_000]);
    let contorno = vec![
        (a, b, [0.0, 0.0]),
        (b, c, [0.0, 0.0]),
        (c, d, [0.0, 0.0]),
        (d, a, [0.0, 0.0]),
    ];
    let mut sem_livre = vec![a, b, c, d];
    sem_livre.sort_unstable();
    let mut livre = vec![a, c, d];
    livre.sort_unstable();
    assert_eq!(quinas_do_contorno(&contorno, false), sem_livre);
    assert_eq!(quinas_do_contorno(&contorno, true), livre);
}

#[test]
fn canto_de_9_5_graus_fora_do_contorno_livre_tem_a_vertical() {
    use super::malha::EixoLocal;
    // O mesmo quadrilátero da prova anterior, como uma parte só: 4 quinas sem contorno livre, 3
    // com ele. A vertical do canto de 9,5 graus fica na chapa diagonal e some no disco.
    let parte = vec![[0, 0], [1_000_000, 0], [1_986_286, 165_048], [0, 1_000_000]];
    let t = modelo::Transformacao::identidade();
    let cor = [200, 200, 200, 255];
    let (sem_livre, _) = MalhaMundo::caixa_de_poligonos_veio(
        &t,
        2.0,
        2.0,
        18.0,
        std::slice::from_ref(&parte),
        cor,
        EixoLocal::X,
        false,
    );
    let (livre, _) = MalhaMundo::caixa_de_poligonos_veio(
        &t,
        2.0,
        2.0,
        18.0,
        std::slice::from_ref(&parte),
        cor,
        EixoLocal::X,
        true,
    );
    assert!(fechada(&sem_livre));
    assert!(fechada(&livre));
    assert_eq!(arestas_verticais(&sem_livre), 4);
    assert_eq!(arestas_verticais(&livre), 3);
}

#[test]
fn disco_com_furo_de_100_mm_a_137_menos_61_do_centro_tem_malha_fechada() {
    // O furo de 100 mm de diâmetro fica a (137, −61) mm do centro do disco (400, 400): o centro
    // do furo é (537, 339). A 199,9 mm do centro do disco, com raio de 50, ele cabe no disco.
    let mut recortes = cantos_do_disco(false);
    recortes.push((circulo_mm(537.0, 339.0, 50.0, 72), false));
    let projeto = projeto_com_chanfros(800.0, 800.0, &recortes, false);
    let cena = CenaVista::montar(&projeto, &CenasImportadas::new());
    assert_eq!(cena.objetos.len(), 1);
    let m = &cena.objetos[0].malha;
    assert!(fechada(m));
    assert!(todo_vertice_usado(m));
    assert_eq!(arestas_verticais(m), 0);
    let esperada = area_poligono_regular(216, 400.0) - area_poligono_regular(72, 50.0);
    assert!((area_de_cima(m) - esperada).abs() <= esperada * 1e-4);
}

#[test]
fn disco_girado_3_graus_tem_malha_fechada() {
    // Disco de raio 400 com 24 lados (passo de 15 graus), girado 3 graus. O giro está só nos
    // recortes: a chapa fica alinhada e é o retângulo que envolve o contorno do disco.
    let contorno: Vec<(f64, f64)> = (0..24)
        .map(|k| {
            let t = (3.0 + 15.0 * f64::from(k)).to_radians();
            (400.0 + 400.0 * t.cos(), 400.0 + 400.0 * t.sin())
        })
        .collect();
    let x0 = contorno.iter().map(|p| p.0).fold(f64::INFINITY, f64::min);
    let x1 = contorno
        .iter()
        .map(|p| p.0)
        .fold(f64::NEG_INFINITY, f64::max);
    let y0 = contorno.iter().map(|p| p.1).fold(f64::INFINITY, f64::min);
    let y1 = contorno
        .iter()
        .map(|p| p.1)
        .fold(f64::NEG_INFINITY, f64::max);
    let v: Vec<(f64, f64)> = contorno.iter().map(|&(x, y)| (x - x0, y - y0)).collect();
    let (comprimento, largura) = (x1 - x0, y1 - y0);
    // Os extremos caem em k = 0 (direita), 6 (cima), 12 (esquerda) e 18 (baixo).
    let trecho =
        |de: usize, ate: usize| -> Vec<(f64, f64)> { (de..=ate).map(|k| v[k % 24]).collect() };
    let com_canto = |canto: (f64, f64), de: usize, ate: usize| {
        let mut pontos = vec![canto];
        pontos.extend(trecho(de, ate));
        (pontos, false)
    };
    let recortes = vec![
        com_canto((comprimento, largura), 0, 6),
        com_canto((0.0, largura), 6, 12),
        com_canto((0.0, 0.0), 12, 18),
        com_canto((comprimento, 0.0), 18, 24),
    ];
    let projeto = projeto_com_chanfros(comprimento, largura, &recortes, false);
    let cena = CenaVista::montar(&projeto, &CenasImportadas::new());
    assert_eq!(cena.objetos.len(), 1);
    let m = &cena.objetos[0].malha;
    assert!(fechada(m));
    assert!(todo_vertice_usado(m));
    // Cada giro do contorno é de 15 graus, acima do limite de 10: os 24 vértices são quinas.
    assert_eq!(arestas_verticais(m), 24);
    let area = area_poligono_regular(24, 400.0);
    assert!((area_de_cima(m) - area).abs() <= area * 1e-4);
}

#[test]
fn vertice_da_vizinha_fora_da_aresta_por_1_micrometro_nao_entra_na_aresta() {
    use super::contorno::com_vertices_das_outras;
    // Parte 0: quadrado de 1000 µm. Parte 1: a aresta de baixo vai até x = 1001 µm, 1 µm além da
    // quina (1000, 1000) da parte 0, então a ponta fica fora do trecho da parte 0 e não entra.
    let parte0 = vec![[0, 0], [1000, 0], [1000, 1000], [0, 1000]];
    let parte1 = vec![[0, 1000], [1001, 1000], [1001, 2000], [0, 2000]];
    let poligonos = vec![parte0.clone(), parte1.clone()];
    assert_eq!(com_vertices_das_outras(0, &poligonos), parte0);
    // A parte 1 ganha o vértice (1000, 1000) da parte 0, que cai exatamente sobre a sua aresta de
    // baixo, de (0, 1000) a (1001, 1000).
    assert_eq!(
        com_vertices_das_outras(1, &poligonos),
        vec![
            [0, 1000],
            [1000, 1000],
            [1001, 1000],
            [1001, 2000],
            [0, 2000]
        ]
    );
}

#[test]
fn partes_com_junta_de_1_micrometro_fecham_a_malha() {
    // A mesma junta de 1 µm, agora na malha: a parte 1 tem a aresta de baixo 1 µm mais comprida
    // que a de cima da parte 0. A malha das duas partes fecha: nenhuma aresta de triângulo fica
    // solta, nem sobra.
    use super::malha::EixoLocal;
    let parte0 = vec![[0, 0], [1000, 0], [1000, 1000], [0, 1000]];
    let parte1 = vec![[0, 1000], [1001, 1000], [1001, 2000], [0, 2000]];
    let (m, _) = MalhaMundo::caixa_de_poligonos_veio(
        &modelo::Transformacao::identidade(),
        2.0,
        2.0,
        18.0,
        &[parte0, parte1],
        [200, 200, 200, 255],
        EixoLocal::X,
        false,
    );
    assert!(fechada(&m));
}

/// O material cinza de sRGB 0,5 (como o leitor de .skp e o glTF o entregam) aparece como 128 na
/// malha do mundo, que é o que a vista desenha. Prova o **consumidor** (a vista multiplica por
/// 255), não o formato: a conversão do glTF e do .skp é provada em `gltf_montado.rs` e em
/// `leitor_skp/tests/gerados.rs`.
#[test]
fn material_cinza_de_srgb_meio_aparece_como_128_na_vista() {
    use importador::candidatas::Triangulo;
    use importador::cena::{CenaBruta, Eixo, Formato, Malha, Material, NoBruto, Opcoes, montar};
    let v = [
        [0.0, 0.0, 0.0],
        [600.0, 0.0, 0.0],
        [600.0, 400.0, 0.0],
        [0.0, 400.0, 0.0],
    ];
    let triangulos = vec![Triangulo {
        posicoes: [v[0], v[1], v[2]],
        uvs: None,
        uv_para_veio: true,
        material: Some(0),
    }];
    let identidade = [
        1.0, 0.0, 0.0, 0.0, //
        0.0, 1.0, 0.0, 0.0, //
        0.0, 0.0, 1.0, 0.0, //
        0.0, 0.0, 0.0, 1.0,
    ];
    let bruta = CenaBruta {
        formato: Formato::Obj,
        nos: vec![NoBruto {
            nome: None,
            filhos: Vec::new(),
            matriz_local: identidade,
            malha: Some(0),
            extras: None,
        }],
        raizes: vec![0],
        malhas: vec![Malha {
            nome: None,
            triangulos,
            extras: None,
        }],
        materiais: vec![Material {
            nome: None,
            cor_base: [0.5, 0.5, 0.5, 1.0],
            textura_cor_base: None,
            opacidade: 1.0,
            vidro: false,
            extras: None,
        }],
        texturas: Vec::new(),
        mm_por_unidade: 1.0,
        unidade_informada: true,
        eixo_para_cima: Eixo::Z,
        avisos: Vec::new(),
        ocorrencias: Vec::new(),
        gerador: None,
        extras: None,
    };
    let cena = montar(bruta, &Opcoes::default()).unwrap();
    let partes = partes_da_importada(&cena);
    let cor = partes[0].malha.cores[0];
    assert_eq!(cor[3], 255);
    for canal in &cor[..3] {
        assert!((i32::from(*canal) - 128).abs() <= 1, "canal {canal}");
    }
}

// ---- Vãos nas paredes (3D): a parede é a caixa menos os vãos das aberturas.

/// Área, em mm², de um triângulo no mundo.
fn area_do_triangulo(p: [V3; 3]) -> f64 {
    let c = cruz(subtrair(p[1], p[0]), subtrair(p[2], p[0]));
    0.5 * (c[0] * c[0] + c[1] * c[1] + c[2] * c[2]).sqrt()
}

fn centroide(p: [V3; 3]) -> V3 {
    [
        (p[0][0] + p[1][0] + p[2][0]) / 3.0,
        (p[0][1] + p[1][1] + p[2][1]) / 3.0,
        (p[0][2] + p[1][2] + p[2][2]) / 3.0,
    ]
}

/// Os triângulos de uma face larga da parede, pela normal no mundo: `sinal` = -1.0 é a de trás (y = 0,
/// normal -n) e 1.0 a da frente (y = espessura). Na parede de `projeto_com_parede_e_aberturas` (eixo
/// em +x), a espessura é o eixo y.
fn triangulos_da_face(malha: &MalhaMundo, sinal: f64) -> Vec<[V3; 3]> {
    (0..malha.triangulos.len())
        .filter(|i| malha.normal_do_triangulo(*i)[1] * sinal > 0.5)
        .map(|i| malha.vertices_do_triangulo(i))
        .collect()
}

/// Projeto com uma parede de `comprimento` x `altura` (espessura 150, eixo no início, da origem
/// para +x, sem material) e as aberturas `(tipo, posição, largura, altura, peitoril)` nela.
fn projeto_com_parede_e_aberturas(
    comprimento: f64,
    altura: f64,
    aberturas: &[(modelo::TipoAbertura, f64, f64, f64, f64)],
) -> (Projeto, Id<Parede>) {
    let mut projeto = Projeto::novo("paredes com vãos");
    let (parede, _) = projeto
        .transacao("parede com vãos", |tx| {
            let ambiente = tx.inserir(modelo::Ambiente {
                codigo: 1,
                nome: "Sala".into(),
                pe_direito: altura,
                ordem: 1,
                nivel: None,
                etiquetas: vec![],
            });
            let parede = tx.inserir(modelo::Parede {
                ambiente,
                nivel: None,
                inicio: PontoPlanta { x: 0.0, y: 0.0 },
                fim: PontoPlanta {
                    x: comprimento,
                    y: 0.0,
                },
                espessura: 150.0,
                altura,
                lado_referencia: LadoReferencia::Esquerdo,
                fase: modelo::Fase::Existente,
                etiquetas: vec![],
                material_face_esquerda: None,
                material_face_direita: None,
            });
            for &(tipo, posicao, largura, alt, peitoril) in aberturas {
                tx.inserir(modelo::Abertura {
                    parede,
                    tipo,
                    posicao,
                    largura,
                    altura: alt,
                    peitoril,
                    sentido: None,
                    detalhe: None,
                    fase: modelo::Fase::Existente,
                    etiquetas: vec![],
                });
            }
            Ok(parede)
        })
        .expect("transacao");
    (projeto, parede)
}

fn objeto_da_parede(cena: &CenaVista, parede: Id<Parede>) -> &ObjetoVista {
    cena.objetos
        .iter()
        .find(|o| o.referencia == ReferenciaObjeto::Parede { parede })
        .expect("parede na cena 3D")
}

/// PR 8: a porta e a janela de cada abertura são uma esquadria 3D no vão; o vão sem folha não tem.
#[test]
fn esquadria_so_para_porta_e_janela_e_nao_para_o_vao() {
    let (projeto, _parede) = projeto_com_parede_e_aberturas(
        4000.0,
        2700.0,
        &[
            (modelo::TipoAbertura::Porta, 500.0, 800.0, 2100.0, 0.0),
            (modelo::TipoAbertura::Janela, 1600.0, 1200.0, 1200.0, 1000.0),
            (modelo::TipoAbertura::Vao, 3000.0, 600.0, 2700.0, 0.0),
        ],
    );
    let cena = CenaVista::montar(&projeto, &CenasImportadas::new());
    let esquadrias: Vec<&ObjetoVista> = cena
        .objetos
        .iter()
        .filter(|o| matches!(o.referencia, ReferenciaObjeto::Abertura { .. }))
        .collect();
    assert_eq!(esquadrias.len(), 2, "porta e janela, não o vão");
    for o in esquadrias {
        assert!(!o.malha.triangulos.is_empty());
        assert!(fechada(&o.malha), "a esquadria é malha fechada");
    }
}

/// A esquadria fica dentro da caixa da parede: a caixa da obra (colisão, encaixe, enquadramento) não
/// muda por causa dela.
#[test]
fn esquadria_fica_dentro_da_caixa_da_parede() {
    let (projeto, parede) = projeto_com_parede_e_aberturas(
        4000.0,
        2700.0,
        &[
            (modelo::TipoAbertura::Porta, 500.0, 800.0, 2100.0, 0.0),
            (modelo::TipoAbertura::Janela, 1600.0, 1200.0, 1200.0, 1000.0),
        ],
    );
    let cena = CenaVista::montar(&projeto, &CenasImportadas::new());
    let caixa_da_parede = objeto_da_parede(&cena, parede).caixa;
    let tol = 1e-6;
    for o in cena
        .objetos
        .iter()
        .filter(|o| matches!(o.referencia, ReferenciaObjeto::Abertura { .. }))
    {
        for p in &o.malha.posicoes {
            for k in 0..3 {
                assert!(
                    p[k] >= caixa_da_parede.min[k] - tol && p[k] <= caixa_da_parede.max[k] + tol,
                    "vértice {p:?} fora da caixa da parede no eixo {k}"
                );
            }
        }
    }
}

/// PR 8: clicar na esquadria é clicar na abertura (a referência que a seleção usa), e a fase dela é a
/// da abertura, como a da parede é a da parede.
#[test]
fn esquadria_referencia_a_abertura_e_segue_a_fase_dela() {
    let (projeto, _parede) = projeto_com_parede_e_aberturas(
        4000.0,
        2700.0,
        &[(modelo::TipoAbertura::Porta, 500.0, 800.0, 2100.0, 0.0)],
    );
    let cena = CenaVista::montar(&projeto, &CenasImportadas::new());
    let (id_ab, ab) = projeto.aberturas().iter().next().expect("uma abertura");
    assert!(
        cena.objetos
            .iter()
            .any(|o| o.referencia == ReferenciaObjeto::Abertura { abertura: id_ab }),
        "a esquadria aponta para a abertura dela"
    );
    assert_eq!(
        crate::reforma::fase_do_objeto(&projeto, &ReferenciaObjeto::Abertura { abertura: id_ab }),
        Some(ab.fase)
    );
}

/// M5 (revisão do PR 8): a esquadria sai com o nome do tipo ("Porta" ou "Janela") e com as medidas dela
/// (largura, espessura da parede e altura), para o JSON da IA.
#[test]
fn esquadria_leva_o_nome_do_tipo_e_as_medidas_proprias() {
    let (projeto, _parede) = projeto_com_parede_e_aberturas(
        4000.0,
        2700.0,
        &[
            (modelo::TipoAbertura::Porta, 500.0, 800.0, 2100.0, 0.0),
            (modelo::TipoAbertura::Janela, 1600.0, 1200.0, 1200.0, 1000.0),
        ],
    );
    let cena = CenaVista::montar(&projeto, &CenasImportadas::new());
    let de = |tipo: modelo::TipoAbertura| {
        let (id_ab, _) = projeto
            .aberturas()
            .iter()
            .find(|(_, a)| a.tipo == tipo)
            .expect("a abertura");
        cena.objetos
            .iter()
            .find(|o| o.referencia == ReferenciaObjeto::Abertura { abertura: id_ab })
            .expect("a esquadria")
            .clone()
    };
    let porta = de(modelo::TipoAbertura::Porta);
    assert_eq!(porta.nome, "Porta");
    assert_eq!(porta.dimensoes_mm, Some([800.0, 150.0, 2100.0]));
    let janela = de(modelo::TipoAbertura::Janela);
    assert_eq!(janela.nome, "Janela");
    assert_eq!(janela.dimensoes_mm, Some([1200.0, 150.0, 1200.0]));
}

/// M8 (revisão do PR 8): projeto sem aberturas tem a mesma cena de antes: só a parede, sem esquadria, e
/// a malha dela é a caixa de 12 triângulos (a montagem das esquadrias não mexe nela).
#[test]
fn projeto_sem_aberturas_tem_so_a_parede_com_a_malha_de_antes() {
    let (projeto, parede) = projeto_com_parede_e_aberturas(4000.0, 2700.0, &[]);
    let cena = CenaVista::montar(&projeto, &CenasImportadas::new());
    assert_eq!(cena.objetos.len(), 1, "só a parede");
    assert!(
        !cena
            .objetos
            .iter()
            .any(|o| matches!(o.referencia, ReferenciaObjeto::Abertura { .. })),
        "nenhuma esquadria sem abertura"
    );
    let obj = objeto_da_parede(&cena, parede);
    assert_eq!(obj.malha.triangulos.len(), 12, "parede sem vão é uma caixa");
    assert!(fechada(&obj.malha));
    let outra = CenaVista::montar(&projeto, &CenasImportadas::new());
    assert_eq!(
        outra.objetos[0].malha, obj.malha,
        "a montagem é a mesma nas duas vezes"
    );
}

/// M3 (revisão do PR 8): a malha do corte 2D não leva as dobradiças, as maçanetas e os pinos da porta; a
/// 3D leva. A janela, sem ferragem, sai igual.
#[test]
fn malha_do_corte_da_porta_nao_leva_ferragem_e_a_janela_sai_igual() {
    let (projeto, _parede) = projeto_com_parede_e_aberturas(
        4000.0,
        2700.0,
        &[
            (modelo::TipoAbertura::Porta, 500.0, 800.0, 2100.0, 0.0),
            (modelo::TipoAbertura::Janela, 1600.0, 1200.0, 1200.0, 1000.0),
        ],
    );
    let cena = CenaVista::montar(&projeto, &CenasImportadas::new());
    let esquadria_de = |tipo: modelo::TipoAbertura| {
        let (id_ab, _) = projeto
            .aberturas()
            .iter()
            .find(|(_, a)| a.tipo == tipo)
            .expect("a abertura");
        cena.objetos
            .iter()
            .find(|o| o.referencia == ReferenciaObjeto::Abertura { abertura: id_ab })
            .expect("a esquadria")
    };
    let metal = Aparencia::opaca("Metal", COR_METAL, 0.35, 1.0);
    let id_metal = cena
        .aparencias
        .iter()
        .position(|a| *a == metal)
        .map(|i| i as IdAparencia + 1)
        .expect("a porta tem ferragem na 3D");
    let porta = esquadria_de(modelo::TipoAbertura::Porta);
    assert!(
        porta.malha.aparencias.contains(&id_metal),
        "a 3D leva a ferragem"
    );
    let corte = cena.malha_do_corte(porta);
    assert!(corte.triangulos.len() < porta.malha.triangulos.len());
    assert!(corte.aparencias.iter().all(|a| *a != id_metal));
    let janela = esquadria_de(modelo::TipoAbertura::Janela);
    assert_eq!(
        cena.malha_do_corte(janela).triangulos.len(),
        janela.malha.triangulos.len(),
        "a janela não tem ferragem: sai igual"
    );
}

/// M1 (revisão do PR 8): a porta que passa da parede por fração de milímetro ganha a esquadria, no vão
/// que a parede recorta (sem buraco e sem perder a esquadria por tolerância própria).
#[test]
fn esquadria_de_porta_que_passa_fracao_de_milimetro_da_parede_existe_e_fica_no_vao() {
    let (projeto, _parede) = projeto_com_parede_e_aberturas(
        4000.0,
        2700.0,
        &[(modelo::TipoAbertura::Porta, 3200.3, 800.0, 2100.0, 0.0)],
    );
    let cena = CenaVista::montar(&projeto, &CenasImportadas::new());
    let (id_ab, _) = projeto.aberturas().iter().next().expect("a porta");
    let esquadria = cena
        .objetos
        .iter()
        .find(|o| o.referencia == ReferenciaObjeto::Abertura { abertura: id_ab })
        .expect("a porta de 0,3 mm a mais ainda tem esquadria");
    for &i in esquadria.malha.triangulos.iter().flatten() {
        let x = esquadria.malha.posicoes[i as usize][0];
        assert!(
            (3200.3 - 1e-6..=4000.0 + 1e-6).contains(&x),
            "a esquadria sai do vão que a parede recortou: x={x}"
        );
    }
}

/// Na parede de `comprimento` x `altura`, o mundo tem x = posição ao longo do eixo e z = altura.
/// Um centro de triângulo dentro do vão (aberto nos dois lados) não pode existir.
fn sem_triangulo_dentro(faces: &[[V3; 3]], x0: f64, x1: f64, z0: f64, z1: f64) {
    for tri in faces {
        let c = centroide(*tri);
        assert!(
            !(c[0] > x0 && c[0] < x1 && c[2] > z0 && c[2] < z1),
            "triângulo no vão: centro {c:?}"
        );
    }
}

/// Soma das áreas dos triângulos cujo centro cai no retângulo aberto `(x0, x1) x (z0, z1)`.
fn area_no_retangulo(faces: &[[V3; 3]], x0: f64, x1: f64, z0: f64, z1: f64) -> f64 {
    faces
        .iter()
        .filter(|tri| {
            let c = centroide(**tri);
            c[0] > x0 && c[0] < x1 && c[2] > z0 && c[2] < z1
        })
        .map(|tri| area_do_triangulo(*tri))
        .sum()
}

#[test]
fn porta_tira_a_area_do_vao_das_duas_faces_da_parede() {
    let (projeto, parede) = projeto_com_parede_e_aberturas(
        4000.0,
        2700.0,
        &[(modelo::TipoAbertura::Porta, 1000.0, 800.0, 2100.0, 0.0)],
    );
    let cena = CenaVista::montar(&projeto, &CenasImportadas::new());
    let obj = objeto_da_parede(&cena, parede);
    assert!(
        fechada(&obj.malha),
        "a casca da porta tem aresta que não fecha"
    );
    let esperada = 4000.0 * 2700.0 - 800.0 * 2100.0;
    for sinal in [-1.0, 1.0] {
        let faces = triangulos_da_face(&obj.malha, sinal);
        let area: f64 = faces.iter().map(|t| area_do_triangulo(*t)).sum();
        assert!(
            (area - esperada).abs() < 1e-3,
            "face {sinal}: {area} != {esperada}"
        );
        sem_triangulo_dentro(&faces, 1000.0, 1800.0, 0.0, 2100.0);
    }
}

#[test]
fn janela_com_peitoril_deixa_peitoril_e_verga_e_o_vao_vazio() {
    let (projeto, parede) = projeto_com_parede_e_aberturas(
        4000.0,
        2700.0,
        &[(modelo::TipoAbertura::Janela, 1000.0, 1200.0, 1200.0, 1000.0)],
    );
    let cena = CenaVista::montar(&projeto, &CenasImportadas::new());
    let obj = objeto_da_parede(&cena, parede);
    assert!(
        fechada(&obj.malha),
        "a casca da janela tem aresta que não fecha"
    );
    for sinal in [-1.0, 1.0] {
        let faces = triangulos_da_face(&obj.malha, sinal);
        let area: f64 = faces.iter().map(|t| area_do_triangulo(*t)).sum();
        assert!((area - (4000.0 * 2700.0 - 1200.0 * 1200.0)).abs() < 1e-3);
        // Peitoril (0 a 1000) e verga (2200 a 2700), só no trecho da janela.
        let peitoril = area_no_retangulo(&faces, 1000.0, 2200.0, 0.0, 1000.0);
        assert!(
            (peitoril - 1200.0 * 1000.0).abs() < 1e-3,
            "peitoril {peitoril}"
        );
        let verga = area_no_retangulo(&faces, 1000.0, 2200.0, 2200.0, 2700.0);
        assert!((verga - 1200.0 * 500.0).abs() < 1e-3, "verga {verga}");
        // O vão em si não tem face.
        sem_triangulo_dentro(&faces, 1000.0, 2200.0, 1000.0, 2200.0);
    }
}

#[test]
fn mudanca_na_planta_aparece_na_cena_seguinte() {
    let (mut projeto, parede) = projeto_com_parede_e_aberturas(4000.0, 2700.0, &[]);
    let antes = CenaVista::montar(&projeto, &CenasImportadas::new());
    let area_cheia: f64 = triangulos_da_face(&objeto_da_parede(&antes, parede).malha, -1.0)
        .iter()
        .map(|t| area_do_triangulo(*t))
        .sum();
    assert!((area_cheia - 4000.0 * 2700.0).abs() < 1e-3);
    // Abertura criada depois, como a planta faz: a cena seguinte já tem o vão.
    projeto
        .transacao("porta", |tx| {
            tx.inserir(modelo::Abertura {
                parede,
                tipo: modelo::TipoAbertura::Porta,
                posicao: 500.0,
                largura: 900.0,
                altura: 2100.0,
                peitoril: 0.0,
                sentido: None,
                detalhe: None,
                fase: modelo::Fase::Existente,
                etiquetas: vec![],
            });
            Ok(())
        })
        .expect("transacao");
    let depois = CenaVista::montar(&projeto, &CenasImportadas::new());
    let faces = triangulos_da_face(&objeto_da_parede(&depois, parede).malha, -1.0);
    let area: f64 = faces.iter().map(|t| area_do_triangulo(*t)).sum();
    assert!((area - (4000.0 * 2700.0 - 900.0 * 2100.0)).abs() < 1e-3);
}

#[test]
fn parede_coberta_por_um_vao_so_nao_tem_triangulos_e_nao_quebra_a_cena() {
    // Um vão que cobre a parede inteira: a parede some da malha, mas o objeto continua na cena
    // (para a seleção de quem o tem) e a montagem não entra em pânico.
    let (projeto, parede) = projeto_com_parede_e_aberturas(
        4000.0,
        2700.0,
        &[(modelo::TipoAbertura::Vao, 0.0, 4000.0, 2700.0, 0.0)],
    );
    let cena = CenaVista::montar(&projeto, &CenasImportadas::new());
    let obj = objeto_da_parede(&cena, parede);
    assert!(obj.malha.triangulos.is_empty());
}

#[test]
fn parede_com_vao_tem_so_a_casca_sem_faces_internas() {
    // Parede 4000 × 2700 (espessura 150), janela 1200 × 1200 com peitoril 1000. A casca: as duas
    // faces largas (c·h − vão, cada), topo e base (c·e, cada), as pontas (e·h, cada) e os requadros
    // (peitoril, verga e as duas jambas: 1200 × 150 cada). Faces internas (o par de costas dentro da
    // parede, que a grade de caixas punha) somariam 2,58 m² a mais.
    let (projeto, parede) = projeto_com_parede_e_aberturas(
        4000.0,
        2700.0,
        &[(modelo::TipoAbertura::Janela, 1000.0, 1200.0, 1200.0, 1000.0)],
    );
    let cena = CenaVista::montar(&projeto, &CenasImportadas::new());
    let malha = &objeto_da_parede(&cena, parede).malha;
    assert!(
        fechada(malha),
        "a casca com janela tem aresta que não fecha"
    );
    let area: f64 = (0..malha.triangulos.len())
        .map(|i| area_do_triangulo(malha.vertices_do_triangulo(i)))
        .sum();
    let esperada = 2.0 * (4000.0 * 2700.0 - 1200.0 * 1200.0)
        + 2.0 * 4000.0 * 150.0
        + 2.0 * 150.0 * 2700.0
        + 4.0 * 1200.0 * 150.0;
    assert!(
        (area - esperada).abs() < 1e-3 * esperada,
        "área {area:.0} mm², esperada {esperada:.0} mm² (a diferença é face interna)"
    );
}

#[test]
fn arestas_do_contorno_nao_atravessam_o_vao() {
    // Nenhum ponto médio de aresta cai dentro de um vão, nem sobre o chão ou o teto que o vão corta
    // (a porta no chão, o vão até o topo, os vãos sobrepostos). Com a grade antiga, a porta tinha
    // quatro arestas no vão: a linha do chão atravessando, e as do contorno de cada vão.
    fn arestas_no_vao(malha: &MalhaMundo, vaos: &[(f64, f64, f64, f64)], altura: f64) -> usize {
        let tol = 1e-3;
        malha
            .arestas
            .iter()
            .filter(|a| {
                let (p, q) = (malha.posicoes[a[0] as usize], malha.posicoes[a[1] as usize]);
                let m = [
                    (p[0] + q[0]) / 2.0,
                    (p[1] + q[1]) / 2.0,
                    (p[2] + q[2]) / 2.0,
                ];
                vaos.iter().any(|&(x0, x1, z0, z1)| {
                    let no_meio = m[0] > x0 + tol && m[0] < x1 - tol;
                    let dentro = no_meio && m[2] > z0 + tol && m[2] < z1 - tol;
                    let chao = no_meio && m[2].abs() < tol && z0 < tol;
                    let teto = no_meio && (m[2] - altura).abs() < tol && z1 > altura - tol;
                    dentro || chao || teto
                })
            })
            .count()
    }
    // (aberturas da parede, retângulos esperados em (x0, x1, z0, z1)).
    type Caso<'a> = (
        &'a [(modelo::TipoAbertura, f64, f64, f64, f64)],
        Vec<(f64, f64, f64, f64)>,
    );
    let casos: [Caso<'_>; 3] = [
        // Porta no chão: 1000..1800 em x, de 0 a 2100.
        (
            &[(modelo::TipoAbertura::Porta, 1000.0, 800.0, 2100.0, 0.0)],
            vec![(1000.0, 1800.0, 0.0, 2100.0)],
        ),
        // Janela até o teto: de 1000 a 1800 em x, de 1000 a 2700 em z.
        (
            &[(modelo::TipoAbertura::Janela, 1000.0, 800.0, 1700.0, 1000.0)],
            vec![(1000.0, 1800.0, 1000.0, 2700.0)],
        ),
        // Duas janelas sobrepostas em x (1000..2200 e 1800..3000).
        (
            &[
                (modelo::TipoAbertura::Janela, 1000.0, 1200.0, 1200.0, 1000.0),
                (modelo::TipoAbertura::Janela, 1800.0, 1200.0, 800.0, 1200.0),
            ],
            vec![
                (1000.0, 2200.0, 1000.0, 2200.0),
                (1800.0, 3000.0, 1200.0, 2000.0),
            ],
        ),
    ];
    for (aberturas, vaos) in casos {
        let (projeto, parede) = projeto_com_parede_e_aberturas(4000.0, 2700.0, aberturas);
        let cena = CenaVista::montar(&projeto, &CenasImportadas::new());
        let malha = &objeto_da_parede(&cena, parede).malha;
        assert!(fechada(malha), "aberturas {aberturas:?}: casca não fecha");
        assert_eq!(
            arestas_no_vao(malha, &vaos, 2700.0),
            0,
            "aberturas {aberturas:?}"
        );
    }
}

#[test]
fn muitos_vaos_numa_parede_longa_geram_triangulos_proporcionais_aos_vaos() {
    // 40 janelas de larguras e alturas diferentes numa parede de 20 m: a casca tem um número de
    // triângulos da ordem do número de vãos (a grade de células dava cerca de 60 mil), e a área é a
    // casca exata (as duas faces largas, topo, base, pontas e os quatro requadros de cada vão).
    let aberturas: Vec<(modelo::TipoAbertura, f64, f64, f64, f64)> = (0..40)
        .map(|i| {
            (
                modelo::TipoAbertura::Janela,
                200.0 + f64::from(i) * 480.0,
                400.0,
                600.0 + f64::from(i % 7) * 100.0,
                300.0 + f64::from(i % 5) * 200.0,
            )
        })
        .collect();
    let (projeto, parede) = projeto_com_parede_e_aberturas(20000.0, 2700.0, &aberturas);
    let cena = CenaVista::montar(&projeto, &CenasImportadas::new());
    let malha = &objeto_da_parede(&cena, parede).malha;
    assert!(fechada(malha), "muitos vãos: casca não fecha");
    let n = malha.triangulos.len();
    assert!(
        n <= 100 * aberturas.len(),
        "{n} triângulos para {} vãos",
        aberturas.len()
    );
    let area: f64 = (0..n)
        .map(|i| area_do_triangulo(malha.vertices_do_triangulo(i)))
        .sum();
    let vaos_area: f64 = aberturas.iter().map(|a| a.2 * a.3).sum();
    let requadros: f64 = aberturas
        .iter()
        .map(|a| 2.0 * a.2 * 150.0 + 2.0 * a.3 * 150.0)
        .sum();
    let esperada = 2.0 * (20000.0 * 2700.0 - vaos_area)
        + 2.0 * 20000.0 * 150.0
        + 2.0 * 150.0 * 2700.0
        + requadros;
    assert!(
        (area - esperada).abs() < 1e-6 * esperada,
        "área {area:.0} esperada {esperada:.0}"
    );
}

#[test]
fn uv_da_face_com_vao_segue_pela_parede_inteira() {
    // O veio é o do eixo da parede: o UV da face y = 0 é (x, z) em mm, em qualquer trecho.
    let (projeto, parede) = projeto_com_parede_e_aberturas(
        4000.0,
        2700.0,
        &[(modelo::TipoAbertura::Janela, 1000.0, 1200.0, 1200.0, 1000.0)],
    );
    let cena = CenaVista::montar(&projeto, &CenasImportadas::new());
    let malha = &objeto_da_parede(&cena, parede).malha;
    assert!(fechada(malha), "uv com vão: casca não fecha");
    let mut conferidos = 0;
    for i in super::parede::faces_da_parede(malha, [0.0, -1.0, 0.0]) {
        let uvs = malha.uvs[i];
        for (k, p) in malha.vertices_do_triangulo(i).iter().enumerate() {
            assert!(
                (f64::from(uvs[k][0]) - p[0]).abs() < 1e-3,
                "u {uvs:?} {p:?}"
            );
            assert!(
                (f64::from(uvs[k][1]) - p[2]).abs() < 1e-3,
                "v {uvs:?} {p:?}"
            );
            conferidos += 1;
        }
    }
    assert!(conferidos > 0);
}

#[test]
fn caixa_p99_de_arquivo_y_para_cima_vira_z_para_cima() {
    // glTF (Y para cima): um abajur de 2 m em pé. No arquivo, a altura está no eixo Y.
    let mut importada = cena_de_dois_corpos(1.0);
    importada.eixo_para_cima = importador::cena::Eixo::Y;
    let no_arquivo = [-250.0, 0.0, -250.0, 250.0, 2000.0, 250.0];
    let na_vista = caixa_p99_no_espaco_da_vista(&importada, no_arquivo);
    assert!((na_vista[2] - 0.0).abs() < 1e-9, "{na_vista:?}");
    assert!((na_vista[5] - 2000.0).abs() < 1e-9, "{na_vista:?}");
    assert!((na_vista[1] + 250.0).abs() < 1e-9 && (na_vista[4] - 250.0).abs() < 1e-9);
    assert!((na_vista[0] + 250.0).abs() < 1e-9 && (na_vista[3] - 250.0).abs() < 1e-9);
    // Com o eixo Z, a caixa fica como está.
    importada.eixo_para_cima = importador::cena::Eixo::Z;
    assert_eq!(
        caixa_p99_no_espaco_da_vista(&importada, no_arquivo),
        no_arquivo
    );
}

#[test]
fn caixa_com_vaos_com_medida_negativa_ou_zero_nao_entra_em_panico() {
    // S7: o `clamp` dos vãos entra em pânico quando o limite fica abaixo do mínimo (comprimento ou
    // espessura negativos). Sem medida positiva não há parede para desenhar: malha vazia.
    let t = modelo::Transformacao::identidade();
    let vaos = [[100.0, 200.0, 0.0, 500.0]];
    let cor = [200, 200, 200, 255];
    for (c, e) in [
        (-100.0, 150.0),
        (1000.0, -150.0),
        (-1.0, -1.0),
        (0.0, 150.0),
        (1000.0, 0.0),
        (f64::NAN, 150.0),
        (1000.0, f64::NAN),
    ] {
        let m = MalhaMundo::caixa_com_vaos_veio(&t, c, 150.0, e, &vaos, cor, EixoLocal::X);
        assert!(
            m.triangulos.is_empty(),
            "c={c} e={e}: {} triângulos",
            m.triangulos.len()
        );
    }
}

#[test]
fn vao_sem_medida_valida_nao_recorta_e_nao_inventa() {
    let (projeto, parede) = projeto_com_parede_e_aberturas(4000.0, 2700.0, &[]);
    let comprimento = 4000.0;
    let altura = projeto.paredes().obter(parede).expect("parede").altura;
    let com = |largura: f64, alt: f64, peitoril: f64| {
        let ab = modelo::Abertura {
            parede,
            tipo: modelo::TipoAbertura::Porta,
            posicao: 500.0,
            largura,
            altura: alt,
            peitoril,
            sentido: None,
            detalhe: None,
            fase: modelo::Fase::Existente,
            etiquetas: vec![],
        };
        recortes_da_parede(comprimento, altura, &[&ab])
    };
    assert!(com(900.0, f64::NAN, 0.0).is_empty());
    assert!(com(900.0, 0.0, 0.0).is_empty());
    assert!(com(0.0, 2100.0, 0.0).is_empty());
    assert!(com(900.0, 2100.0, f64::INFINITY).is_empty());
    // Peitoril acima da parede: não há o que recortar.
    assert!(com(900.0, 2100.0, 2800.0).is_empty());
    // Com medida, o recorte sai, cortado à parede.
    assert_eq!(com(900.0, 2100.0, 0.0), vec![[500.0, 1400.0, 0.0, 2100.0]]);
    assert_eq!(com(900.0, 3000.0, 0.0), vec![[500.0, 1400.0, 0.0, 2700.0]]);
}

#[test]
fn chapa_800_por_600_com_dois_triangulos_que_se_cruzam_e_um_losango_tem_malha_fechada() {
    // Chapa 800 × 600. Triângulo (400,0)(800,0)(800,300) e triângulo (800,100)(800,600)(300,600):
    // as hipotenusas se cruzam em (4800/7, 1500/7), e a parte comum mede 80000/7 mm² (triângulo de
    // base 800/7 e altura 200). Área de cada um: 60 000 e 125 000 mm². Losango de centro (150, 450)
    // e meia diagonal 60 mm: 2 × 60 × 60 = 7 200 mm², longe dos triângulos. Área de cima:
    // 480 000 − (60 000 + 125 000 − 80 000/7) − 7 200 = 299 228,571 mm².
    let recortes = vec![
        (vec![(400.0, 0.0), (800.0, 0.0), (800.0, 300.0)], false),
        (vec![(800.0, 100.0), (800.0, 600.0), (300.0, 600.0)], false),
        (
            vec![
                (150.0, 390.0),
                (210.0, 450.0),
                (150.0, 510.0),
                (90.0, 450.0),
            ],
            false,
        ),
    ];
    let projeto = projeto_com_chanfros(800.0, 600.0, &recortes, false);
    let cena = CenaVista::montar(&projeto, &CenasImportadas::new());
    assert_eq!(cena.objetos.len(), 1);
    let m = &cena.objetos[0].malha;
    assert!(fechada(m));
    assert!(todo_vertice_usado(m));
    let esperada = 480_000.0 - (60_000.0 + 125_000.0 - 80_000.0 / 7.0) - 7_200.0;
    assert!((area_de_cima(m) - esperada).abs() <= esperada * 1e-4);
}

#[test]
fn quina_do_chanfro_na_montagem_mostra_as_cinco_quinas_da_chapa_sem_contorno_livre() {
    // Chapa de 800 x 600 com um chanfro no canto (0, 0), de 600 x 100 mm. O contorno tem cinco
    // vértices, e a chapa sem contorno livre mostra todas as quinas. A hipotenusa gira 9,46 graus
    // numa ponta, abaixo do limite das quinas; por isso só a conta da montagem (`tem_contorno_livre`)
    // deixa as cinco arestas verticais.
    let projeto = projeto_com_chanfros(
        800.0,
        600.0,
        &[(vec![(0.0, 0.0), (600.0, 0.0), (0.0, 100.0)], false)],
        false,
    );
    let cena = CenaVista::montar(&projeto, &CenasImportadas::new());
    assert_eq!(cena.objetos.len(), 1);
    assert_eq!(arestas_verticais(&cena.objetos[0].malha), 5);
}

/// Uma textura gerada de teste; a semente distingue uma da outra.
fn textura_de_teste(semente: usize) -> TexturaCena {
    TexturaCena::gerada(PadraoMaterial::Concreto {
        cor: [100; 3],
        semente: semente as _,
    })
}

/// Uma aparência opaca de teste que cita a textura `textura` (posição na lista de texturas).
fn aparencia_com_textura(nome: &str, textura: Option<u32>) -> Aparencia {
    Aparencia {
        textura_cor: textura,
        ..Aparencia::opaca(nome, [200, 200, 200], 0.5, 0.0)
    }
}

#[test]
fn sem_texturas_soltas_tira_a_do_meio_que_ninguem_usa() {
    let mut c = cena_de_tres_caixas();
    c.texturas = vec![
        textura_de_teste(1),
        textura_de_teste(2),
        textura_de_teste(3),
    ];
    let a1 = c.adicionar_aparencia(aparencia_com_textura("um", Some(0)));
    let a2 = c.adicionar_aparencia(aparencia_com_textura("solta", Some(1)));
    let a3 = c.adicionar_aparencia(aparencia_com_textura("tres", Some(2)));
    assert_eq!((a1, a2, a3), (1, 2, 3), "ids de aparência na ordem");
    let n0 = c.objetos[0].malha.triangulos.len();
    let n2 = c.objetos[2].malha.triangulos.len();
    c.objetos[0].malha.aparencias = vec![a1; n0];
    c.objetos[2].malha.aparencias = vec![a3; n2];

    let limpa = c.sem_texturas_soltas();

    assert_eq!(limpa.texturas.len(), 2, "sobram duas texturas");
    assert_eq!(limpa.texturas[0].fonte, textura_de_teste(1).fonte);
    assert_eq!(limpa.texturas[1].fonte, textura_de_teste(3).fonte);
    assert_eq!(
        limpa.aparencias.len(),
        3,
        "a lista de aparências mantém o tamanho"
    );
    assert_eq!(limpa.aparencias[0].textura_cor, Some(0));
    assert_eq!(
        limpa.aparencias[1].textura_cor, None,
        "aparência sem uso perde a textura"
    );
    assert_eq!(
        limpa.aparencias[2].textura_cor,
        Some(1),
        "a 3ª aponta para a nova posição 1"
    );
    assert_eq!(
        limpa.objetos[2].malha.aparencias,
        vec![a3; n2],
        "os ids das malhas não mudam"
    );
}

#[test]
fn textura_usada_so_por_malha_base_fica() {
    let mut c = CenaVista::vazia();
    c.texturas = vec![textura_de_teste(1), textura_de_teste(2)];
    let a_da_base = c.adicionar_aparencia(aparencia_com_textura("base", Some(0)));
    let _solta = c.adicionar_aparencia(aparencia_com_textura("solta", Some(1)));
    let mut base = MalhaMundo::caixa_orientada(
        &Transformacao::identidade(),
        10.0,
        10.0,
        10.0,
        [1, 2, 3, 255],
    );
    base.aparencias = vec![a_da_base; base.triangulos.len()];
    c.malhas_base.push(base);
    c.adicionar(
        ReferenciaObjeto::Decoracao {
            malha: Id::de_uuid(modelo::Uuid::from_u128(9)),
        },
        "copia".to_owned(),
        MalhaMundo::caixa_orientada(
            &Transformacao::identidade(),
            10.0,
            10.0,
            10.0,
            [1, 2, 3, 255],
        ),
    );
    if let Some(objeto) = c.objetos.last_mut() {
        objeto.instancia = Some(InstanciaDeMalha {
            base: 0,
            transformacao: Transformacao::identidade(),
        });
    }

    let limpa = c.sem_texturas_soltas();

    assert_eq!(
        limpa.texturas.len(),
        1,
        "a textura da malha-base fica, a solta sai"
    );
    assert_eq!(limpa.texturas[0].fonte, textura_de_teste(1).fonte);
    assert_eq!(limpa.aparencias[0].textura_cor, Some(0));
    assert_eq!(limpa.aparencias[1].textura_cor, None);
}

#[test]
fn sem_textura_solta_a_cena_sai_igual() {
    let mut c = cena_de_tres_caixas();
    c.texturas = vec![textura_de_teste(1)];
    let a = c.adicionar_aparencia(aparencia_com_textura("um", Some(0)));
    let n0 = c.objetos[0].malha.triangulos.len();
    c.objetos[0].malha.aparencias = vec![a; n0];
    assert_eq!(c.clone().sem_texturas_soltas(), c);
}

#[test]
fn sem_texturas_soltas_cena_vazia_e_id_fora_da_tabela() {
    let mut vazia = CenaVista::vazia();
    vazia.texturas = vec![textura_de_teste(1)];
    assert!(vazia.sem_texturas_soltas().texturas.is_empty());

    let mut c = cena_de_tres_caixas();
    c.texturas = vec![textura_de_teste(1)];
    let n0 = c.objetos[0].malha.triangulos.len();
    c.objetos[0].malha.aparencias = vec![99; n0];
    let limpa = c.sem_texturas_soltas();
    assert!(
        limpa.texturas.is_empty(),
        "id maior que a tabela é ignorado, sem pânico"
    );
}
