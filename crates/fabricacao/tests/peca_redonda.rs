//! Peça redonda na fresa (P0 do virar chapa): a peça A (800 × 800 × 18, com o disco de raio 400 e
//! um furo redondo de 100 mm no centro) e a peça B (600 × 400 × 18 em L) passam pela trajetória, pelo
//! simulador de remoção, pelo DXF de corte, pelo G-code e pela verificação. Só prova: não muda o
//! programa.
//!
//! Como a peça redonda é gravada: a chapa é o quadrado de 800 mm e cada canto tem um `Recorte` (o
//! canto, o ponto do meio de uma borda, o arco de 54 lados até o ponto do meio da outra e de volta
//! ao canto). O furo de 100 mm é um `Recorte` interno.

mod comum;

use comum::leitor_dxf::ler;
use comum::simulador::Grade;
use comum::{mm, projeto_de_uma_peca};
use fabricacao::lista::escrever_lista;
use fabricacao::maquina::{ConfigGcode, EixoDaMesa, ModoDosArcos, ZeroZ};
use fabricacao::para_testes::dxf_da_peca;
use fabricacao::perfil::{CampoColuna, Canto, Coluna, ConfigNesting};
use fabricacao::trajetoria::{
    Movimento, Operacao, TipoDeOperacao, Trajetorias, trajetorias_do_projeto,
};
use fabricacao::verificacao::Nivel;
use fabricacao::{
    Perfil, gcode_do_projeto, pecas_do_projeto, perfis_de_fabrica, verificar, verificar_chapas,
};
use modelo::{OrigemUsinagem, Ponto2, Projeto, Usinagem};

/// Espessura das duas peças.
const ESPESSURA: f64 = 18.0;

/// Arredonda para o micrômetro, como a `Medida` faz.
fn arredonda(v: f64) -> f64 {
    (v * 1000.0).round() / 1000.0
}

/// Perfil dos testes: o de fábrica com o cadastro de máquina do módulo e o arranjo livre (nesting)
/// sem folga, como na trajetória.
fn perfil() -> Perfil {
    let mut p = perfis_de_fabrica().remove(2);
    p.maquina = Some(comum::cadastro_de_maquina());
    p.plano.nesting = Some(ConfigNesting {
        diametro_da_fresa: None,
        folga: mm(0.0),
    });
    p
}

/// Perfil do G-code da prova, como o de `tests/gcode.rs` (dialeto genérico, arcos com centro
/// relativo, 3 casas), na mesa de 3 x 3 m com a origem no canto inferior esquerdo.
fn perfil_do_gcode() -> Perfil {
    let mut p = perfis_de_fabrica().remove(2);
    p.plano.nesting = Some(ConfigNesting {
        diametro_da_fresa: None,
        folga: mm(0.0),
    });
    let mut m = comum::cadastro_de_maquina();
    m.mesa.tamanho_x = mm(3_000.0);
    m.mesa.tamanho_y = mm(3_000.0);
    m.mesa.origem = Canto::InferiorEsquerdo;
    m.mesa.comprimento_da_chapa_em = EixoDaMesa::X;
    m.mesa.zero_z = ZeroZ::TopoDaChapa;
    let corte = m.corte.as_mut().expect("o cadastro de teste tem corte");
    corte.area_da_peca_pequena = 600;
    corte.pele = mm(1.0);
    let mut gcode = ConfigGcode::generico();
    gcode.arcos = ModoDosArcos::CentroRelativo;
    gcode.casas_decimais = 3;
    m.gcode = Some(gcode);
    p.maquina = Some(m);
    p
}

fn recorte(pontos: &[(f64, f64)]) -> Usinagem {
    Usinagem::Recorte {
        contorno: pontos
            .iter()
            .map(|&(x, y)| Ponto2::novo(mm(x), mm(y)))
            .collect(),
        origem: OrigemUsinagem::Manual,
        fita: None,
    }
}

/// Recorte de um canto da peça A: o canto, depois 55 pontos do arco de raio 400 centrado em
/// (400, 400), de `direcao + 45°` até `direcao - 45°` (54 lados). O primeiro ponto do arco é o
/// meio de uma borda, e o último, o meio da outra.
fn recorte_de_canto(canto: (f64, f64), direcao: f64) -> Usinagem {
    let mut pontos = vec![canto];
    for k in 0..=54 {
        let a = (direcao + 45.0 - 90.0 * f64::from(k) / 54.0).to_radians();
        pontos.push((
            arredonda(400.0 + 400.0 * a.cos()),
            arredonda(400.0 + 400.0 * a.sin()),
        ));
    }
    recorte(&pontos)
}

/// Furo redondo de 100 mm no centro da peça A, com 72 lados.
fn furo_central() -> Usinagem {
    let pontos: Vec<(f64, f64)> = (0..72)
        .map(|k| {
            let a = (360.0 * f64::from(k) / 72.0).to_radians();
            (
                arredonda(400.0 + 50.0 * a.cos()),
                arredonda(400.0 + 50.0 * a.sin()),
            )
        })
        .collect();
    recorte(&pontos)
}

/// Peça A: 800 × 800 × 18, quatro recortes de canto e o furo central.
fn peca_a() -> Projeto {
    let mut usinagens = vec![
        recorte_de_canto((0.0, 0.0), -135.0),
        recorte_de_canto((800.0, 0.0), -45.0),
        recorte_de_canto((800.0, 800.0), 45.0),
        recorte_de_canto((0.0, 800.0), 135.0),
    ];
    usinagens.push(furo_central());
    projeto_de_uma_peca(usinagens, 800.0, 800.0, ESPESSURA)
}

/// Peça B: 600 × 400 × 18, com um recorte de 200 × 150 no canto (400, 250)-(600, 400).
fn peca_b() -> Projeto {
    projeto_de_uma_peca(
        vec![recorte(&[
            (400.0, 250.0),
            (600.0, 250.0),
            (600.0, 400.0),
            (400.0, 400.0),
        ])],
        600.0,
        400.0,
        ESPESSURA,
    )
}

fn trajetoria(projeto: &Projeto) -> Trajetorias {
    trajetorias_do_projeto(projeto, &perfil())
}

/// Códigos dos erros de nível `Erro` que começam com `FB` (o que a trajetória da fresa não pode
/// ter).
fn erros_fb(t: &Trajetorias) -> Vec<&str> {
    t.verificacoes
        .iter()
        .filter(|v| v.nivel == Nivel::Erro && v.codigo.starts_with("FB"))
        .map(|v| v.codigo)
        .collect()
}

/// Operações de todas as chapas, na ordem delas.
fn operacoes(t: &Trajetorias) -> Vec<&Operacao> {
    t.chapas.iter().flat_map(|c| c.operacoes.iter()).collect()
}

/// Micrômetros de uma medida em mm (o simulador e a trajetória usam `i64`).
fn um(v: f64) -> i64 {
    (v * 1000.0).round() as i64
}

fn um_medida(m: modelo::Medida) -> i64 {
    i64::from(m.um())
}

/// Ponto da peça (em mm, coordenadas de corte) na chapa inteira, em micrômetros, conforme o plano:
/// a peça pode ter sido girada. Como em `tests/trajetoria.rs`.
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

/// Centro da peça A (o centro do disco de raio 400), em micrômetros, na chapa.
fn centro_da_peca(t: &Trajetorias) -> (i64, i64) {
    na_chapa_da_peca(t, (400.0, 400.0))
}

/// Micrômetros para milímetros.
fn mm_de(p: (i64, i64)) -> (f64, f64) {
    (p.0 as f64 / 1000.0, p.1 as f64 / 1000.0)
}

fn distancia(p: (f64, f64), c: (f64, f64)) -> f64 {
    (p.0 - c.0).hypot(p.1 - c.1)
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

/// Pontos, em mm na chapa, dos movimentos de corte no fundo da operação (a última passada).
fn pontos_no_fundo(op: &Operacao) -> Vec<(f64, f64)> {
    let fundo = fundo_da_operacao(op);
    op.movimentos
        .iter()
        .filter_map(|m| match *m {
            Movimento::Corte { x, y, z, .. } | Movimento::Arco { x, y, z, .. } if z == fundo => {
                Some(mm_de((x, y)))
            }
            _ => None,
        })
        .collect()
}

/// Confere os pontos de corte no fundo de um contorno de raio `raio` (mm) em volta de `c`: no meio
/// do percurso, todo ponto tem de estar a `raio ± tol`. Antes do primeiro e depois do último ponto
/// nesse raio é aproximação e saída, que ficam fora da tolerância. Devolve `(no_raio, aproximacao,
/// saida)`.
fn conferir_raio(
    pontos: &[(f64, f64)],
    c: (f64, f64),
    raio: f64,
    tol: f64,
) -> (usize, usize, usize) {
    let no_raio = |i: usize| (distancia(pontos[i], c) - raio).abs() <= tol;
    let primeiro = (0..pontos.len()).find(|&i| no_raio(i));
    let ultimo = (0..pontos.len()).rfind(|&i| no_raio(i));
    let (Some(ini), Some(fim)) = (primeiro, ultimo) else {
        panic!(
            "nenhum ponto de corte a {raio} mm do centro, em {} pontos",
            pontos.len()
        );
    };
    let fora: Vec<(f64, f64, f64)> = (ini..=fim)
        .filter(|&i| !no_raio(i))
        .map(|i| (pontos[i].0, pontos[i].1, distancia(pontos[i], c)))
        .collect();
    assert!(
        fora.is_empty(),
        "fora de {raio} mm no meio do percurso (x, y, distância): {:?}",
        &fora[..fora.len().min(5)]
    );
    (fim + 1 - ini, ini, pontos.len() - 1 - fim)
}

/// Movimentos de corte (G1, G2 e G3) de um G-code, em mm: `(x, y, z)`. X, Y e Z são modais, como
/// no G-code: a palavra que falta vale a da linha anterior. Linhas sem G e comentários não entram.
fn cortes_do_gcode(texto: &str) -> Vec<(f64, f64, f64)> {
    let (mut x, mut y, mut z) = (0.0_f64, 0.0_f64, 0.0_f64);
    let mut cortes = vec![];
    for linha in texto.lines() {
        let linha = linha.trim();
        if linha.starts_with('(') || linha.starts_with(';') {
            continue;
        }
        let mut palavras = linha.split_whitespace();
        let Some(codigo) = palavras.next() else {
            continue;
        };
        if !codigo.starts_with('G') {
            continue;
        }
        for palavra in palavras {
            let (eixo, valor) = palavra.split_at(1);
            match eixo {
                "X" => x = valor.parse().expect("X numérico"),
                "Y" => y = valor.parse().expect("Y numérico"),
                "Z" => z = valor.parse().expect("Z numérico"),
                _ => {}
            }
        }
        if matches!(codigo, "G1" | "G2" | "G3") {
            cortes.push((x, y, z));
        }
    }
    cortes
}

/// Prova 1: a fresa de 6 mm, no fundo do contorno da peça A, passa a 403 mm do centro (raio 400
/// mais os 3 mm da fresa), com tolerância de 0,06 mm. A aproximação e a saída do contorno ficam
/// fora dessa conta: são os pontos antes do primeiro e depois do último ponto a 403 mm. O furo de
/// 100 mm tem o centro da fresa a 47 mm (raio 50 menos os 3 mm), com a mesma tolerância e pelo
/// menos 72 pontos no fundo (o furo tem 72 lados).
#[test]
fn trajetorias_do_projeto_da_peca_a_passam_a_403_mm() {
    let t = trajetoria(&peca_a());
    assert!(erros_fb(&t).is_empty(), "{:?}", t.verificacoes);
    assert!(!t.chapas.is_empty(), "{:?}", t.verificacoes);
    let c = mm_de(centro_da_peca(&t));
    let contornos: Vec<&Operacao> = operacoes(&t)
        .into_iter()
        .filter(|o| o.tipo == TipoDeOperacao::Contorno)
        .collect();
    assert_eq!(
        contornos.len(),
        1,
        "um contorno: os recortes de canto são parte da linha"
    );
    let (no_raio, aproximacao, saida) =
        conferir_raio(&pontos_no_fundo(contornos[0]), c, 403.0, 0.06);
    assert!(
        no_raio >= 216,
        "o contorno tem 216 pontos no arco (4 x 54 lados): {no_raio} a 403 mm"
    );
    assert!(
        aproximacao <= 10 && saida <= 10,
        "aproximação {aproximacao} e saída {saida} pontos fora do raio: no máximo 10 cada"
    );
    let furos: Vec<&Operacao> = operacoes(&t)
        .into_iter()
        .filter(|o| o.tipo == TipoDeOperacao::Recorte)
        .collect();
    assert_eq!(furos.len(), 1, "um recorte interno: o furo de 100 mm");
    let (no_raio, aproximacao, saida) = conferir_raio(&pontos_no_fundo(furos[0]), c, 47.0, 0.06);
    assert!(
        no_raio >= 72,
        "o furo tem 72 lados: {no_raio} pontos a 47 mm no fundo"
    );
    assert!(
        aproximacao <= 10 && saida <= 10,
        "furo: aproximação {aproximacao} e saída {saida} pontos fora do raio: no máximo 10 cada"
    );
}

/// Prova 2: o simulador da peça A, com todas as operações da chapa e a fresa do cadastro de cada
/// uma. Nada é cortado a mais de 0,25 mm para dentro da peça (a peça é o disco de raio 400 sem o
/// furo de raio 50), e a faixa de 2 mm por fora do contorno sai até o fundo (-18,5 mm, com 0,5 mm
/// de folga).
#[test]
fn simulador_da_peca_a_nao_corta_dentro_e_a_faixa_de_fora_sai_ate_o_fundo() {
    let t = trajetoria(&peca_a());
    assert!(erros_fb(&t).is_empty(), "{:?}", t.verificacoes);
    assert!(!t.chapas.is_empty(), "{:?}", t.verificacoes);
    let centro = centro_da_peca(&t);
    let c = mm_de(centro);
    let meia = um(450.0);
    let mut g = Grade::janela(
        centro.0 - meia,
        centro.1 - meia,
        2 * meia,
        2 * meia,
        um(1.0),
    );
    for op in operacoes(&t) {
        g.executar(&op.movimentos, diametro_da_fresa(op.ferramenta));
    }
    let dentro_da_peca = |x: i64, y: i64| {
        let r = distancia(mm_de((x, y)), c);
        r > 50.0 && r < 400.0
    };
    let perto_da_borda = |x: i64, y: i64| {
        let r = distancia(mm_de((x, y)), c);
        (r - 400.0).abs().min((r - 50.0).abs()) <= 0.25
    };
    let cortou_dentro =
        g.cortes_fora_do_permitido(|x, y| !dentro_da_peca(x, y) || perto_da_borda(x, y));
    assert!(
        cortou_dentro.is_empty(),
        "cortou a mais de 0,25 mm para dentro da peça: {:?}",
        &cortou_dentro[..cortou_dentro.len().min(5)]
    );
    let faixa = |x: i64, y: i64| {
        let d = distancia(mm_de((x, y)), c) - 400.0;
        d > 0.0 && d <= 2.0
    };
    let faltou = g.faltou(faixa, um(-18.5), um(0.5));
    assert!(
        faltou.is_empty(),
        "faltou na faixa de 2 mm por fora: {} células",
        faltou.len()
    );
}

/// Diâmetro, em micrômetros, da ferramenta de posição `posicao` no cadastro de teste.
fn diametro_da_fresa(posicao: u32) -> i64 {
    let m = comum::cadastro_de_maquina();
    let f = m
        .ferramentas
        .iter()
        .find(|f| f.posicao == posicao)
        .expect("a ferramenta da operação está no cadastro");
    i64::from(f.diametro.um())
}

/// Prova 4: o G-code da peça A, com o dialeto genérico de `tests/gcode.rs`, sai sem erro, e os X/Y
/// do contorno no fundo ficam a 403 mm do centro da peça, com tolerância de 0,07 mm. A aproximação
/// e a saída ficam fora da conta, como na prova 1. Só o contorno entra: os pontos do furo (a 47 mm)
/// são de outra operação.
#[test]
fn gcode_da_peca_a_sai_sem_erro_e_o_contorno_fica_a_403_mm() {
    let projeto = peca_a();
    let s = gcode_do_projeto(&projeto, &perfil_do_gcode());
    assert!(
        s.verificacoes.iter().all(|v| v.nivel != Nivel::Erro),
        "{:?}",
        s.verificacoes
    );
    assert_eq!(s.arquivos.len(), 1, "{:?}", s.verificacoes);
    let texto =
        String::from_utf8(s.arquivos.values().next().expect("um arquivo").clone()).expect("texto");
    let c = mm_de(centro_da_peca(&trajetoria(&projeto)));
    let cortes = cortes_do_gcode(&texto);
    let fundo = cortes.iter().map(|k| k.2).fold(f64::INFINITY, f64::min);
    let contorno: Vec<(f64, f64)> = cortes
        .iter()
        .filter(|k| k.2 == fundo)
        .map(|k| (k.0, k.1))
        .filter(|&p| distancia(p, c) > 100.0)
        .collect();
    let (no_raio, aproximacao, saida) = conferir_raio(&contorno, c, 403.0, 0.07);
    assert!(
        no_raio >= 216,
        "pontos no raio 403 mm: {no_raio} (esperado pelo menos 216)"
    );
    assert!(
        aproximacao <= 10 && saida <= 10,
        "aproximação {aproximacao} e saída {saida} pontos (no máximo 10 e 10)"
    );
    // O furo de 100 mm é aberto em várias passadas, então o critério não é o do contorno: nenhum
    // corte no fundo a menos de 100 mm do centro passa de 47,07 mm (a fresa não entra na peça), e
    // pelo menos 72 ficam a 47,00 ± 0,07 mm.
    let no_furo: Vec<f64> = cortes
        .iter()
        .filter(|k| k.2 == fundo)
        .map(|k| distancia((k.0, k.1), c))
        .filter(|&d| d < 100.0)
        .collect();
    let maior = no_furo.iter().copied().fold(0.0_f64, f64::max);
    assert!(
        maior <= 47.07,
        "corte no fundo a {maior:.3} mm do centro (no máximo 47,07)"
    );
    let no_raio_do_furo = no_furo
        .iter()
        .filter(|&&d| (d - 47.0).abs() <= 0.07)
        .count();
    assert!(
        no_raio_do_furo >= 72,
        "pontos no furo a 47,00 ± 0,07 mm: {no_raio_do_furo} (esperado pelo menos 72)"
    );
}

/// Prova 5: nada de CH003 (qualquer nível) e nenhum FB de nível `Erro` sai na peça A, somando a
/// verificação da peça (`verificar`), a da chapa (`verificar_chapas`) e a da trajetória. Os achados
/// que aparecem vão na mensagem, com o código e o nível.
#[test]
fn verificacao_completa_da_peca_a_nao_tem_ch003_nem_fb_de_erro() {
    let projeto = peca_a();
    let perfil = perfil();
    let pecas = pecas_do_projeto(&projeto, &perfil);
    let t = trajetoria(&projeto);
    let achados: Vec<String> = verificar(&projeto, &perfil, &pecas)
        .iter()
        .chain(verificar_chapas(&projeto).iter())
        .chain(t.verificacoes.iter())
        .filter(|v| v.codigo == "CH003" || (v.codigo.starts_with("FB") && v.nivel == Nivel::Erro))
        .map(|v| format!("{} {:?}: {}", v.codigo, v.nivel, v.mensagem))
        .collect();
    assert!(achados.is_empty(), "{}", achados.join("\n"));
}

/// Prova 5, parte da chapa: `verificar_chapas` (a conta do CH003, que a trajetória e o G-code usam)
/// não dá nenhum achado na peça A.
#[test]
fn verificar_chapas_da_peca_a_nao_acha_nada() {
    let achados = verificar_chapas(&peca_a());
    assert!(achados.is_empty(), "{achados:?}");
}

/// Prova 3: o DXF de corte da peça A leva os pontos do arco no raio 400 (tolerância 0,002 mm mais
/// 0,0005 mm do arredondamento da escrita) e os do furo no raio 50. Os quatro cantos, a 565,69 mm
/// do centro, são os únicos vértices fora dos dois raios.
#[test]
fn dxf_de_corte_da_peca_a_tem_os_pontos_do_arco_no_raio_certo() {
    let perfil = perfil();
    let pecas = pecas_do_projeto(&peca_a(), &perfil);
    assert_eq!(pecas.len(), 1);
    let dxf = ler(&dxf_da_peca(&perfil, &pecas[0]).expect("dxf").principal);
    assert_eq!(dxf.caixa("CONTORNO"), (0.0, 0.0, 800.0, 800.0));
    let tolerancia = 0.0025;
    let (mut no_arco, mut no_furo) = (0usize, 0usize);
    for e in dxf.da_camada("RECORTE") {
        for &(x, y) in &e.vertices {
            let d = (x - 400.0).hypot(y - 400.0);
            if d > 500.0 {
                assert!(
                    (x == 0.0 || x == 800.0) && (y == 0.0 || y == 800.0),
                    "vértice longe do centro e fora de canto: ({x}, {y})"
                );
            } else if (d - 400.0).abs() < 1.0 {
                assert!((d - 400.0).abs() <= tolerancia, "arco a {d} de (400, 400)");
                no_arco += 1;
            } else {
                assert!((d - 50.0).abs() <= tolerancia, "furo a {d} de (400, 400)");
                no_furo += 1;
            }
        }
    }
    assert_eq!(no_arco, 4 * 55, "os 4 arcos de 54 lados, com as pontas");
    assert_eq!(no_furo, 72, "o furo de 72 lados");
}

/// Prova 5, parte da peça: `verificar` (da peça, sem `verificar_chapas`) não dá achado para a peça A.
#[test]
fn verificar_da_peca_a_nao_acha_nada() {
    let projeto = peca_a();
    let perfil = perfil();
    let pecas = pecas_do_projeto(&projeto, &perfil);
    let achados = verificar(&projeto, &perfil, &pecas);
    assert!(achados.is_empty(), "{achados:?}");
}

/// Prova 6: a peça B, em L, tem só o contorno e não dá erro de trajetória.
#[test]
fn peca_b_em_l_tem_contorno_sem_erro() {
    let t = trajetoria(&peca_b());
    assert!(erros_fb(&t).is_empty(), "{:?}", t.verificacoes);
    let ops = operacoes(&t);
    assert_eq!(ops.len(), 1, "um contorno: o recorte é parte da linha");
    assert_eq!(ops[0].tipo, TipoDeOperacao::Contorno);
}

/// Peça B (L de 600 × 400 × 18, com o recorte de 200 × 150): o DXF de corte tem o contorno da chapa e os
/// quatro vértices do recorte, no canto (400, 250)-(600, 400).
#[test]
fn dxf_de_corte_da_peca_b_tem_o_contorno_e_o_recorte_no_canto() {
    let perfil = perfil();
    let pecas = pecas_do_projeto(&peca_b(), &perfil);
    assert_eq!(pecas.len(), 1);
    let dxf = ler(&dxf_da_peca(&perfil, &pecas[0]).expect("dxf").principal);
    assert_eq!(dxf.caixa("CONTORNO"), (0.0, 0.0, 600.0, 400.0));
    let cantos = [
        (400.0, 250.0),
        (600.0, 250.0),
        (600.0, 400.0),
        (400.0, 400.0),
    ];
    let mut vistos = 0usize;
    for e in dxf.da_camada("RECORTE") {
        for &(x, y) in &e.vertices {
            assert!(
                cantos
                    .iter()
                    .any(|&(cx, cy)| (x - cx).abs() <= 0.0025 && (y - cy).abs() <= 0.0025),
                "vértice do recorte fora do canto: ({x}, {y})"
            );
            vistos += 1;
        }
    }
    assert!(vistos >= 4, "os 4 vértices do recorte no DXF: {vistos}");
}

/// O G-code da peça B sai sem nenhum erro e com um arquivo, como o da peça A.
#[test]
fn gcode_da_peca_b_sai_sem_erro() {
    let s = gcode_do_projeto(&peca_b(), &perfil_do_gcode());
    assert!(
        s.verificacoes.iter().all(|v| v.nivel != Nivel::Erro),
        "{:?}",
        s.verificacoes
    );
    assert_eq!(s.arquivos.len(), 1, "{:?}", s.verificacoes);
}

/// A verificação completa da peça B (da peça, da chapa e da trajetória) não tem CH003 nem FB de erro.
#[test]
fn verificacao_completa_da_peca_b_nao_tem_fb_de_erro_nem_ch003() {
    let projeto = peca_b();
    let perfil = perfil();
    let pecas = pecas_do_projeto(&projeto, &perfil);
    let t = trajetoria(&projeto);
    let achados: Vec<String> = verificar(&projeto, &perfil, &pecas)
        .iter()
        .chain(verificar_chapas(&projeto).iter())
        .chain(t.verificacoes.iter())
        .filter(|v| v.codigo == "CH003" || (v.codigo.starts_with("FB") && v.nivel == Nivel::Erro))
        .map(|v| format!("{} {:?}: {}", v.codigo, v.nivel, v.mensagem))
        .collect();
    assert!(achados.is_empty(), "{}", achados.join("\n"));
}

/// A lista da peça B, com a coluna Observação, leva "com recorte: ver desenho".
#[test]
fn lista_da_peca_b_leva_com_recorte_ver_desenho_na_observacao() {
    let projeto = peca_b();
    let mut perfil = perfil();
    perfil.lista.colunas = vec![Coluna {
        campo: CampoColuna::Observacao,
        titulo: "Observação".to_owned(),
        texto: None,
    }];
    let pecas = pecas_do_projeto(&projeto, &perfil);
    let ferragens = fabricacao::ferragens_do_projeto(&projeto, &perfil);
    let texto =
        String::from_utf8(escrever_lista(&projeto, &perfil, &pecas, &ferragens)).expect("utf-8");
    assert!(texto.contains("com recorte: ver desenho"), "{texto}");
}
