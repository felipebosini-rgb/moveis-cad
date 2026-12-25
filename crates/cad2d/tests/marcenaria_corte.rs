//! Detalhamento de marcenaria, M3: o corte do móvel (plano, seções, hachura, tubos, cotas e avisos).
//! Cada teste confere uma regra com uma conta feita à mão. Os números de 1:20 são os do contrato.

mod comum_prancha;
mod comum_vistas;

use std::collections::BTreeMap;

use cad2d::cotas::texto_da_cota;
use cad2d::dxf::ler_dxf;
use cad2d::prancha::{EstadoDaVista, gerar_vista};
use cad2d::vistas::{
    CodigoDeAviso, ParametrosVista, ProjecaoDaVista, Vista, camadas, gerar_detalhe_de_marcenaria,
    para_dxf, religar_cotas,
};
use comum_prancha::*;
use comum_vistas::*;
use modelo::{
    Ambiente, Base, Caixa, Canto, Chapa, Conteudo, ConteudoDaMarcenaria, Cota, Documento2D,
    Entidade2D, Face, Forma2D, Id, IdQualquer, Lado, LigacaoObjeto, Medida, Movel, NomeTabela,
    OrigemUsinagem, PadraoConstrutivo, Papel, Passa, Ponto2, Projeto, Receita, ReferenciaObjeto,
    Tampo, TipoCota, TipoDaVista, TipoDeCanto, Transformacao, Usinagem, Vao, Vetor3D,
};

/// Um segmento do desenho, em mm.
type Seg = ((f64, f64), (f64, f64));

/// Tolerância para comparar coordenadas do desenho (mm).
const TOL: f64 = 1e-3;

const IDENT: [[f64; 3]; 3] = [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]];

/// A porta do helper `movel`: comprimento em X, largura em Z, espessura em -Y.
const PORTA: [[f64; 3]; 3] = [[1.0, 0.0, 0.0], [0.0, 0.0, -1.0], [0.0, 1.0, 0.0]];

/// Uma porta em pé: o x local vai para Z (o comprimento), o y local para X e a espessura (z local)
/// para +Y. Com a origem em y = -18 ela ocupa Y de -18 a 0, como a porta do helper `movel`.
const PORTA_EM_PE: [[f64; 3]; 3] = [[0.0, 1.0, 0.0], [0.0, 0.0, 1.0], [1.0, 0.0, 0.0]];

/// Um móvel sem chapas e sem receita (só a caixa de identidade).
fn movel_nu(p: &mut Projeto, amb: Id<Ambiente>, nome: &str) -> Id<Movel> {
    inserir(
        p,
        Movel {
            ambiente: amb,
            nome: nome.into(),
            posicao: Transformacao::identidade(),
            receita: None,
            ajustes: vec![],
            encostado_em: None,
            etiquetas: vec![],
            numero: 0,
            proximo_numero_peca: 1,
            bancada: None,
        },
    )
}

/// O corte de trecho 0 a `escala` (1:20 por padrão), com a posição dada.
fn corte_com(p: &Projeto, m: Id<Movel>, posicao: Option<f64>, escala: f64) -> Vista {
    let parametros = ParametrosVista {
        escala,
        ..ParametrosVista::default()
    };
    gerar_detalhe_de_marcenaria(
        p,
        m,
        ConteudoDaMarcenaria::Corte {
            trecho: 0,
            posicao: posicao.map(mm),
        },
        &parametros,
    )
}

fn corte(p: &Projeto, m: Id<Movel>, posicao: Option<f64>) -> Vista {
    corte_com(p, m, posicao, 20.0)
}

/// Qualquer conteúdo de marcenaria, com os parâmetros padrão.
fn gerar(p: &Projeto, m: Id<Movel>, c: ConteudoDaMarcenaria) -> Vista {
    gerar_detalhe_de_marcenaria(p, m, c, &ParametrosVista::default())
}

/// Os segmentos de uma camada: linhas e os lados das polilinhas.
fn segmentos(v: &Vista, camada: &str) -> Vec<Seg> {
    let mut saida = Vec::new();
    for e in &v.documento.modelo {
        if e.comuns.camada != camada {
            continue;
        }
        match &e.forma {
            Forma2D::Linha(l) => saida.push(((l.inicio.x, l.inicio.y), (l.fim.x, l.fim.y))),
            Forma2D::Polilinha(pl) => {
                let pts: Vec<(f64, f64)> = pl.vertices.iter().map(|v| (v.x, v.y)).collect();
                for w in pts.windows(2) {
                    saida.push((w[0], w[1]));
                }
                if pl.fechada && pts.len() >= 2 {
                    saida.push((pts[pts.len() - 1], pts[0]));
                }
            }
            _ => {}
        }
    }
    saida
}

/// Os lados de um retângulo `(x0, y0, x1, y1)`.
fn lados(x0: f64, y0: f64, x1: f64, y1: f64) -> Vec<Seg> {
    vec![
        ((x0, y0), (x1, y0)),
        ((x1, y0), (x1, y1)),
        ((x1, y1), (x0, y1)),
        ((x0, y1), (x0, y0)),
    ]
}

/// Se o segmento `a`-`b` está no desenho (qualquer sentido).
fn tem_lado(segs: &[Seg], a: (f64, f64), b: (f64, f64)) -> bool {
    let perto = |p: (f64, f64), q: (f64, f64)| (p.0 - q.0).abs() <= TOL && (p.1 - q.1).abs() <= TOL;
    segs.iter()
        .any(|&(x, y)| (perto(x, a) && perto(y, b)) || (perto(x, b) && perto(y, a)))
}

fn tem_retangulo(segs: &[Seg], x0: f64, y0: f64, x1: f64, y1: f64) -> bool {
    lados(x0, y0, x1, y1)
        .iter()
        .all(|&(a, b)| tem_lado(segs, a, b))
}

fn comprimento_total(segs: &[Seg]) -> f64 {
    segs.iter()
        .map(|&((ax, ay), (bx, by))| ((ax - bx).powi(2) + (ay - by).powi(2)).sqrt())
        .sum()
}

/// A soma das áreas dos contornos de hachura do desenho (mm²), pela fórmula do polígono.
fn area_das_hachuras(v: &Vista) -> f64 {
    let mut total = 0.0;
    for e in &v.documento.modelo {
        if let Forma2D::Hachura(h) = &e.forma {
            for contorno in &h.contornos {
                let pts: Vec<(f64, f64)> = contorno.vertices.iter().map(|p| (p.x, p.y)).collect();
                let n = pts.len();
                let mut soma = 0.0;
                for i in 0..n {
                    let (a, b) = (pts[i], pts[(i + 1) % n]);
                    soma += a.0 * b.1 - b.0 * a.1;
                }
                total += (soma / 2.0).abs();
            }
        }
    }
    total
}

/// Os textos de todas as cotas do desenho, como se imprimem.
fn textos_das_cotas(v: &Vista) -> Vec<String> {
    v.documento
        .modelo
        .iter()
        .filter_map(|e| match &e.forma {
            Forma2D::Cota(c) => Some(texto_da_cota(&v.documento, c)),
            _ => None,
        })
        .collect()
}

fn cotas(v: &Vista) -> Vec<&Cota> {
    v.documento
        .modelo
        .iter()
        .filter_map(|e| match &e.forma {
            Forma2D::Cota(c) => Some(c),
            _ => None,
        })
        .collect()
}

/// As cadeias de uma direção: cada linha de cota com os textos dela, "|" entre eles, da frente para
/// o fundo (y crescente) ou de baixo para cima. As linhas vão da mais baixa para a mais alta (as
/// horizontais) e da mais à esquerda para a mais à direita (as verticais).
fn cadeias(v: &Vista, vertical: bool) -> Vec<String> {
    let mut linhas: BTreeMap<i64, Vec<(f64, String)>> = BTreeMap::new();
    for c in cotas(v) {
        if (c.rotacao.abs() > 45.0) != vertical {
            continue;
        }
        let (linha, ordem) = if vertical {
            (c.ponto_definicao.x, c.ponto13.y.min(c.ponto14.y))
        } else {
            (c.ponto_definicao.y, -c.ponto13.x.max(c.ponto14.x))
        };
        linhas
            .entry((linha * 1000.0).round() as i64)
            .or_default()
            .push((ordem, texto_da_cota(&v.documento, c)));
    }
    linhas
        .into_values()
        .map(|mut g| {
            g.sort_by(|a, b| a.0.total_cmp(&b.0));
            g.into_iter().map(|x| x.1).collect::<Vec<_>>().join("|")
        })
        .collect()
}

fn codigos(v: &Vista) -> Vec<CodigoDeAviso> {
    v.avisos.iter().map(|a| a.codigo).collect()
}

/// A base de 900 x 600 x 18 na origem, com as usinagens dadas, num móvel sem receita.
fn base_com(usinagens: Vec<Usinagem>) -> (Projeto, Id<Movel>) {
    let mut p = Projeto::novo("t");
    let amb = ambiente(&mut p, "A", None);
    let mat = material(&mut p);
    let m = movel_nu(&mut p, amb, "Armário");
    let mut base = chapa(
        m,
        mat,
        Papel::Base,
        900.0,
        600.0,
        rot(IDENT, [0.0, 0.0, 0.0]),
    );
    base.usinagens = usinagens;
    inserir(&mut p, base);
    (p, m)
}

/// Um rasgo reto de (x0, 580) a (x1, 580) na face principal, largura 6, profundidade 8.
fn rasgo(x0: f64, x1: f64) -> Usinagem {
    Usinagem::Rasgo {
        face: Face::Principal,
        de: Ponto2::novo(mm(x0), mm(580.0)),
        ate: Ponto2::novo(mm(x1), mm(580.0)),
        largura: mm(6.0),
        profundidade: mm(8.0),
        origem: OrigemUsinagem::Receita,
    }
}

/// O móvel do helper `movel` (900 x 600 x 800, com a porta de y -18 a 0).
fn caixa_com_porta() -> (Projeto, Id<Movel>) {
    let mut p = Projeto::novo("t");
    let amb = ambiente(&mut p, "A", None);
    let m = movel(
        &mut p,
        amb,
        "Armário",
        Transformacao::identidade(),
        (900.0, 600.0, 800.0),
    );
    (p, m)
}

#[test]
fn plano_450_do_movel_de_900_mostra_as_secoes_e_as_cotas_do_contrato() {
    let (p, m) = caixa_com_porta();
    let v = corte(&p, m, Some(450.0));
    assert!(v.avisos.is_empty(), "{:?}", v.avisos);
    let contorno = segmentos(&v, camadas::MOVEL);
    // Base, tampo e porta cortados: cada seção tem o seu contorno.
    assert!(tem_retangulo(&contorno, -600.0, 0.0, 0.0, 18.0));
    assert!(tem_retangulo(&contorno, -600.0, 782.0, 0.0, 800.0));
    assert!(tem_retangulo(&contorno, 0.0, 0.0, 18.0, 800.0));
    // Embaixo só o total 600; em cima 18|600 e o total 618. À esquerda, o total e a cadeia.
    assert_eq!(cadeias(&v, false), ["600", "18|600", "618"]);
    assert_eq!(cadeias(&v, true), ["800", "18|764|18"]);
}

#[test]
fn prateleira_fixa_entra_com_a_linha_de_cota_5_mm_de_papel_acima() {
    let (mut p, m) = caixa_com_porta();
    let mat = material(&mut p);
    inserir(
        &mut p,
        chapa(
            m,
            mat,
            Papel::PrateleiraFixa,
            864.0,
            550.0,
            rot(IDENT, [18.0, 20.0, 400.0]),
        ),
    );
    let v = corte(&p, m, Some(450.0));
    assert!(v.avisos.is_empty(), "{:?}", v.avisos);
    // Prateleira 20|550|30 de profundidade, na linha 5 mm de papel acima dela (400 + 18 + 100).
    assert_eq!(cadeias(&v, false), ["600", "20|550|30", "18|600", "618"]);
    assert_eq!(cadeias(&v, true), ["800", "18|382|18|364|18"]);
    let na_prateleira = cotas(&v)
        .iter()
        .filter(|c| c.rotacao == 0.0 && (c.ponto_definicao.y - 518.0).abs() <= TOL)
        .count();
    assert_eq!(na_prateleira, 3, "linha da prateleira em y 518");
}

#[test]
fn rasgo_do_exemplo_da_secao_2_tira_o_entalhe_da_secao() {
    // Base 900 x 600 x 18, rasgo na principal de (0, 580) a (900, 580), largura 6, profundidade 8,
    // plano 450: três retângulos, área 10 752 mm² e contorno somado 1 252 mm.
    let (p, m) = base_com(vec![rasgo(0.0, 900.0)]);
    let v = corte(&p, m, Some(450.0));
    assert!(v.avisos.is_empty(), "{:?}", v.avisos);
    assert!(
        (area_das_hachuras(&v) - 10_752.0).abs() < 0.01,
        "{}",
        area_das_hachuras(&v)
    );
    let contorno = comprimento_total(&segmentos(&v, camadas::MOVEL));
    assert!((contorno - 1_252.0).abs() < 0.01, "{contorno}");
    // O rasgo é centrado no eixo (577 a 583 em y, de 10 a 18 em z): as bordas dele saem nessas posições.
    let contorno_segs = segmentos(&v, camadas::MOVEL);
    assert!(tem_lado(&contorno_segs, (-583.0, 10.0), (-583.0, 18.0)));
    assert!(tem_lado(&contorno_segs, (-577.0, 10.0), (-577.0, 18.0)));
}

#[test]
fn rasgo_que_nao_chega_ao_plano_nao_muda_a_secao_e_rebaixo_igual_da_o_mesmo() {
    // Rasgo de 0 a 300 não cruza o plano 450: a seção é a base inteira (900 x 600 x 18 = 10 800).
    let (p, m) = base_com(vec![rasgo(0.0, 300.0)]);
    let v = corte(&p, m, Some(450.0));
    assert!((area_das_hachuras(&v) - 10_800.0).abs() < 0.01);
    // Rebaixo retangular igual ao rasgo: mesma seção do exemplo.
    let rebaixo = Usinagem::Rebaixo {
        face: Face::Principal,
        contorno: vec![
            Ponto2::novo(mm(0.0), mm(577.0)),
            Ponto2::novo(mm(900.0), mm(577.0)),
            Ponto2::novo(mm(900.0), mm(583.0)),
            Ponto2::novo(mm(0.0), mm(583.0)),
        ],
        profundidade: mm(8.0),
        origem: OrigemUsinagem::Receita,
    };
    let (p2, m2) = base_com(vec![rebaixo]);
    let v2 = corte(&p2, m2, Some(450.0));
    assert!((area_das_hachuras(&v2) - 10_752.0).abs() < 0.01);
    assert!(v2.avisos.is_empty(), "{:?}", v2.avisos);
}

#[test]
fn rasgo_inclinado_sai_sem_o_entalhe_e_avisa() {
    let inclinado = Usinagem::Rasgo {
        face: Face::Principal,
        de: Ponto2::novo(mm(0.0), mm(0.0)),
        ate: Ponto2::novo(mm(900.0), mm(300.0)),
        largura: mm(6.0),
        profundidade: mm(8.0),
        origem: OrigemUsinagem::Manual,
    };
    let (p, m) = base_com(vec![inclinado]);
    let v = corte(&p, m, Some(450.0));
    assert!(
        codigos(&v).contains(&CodigoDeAviso::SecaoSimplificada),
        "{:?}",
        v.avisos
    );
    assert!((area_das_hachuras(&v) - 10_800.0).abs() < 0.01);
}

#[test]
fn furo_nao_muda_a_secao_e_nao_avisa() {
    let furo = Usinagem::Furo {
        face: Face::Principal,
        x: mm(450.0),
        y: mm(300.0),
        diametro: mm(3.0),
        profundidade: mm(10.0),
        passante: false,
        escareado: false,
        origem: OrigemUsinagem::Manual,
    };
    let (p, m) = base_com(vec![furo]);
    let v = corte(&p, m, Some(450.0));
    assert!(v.avisos.is_empty(), "{:?}", v.avisos);
    assert!((area_das_hachuras(&v) - 10_800.0).abs() < 0.01);
}

#[test]
fn hachura_solida_a_1_20_e_diagonal_a_1_10() {
    let (p, m) = caixa_com_porta();
    let solidas = |v: &Vista| -> Vec<bool> {
        v.documento
            .modelo
            .iter()
            .filter_map(|e| match &e.forma {
                Forma2D::Hachura(h) => Some(h.solida),
                _ => None,
            })
            .collect()
    };
    // 1:20: a chapa de 18 mm dá 0,9 mm de papel: todas sólidas.
    let a20 = solidas(&corte_com(&p, m, Some(450.0), 20.0));
    assert!(!a20.is_empty() && a20.iter().all(|s| *s), "{a20:?}");
    // 1:10: 1,8 mm de papel: diagonais.
    let a10 = solidas(&corte_com(&p, m, Some(450.0), 10.0));
    assert!(!a10.is_empty() && a10.iter().all(|s| !*s), "{a10:?}");
}

#[test]
fn plano_fora_do_movel_sai_com_vista_invalida_e_dentro_da_lateral_sai_cortada() {
    let (p, m) = caixa_com_porta();
    for fora in [-10.0, 0.0, 900.0] {
        let v = corte(&p, m, Some(fora));
        assert!(v.documento.modelo.is_empty(), "{fora}");
        assert_eq!(codigos(&v), vec![CodigoDeAviso::VistaInvalida], "{fora}");
    }
    // Plano 9 mm: dentro da lateral esquerda, que sai cortada inteira (600 x 800 de h e v).
    let v = corte(&p, m, Some(9.0));
    assert!(!codigos(&v).contains(&CodigoDeAviso::VistaInvalida));
    // Cada cortada tem o seu contorno: a lateral (h -600 a 0, v 0 a 800) sai inteira.
    let contorno = segmentos(&v, camadas::MOVEL);
    assert!(tem_retangulo(&contorno, -600.0, 0.0, 0.0, 800.0));
}

#[test]
fn atras_do_plano_so_aparece_a_borda_da_lateral_direita_que_as_secoes_nao_tapam() {
    // A lateral direita vai de h -600 a 0 e de v 0 a 800. A base, o tampo e a porta cortados tapam
    // três lados dela (a borda da seção conta como tapada): sobra só h = -600, de v 18 a 782. A
    // esquerda, aqui com 650 de profundidade, fica antes do plano: a borda dela, em -650, não sai.
    let (mut p, m) = caixa_com_porta();
    let esquerda = id_da_chapa(&p, m, Papel::LateralEsquerda);
    p.transacao("esquerda mais funda", |tx| {
        tx.alterar(esquerda, |c: &mut Chapa| c.largura = mm(650.0))
    })
    .expect("esquerda mais funda");
    let atras = segmentos(&corte(&p, m, Some(450.0)), camadas::CHAPA);
    assert_eq!(atras.len(), 1, "{atras:?}");
    assert!(
        tem_lado(&atras, (-600.0, 18.0), (-600.0, 782.0)),
        "{atras:?}"
    );
}

#[test]
fn posicao_vazia_e_igual_a_meio_da_porta_inteira() {
    let (p, m) = caixa_com_porta();
    let vazio = corte(&p, m, None);
    let meio = corte(&p, m, Some(450.0));
    assert_eq!(textos_das_cotas(&vazio), textos_das_cotas(&meio));
    assert!(vazio.avisos.is_empty(), "{:?}", vazio.avisos);
}

#[test]
fn porta_de_500_a_900_com_posicao_vazia_entra_5_mm_na_frente() {
    // Sem porta no meio: o plano vazio cai na folga e entra 5 mm na porta da direita (505).
    let mut p = Projeto::novo("t");
    let amb = ambiente(&mut p, "A", None);
    let mat = material(&mut p);
    let m = movel_nu(&mut p, amb, "Armário");
    inserir(
        &mut p,
        chapa(m, mat, Papel::Base, 900.0, 600.0, rot(IDENT, [0.0; 3])),
    );
    inserir(
        &mut p,
        chapa(
            m,
            mat,
            Papel::Tampo,
            900.0,
            600.0,
            rot(IDENT, [0.0, 0.0, 782.0]),
        ),
    );
    inserir(
        &mut p,
        chapa(
            m,
            mat,
            Papel::Porta,
            400.0,
            800.0,
            rot(PORTA, [500.0, 0.0, 0.0]),
        ),
    );
    let v = corte(&p, m, None);
    assert!(v.avisos.is_empty(), "{:?}", v.avisos);
    assert_eq!(cadeias(&v, false), ["600", "18|600", "618"]);
    // A seção da porta (h 0 a 18, v 0 a 800) é o contorno que sai.
    let contorno = segmentos(&v, camadas::MOVEL);
    assert!(tem_retangulo(&contorno, 0.0, 0.0, 18.0, 800.0));
}

#[test]
fn movel_sem_chapas_sai_com_aviso() {
    let mut p = Projeto::novo("t");
    let amb = ambiente(&mut p, "A", None);
    let m = movel_nu(&mut p, amb, "Vazio");
    let v = corte(&p, m, Some(450.0));
    assert!(v.documento.modelo.is_empty());
    assert_eq!(codigos(&v), vec![CodigoDeAviso::MovelSemChapas]);
}

#[test]
fn cotas_desligadas_nao_saem_mas_o_titulo_fica() {
    let (p, m) = caixa_com_porta();
    let parametros = ParametrosVista {
        escala: 20.0,
        cotas: false,
        ..ParametrosVista::default()
    };
    let v = gerar_detalhe_de_marcenaria(
        &p,
        m,
        ConteudoDaMarcenaria::Corte {
            trecho: 0,
            posicao: Some(mm(450.0)),
        },
        &parametros,
    );
    assert!(cotas(&v).is_empty());
    assert!(
        v.documento
            .modelo
            .iter()
            .any(|e| matches!(&e.forma, Forma2D::Texto(t) if t.valor == "CORTE")),
        "título CORTE"
    );
}

/// A projeção do corte do trecho A com a posição dada, para religar as cotas.
fn projecao_corte(m: Id<Movel>, posicao: Option<f64>) -> ProjecaoDaVista {
    ProjecaoDaVista::DetalheDeMarcenaria {
        movel: m,
        conteudo: ConteudoDaMarcenaria::Corte {
            trecho: 0,
            posicao: posicao.map(mm),
        },
    }
}

fn par_1_20() -> ParametrosVista {
    ParametrosVista {
        escala: 20.0,
        ..ParametrosVista::default()
    }
}

/// A chapa do móvel com o papel dado (a primeira, se houver mais de uma).
fn id_da_chapa(p: &Projeto, m: Id<Movel>, papel: Papel) -> Id<Chapa> {
    p.chapas_do_movel(m)
        .find(|(_, c)| c.papel == papel)
        .map(|(id, _)| id)
        .expect("chapa do papel")
}

/// Cada cota do desenho pelo id: as duas pontas e o texto. Religar não muda o id da cota.
type Foto = BTreeMap<String, ((f64, f64, f64), (f64, f64, f64), String)>;

fn foto_das_cotas(d: &Documento2D) -> Foto {
    let mut saida = BTreeMap::new();
    for e in &d.modelo {
        if let Forma2D::Cota(c) = &e.forma {
            let p13 = (c.ponto13.x, c.ponto13.y, c.ponto13.z);
            let p14 = (c.ponto14.x, c.ponto14.y, c.ponto14.z);
            saida.insert(e.id.uuid().to_string(), (p13, p14, texto_da_cota(d, c)));
        }
    }
    saida
}

/// Muda a profundidade do móvel: a largura (em Y) de base, tampo e laterais vai para `nova`.
fn mudar_profundidade(p: &mut Projeto, m: Id<Movel>, nova: f64) {
    let ids: Vec<Id<Chapa>> = p
        .chapas_do_movel(m)
        .filter(|(_, c)| {
            matches!(
                c.papel,
                Papel::Base | Papel::Tampo | Papel::LateralEsquerda | Papel::LateralDireita
            )
        })
        .map(|(id, _)| id)
        .collect();
    p.transacao("mudar profundidade", |tx| {
        for id in ids {
            tx.alterar(id, |c: &mut Chapa| c.largura = mm(nova))?;
        }
        Ok(())
    })
    .expect("mudar profundidade");
}

/// Os textos de um documento (cotas e textos), ordenados.
fn textos_de(d: &Documento2D) -> Vec<String> {
    let mut saida: Vec<String> = d
        .modelo
        .iter()
        .filter_map(|e| match &e.forma {
            Forma2D::Cota(c) => Some(texto_da_cota(d, c)),
            Forma2D::Texto(t) => Some(t.valor.clone()),
            _ => None,
        })
        .collect();
    saida.sort();
    saida
}

fn contar_hachuras(d: &Documento2D) -> usize {
    d.modelo
        .iter()
        .filter(|e| matches!(e.forma, Forma2D::Hachura(_)))
        .count()
}

/// Uma cota linear com a ponta 0 ligada ao canto `canto` (x_max, y_max, z_max) da chapa.
fn cota_ligada(chapa: Id<Chapa>, canto: [bool; 3]) -> Cota {
    let mut c = Cota {
        tipo: TipoCota::Linear,
        estilo: "AX-COTA".into(),
        ponto13: Vetor3D::novo(0.0, 0.0, 0.0),
        ponto14: Vetor3D::novo(0.0, 0.0, 0.0),
        ..Cota::default()
    };
    c.ligacoes[0].objeto = Some(LigacaoObjeto {
        objeto: IdQualquer {
            tabela: NomeTabela::Chapas,
            id: chapa.uuid(),
        },
        referencia: ReferenciaObjeto::Chapa {
            x_max: canto[0],
            y_max: canto[1],
            z_max: canto[2],
        },
        vista: 0,
    });
    c
}

fn documento_com(c: Cota) -> Documento2D {
    let mut d = Documento2D::novo();
    d.modelo.push(Entidade2D::nova(Forma2D::Cota(c)));
    d
}

fn cota_do(d: &Documento2D) -> &Cota {
    match &d.modelo[0].forma {
        Forma2D::Cota(c) => c,
        o => panic!("não é cota: {o:?}"),
    }
}

#[test]
fn chapa_deslocada_7_3_mm_em_y_leva_a_cota_junto() {
    let (mut p, m) = caixa_com_porta();
    let tampo = id_da_chapa(&p, m, Papel::Tampo);
    p.transacao("deslocar tampo", |tx| {
        tx.alterar(tampo, |c: &mut Chapa| c.posicao.translacao[1] += 7.3)
    })
    .expect("deslocar tampo");
    let v = corte(&p, m, Some(450.0));
    assert!(v.avisos.is_empty(), "{:?}", v.avisos);
    // O tampo vai de y 7,3 a 607,3 e sai cortado em h -607,3 a -7,3 (z 782 a 800).
    let contorno = segmentos(&v, camadas::MOVEL);
    assert!(tem_retangulo(&contorno, -607.3, 782.0, -7.3, 800.0));
    // Em cima, as pontas são -18 (frente), 0, 7,3 (tampo), 600 (base) e 607,3 (tampo): 625,3 no total.
    let textos = textos_das_cotas(&v);
    for esperado in ["7,3", "592,7", "625,3"] {
        assert!(
            textos.iter().any(|t| t == esperado),
            "{esperado} em {textos:?}"
        );
    }
}

#[test]
fn religar_depois_de_mudar_o_movel_e_igual_a_regerar() {
    let plano = Some(450.0);
    let par = par_1_20();
    let (mut p, m) = caixa_com_porta();
    let mut v = corte(&p, m, plano);
    let inicial = foto_das_cotas(&v.documento);
    // Sem mudar nada, religar não altera o documento.
    let avisos = religar_cotas(&p, &mut v.documento, &projecao_corte(m, plano), &par);
    assert!(avisos.is_empty(), "{avisos:?}");
    assert_eq!(foto_das_cotas(&v.documento), inicial);
    // Profundidade de 600 para 700 (mudança inteira de 100 mm): religar dá o mesmo que gerar de novo.
    mudar_profundidade(&mut p, m, 700.0);
    let avisos = religar_cotas(&p, &mut v.documento, &projecao_corte(m, plano), &par);
    assert!(avisos.is_empty(), "{avisos:?}");
    let novo = corte(&p, m, plano);
    assert_eq!(
        foto_das_cotas(&v.documento),
        foto_das_cotas(&novo.documento)
    );
    assert!(
        textos_das_cotas(&v).iter().any(|t| t == "700"),
        "{:?}",
        textos_das_cotas(&v)
    );
    // Meio milímetro a mais, a partir de 600: a cota de 600 passa a "600,5" e a casa cresce.
    let (mut p2, m2) = caixa_com_porta();
    let mut v2 = corte(&p2, m2, plano);
    mudar_profundidade(&mut p2, m2, 600.5);
    let avisos = religar_cotas(&p2, &mut v2.documento, &projecao_corte(m2, plano), &par);
    assert!(avisos.is_empty(), "{avisos:?}");
    let novo2 = corte(&p2, m2, plano);
    assert_eq!(
        foto_das_cotas(&v2.documento),
        foto_das_cotas(&novo2.documento)
    );
    assert!(
        textos_das_cotas(&v2).iter().any(|t| t == "600,5"),
        "{:?}",
        textos_das_cotas(&v2)
    );
}

#[test]
fn dxf_ida_e_volta_leva_textos_texto_movido_ponto_e_hachuras() {
    let (p, m) = caixa_com_porta();
    let mut v = corte(&p, m, Some(450.0));
    // Uma cota com o texto ainda na posição padrão é movida à mão: o DXF leva a posição dele.
    // (A cadeia do corte já põe alguns textos fora do padrão, com a 279 = 2; esses ficam como estão.)
    let mut movida = false;
    for e in v.documento.modelo.iter_mut() {
        if let Forma2D::Cota(c) = &mut e.forma
            && !movida
            && !c.texto_movido
        {
            c.texto_movido = true;
            c.ponto_texto = Vetor3D::novo(c.ponto_texto.x + 12.5, c.ponto_texto.y + 7.25, 0.0);
            movida = true;
        }
    }
    assert!(movida, "há cota para mover");
    let gravado = para_dxf(&v).expect("gravar o DXF");
    let lido = ler_dxf(&gravado.bytes).expect("ler o DXF");
    assert_eq!(textos_de(&lido.documento), textos_de(&v.documento));
    assert_eq!(
        contar_hachuras(&lido.documento),
        contar_hachuras(&v.documento)
    );
    // Os textos movidos (posição e flag) voltam iguais, a 0,001 mm.
    let movidos = |d: &Documento2D| -> Vec<(f64, f64)> {
        let mut pts: Vec<(f64, f64)> = d
            .modelo
            .iter()
            .filter_map(|e| match &e.forma {
                Forma2D::Cota(c) if c.texto_movido => Some((c.ponto_texto.x, c.ponto_texto.y)),
                _ => None,
            })
            .collect();
        pts.sort_by(|a, b| a.partial_cmp(b).expect("coordenadas finitas"));
        pts
    };
    let antes = movidos(&v.documento);
    let depois = movidos(&lido.documento);
    assert_eq!(antes.len(), depois.len(), "{antes:?} / {depois:?}");
    for (a, b) in antes.iter().zip(&depois) {
        assert!(
            (a.0 - b.0).abs() < 0.001 && (a.1 - b.1).abs() < 0.001,
            "{a:?} / {b:?}"
        );
    }
}

#[test]
fn na_prancha_plano_fora_do_movel_fica_indisponivel_e_plano_dentro_fica_pronto() {
    let (mut p, m) = caixa_com_porta();
    let fora = vista_nova(
        &mut p,
        "Corte fora",
        20,
        TipoDaVista::DetalheDeMarcenaria {
            movel: m,
            conteudo: ConteudoDaMarcenaria::Corte {
                trecho: 0,
                posicao: Some(mm(-10.0)),
            },
        },
    );
    let g = gerar_vista(&p, fora, Default::default(), &Default::default());
    match &g.estado {
        EstadoDaVista::Indisponivel(motivo) => {
            assert_eq!(motivo, "O plano do corte passa fora do trecho A do móvel.")
        }
        outro => panic!("a vista deveria estar indisponível: {outro:?}"),
    }
    assert!(g.exibicao.primitivas.is_empty());
    let dentro = vista_nova(
        &mut p,
        "Corte dentro",
        20,
        TipoDaVista::DetalheDeMarcenaria {
            movel: m,
            conteudo: ConteudoDaMarcenaria::Corte {
                trecho: 0,
                posicao: Some(mm(450.0)),
            },
        },
    );
    let g = gerar_vista(&p, dentro, Default::default(), &Default::default());
    assert!(matches!(g.estado, EstadoDaVista::Pronta), "{:?}", g.estado);
    assert!(!g.exibicao.primitivas.is_empty());
}

#[test]
fn porta_de_0_a_400_e_sem_porta_nao_cortam_frente_e_em_cima_so_sai_o_total() {
    for porta in [Some((0.0, 400.0)), None] {
        let mut p = Projeto::novo("t");
        let amb = ambiente(&mut p, "A", None);
        let mat = material(&mut p);
        let m = movel_nu(&mut p, amb, "Armário");
        inserir(
            &mut p,
            chapa(m, mat, Papel::Base, 900.0, 600.0, rot(IDENT, [0.0; 3])),
        );
        inserir(
            &mut p,
            chapa(
                m,
                mat,
                Papel::Tampo,
                900.0,
                600.0,
                rot(IDENT, [0.0, 0.0, 782.0]),
            ),
        );
        if let Some((x0, x1)) = porta {
            inserir(
                &mut p,
                chapa(
                    m,
                    mat,
                    Papel::Porta,
                    x1 - x0,
                    800.0,
                    rot(PORTA, [x0, 0.0, 0.0]),
                ),
            );
        }
        let v = corte(&p, m, None);
        assert!(v.avisos.is_empty(), "{porta:?}: {:?}", v.avisos);
        // Plano em 450: a porta (0 a 400) fica na frente dele e não sai em seção.
        let contorno = segmentos(&v, camadas::MOVEL);
        assert!(
            !tem_retangulo(&contorno, 0.0, 0.0, 18.0, 800.0),
            "{porta:?}"
        );
        // Em cima e embaixo só o total 600 (base e tampo), sem o 618 da cadeia com a frente.
        assert_eq!(cadeias(&v, false), ["600", "600"], "{porta:?}");
    }
}

#[test]
fn corte_da_caixa_sai_desenhado_e_o_trecho_que_o_movel_nao_tem_sai_indisponivel() {
    let (mut p, m) = caixa_com_porta();
    let v = corte(&p, m, None);
    assert!(!v.documento.modelo.is_empty());
    assert!(
        !codigos(&v).iter().any(|c| matches!(
            c,
            CodigoDeAviso::AindaNaoDisponivel | CodigoDeAviso::VistaInvalida
        )),
        "{:?}",
        v.avisos
    );
    let inteiro = vista_nova(
        &mut p,
        "Corte da caixa",
        20,
        TipoDaVista::DetalheDeMarcenaria {
            movel: m,
            conteudo: ConteudoDaMarcenaria::Corte {
                trecho: 0,
                posicao: None,
            },
        },
    );
    let g = gerar_vista(&p, inteiro, Default::default(), &Default::default());
    assert!(matches!(g.estado, EstadoDaVista::Pronta), "{:?}", g.estado);
    assert!(!g.exibicao.primitivas.is_empty());
    let sem_trecho = vista_nova(
        &mut p,
        "Corte sem o trecho B",
        20,
        TipoDaVista::DetalheDeMarcenaria {
            movel: m,
            conteudo: ConteudoDaMarcenaria::Corte {
                trecho: 1,
                posicao: Some(mm(100.0)),
            },
        },
    );
    let g = gerar_vista(&p, sem_trecho, Default::default(), &Default::default());
    match &g.estado {
        EstadoDaVista::Indisponivel(motivo) => {
            assert_eq!(motivo, "O móvel não tem o trecho B: ele tem 1 trecho(s).")
        }
        outro => panic!("deveria estar indisponível: {outro:?}"),
    }
}

/// Um balcão de dois trechos ("A" e "B") com um canto cego entre eles: a receita mínima que a
/// validação aceita (o segundo trecho copia o primeiro, sem frentes, com outro nó de vão).
fn movel_de_dois_trechos() -> (Projeto, Id<Movel>) {
    let mut p = Projeto::novo("t");
    let amb = ambiente(&mut p, "A", None);
    let m = movel(
        &mut p,
        amb,
        "Balcão",
        Transformacao::translacao(0.0, 0.0, 0.0),
        (900.0, 600.0, 800.0),
    );
    let mat = material(&mut p);
    let caixa = Caixa {
        largura: mm(450.0),
        altura: mm(720.0),
        profundidade: mm(560.0),
        material_caixa: mat,
        material_fundo: mat,
        material_frente: mat,
        material_fita_caixa: None,
        material_fita_frente: None,
        tampo: Tampo::Travessas { largura: mm(80.0) },
        base: Base::Pes {
            altura: mm(100.0),
            recuo_rodape: mm(50.0),
        },
        lateral_a_vista: [false, false],
    };
    let vazio = || Vao {
        no: 0,
        conteudo: Conteudo::Livre(Vec::new()),
    };
    let mut receita = Receita::um_trecho(
        1,
        caixa,
        vazio(),
        Vec::new(),
        PadraoConstrutivo::default(),
        1,
    );
    let mut segundo = receita.trechos[0].clone();
    segundo.interior = Vao {
        no: 101,
        conteudo: Conteudo::Livre(Vec::new()),
    };
    receita.trechos.push(segundo);
    receita.cantos = vec![Canto {
        virada: Lado::Esquerda,
        passa: Passa::Primeiro,
        tipo: TipoDeCanto::Cego,
        regua: Medida::ZERO,
    }];
    receita.proximo_no = 200;
    p.transacao("receita de dois trechos", |tx| {
        tx.alterar(m, |mv: &mut Movel| mv.receita = Some(receita))
    })
    .expect("receita de dois trechos");
    (p, m)
}

#[test]
fn movel_de_dois_trechos_no_corte_aceita_a_e_b_e_recusa_o_c() {
    let (p, m) = movel_de_dois_trechos();
    p.validar().expect("a receita de dois trechos é válida");
    // O A tem as chapas do móvel e sai desenhado.
    let a = corte(&p, m, None);
    assert!(
        !codigos(&a).contains(&CodigoDeAviso::VistaInvalida),
        "{:?}",
        a.avisos
    );
    assert!(!a.documento.modelo.is_empty());
    // O B não tem chapas: sai vazio com um só aviso, de móvel sem chapas.
    let b = gerar(
        &p,
        m,
        ConteudoDaMarcenaria::Corte {
            trecho: 1,
            posicao: Some(mm(100.0)),
        },
    );
    assert!(b.documento.modelo.is_empty());
    assert_eq!(b.avisos.len(), 1, "{:?}", b.avisos);
    assert_eq!(b.avisos[0].codigo, CodigoDeAviso::MovelSemChapas);
    assert_eq!(b.avisos[0].objeto, Some(IdQualquer::de(m)));
    // O C não existe: recusado com a frase do trecho.
    let c = gerar(
        &p,
        m,
        ConteudoDaMarcenaria::Corte {
            trecho: 2,
            posicao: None,
        },
    );
    assert!(c.documento.modelo.is_empty());
    assert_eq!(c.avisos.len(), 1, "{:?}", c.avisos);
    assert_eq!(c.avisos[0].codigo, CodigoDeAviso::VistaInvalida);
    assert_eq!(c.avisos[0].objeto, Some(IdQualquer::de(m)));
    assert_eq!(
        c.avisos[0].mensagem,
        "O móvel não tem o trecho C: ele tem 2 trecho(s)."
    );
}

#[test]
fn ligacao_a_lateral_direita_e_avaliada_e_a_de_outro_movel_fica_parada() {
    let mut p = Projeto::novo("t");
    let amb = ambiente(&mut p, "A", None);
    let m = movel(
        &mut p,
        amb,
        "Armário",
        Transformacao::identidade(),
        (900.0, 600.0, 800.0),
    );
    let outro = movel_em(&mut p, amb, "Outro", 2000.0, 0.0, (900.0, 600.0, 800.0));
    let lateral = id_da_chapa(&p, m, Papel::LateralDireita);
    let proj = projecao_corte(m, Some(450.0));
    let par = par_1_20();
    // Canto de x máximo, y mínimo e z máximo: na projeção do corte, h = -y e v = z, então (0, 800).
    let mut d = documento_com(cota_ligada(lateral, [true, false, true]));
    let avisos = religar_cotas(&p, &mut d, &proj, &par);
    assert!(avisos.is_empty(), "{avisos:?}");
    let c = cota_do(&d);
    assert!(
        c.ponto13.x.abs() < 1e-6 && (c.ponto13.y - 800.0).abs() < 1e-6,
        "ponta em {:?}",
        (c.ponto13.x, c.ponto13.y)
    );
    // Canto de y máximo: (-600, 800).
    let mut d = documento_com(cota_ligada(lateral, [true, true, true]));
    let avisos = religar_cotas(&p, &mut d, &proj, &par);
    assert!(avisos.is_empty(), "{avisos:?}");
    let c = cota_do(&d);
    assert!(
        (c.ponto13.x + 600.0).abs() < 1e-6 && (c.ponto13.y - 800.0).abs() < 1e-6,
        "ponta em {:?}",
        (c.ponto13.x, c.ponto13.y)
    );
    // Chapa de outro móvel: a ligação fica, a cota para e sai um aviso de não avaliável.
    let de_outro = id_da_chapa(&p, outro, Papel::LateralDireita);
    let mut d = documento_com(cota_ligada(de_outro, [true, false, true]));
    let antes = cota_do(&d).clone();
    let avisos = religar_cotas(&p, &mut d, &proj, &par);
    assert_eq!(avisos.len(), 1, "{avisos:?}");
    assert_eq!(avisos[0].codigo, CodigoDeAviso::LigacaoNaoAvaliavel);
    let depois = cota_do(&d);
    assert_eq!(depois.ligacoes[0].objeto, antes.ligacoes[0].objeto);
    assert_eq!(depois.ponto13, antes.ponto13, "a cota para");
}

#[test]
fn peca_antes_do_plano_so_da_a_ponta_da_cota() {
    // Base e porta de 0 a 400 ficam antes do plano 450 (não se desenham); só o tampo é cortado. A
    // altura vem das cortadas (782 e 800), e o z = 0 da ponta de baixo sai só da base: sem ela não
    // sai a cadeia 782|18 = 800.
    let mut p = Projeto::novo("t");
    let amb = ambiente(&mut p, "A", None);
    let mat = material(&mut p);
    let m = movel_nu(&mut p, amb, "Armário");
    inserir(
        &mut p,
        chapa(m, mat, Papel::Base, 400.0, 600.0, rot(IDENT, [0.0; 3])),
    );
    inserir(
        &mut p,
        chapa(
            m,
            mat,
            Papel::Tampo,
            900.0,
            600.0,
            rot(IDENT, [0.0, 0.0, 782.0]),
        ),
    );
    inserir(
        &mut p,
        chapa(m, mat, Papel::Porta, 400.0, 800.0, rot(PORTA, [0.0; 3])),
    );
    let v = corte(&p, m, Some(450.0));
    let textos = textos_das_cotas(&v);
    for esperado in ["782", "18", "800"] {
        assert!(
            textos.iter().any(|t| t == esperado),
            "{esperado} em {textos:?}"
        );
    }
}

// --- Correção 1: a cota mede a seção desenhada ---

/// Um recorte retangular da chapa, de (x0, y0) a (x1, y1) na face.
fn recorte(x0: f64, y0: f64, x1: f64, y1: f64) -> Usinagem {
    recorte_de(&[(x0, y0), (x1, y0), (x1, y1), (x0, y1)])
}

fn recorte_de(pontos: &[(f64, f64)]) -> Usinagem {
    Usinagem::Recorte {
        contorno: pontos
            .iter()
            .map(|&(x, y)| Ponto2::novo(mm(x), mm(y)))
            .collect(),
        origem: OrigemUsinagem::Manual,
        fita: None,
    }
}

/// A caixa sem porta com uma prateleira de 864 x 580 em (18, 0, 400) com o recorte dado.
fn caixa_com_prateleira(usinagem: Usinagem) -> (Projeto, Id<Movel>, Id<Chapa>) {
    let (mut p, m) = caixa_com_porta();
    let mat = material(&mut p);
    let mut c = chapa(
        m,
        mat,
        Papel::PrateleiraFixa,
        864.0,
        580.0,
        rot(IDENT, [18.0, 0.0, 400.0]),
    );
    c.usinagens.push(usinagem);
    let id = inserir(&mut p, c);
    (p, m, id)
}

/// Quantas pontas de cota não têm ligação.
fn pontas_soltas(v: &Vista) -> usize {
    cotas(v)
        .iter()
        .flat_map(|c| &c.ligacoes[..2])
        .filter(|l| l.objeto.is_none())
        .count()
}

#[test]
fn prateleira_em_l_e_cotada_pela_secao_e_a_aba_aparece_atras() {
    // A prateleira perde o canto da frente de x 0 a 600 da chapa (18 a 618 do móvel), 250 de fundo.
    // No plano 450 a seção vai de y 250 a 580; a aba, de y 0 a 580, começa em x 618.
    let (p, m, _) = caixa_com_prateleira(recorte(0.0, 0.0, 600.0, 250.0));
    let v = corte(&p, m, Some(450.0));
    assert!(v.avisos.is_empty(), "{:?}", v.avisos);
    let contorno = segmentos(&v, camadas::MOVEL);
    assert!(tem_retangulo(&contorno, -580.0, 400.0, -250.0, 418.0));
    // Pela caixa seria 580|20.
    assert_eq!(cadeias(&v, false), ["600", "250|330|20", "18|600", "618"]);
    // O degrau não é canto de chapa: a ponta dele sai solta nas duas cotas que a dividem.
    assert_eq!(pontas_soltas(&v), 2);
    // A aba: as duas arestas, de h -250 até a porta (h 0), que tapa a borda da frente dela.
    let atras = segmentos(&v, camadas::CHAPA);
    assert!(tem_lado(&atras, (-250.0, 400.0), (0.0, 400.0)), "{atras:?}");
    assert!(tem_lado(&atras, (-250.0, 418.0), (0.0, 418.0)), "{atras:?}");
    // No plano 700 o corte já passa na aba: cota inteira, tudo ligado, nada além da seção.
    let v = corte(&p, m, Some(700.0));
    assert_eq!(cadeias(&v, false), ["600", "580|20", "18|600", "618"]);
    assert_eq!(pontas_soltas(&v), 0);
    assert_eq!(segmentos(&v, camadas::CHAPA).len(), 1);
}

#[test]
fn degrau_do_l_nao_se_liga_ao_canto_de_outra_chapa_no_mesmo_y() {
    // Outra prateleira, embaixo, com a frente em y 250: é coincidência, e o degrau da de cima não
    // pode seguir essa chapa ao religar.
    let (mut p, m, _) = caixa_com_prateleira(recorte(0.0, 0.0, 600.0, 250.0));
    let mat = material(&mut p);
    let posicao = rot(IDENT, [18.0, 250.0, 200.0]);
    inserir(
        &mut p,
        chapa(m, mat, Papel::PrateleiraFixa, 864.0, 300.0, posicao),
    );
    let v = corte(&p, m, Some(450.0));
    assert_eq!(
        cadeias(&v, false),
        ["600", "250|300|50", "250|330|20", "18|600", "618"]
    );
    assert_eq!(pontas_soltas(&v), 2);
}

#[test]
fn ponta_solta_fica_parada_ao_religar_e_as_outras_acompanham() {
    let (mut p, m, id) = caixa_com_prateleira(recorte(0.0, 0.0, 600.0, 250.0));
    let (plano, par) = (Some(450.0), par_1_20());
    let mut v = corte(&p, m, plano);
    let antes = foto_das_cotas(&v.documento);
    let proj = projecao_corte(m, plano);
    assert!(religar_cotas(&p, &mut v.documento, &proj, &par).is_empty());
    assert_eq!(foto_das_cotas(&v.documento), antes, "nada mudou no móvel");
    // A prateleira cresce 10 mm atrás: 330 vira 340 e 20 vira 10; o degrau continua em 250.
    p.transacao("crescer", |tx| {
        tx.alterar(id, |c: &mut Chapa| c.largura = mm(590.0))
    })
    .expect("crescer");
    assert!(religar_cotas(&p, &mut v.documento, &proj, &par).is_empty());
    assert!(
        cadeias(&v, false).contains(&"250|340|10".to_string()),
        "{:?}",
        cadeias(&v, false)
    );
}

#[test]
fn chanfro_e_cotado_no_ponto_em_que_o_plano_o_cruza() {
    // Chanfro de (0, 300) a (600, 0) na chapa: em x 432 da chapa (plano 450) a frente fica em y 84.
    let (p, m, _) = caixa_com_prateleira(recorte_de(&[(0.0, 0.0), (600.0, 0.0), (0.0, 300.0)]));
    let v = corte(&p, m, Some(450.0));
    assert!(v.avisos.is_empty(), "{:?}", v.avisos);
    assert!(
        cadeias(&v, false).contains(&"84|496|20".to_string()),
        "{:?}",
        cadeias(&v, false)
    );
    assert!(tem_retangulo(
        &segmentos(&v, camadas::MOVEL),
        -580.0,
        400.0,
        -84.0,
        418.0
    ));
}

#[test]
fn chapa_que_o_plano_so_cruza_no_vazio_do_recorte_nao_e_cotada() {
    // O recorte tira a prateleira inteira de x 300 a 600 da chapa (318 a 618 do móvel): no plano
    // 450 não há seção dela. Não entra na profundidade nem na altura; o pedaço da direita aparece
    // atrás, com as duas arestas de h -580 a 0.
    let (p, m, _) = caixa_com_prateleira(recorte(300.0, 0.0, 600.0, 580.0));
    let v = corte(&p, m, Some(450.0));
    assert!(v.avisos.is_empty(), "{:?}", v.avisos);
    assert_eq!(contar_hachuras(&v.documento), 3, "base, tampo e porta");
    assert_eq!(cadeias(&v, false), ["600", "18|600", "618"]);
    assert_eq!(cadeias(&v, true), ["800", "18|764|18"]);
    let atras = segmentos(&v, camadas::CHAPA);
    assert!(tem_lado(&atras, (-580.0, 400.0), (0.0, 400.0)), "{atras:?}");
    assert!(tem_lado(&atras, (-580.0, 418.0), (0.0, 418.0)), "{atras:?}");
}

#[test]
fn boca_do_rasgo_de_chapa_com_aba_nao_sai_riscada() {
    // Base em L com o rasgo do fundo: a aba passa da seção, mas a boca do rasgo (h -583 a -577, em
    // v 18) continua aberta.
    let (p, m) = base_com(vec![recorte(0.0, 0.0, 600.0, 250.0), rasgo(0.0, 900.0)]);
    let v = corte(&p, m, Some(450.0));
    // Área: 350 x 18 menos 6 x 8.
    assert!((area_das_hachuras(&v) - 6_252.0).abs() < 0.01);
    let atras = segmentos(&v, camadas::CHAPA);
    assert_eq!(atras.len(), 3, "só os três lados da aba: {atras:?}");
    assert!(tem_lado(&atras, (0.0, 0.0), (0.0, 18.0)), "{atras:?}");
    assert!(
        atras.iter().all(|(a, b)| a.0.min(b.0) >= -250.0 - TOL),
        "{atras:?}"
    );
}

#[test]
fn chapa_inclinada_a_30_graus_sai_hachurada_e_fora_das_cotas() {
    // 864 x 300 x 18 girada 30 graus em torno de X, com o canto em (18, 100, 400). Com cos 30 =
    // 0,866025 e sen 30 = 0,5, os cantos (y, z) da seção são (100, 400), (359,808, 550),
    // (350,808, 565,588) e (91, 415,588).
    let (sen, cos) = (0.5, 0.75_f64.sqrt());
    let giro = [[1.0, 0.0, 0.0], [0.0, cos, -sen], [0.0, sen, cos]];
    let (mut p, m) = caixa_com_porta();
    let mat = material(&mut p);
    inserir(
        &mut p,
        chapa(
            m,
            mat,
            Papel::PrateleiraFixa,
            864.0,
            300.0,
            rot(giro, [18.0, 100.0, 400.0]),
        ),
    );
    let v = corte(&p, m, Some(450.0));
    let cantos = [
        (-100.0, 400.0),
        (-359.808, 550.0),
        (-350.808, 565.588),
        (-91.0, 415.588),
    ];
    let contorno = segmentos(&v, camadas::MOVEL);
    for k in 0..4 {
        assert!(tem_lado(&contorno, cantos[k], cantos[(k + 1) % 4]), "{k}");
    }
    // Base, tampo (10 800 cada), porta (14 400) e a inclinada (300 x 18 = 5 400).
    assert_eq!(contar_hachuras(&v.documento), 4);
    assert!((area_das_hachuras(&v) - 41_400.0).abs() < 1.0);
    assert_eq!(cadeias(&v, false), ["600", "18|600", "618"]);
    assert_eq!(cadeias(&v, true), ["800", "18|764|18"]);
    assert_eq!(codigos(&v), [CodigoDeAviso::CotasIncompletas]);
    assert!(
        v.avisos[0].mensagem.starts_with("1 peça(s) inclinada(s)"),
        "{:?}",
        v.avisos
    );
}

#[test]
fn porta_inclinada_cortada_tambem_avisa() {
    // Frente não conta na caixa do trecho, mas a cortada inclinada fica sem medida do mesmo jeito.
    let (sen, cos) = (0.5, 0.75_f64.sqrt());
    let (mut p, m) = caixa_com_porta();
    let porta = id_da_chapa(&p, m, Papel::Porta);
    p.transacao("girar a porta", |tx| {
        tx.alterar(porta, |c: &mut Chapa| {
            // A porta girada 30 graus em torno de Z, com a dobradiça em x 0.
            c.posicao.rotacao =
                [[cos, 0.0, sen], [-sen, 0.0, cos], [0.0, 1.0, 0.0]].map(|l| [l[0], l[1], -l[2]]);
        })
    })
    .expect("girar a porta");
    let v = corte(&p, m, Some(450.0));
    assert_eq!(codigos(&v), [CodigoDeAviso::CotasIncompletas]);
    assert_eq!(contar_hachuras(&v.documento), 3, "a porta sai cortada");
}

#[test]
fn gaveta_sem_a_traseira_no_plano_e_corte_sem_profundidade_avisam() {
    // Só a contrafrente cortada: não há o que medir, e o aviso sai. (Chapa com chave pede receita: a
    // de dois trechos tem as chapas da caixa no A.)
    let (mut p, m) = movel_de_dois_trechos();
    let mat = material(&mut p);
    let gerada = |papel: Papel, y: f64| {
        let mut c = chapa(
            m,
            mat,
            papel.clone(),
            800.0,
            120.0,
            rot(PORTA, [50.0, y, 200.0]),
        );
        c.origem = modelo::Origem::Gerada {
            chave: modelo::Chave::no_trecho(0, 7, papel, 0),
        };
        c
    };
    let (contra, traseira) = (
        gerada(Papel::ContrafrenteGaveta, 38.0),
        gerada(Papel::TraseiraGaveta, 520.0),
    );
    inserir(&mut p, contra);
    let v = corte(&p, m, Some(450.0));
    assert_eq!(codigos(&v), [CodigoDeAviso::CotasIncompletas]);
    assert_eq!(cadeias(&v, false), ["600", "18|600", "618"]);
    // Com a traseira: de y 20 a 520, sem aviso.
    inserir(&mut p, traseira);
    let v = corte(&p, m, Some(450.0));
    assert!(v.avisos.is_empty(), "{:?}", v.avisos);
    assert_eq!(cadeias(&v, false), ["600", "500", "18|600", "618"]);
    // Só uma lateral cortada: há seção e nenhuma medida de profundidade.
    let mut p = Projeto::novo("t");
    let amb = ambiente(&mut p, "A", None);
    let m = movel(
        &mut p,
        amb,
        "Armário",
        Transformacao::identidade(),
        (900.0, 600.0, 800.0),
    );
    let sobram: Vec<Id<Chapa>> = p
        .chapas_do_movel(m)
        .filter(|(_, c)| c.papel != Papel::LateralEsquerda && c.papel != Papel::LateralDireita)
        .map(|(id, _)| id)
        .collect();
    p.transacao("tirar", |tx| {
        for id in sobram {
            tx.remover(id)?;
        }
        Ok(())
    })
    .expect("tirar");
    let v = corte(&p, m, Some(9.0));
    assert_eq!(contar_hachuras(&v.documento), 1);
    assert!(cadeias(&v, false).is_empty());
    assert_eq!(codigos(&v), [CodigoDeAviso::CotasIncompletas]);
}

#[test]
fn rebaixo_de_cinco_pontos_sai_sem_o_entalhe_e_avisa() {
    let rebaixo = Usinagem::Rebaixo {
        face: Face::Principal,
        contorno: [
            (300.0, 100.0),
            (600.0, 100.0),
            (600.0, 200.0),
            (450.0, 250.0),
            (300.0, 200.0),
        ]
        .iter()
        .map(|&(x, y)| Ponto2::novo(mm(x), mm(y)))
        .collect(),
        profundidade: mm(8.0),
        origem: OrigemUsinagem::Manual,
    };
    let (p, m) = base_com(vec![rebaixo]);
    let v = corte(&p, m, Some(450.0));
    assert_eq!(codigos(&v), [CodigoDeAviso::SecaoSimplificada]);
    assert!((area_das_hachuras(&v) - 10_800.0).abs() < 0.01);
}

#[test]
fn gerar_de_novo_da_o_mesmo_documento() {
    let (p, m, _) = caixa_com_prateleira(recorte(0.0, 0.0, 600.0, 250.0));
    let (a, b) = (corte(&p, m, None), corte(&p, m, None));
    assert_eq!(a.documento, b.documento);
    assert_eq!(a.avisos, b.avisos);
}

#[test]
fn titulo_so_sai_quando_a_vista_pede_titulo() {
    let (p, m) = caixa_com_porta();
    let titulos = |titulo: bool| {
        let parametros = ParametrosVista {
            titulo,
            ..par_1_20()
        };
        let conteudo = ConteudoDaMarcenaria::Corte {
            trecho: 0,
            posicao: None,
        };
        let v = gerar_detalhe_de_marcenaria(&p, m, conteudo, &parametros);
        let textos = v.documento.modelo.iter();
        textos
            .filter(|e| matches!(&e.forma, Forma2D::Texto(_)))
            .count()
    };
    assert_eq!((titulos(true), titulos(false)), (1, 0));
}

#[test]
fn linha_da_prateleira_nao_passa_do_meio_do_vao_ate_a_de_cima() {
    // Prateleiras em z 400..418 e 480..498: o vão é de 62, e a linha da de baixo cai em 418 + 31 =
    // 449, não em 518. A de cima tem o tampo a 284: linha em 498 + 100 = 598.
    let (mut p, m) = caixa_com_porta();
    let mat = material(&mut p);
    for (largura, z) in [(550.0, 400.0), (500.0, 480.0)] {
        inserir(
            &mut p,
            chapa(
                m,
                mat,
                Papel::PrateleiraFixa,
                864.0,
                largura,
                rot(IDENT, [18.0, 20.0, z]),
            ),
        );
    }
    let v = corte(&p, m, Some(450.0));
    let mut linhas: Vec<i64> = cotas(&v)
        .iter()
        .filter(|c| c.rotacao == 0.0 && c.ponto_definicao.y > 0.0 && c.ponto_definicao.y < 800.0)
        .map(|c| (c.ponto_definicao.y * 1000.0).round() as i64)
        .collect();
    linhas.sort_unstable();
    linhas.dedup();
    assert_eq!(linhas, [449_000, 598_000]);
}

#[test]
fn arremate_curto_sai_com_o_texto_no_meio_do_trecho_dele() {
    // Fechamento de 40 mm em cima (z 800 a 840). A 1:20 o "40" não cabe entre as setas: o texto sai
    // movido, centrado em v 820, na faixa do total (x -600 - 14 x 20 = -880).
    let (mut p, m) = caixa_com_porta();
    let mat = material(&mut p);
    inserir(
        &mut p,
        chapa(
            m,
            mat,
            Papel::Fechamento,
            900.0,
            40.0,
            rot(PORTA, [0.0, 20.0, 800.0]),
        ),
    );
    let v = corte(&p, m, Some(450.0));
    assert!(v.avisos.is_empty(), "{:?}", v.avisos);
    assert_eq!(cadeias(&v, true), ["800|40", "18|764|18"]);
    let todas = cotas(&v);
    let arremate = todas
        .iter()
        .find(|c| texto_da_cota(&v.documento, c) == "40")
        .expect("cota do arremate");
    assert!((arremate.ponto_definicao.x + 880.0).abs() <= TOL);
    assert!(arremate.texto_movido);
    assert!((arremate.ponto_texto.y - 820.0).abs() <= TOL);
}

// --- Correção 2: fresta e ponta com a chapa dona da borda ---

/// Se os segmentos horizontais em `v` cobrem de `h0` a `h1` (juntando os que se emendam).
fn cobre_em_v(segs: &[Seg], v: f64, h0: f64, h1: f64) -> bool {
    let mut faixas: Vec<(f64, f64)> = segs
        .iter()
        .filter(|(a, b)| (a.1 - v).abs() <= TOL && (b.1 - v).abs() <= TOL)
        .map(|(a, b)| (a.0.min(b.0), a.0.max(b.0)))
        .collect();
    faixas.sort_by(|x, y| x.0.total_cmp(&y.0));
    let mut ate = h0;
    for (a, b) in faixas {
        if a <= ate + TOL {
            ate = ate.max(b);
        }
    }
    ate >= h1 - TOL
}

/// Se alguma ponta de cota horizontal que cai em `y` (mm, h = -y) não tem ligação.
fn ponta_solta_em(v: &Vista, y: f64) -> bool {
    cotas(v)
        .iter()
        .filter(|c| c.rotacao.abs() <= 45.0)
        .any(|c| {
            [(&c.ponto13, &c.ligacoes[0]), (&c.ponto14, &c.ligacoes[1])]
                .iter()
                .any(|(ponto, lig)| (ponto.x + y).abs() <= TOL && lig.objeto.is_none())
        })
}

#[test]
fn fresta_na_secao_devolve_a_peca_de_tras_na_boca() {
    // Recorte que tira a faixa de y 200 a 400: no plano 450 a seção sai em dois pedaços (h -200 a 0
    // e -580 a -400), com a fresta entre eles. A parte de trás da prateleira aparece na boca.
    let (p, m, _) = caixa_com_prateleira(recorte(0.0, 200.0, 600.0, 400.0));
    let v = corte(&p, m, Some(450.0));
    assert!(v.avisos.is_empty(), "{:?}", v.avisos);
    let contorno = segmentos(&v, camadas::MOVEL);
    assert!(tem_retangulo(&contorno, -200.0, 400.0, 0.0, 418.0));
    assert!(tem_retangulo(&contorno, -580.0, 400.0, -400.0, 418.0));
    let atras = segmentos(&v, camadas::CHAPA);
    assert!(cobre_em_v(&atras, 400.0, -400.0, -200.0), "{atras:?}");
    assert!(cobre_em_v(&atras, 418.0, -400.0, -200.0), "{atras:?}");
}

#[test]
fn degrau_da_base_nao_se_liga_ao_canto_da_prateleira_no_mesmo_y() {
    // A base recortada de y 0 a 250 tem a borda em y 250, que é só o degrau dela (a caixa da base
    // tem canto em 0 e 600). A prateleira de y 250 a 550 tem canto nesse Y: a ponta não liga a ela.
    let (mut p, m) = caixa_com_porta();
    let base = id_da_chapa(&p, m, Papel::Base);
    p.transacao("recortar a base", |tx| {
        tx.alterar(base, |c: &mut Chapa| {
            c.usinagens.push(recorte(0.0, 0.0, 600.0, 250.0))
        })
    })
    .expect("recortar a base");
    let mat = material(&mut p);
    let prateleira = inserir(
        &mut p,
        chapa(
            m,
            mat,
            Papel::PrateleiraFixa,
            864.0,
            300.0,
            rot(IDENT, [18.0, 250.0, 400.0]),
        ),
    );
    let mut v = corte(&p, m, Some(450.0));
    assert!(
        cadeias(&v, false).contains(&"18|250|350".to_string()),
        "{:?}",
        cadeias(&v, false)
    );
    assert!(
        ponta_solta_em(&v, 250.0),
        "a ponta em y 250 ligou a outra chapa"
    );
    // Leva a prateleira para y 300 e religa: os textos não mudam e a ponta não anda.
    p.transacao("levar a prateleira para y 300", |tx| {
        tx.alterar(prateleira, |c: &mut Chapa| {
            c.posicao = rot(IDENT, [18.0, 300.0, 400.0])
        })
    })
    .expect("mover a prateleira");
    let proj = projecao_corte(m, Some(450.0));
    assert!(religar_cotas(&p, &mut v.documento, &proj, &par_1_20()).is_empty());
    assert!(
        cadeias(&v, false).contains(&"18|250|350".to_string()),
        "{:?}",
        cadeias(&v, false)
    );
    assert!(ponta_solta_em(&v, 250.0), "a ponta andou ao religar");
}

/// A caixa com a porta recortada de Z 300 a 500 até X 450 (local da porta: x = X, y = Z).
fn caixa_com_porta_recortada() -> (Projeto, Id<Movel>) {
    let (mut p, m) = caixa_com_porta();
    let porta = id_da_chapa(&p, m, Papel::Porta);
    p.transacao("recortar a porta", |tx| {
        tx.alterar(porta, |c: &mut Chapa| {
            c.usinagens.push(recorte(0.0, 300.0, 450.0, 500.0))
        })
    })
    .expect("recortar a porta");
    (p, m)
}

#[test]
fn porta_com_recorte_sai_em_dois_pedacos_e_a_espessura_fica_na_cadeia_de_cima() {
    // No plano 450, a porta (X 0 a 900, Z 0 a 800) tem o recorte até X 450: sai em Z 0 a 300 e 500 a 800.
    let (p, m) = caixa_com_porta_recortada();
    let v = corte(&p, m, Some(450.0));
    assert!(v.avisos.is_empty(), "{:?}", v.avisos);
    let contorno = segmentos(&v, camadas::MOVEL);
    assert!(tem_retangulo(&contorno, 0.0, 0.0, 18.0, 300.0));
    assert!(tem_retangulo(&contorno, 0.0, 500.0, 18.0, 800.0));
    // A espessura da porta (18) entra na cota de cima.
    assert!(
        cadeias(&v, false).iter().any(|c| c.contains("18")),
        "{:?}",
        cadeias(&v, false)
    );
}

#[test]
fn porta_recortada_no_plano_dentro_do_recorte_deixa_a_fresta_com_a_parte_de_tras() {
    // No plano 200 (dentro do recorte), a seção sai nos mesmos dois pedaços; na fresta Z 300 a 500
    // aparece a parte da porta depois de X 450, que é a peça de trás.
    let (p, m) = caixa_com_porta_recortada();
    let v = corte(&p, m, Some(200.0));
    assert!(v.avisos.is_empty(), "{:?}", v.avisos);
    let contorno = segmentos(&v, camadas::MOVEL);
    assert!(tem_retangulo(&contorno, 0.0, 0.0, 18.0, 300.0));
    assert!(tem_retangulo(&contorno, 0.0, 500.0, 18.0, 800.0));
    let atras = segmentos(&v, camadas::CHAPA);
    // Os dois lados da peça de trás (h 0 e 18) cobrem a fresta de Z 300 a 500.
    assert!(tem_lado(&atras, (0.0, 300.0), (0.0, 500.0)), "{atras:?}");
    assert!(tem_lado(&atras, (18.0, 300.0), (18.0, 500.0)), "{atras:?}");
}

/// A caixa do helper `movel` sem a porta: base, tampo e as duas laterais, de 900 x 600 x 800.
fn caixa_sem_porta() -> (Projeto, Id<Movel>) {
    let mut p = Projeto::novo("t");
    let amb = ambiente(&mut p, "A", None);
    let mat = material(&mut p);
    let m = movel_nu(&mut p, amb, "Armário");
    let lateral = [[0.0, 0.0, -1.0], [0.0, 1.0, 0.0], [1.0, 0.0, 0.0]];
    inserir(
        &mut p,
        chapa(m, mat, Papel::Base, 900.0, 600.0, rot(IDENT, [0.0; 3])),
    );
    inserir(
        &mut p,
        chapa(
            m,
            mat,
            Papel::Tampo,
            900.0,
            600.0,
            rot(IDENT, [0.0, 0.0, 782.0]),
        ),
    );
    inserir(
        &mut p,
        chapa(
            m,
            mat,
            Papel::LateralEsquerda,
            800.0,
            600.0,
            rot(lateral, [18.0, 0.0, 0.0]),
        ),
    );
    inserir(
        &mut p,
        chapa(
            m,
            mat,
            Papel::LateralDireita,
            800.0,
            600.0,
            rot(lateral, [900.0, 0.0, 0.0]),
        ),
    );
    (p, m)
}

#[test]
fn porta_com_emenda_no_plano_nao_some() {
    // Porta em pé: X 0 a 900, Z 0 a 800, recortada de X 0 a 450 e Z 300 a 500. O x local vai para Z e
    // o y local para X, então a divisão é em X: a emenda cai em X 450, que é o plano.
    let (mut p, m) = caixa_sem_porta();
    let mat = material(&mut p);
    let mut porta = chapa(
        m,
        mat,
        Papel::Porta,
        800.0,
        900.0,
        rot(PORTA_EM_PE, [0.0, -18.0, 0.0]),
    );
    porta.usinagens.push(recorte(300.0, 0.0, 500.0, 450.0));
    inserir(&mut p, porta);
    let v = corte(&p, m, Some(450.0));
    assert!(v.avisos.is_empty(), "{:?}", v.avisos);
    let contorno = segmentos(&v, camadas::MOVEL);
    // A porta sai cortada: os trechos de Z 0 a 300 e de Z 500 a 800, com a espessura de 18.
    assert!(tem_retangulo(&contorno, 0.0, 0.0, 18.0, 300.0));
    assert!(tem_retangulo(&contorno, 0.0, 500.0, 18.0, 800.0));
    // No plano da borda (X 450) o trecho de Z 300 a 500 só encosta na face da parte de trás: não
    // tem seção. No plano exatamente na borda vale qualquer dos dois lados; o que não pode é a porta
    // sumir, e as asserções acima já garantem que ela sai.
    assert!(!tem_retangulo(&contorno, 0.0, 300.0, 18.0, 500.0));
    // Seção no plano 450, à mão: base 600 x 18 = 10 800, tampo 600 x 18 = 10 800 e porta
    // 18 x (300 + 300) = 10 800, total 32 400 mm². Hachura dupla da porta daria mais que isso.
    assert_eq!(contar_hachuras(&v.documento), 3, "base, tampo e porta");
    assert!(
        (area_das_hachuras(&v) - 32_400.0).abs() < 0.01,
        "{}",
        area_das_hachuras(&v)
    );
    assert!(
        cadeias(&v, false).iter().any(|c| c.contains("18")),
        "{:?}",
        cadeias(&v, false)
    );
}
