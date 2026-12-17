//! Tampa do corte (R2 do PR 145): o interior cortado sai como hachura sólida, uma por região, e os traços de trás
//! que caem sob ela saem do desenho. As coordenadas são em mm do projeto; o plano horizontal fica abaixo da cota
//! dele, como na planta.

use modelo::{Entidade2D, Forma2D, Hachura};
use vista_corte::{
    CAMADA_CORTADO, CAMADA_OCULTA, CAMADA_TAMPA, CAMADA_VISTA, MalhaCorte, OpcoesCorte, Plano,
    VistaDeCorte, gerar_vista_corte,
};

/// Uma caixa alinhada aos eixos (triângulos e arestas como na vista 3D).
fn caixa(x0: f64, x1: f64, y0: f64, y1: f64, z0: f64, z1: f64) -> MalhaCorte {
    MalhaCorte {
        posicoes: vec![
            [x0, y0, z0],
            [x1, y0, z0],
            [x1, y1, z0],
            [x0, y1, z0],
            [x0, y0, z1],
            [x1, y0, z1],
            [x1, y1, z1],
            [x0, y1, z1],
        ],
        triangulos: vec![
            [0, 2, 1],
            [0, 3, 2],
            [4, 5, 6],
            [4, 6, 7],
            [0, 1, 5],
            [0, 5, 4],
            [3, 7, 6],
            [3, 6, 2],
            [0, 4, 7],
            [0, 7, 3],
            [1, 2, 6],
            [1, 6, 5],
        ],
        arestas: vec![
            [0, 1],
            [1, 2],
            [2, 3],
            [3, 0],
            [4, 5],
            [5, 6],
            [6, 7],
            [7, 4],
            [0, 4],
            [1, 5],
            [2, 6],
            [3, 7],
        ],
    }
}

/// A mesma caixa girada em torno de Z (ângulo em radianos): as faces deixam de ser alinhadas aos eixos.
fn caixa_girada(x0: f64, x1: f64, y0: f64, y1: f64, z0: f64, z1: f64, angulo: f64) -> MalhaCorte {
    let mut m = caixa(x0, x1, y0, y1, z0, z1);
    let (cx, cy) = ((x0 + x1) / 2.0, (y0 + y1) / 2.0);
    let (seno, cosseno) = angulo.sin_cos();
    for p in &mut m.posicoes {
        let (dx, dy) = (p[0] - cx, p[1] - cy);
        p[0] = cx + dx * cosseno - dy * seno;
        p[1] = cy + dx * seno + dy * cosseno;
    }
    m
}

/// Um tubo retangular (paredes e um anel no topo, que liga o de fora ao de dentro: é uma peça só).
/// De fora 1000 x 500 mm, de dentro 600 x 300 mm (200 a 800 em x, 100 a 400 em y), altura 600 mm.
fn tubo() -> MalhaCorte {
    let h = 600.0;
    let fora = [(0.0, 0.0), (1000.0, 0.0), (1000.0, 500.0), (0.0, 500.0)];
    let dentro = [
        (200.0, 100.0),
        (800.0, 100.0),
        (800.0, 400.0),
        (200.0, 400.0),
    ];
    let mut posicoes = Vec::new();
    for (x, y) in fora {
        posicoes.push([x, y, 0.0]);
    }
    for (x, y) in fora {
        posicoes.push([x, y, h]);
    }
    for (x, y) in dentro {
        posicoes.push([x, y, 0.0]);
    }
    for (x, y) in dentro {
        posicoes.push([x, y, h]);
    }
    // Índices: fora embaixo 0..4, fora em cima 4..8, dentro embaixo 8..12, dentro em cima 12..16.
    let mut triangulos: Vec<[u32; 3]> = Vec::new();
    for i in 0..4u32 {
        let j = (i + 1) % 4;
        for base in [0u32, 8u32] {
            triangulos.push([base + i, base + j, base + 4 + j]);
            triangulos.push([base + i, base + 4 + j, base + 4 + i]);
        }
        triangulos.push([4 + i, 4 + j, 12 + j]);
        triangulos.push([4 + i, 12 + j, 12 + i]);
    }
    // Arestas de contorno: as duas bordas (fora e dentro) em cima e embaixo, e as quinas.
    let mut arestas: Vec<[u32; 2]> = Vec::new();
    for base in [0u32, 8u32] {
        for i in 0..4u32 {
            let j = (i + 1) % 4;
            arestas.push([base + i, base + j]);
            arestas.push([base + 4 + i, base + 4 + j]);
            arestas.push([base + i, base + 4 + i]);
        }
    }
    MalhaCorte {
        posicoes,
        triangulos,
        arestas,
    }
}

fn plano(altura: f64) -> Plano {
    Plano::horizontal(altura).expect("plano horizontal")
}

fn gerar(malhas: &[MalhaCorte], altura: f64) -> VistaDeCorte {
    gerar_vista_corte(malhas, &plano(altura), &OpcoesCorte::default()).expect("vista do corte")
}

/// Todas as hachuras da vista.
fn hachuras(v: &VistaDeCorte) -> Vec<&Hachura> {
    v.vista
        .documento
        .modelo
        .iter()
        .filter_map(|e: &Entidade2D| match &e.forma {
            Forma2D::Hachura(h) => Some(h),
            _ => None,
        })
        .collect()
}

/// Área (mm²) de um contorno de hachura, pela fórmula de Gauss (sempre positiva). Conta a partir do primeiro vértice,
/// para o produto de coordenadas grandes (UTM) não perder precisão.
fn area(h: &Hachura, i: usize) -> f64 {
    let v = &h.contornos[i].vertices;
    let n = v.len();
    let o = v[0];
    let mut soma = 0.0;
    for k in 0..n {
        let (a, b) = (v[k], v[(k + 1) % n]);
        let (ax, ay, bx, by) = (a.x - o.x, a.y - o.y, b.x - o.x, b.y - o.y);
        soma += ax * by - bx * ay;
    }
    (soma / 2.0).abs()
}

fn perto(a: f64, b: f64) -> bool {
    (a - b).abs() <= 1e-3 * b.abs().max(1.0)
}

#[test]
fn caixa_cortada_ao_meio_tem_uma_tampa_sem_furo() {
    let v = gerar(&[caixa(0.0, 1000.0, 0.0, 500.0, 0.0, 600.0)], 300.0);
    let hs = hachuras(&v);
    assert_eq!(hs.len(), 1, "uma peça cortada, uma tampa");
    let h = hs[0];
    assert!(h.solida, "a tampa é sólida");
    assert_eq!(h.contornos.len(), 1, "sem furo");
    assert!(perto(area(h, 0), 500_000.0), "área {}", area(h, 0));
}

#[test]
fn tubo_cortado_tem_laco_de_fora_e_furo() {
    let v = gerar(&[tubo()], 300.0);
    let hs = hachuras(&v);
    assert_eq!(hs.len(), 1, "uma peça, uma tampa com furo");
    let h = hs[0];
    assert_eq!(h.contornos.len(), 2, "contorno de fora e furo");
    let de_fora: Vec<usize> = (0..2).filter(|&i| h.contornos[i].flags == 3).collect();
    assert_eq!(de_fora.len(), 1, "exatamente um contorno é o de fora");
    let fora = de_fora[0];
    let furo = 1 - fora;
    assert!(perto(area(h, fora), 500_000.0), "fora {}", area(h, fora));
    assert!(perto(area(h, furo), 180_000.0), "furo {}", area(h, furo));
}

#[test]
fn peca_que_so_encosta_no_plano_nao_gera_tampa() {
    // Caixa acima do plano, com a base exatamente na cota dele: toca, não corta.
    let v = gerar(&[caixa(0.0, 1000.0, 0.0, 500.0, 300.0, 600.0)], 300.0);
    assert!(
        hachuras(&v).is_empty(),
        "sem tampa para peça que só toca o plano"
    );
}

#[test]
fn plano_longe_das_pecas_nao_gera_tampa() {
    let v = gerar(&[caixa(0.0, 1000.0, 0.0, 500.0, 400.0, 600.0)], 100.0);
    assert!(hachuras(&v).is_empty());
}

#[test]
fn pecas_separadas_que_se_sobrepoem_ficam_cada_uma_com_sua_tampa() {
    // Dois sólidos que se cruzam (sem vértice comum): a sobreposição não pode apagar a tampa de nenhum dos dois.
    let v = gerar(
        &[
            caixa(0.0, 1000.0, 0.0, 500.0, 0.0, 600.0),
            caixa(800.0, 1200.0, 100.0, 400.0, 0.0, 600.0),
        ],
        300.0,
    );
    let hs = hachuras(&v);
    assert_eq!(hs.len(), 2, "uma tampa por peça");
    for h in hs {
        assert_eq!(h.contornos.len(), 1, "sem furo por sobreposição");
    }
}

#[test]
fn movel_tipico_tem_tampa_em_cada_peca_cortada() {
    // Duas laterais, um fundo e uma base; o plano corta laterais e fundo, e a base fica abaixo do plano.
    let laterais = [
        caixa(0.0, 18.0, 0.0, 500.0, 0.0, 720.0),
        caixa(582.0, 600.0, 0.0, 500.0, 0.0, 720.0),
    ];
    let fundo = caixa(18.0, 582.0, 490.0, 508.0, 0.0, 720.0);
    let base = caixa(18.0, 582.0, 0.0, 490.0, 0.0, 18.0);
    let mut pecas = laterais.to_vec();
    pecas.push(fundo);
    pecas.push(base);
    let v = gerar(&pecas, 400.0);
    assert_eq!(hachuras(&v).len(), 3, "laterais e fundo cortados, base não");
}

#[test]
fn coordenadas_longe_da_origem_mantem_a_area() {
    // Em UTM (milhões de metros) a área tem de continuar a mesma: o cálculo roda em torno da cena. A caixa é girada,
    // porque a alinhada aos eixos não exercita a precisão do corte inclinado.
    let (dx, dy) = (7.4e9, 3.2e9);
    let v = gerar(
        &[caixa_girada(
            dx,
            dx + 1000.0,
            dy,
            dy + 500.0,
            0.0,
            600.0,
            0.7,
        )],
        300.0,
    );
    let hs = hachuras(&v);
    assert_eq!(hs.len(), 1, "a tampa da caixa girada sai em UTM");
    assert!(perto(area(hs[0], 0), 500_000.0), "área {}", area(hs[0], 0));
}

#[test]
fn caixa_girada_na_origem_tem_a_mesma_area() {
    let v = gerar(
        &[caixa_girada(0.0, 1000.0, 0.0, 500.0, 0.0, 600.0, 0.7)],
        300.0,
    );
    let hs = hachuras(&v);
    assert_eq!(hs.len(), 1);
    assert!(perto(area(hs[0], 0), 500_000.0), "área {}", area(hs[0], 0));
}

#[test]
fn ordem_de_desenho_e_ocultas_visiveis_tampa_cortado() {
    // A ordem tem de ser esta: senão a tampa tapa o contorno, ou fica por baixo das linhas de trás.
    let opcoes = OpcoesCorte {
        beyond: true,
        ..OpcoesCorte::default()
    };
    let v = gerar_vista_corte(
        &[tubo(), caixa(300.0, 500.0, 150.0, 250.0, 0.0, 100.0)],
        &plano(300.0),
        &opcoes,
    )
    .expect("vista");
    let posto = |camada: &str| match camada {
        CAMADA_OCULTA | CAMADA_VISTA => 0,
        CAMADA_TAMPA => 1,
        CAMADA_CORTADO => 2,
        _ => 9,
    };
    let postos: Vec<u8> = v
        .vista
        .documento
        .modelo
        .iter()
        .map(|e| posto(&e.comuns.camada))
        .collect();
    assert!(postos.contains(&1), "há tampa");
    assert!(
        postos.windows(2).all(|w| w[0] <= w[1]),
        "fora de ordem: {postos:?}"
    );
}

#[test]
fn linhas_de_tras_sob_a_tampa_somem_do_desenho() {
    // Uma peça baixa (0 a 100 mm) dentro da área cortada da caixa alta: as arestas dela caem sobre a tampa.
    let v = gerar(
        &[
            caixa(0.0, 1000.0, 0.0, 500.0, 0.0, 600.0),
            caixa(300.0, 500.0, 150.0, 250.0, 0.0, 100.0),
        ],
        300.0,
    );
    let dentro = |p: f64, q: f64| p > 10.0 && p < 990.0 && q > 10.0 && q < 490.0;
    for e in &v.vista.documento.modelo {
        if e.comuns.camada != CAMADA_VISTA {
            continue;
        }
        if let Forma2D::Linha(l) = &e.forma {
            assert!(
                !(dentro(l.inicio.x, l.inicio.y) && dentro(l.fim.x, l.fim.y)),
                "traço de trás dentro da tampa: ({}, {}) - ({}, {})",
                l.inicio.x,
                l.inicio.y,
                l.fim.x,
                l.fim.y
            );
        }
    }
}

#[test]
fn teto_de_entidades_guarda_o_contorno_antes_da_tampa() {
    // Com o teto exato para o contorno, não sobra espaço para a tampa: o contorno inteiro fica.
    let malhas = [caixa(0.0, 1000.0, 0.0, 500.0, 0.0, 600.0)];
    let cheia = gerar(&malhas, 300.0);
    let n_cortado = cheia
        .vista
        .documento
        .modelo
        .iter()
        .filter(|e| e.comuns.camada == CAMADA_CORTADO)
        .count();
    let mut opcoes = OpcoesCorte {
        max_entidades: n_cortado,
        ..OpcoesCorte::default()
    };
    let so_contorno = gerar_vista_corte(&malhas, &plano(300.0), &opcoes).expect("vista");
    assert_eq!(hachuras(&so_contorno).len(), 0, "sem espaço, sem tampa");
    let n_cortado_sem_tampa = so_contorno
        .vista
        .documento
        .modelo
        .iter()
        .filter(|e| e.comuns.camada == CAMADA_CORTADO)
        .count();
    assert_eq!(n_cortado_sem_tampa, n_cortado, "o contorno inteiro fica");
    opcoes.max_entidades = n_cortado + 1;
    let com_tampa = gerar_vista_corte(&malhas, &plano(300.0), &opcoes).expect("vista");
    assert_eq!(
        hachuras(&com_tampa).len(),
        1,
        "um lugar a mais, a tampa entra"
    );
}

#[test]
fn tampa_vai_ao_dxf_e_volta_como_hachura() {
    // A tampa tem de sair no DXF (HATCH) e ler de volta: é o que o usuário leva para outro programa.
    let v = gerar(
        &[
            caixa(0.0, 1000.0, 0.0, 500.0, 0.0, 600.0),
            caixa(800.0, 1200.0, 100.0, 400.0, 0.0, 600.0),
        ],
        300.0,
    );
    let gravacao = cad2d::vistas::para_dxf(&v.vista).expect("gravar o DXF da vista");
    let lido = cad2d::ler_dxf(&gravacao.bytes).expect("ler o DXF gravado");
    let hatches = lido
        .documento
        .modelo
        .iter()
        .filter(|e| matches!(e.forma, Forma2D::Hachura(_)))
        .count();
    assert_eq!(hatches, 2, "uma tampa por peça cortada, também no DXF");
}
