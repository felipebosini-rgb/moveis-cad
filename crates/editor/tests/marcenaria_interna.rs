//! Detalhamento de marcenaria, M2, com o motor: a interna de cada ponto de partida, por trecho, sai
//! com as cadeias e os totais da tabela; a soma dos textos de cada cadeia fecha no total, com
//! chapa de 18 e de 15,5 mm, com tamponamento e arremate; cada cota é a diferença entre duas faces
//! de chapa calculadas no teste; o tubo do cabideiro é o da cena; e o fundo não risca nada.

use cad2d::cotas::texto_da_cota;
use cad2d::vistas::{CodigoDeAviso, ParametrosVista, Vista, camadas, gerar_detalhe_de_marcenaria};
use catalogo::CatalogoDaEmpresa;
use editor::{EdicaoDoMovel, PedidoDeInsercao, PontoDePartida, Sessao};
use modelo::{
    Chapa, Conteudo, ConteudoDaMarcenaria, Cota, Forma2D, Id, ItemFerragem, LadoDoArremate,
    LadoDoTamponamento, Material, Medida, Movel, Papel, Projeto, Receita, RegraFuracao, Sentido,
    Texto, TipoMaterial, Transformacao, Vao,
};

/// Tolerância para comparar coordenadas de desenho (mm).
const TOL: f64 = 1e-3;

/// Um segmento do desenho, em mm.
type Seg = ((f64, f64), (f64, f64));

fn params() -> ParametrosVista {
    ParametrosVista {
        escala: 20.0,
        ..Default::default()
    }
}

fn chapa_em_decimos(codigo: &str, nome: &str, decimos: i32, veio: bool) -> Material {
    Material {
        nome: nome.into(),
        codigo: codigo.into(),
        revisao: 1,
        codigos_externos: Default::default(),
        tipo: TipoMaterial::Chapa {
            espessura: Medida::de_decimos(decimos),
            comprimento: Medida::de_decimos(27500),
            largura: Medida::de_decimos(18500),
            tem_veio: veio,
            refilo: Medida::ZERO,
        },
        cor: Some([200, 200, 200]),
        textura: None,
        aparencia: None,
    }
}

fn fita(codigo: &str) -> Material {
    Material {
        nome: "Fita branca".into(),
        codigo: codigo.into(),
        revisao: 1,
        codigos_externos: Default::default(),
        tipo: TipoMaterial::Fita {
            largura: Medida::de_decimos(220),
            espessura: Medida::de_um(450),
            combina_com: None,
        },
        cor: None,
        textura: None,
        aparencia: None,
    }
}

fn item(codigo: &str, regra: RegraFuracao) -> ItemFerragem {
    ItemFerragem {
        forma: Default::default(),
        nome: codigo.into(),
        codigo: codigo.into(),
        revisao: 1,
        tipo: "ferragem".into(),
        unidade: "un".into(),
        pecas_por_unidade: 1,
        codigos_externos: Default::default(),
        regra,
        conferido_em: None,
    }
}

/// O catálogo: caixa de 18 e de 15,5 mm, fundo de 6 mm, frente e fita. Com `cabideiro`, o tubo e o
/// suporte também.
fn catalogo(cabideiro: bool) -> CatalogoDaEmpresa {
    let mut itens = vec![
        item("MINIFIX", RegraFuracao::minifix()),
        item("CAVILHA", RegraFuracao::cavilha()),
        item("SUPORTE", RegraFuracao::suporte_prateleira()),
        item("DOB-35", RegraFuracao::dobradica_caneco()),
        item("PUX-128", RegraFuracao::puxador()),
        item("COR-45", RegraFuracao::corredica_telescopica()),
        item("PIS-80", RegraFuracao::pistao()),
        item("TRILHO-2", RegraFuracao::trilho()),
        item("ROLDANA", RegraFuracao::sem_usinagem()),
        item("LIGACAO", RegraFuracao::dobradica_de_ligacao()),
        item("CARROSSEL", RegraFuracao::carrossel()),
        item("CANTO-MAGICO", RegraFuracao::canto_magico()),
    ];
    if cabideiro {
        itens.push(item("TUBO", RegraFuracao::tubo_cabideiro()));
        itens.push(item("SUP-CAB", RegraFuracao::suporte_cabideiro()));
    }
    CatalogoDaEmpresa {
        materiais: vec![
            chapa_em_decimos("MDF-B18", "MDF Branco 18", 180, false),
            chapa_em_decimos("MDF-B155", "MDF Branco 15,5", 155, false),
            chapa_em_decimos("MDF-B06", "MDF Branco 6", 60, false),
            chapa_em_decimos("MDF-M18", "MDF Madeirado 18", 180, true),
            fita("FITA-B"),
        ],
        itens,
        ..CatalogoDaEmpresa::default()
    }
}

fn pedido(partida: PontoDePartida, material_caixa: &str) -> PedidoDeInsercao {
    PedidoDeInsercao {
        partida,
        nome: None,
        ambiente: None,
        material_caixa: material_caixa.into(),
        material_fundo: "MDF-B06".into(),
        material_frente: "MDF-M18".into(),
        fita_caixa: Some("FITA-B".into()),
        fita_frente: Some("FITA-B".into()),
        minifix: Some("MINIFIX".into()),
        cavilha: Some("CAVILHA".into()),
        parafuso: None,
        suporte_prateleira: Some("SUPORTE".into()),
        dobradica: Some("DOB-35".into()),
        puxador: Some("PUX-128".into()),
        pistao: Some("PIS-80".into()),
        corredica: Some("COR-45".into()),
        trilho: Some("TRILHO-2".into()),
        ligacao: Some("LIGACAO".into()),
        ferragem_de_canto: match partida.ferragem_de_canto() {
            Some(modelo::TipoFerragemDeCanto::CantoMagico) => Some("CANTO-MAGICO".into()),
            Some(_) => Some("CARROSSEL".into()),
            None => None,
        },
        roldanas: Some("ROLDANA".into()),
        larguras: [None; 3],
    }
}

fn montar(partida: PontoDePartida, material_caixa: &str, cabideiro: bool) -> (Sessao, Id<Movel>) {
    let mut s = Sessao::nova();
    let m = s
        .inserir_movel_de_partida(&pedido(partida, material_caixa), &catalogo(cabideiro))
        .expect("móvel de partida");
    (s, m)
}

fn vista(p: &Projeto, m: Id<Movel>, trecho: u8) -> Vista {
    gerar_detalhe_de_marcenaria(p, m, ConteudoDaMarcenaria::Interna { trecho }, &params())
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

fn e_vertical(c: &Cota) -> bool {
    c.rotacao.abs() > 45.0
}

/// A linha de uma cota (pela direção do desenho): y na horizontal, x na vertical.
fn linha(c: &Cota) -> f64 {
    if e_vertical(c) {
        c.ponto_definicao.x
    } else {
        c.ponto_definicao.y
    }
}

/// As pontas de uma cota ao longo do desenho (y na vertical, x na horizontal), em ordem.
fn pontas(c: &Cota) -> (f64, f64) {
    let (a, b) = if e_vertical(c) {
        (c.ponto13.y, c.ponto14.y)
    } else {
        (c.ponto13.x, c.ponto14.x)
    };
    (a.min(b), a.max(b))
}

/// Os textos em micrômetros: "15,5" vira 15500; "1250" vira 1250000.
fn micrometros(texto: &str) -> i64 {
    let (inteiro, fracao) = match texto.split_once(',') {
        Some((i, f)) => (i, f),
        None => (texto, ""),
    };
    let mut frac = fracao.to_owned();
    while frac.len() < 3 {
        frac.push('0');
    }
    let i: i64 = inteiro.parse().expect("parte inteira");
    let f: i64 = frac[..3].parse().expect("parte decimal");
    i * 1000 + f
}

/// As cadeias de uma orientação: cada linha de cota com os textos dela, "|" entre eles, e o total,
/// que é a cota única de maior vão. `vertical` escolhe a orientação.
fn leitura(v: &Vista, vertical: bool) -> (Vec<String>, String) {
    let mut linhas: std::collections::BTreeMap<i64, Vec<(f64, f64, String)>> =
        std::collections::BTreeMap::new();
    for c in cotas(v) {
        if e_vertical(c) != vertical {
            continue;
        }
        let (a, b) = pontas(c);
        linhas
            .entry((linha(c) * 1000.0).round() as i64)
            .or_default()
            .push((a, b, texto_da_cota(&v.documento, c)));
    }
    let mut cadeias = Vec::new();
    let mut unicas: Vec<(f64, String)> = Vec::new();
    for (_, mut g) in linhas {
        g.sort_by(|x, y| x.0.total_cmp(&y.0));
        cadeias.push(g.iter().map(|x| x.2.clone()).collect::<Vec<_>>().join("|"));
        if g.len() == 1 {
            unicas.push((g[0].1 - g[0].0, g[0].2.clone()));
        }
    }
    let maior = unicas.iter().map(|u| u.0).fold(0.0_f64, f64::max);
    let total = unicas
        .iter()
        .find(|u| (u.0 - maior).abs() <= TOL)
        .map(|u| u.1.clone())
        .unwrap_or_default();
    (cadeias, total)
}

/// Os segmentos de AX-CHAPA da vista (linhas e lados de polilinha), em micrômetros e ordenados.
fn segmentos_da_chapa(v: &Vista) -> Vec<[i64; 4]> {
    let mut saida: Vec<Seg> = Vec::new();
    for e in &v.documento.modelo {
        if e.comuns.camada != camadas::CHAPA {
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
    let mut v: Vec<[i64; 4]> = saida
        .iter()
        .map(|((a, b), (c, d))| [a, b, c, d].map(|x| (x * 1000.0).round() as i64))
        .collect();
    v.sort_unstable();
    v
}

/// As faces do trecho `trecho` no sistema reto dele, pelo caminho que não usa o desenho: os oito
/// cantos de cada chapa do trecho, levados pela posição da chapa e pela inversa do trecho.
/// Uma chapa do trecho: o papel e a caixa dela no sistema do trecho (mm).
type CaixaDeChapa = (Papel, [f64; 3], [f64; 3]);

/// Devolve as coordenadas X e Z das faces (mm) e cada chapa com a caixa dela no trecho.
fn faces_do_trecho(
    p: &Projeto,
    m: Id<Movel>,
    trecho: u8,
) -> (Vec<f64>, Vec<f64>, Vec<CaixaDeChapa>) {
    let inversa = match p.obter(m).and_then(|mv| mv.receita.as_ref()) {
        Some(r) => r.transformacao_do_trecho(usize::from(trecho)).inversa(),
        None => Transformacao::identidade(),
    };
    let mut xs = Vec::new();
    let mut zs = Vec::new();
    let mut caixas = Vec::new();
    for (_, c) in p.chapas_do_movel(m) {
        if c.chave().map_or(0, |k| k.trecho) != trecho {
            continue;
        }
        let dims = [c.comprimento.mm(), c.largura.mm(), c.espessura.mm()];
        let mut mn = [f64::INFINITY; 3];
        let mut mx = [f64::NEG_INFINITY; 3];
        for k in 0..8 {
            let local = [
                if k & 1 != 0 { dims[0] } else { 0.0 },
                if k & 2 != 0 { dims[1] } else { 0.0 },
                if k & 4 != 0 { dims[2] } else { 0.0 },
            ];
            let no_trecho = inversa.aplicar(c.posicao.aplicar(local));
            for i in 0..3 {
                mn[i] = mn[i].min(no_trecho[i]);
                mx[i] = mx[i].max(no_trecho[i]);
            }
        }
        xs.push(mn[0]);
        xs.push(mx[0]);
        zs.push(mn[2]);
        zs.push(mx[2]);
        caixas.push((c.papel.clone(), mn, mx));
    }
    (xs, zs, caixas)
}

fn perto(a: f64, b: f64) -> bool {
    (a - b).abs() <= TOL
}

/// Uma cota é de arremate quando as duas pontas são as faces de um fechamento que está fora da
/// caixa no eixo da cota (o arremate lateral, na horizontal; o de cima ou de baixo, na vertical).
/// Um fechamento de cima que cobre a largura da caixa não conta na horizontal: a cota do total
/// tem as mesmas pontas dele.
fn e_arremate(c: &Cota, fechamentos_fora: &[([f64; 3], [f64; 3])]) -> bool {
    let (a, b) = pontas(c);
    let eixo = if e_vertical(c) { 2 } else { 0 };
    fechamentos_fora
        .iter()
        .any(|(mn, mx)| perto(a, mn[eixo]) && perto(b, mx[eixo]))
}

/// Os fechamentos do trecho que estão fora da caixa (das chapas que não são fechamento nem frente)
/// no eixo `eixo`: as faces de cada um.
fn fechamentos_fora_da_caixa(
    p: &Projeto,
    m: Id<Movel>,
    trecho: u8,
    eixo: usize,
) -> Vec<([f64; 3], [f64; 3])> {
    let (_, _, caixas) = faces_do_trecho(p, m, trecho);
    let frentes = [
        Papel::Porta,
        Papel::PortaCorrer,
        Papel::FrenteGaveta,
        Papel::FrenteFixa,
    ];
    let outras: Vec<([f64; 3], [f64; 3])> = caixas
        .iter()
        .filter(|(papel, _, _)| *papel != Papel::Fechamento && !frentes.contains(papel))
        .map(|(_, mn, mx)| (*mn, *mx))
        .collect();
    let (cmin, cmax) = outras.iter().fold(
        ([f64::INFINITY; 3], [f64::NEG_INFINITY; 3]),
        |(mut a, mut b), (mn, mx)| {
            for i in 0..3 {
                a[i] = a[i].min(mn[i]);
                b[i] = b[i].max(mx[i]);
            }
            (a, b)
        },
    );
    caixas
        .into_iter()
        .filter(|(papel, _, _)| *papel == Papel::Fechamento)
        .filter(|(_, mn, mx)| mx[eixo] <= cmin[eixo] + TOL || mn[eixo] >= cmax[eixo] - TOL)
        .map(|(_, mn, mx)| (mn, mx))
        .collect()
}

/// Uma linha da tabela da seção 7: as cadeias esperadas e o total, de baixo e da esquerda. Cada
/// cadeia esperada tem de estar entre as cadeias da vista. A quantidade de linhas da vista é a das
/// cadeias esperadas mais o total: embaixo, 2 em todas; na esquerda, 4 no BalcaoMisto e no
/// Gaveteiro, 6 no ClosetEmL A e 2 nas outras.
struct Linha {
    partida: PontoDePartida,
    trecho: u8,
    caixa: &'static str,
    h: &'static [&'static str],
    h_total: &'static str,
    v: &'static [&'static str],
    v_total: &'static str,
}

#[test]
fn tabela_da_interna_sai_com_as_cadeias_e_os_totais_do_contrato() {
    use PontoDePartida as P;
    let tabela = [
        Linha {
            partida: P::Balcao,
            trecho: 0,
            caixa: "MDF-B18",
            h: &["18|764|18"],
            h_total: "800",
            v: &["100|18|333|18|333|18"],
            v_total: "820",
        },
        Linha {
            partida: P::Torre,
            trecho: 0,
            caixa: "MDF-B18",
            h: &["18|564|18"],
            h_total: "600",
            v: &["100|18|398,4|18|398,4|18|398,4|18|398,4|18|398,4|18"],
            v_total: "2200",
        },
        Linha {
            partida: P::Gaveteiro,
            trecho: 0,
            caixa: "MDF-B18",
            h: &["18|564|18"],
            h_total: "600",
            v: &["100|18|684|18", "355,4|3|177,8|3|177,8", "717"],
            v_total: "820",
        },
        Linha {
            partida: P::BalcaoMisto,
            trecho: 0,
            caixa: "MDF-B18",
            h: &["18|473|18|473|18"],
            h_total: "1000",
            v: &["100|18|333|18|333|18", "355,4|3|177,8|3|177,8", "717"],
            v_total: "820",
        },
        Linha {
            partida: P::Nicho,
            trecho: 0,
            caixa: "MDF-B18",
            h: &["18|564|18"],
            h_total: "600",
            v: &["18|314|18"],
            v_total: "350",
        },
        Linha {
            partida: P::RoupeiroDeCorrer,
            trecho: 0,
            caixa: "MDF-B18",
            h: &["18|873|18|873|18"],
            h_total: "1800",
            v: &["100|18|776|18|776|18|776|18"],
            v_total: "2500",
        },
        Linha {
            partida: P::BalcaoEmL,
            trecho: 0,
            caixa: "MDF-B18",
            h: &["18|886|18|560|18"],
            h_total: "1500",
            v: &["100|18|333|18|333|18"],
            v_total: "820",
        },
        Linha {
            partida: P::BalcaoEmL,
            trecho: 1,
            caixa: "MDF-B18",
            h: &["50|18|964|18"],
            h_total: "1050",
            v: &["100|18|333|18|333|18"],
            v_total: "820",
        },
        Linha {
            partida: P::ClosetEmL,
            trecho: 0,
            caixa: "MDF-B18",
            h: &["18|489|18|489|18|550|18"],
            h_total: "1600",
            v: &[
                "100|18|1846|18|400|18",
                "100|18|600|18|397,3|18|397,3|18|397,4|18|400|18",
                "100|18|362,3|18|362,3|18|362,3|18|362,3|18|362,3|18|362,5|18",
                "206|3|206|3|206",
                "624",
            ],
            v_total: "2400",
        },
        Linha {
            partida: P::ClosetEmL,
            trecho: 1,
            caixa: "MDF-B18",
            h: &["50|18|573|18|573|18"],
            h_total: "1250",
            v: &["100|18|1846|18|400|18"],
            v_total: "2400",
        },
        Linha {
            partida: P::BalcaoDiagonal,
            trecho: 0,
            caixa: "MDF-B18",
            h: &["18|864|18"],
            h_total: "900",
            v: &["100|18|333|18|333|18"],
            v_total: "820",
        },
        Linha {
            partida: P::BalcaoDiagonal,
            trecho: 1,
            caixa: "MDF-B18",
            h: &["322|18"],
            h_total: "340",
            v: &["18|684|18"],
            v_total: "720",
        },
        Linha {
            partida: P::Balcao,
            trecho: 0,
            caixa: "MDF-B155",
            h: &["15,5|769|15,5"],
            h_total: "800",
            v: &["100|15,5|336,8|15,5|336,7|15,5"],
            v_total: "820",
        },
        Linha {
            partida: P::ClosetEmL,
            trecho: 0,
            caixa: "MDF-B155",
            h: &["15,5|492,8|15,5|492,7|15,5|552,5|15,5"],
            h_total: "1600",
            v: &[
                "100|15,5|1853,5|15,5|400|15,5",
                "100|15,5|600|15,5|402,3|15,5|402,3|15,5|402,4|15,5|400|15,5",
                "100|15,5|365,3|15,5|365,3|15,5|365,3|15,5|365,3|15,5|365,3|15,5|365|15,5",
                "204,7|3|204,8|3|204,8",
                "620,3",
            ],
            v_total: "2400",
        },
    ];
    for l in tabela {
        let (s, m) = montar(l.partida, l.caixa, false);
        let v = vista(s.projeto(), m, l.trecho);
        let (h, ht) = leitura(&v, false);
        let (vv, vt) = leitura(&v, true);
        let nome = format!("{:?} trecho {} {}", l.partida, l.trecho, l.caixa);
        assert_eq!(
            h.len(),
            l.h.len() + 1,
            "{nome}: cadeias de baixo mais o total: {h:?}"
        );
        assert_eq!(
            vv.len(),
            l.v.len() + 1,
            "{nome}: cadeias da esquerda mais o total: {vv:?}"
        );
        for esperada in l.h {
            assert!(
                h.contains(&esperada.to_string()),
                "{nome}: horizontal {h:?}"
            );
        }
        assert_eq!(ht, l.h_total, "{nome}: total de baixo, cadeias {h:?}");
        for esperada in l.v {
            assert!(
                vv.contains(&esperada.to_string()),
                "{nome}: vertical {vv:?}"
            );
        }
        assert_eq!(vt, l.v_total, "{nome}: total da esquerda, cadeias {vv:?}");
    }
}

#[test]
fn torre_com_divisoes_aninhadas_tem_duas_cadeias_de_baixo_e_as_verticais_do_contrato() {
    let (mut s, m) = montar(PontoDePartida::Torre, "MDF-B18", false);
    // A torre de fábrica vem com prateleiras: tira-as, como no teste de cabideiro.
    let r = receita(&s, m);
    let nos: Vec<u32> = match &r.trechos[0].interior.conteudo {
        Conteudo::Livre(itens) => itens.iter().map(|i| i.no()).collect(),
        Conteudo::Dividido { .. } => panic!("a torre não divide"),
    };
    for no in nos {
        s.editar_movel(m, EdicaoDoMovel::RemoverItem { no })
            .expect("tirar prateleira");
    }
    s.editar_movel(
        m,
        EdicaoDoMovel::Prateleiras {
            no: 0,
            quantidade: 0,
        },
    )
    .ok();
    s.editar_movel(
        m,
        EdicaoDoMovel::DividirVaoEm {
            no: 0,
            sentido: Sentido::Horizontal,
            parte_fixa: Medida::de_mm(1000.0).expect("mm"),
        },
    )
    .expect("dividir a torre na horizontal");
    let (cima, baixo) = partes_de(&receita(&s, m).trechos[0].interior);
    s.editar_movel(
        m,
        EdicaoDoMovel::DividirVao {
            no: cima,
            sentido: Sentido::Vertical,
            partes: 2,
        },
    )
    .expect("dividir o vão de cima");
    s.editar_movel(
        m,
        EdicaoDoMovel::DividirVaoEm {
            no: baixo,
            sentido: Sentido::Vertical,
            parte_fixa: Medida::de_mm(200.0).expect("mm"),
        },
    )
    .expect("dividir o vão de baixo");
    let primeiro_de_cima = partes_de_vao(&receita(&s, m).trechos[0].interior, cima)
        .first()
        .copied()
        .expect("primeira parte de cima");
    s.editar_movel(
        m,
        EdicaoDoMovel::Prateleiras {
            no: primeiro_de_cima,
            quantidade: 2,
        },
    )
    .expect("prateleiras no primeiro vão de cima");
    let v = vista(s.projeto(), m, 0);
    let (h, ht) = leitura(&v, false);
    assert!(h.contains(&"18|200|18|346|18".to_string()), "{h:?}");
    assert!(h.contains(&"18|273|18|273|18".to_string()), "{h:?}");
    assert_eq!(ht, "600", "{h:?}");
    assert_eq!(h.len(), 3, "duas cadeias e o total: {h:?}");
    let (vv, vt) = leitura(&v, true);
    assert_eq!(
        vv.len(),
        3,
        "esquerda, direita e o total (a do meio não sai): {vv:?}"
    );
    assert!(
        vv.contains(&"100|18|1000|18|336,7|18|336,7|18|336,6|18".to_string()),
        "{vv:?}"
    );
    assert!(vv.contains(&"100|18|1000|18|1046|18".to_string()), "{vv:?}");
    assert_eq!(vt, "2200", "{vv:?}");
}

/// Os vãos (de cima para baixo) das partes de um vão dividido, pelo `no` deles. Com o vão de `no`
/// dividido, devolve as partes dele.
fn partes_de(interior: &Vao) -> (u32, u32) {
    let partes = match &interior.conteudo {
        Conteudo::Dividido { partes, .. } => partes,
        Conteudo::Livre(_) => panic!("a torre devia estar dividida"),
    };
    (partes[0].vao.no, partes[1].vao.no)
}

fn partes_de_vao(vao: &Vao, no: u32) -> Vec<u32> {
    if vao.no == no {
        return match &vao.conteudo {
            Conteudo::Dividido { partes, .. } => partes.iter().map(|p| p.vao.no).collect(),
            Conteudo::Livre(_) => Vec::new(),
        };
    }
    match &vao.conteudo {
        Conteudo::Dividido { partes, .. } => partes
            .iter()
            .flat_map(|p| partes_de_vao(&p.vao, no))
            .collect(),
        Conteudo::Livre(_) => Vec::new(),
    }
}

fn receita(s: &Sessao, m: Id<Movel>) -> Receita {
    s.projeto()
        .obter(m)
        .and_then(|mv| mv.receita.clone())
        .expect("receita")
}

#[test]
fn a_soma_dos_textos_fecha_em_todo_ponto_de_partida_trecho_e_espessura() {
    for partida in PontoDePartida::TODOS {
        for caixa in ["MDF-B18", "MDF-B155"] {
            let trechos = partida.trechos();
            for trecho in 0..trechos {
                for estado in 0..4 {
                    let (mut s, m) = montar(partida, caixa, true);
                    aplicar_estado(&mut s, m, trecho, estado);
                    let p = s.projeto();
                    let v = vista(p, m, trecho as u8);
                    conferir_somas(
                        p,
                        m,
                        trecho as u8,
                        &v,
                        &format!("{partida:?} {caixa} trecho {trecho} estado {estado}"),
                    );
                }
            }
        }
    }
}

/// Os estados da soma: 0 como veio; 1 com todos os tamponamentos aceitos; 2 com os tamponamentos e
/// os arremates aceitos; 3 só com os arremates aceitos.
fn aplicar_estado(s: &mut Sessao, m: Id<Movel>, trecho: usize, estado: u8) {
    if estado == 1 || estado == 2 {
        for lado in LadoDoTamponamento::TODOS {
            let _ = s.alternar_tamponamento(m, trecho, lado);
        }
    }
    if estado == 2 || estado == 3 {
        for lado in [
            LadoDoArremate::Esquerdo,
            LadoDoArremate::Direito,
            LadoDoArremate::Superior,
        ] {
            let _ = s.alternar_arremate(m, trecho, lado, None);
        }
    }
}

/// A soma de cada cadeia (duas ou mais cotas encostadas, sem os arremates) é igual, em micrômetros,
/// ao texto da cota única com as mesmas pontas. Confere também cada cota com as faces de chapa.
fn conferir_somas(p: &Projeto, m: Id<Movel>, trecho: u8, v: &Vista, nome: &str) {
    let (xs, zs, _) = faces_do_trecho(p, m, trecho);
    let fora_x = fechamentos_fora_da_caixa(p, m, trecho, 0);
    let fora_z = fechamentos_fora_da_caixa(p, m, trecho, 2);
    let todas: Vec<&Cota> = cotas(v);
    // Uma vista sem cota passaria em todas as somas: exige ao menos uma de cada orientação.
    assert!(
        todas.iter().any(|c| !e_vertical(c)),
        "{nome}: nenhuma cota horizontal"
    );
    assert!(
        todas.iter().any(|c| e_vertical(c)),
        "{nome}: nenhuma cota vertical"
    );
    // Caminho independente: cada ponta de cota cai numa face de chapa do trecho, e o valor escrito
    // na cota (lido do texto) é a diferença entre essas duas faces, com as casas que o texto tem.
    for c in &todas {
        let (a, b) = pontas(c);
        let faces = if e_vertical(c) { &zs } else { &xs };
        let face_a = faces.iter().copied().find(|f| perto(*f, a));
        let face_b = faces.iter().copied().find(|f| perto(*f, b));
        let (Some(face_a), Some(face_b)) = (face_a, face_b) else {
            panic!("{nome}: ponta de cota fora das faces ({a}, {b})");
        };
        let texto = texto_da_cota(&v.documento, c);
        let casas = texto.split_once(',').map_or(0, |(_, f)| f.len()) as i32;
        let lido_mm = micrometros(&texto) as f64 / 1000.0;
        let diferenca = (face_b - face_a).abs();
        // Meia unidade da última casa do texto, mais uma folga de 1 nm para o ponto flutuante.
        let meia_casa = 0.5 * 10f64.powi(-casas) + 1e-6;
        assert!(
            (lido_mm - diferenca).abs() <= meia_casa,
            "{nome}: cota '{texto}' não é a diferença das faces ({face_a}, {face_b}) = {diferenca}"
        );
    }
    let sem_arremate: Vec<&Cota> = todas
        .iter()
        .copied()
        .filter(|c| !e_arremate(c, if e_vertical(c) { &fora_z } else { &fora_x }))
        .collect();
    for vertical in [false, true] {
        let mut linhas: std::collections::BTreeMap<i64, Vec<&Cota>> =
            std::collections::BTreeMap::new();
        for c in sem_arremate.iter().filter(|c| e_vertical(c) == vertical) {
            linhas
                .entry((linha(c) * 1000.0).round() as i64)
                .or_default()
                .push(c);
        }
        for (_, mut grupo) in linhas {
            grupo.sort_by(|x, y| pontas(x).0.total_cmp(&pontas(y).0));
            let mut inicio = 0;
            while inicio < grupo.len() {
                let mut fim = inicio;
                while fim + 1 < grupo.len() && perto(pontas(grupo[fim]).1, pontas(grupo[fim + 1]).0)
                {
                    fim += 1;
                }
                if fim > inicio {
                    let (a, b) = (pontas(grupo[inicio]).0, pontas(grupo[fim]).1);
                    let soma: i64 = grupo[inicio..=fim]
                        .iter()
                        .map(|c| micrometros(&texto_da_cota(&v.documento, c)))
                        .sum();
                    let total = sem_arremate
                        .iter()
                        .find(|c| {
                            e_vertical(c) == vertical
                                && perto(pontas(c).0, a)
                                && perto(pontas(c).1, b)
                        })
                        .unwrap_or_else(|| panic!("{nome}: sem cota única de {a} a {b}"));
                    assert_eq!(
                        soma,
                        micrometros(&texto_da_cota(&v.documento, total)),
                        "{nome}: a soma da cadeia não fecha no total"
                    );
                }
                inicio = fim + 1;
            }
        }
    }
}

#[test]
fn tubo_do_cabideiro_e_o_da_cena_nos_dois_trechos() {
    let (s, m) = montar(PontoDePartida::ClosetEmL, "MDF-B155", true);
    let p = s.projeto();
    let cena: Vec<vista3d::FerragemNaCena> = editor::edicao_movel::ferragens_para_cena(p)
        .into_iter()
        .filter(|f| f.movel == m)
        .collect();
    assert_eq!(cena.len(), 2, "um tubo por trecho com cabideiro");
    for f in &cena {
        // O tubo do trecho: o canto da cena, levado pela inversa do trecho, dá o canto no trecho.
        let achou = (0..2u8).any(|trecho| {
            let inversa = receita(&s, m)
                .transformacao_do_trecho(usize::from(trecho))
                .inversa();
            let min = inversa.aplicar(f.local.translacao);
            let max = [
                min[0] + f.tamanho[0],
                min[1] + f.tamanho[1],
                min[2] + f.tamanho[2],
            ];
            retangulo_existe(&vista(p, m, trecho), min, max)
        });
        assert!(
            achou,
            "tubo da cena sem retângulo na vista: {:?}",
            f.local.translacao
        );
    }
    // Os números do contrato (caixa de 15,5): trecho A e trecho B, no sistema de cada trecho.
    let a = vista(p, m, 0);
    assert!(retangulo_existe(
        &a,
        [17.5, 247.9, 1901.5],
        [506.3, 277.9, 1916.5]
    ));
    let b = vista(p, m, 1);
    assert!(retangulo_existe(
        &b,
        [609.7, 247.9, 1901.5],
        [1182.5, 277.9, 1916.5]
    ));
}

/// Há um retângulo (quatro vértices, fechado, na camada de chapa) com estes cantos no plano X-Z.
fn retangulo_existe(v: &Vista, min: [f64; 3], max: [f64; 3]) -> bool {
    v.documento.modelo.iter().any(|e| {
        let Forma2D::Polilinha(pl) = &e.forma else {
            return false;
        };
        if e.comuns.camada != camadas::CHAPA || pl.vertices.len() != 4 {
            return false;
        }
        let x0 = pl
            .vertices
            .iter()
            .map(|q| q.x)
            .fold(f64::INFINITY, f64::min);
        let x1 = pl
            .vertices
            .iter()
            .map(|q| q.x)
            .fold(f64::NEG_INFINITY, f64::max);
        let z0 = pl
            .vertices
            .iter()
            .map(|q| q.y)
            .fold(f64::INFINITY, f64::min);
        let z1 = pl
            .vertices
            .iter()
            .map(|q| q.y)
            .fold(f64::NEG_INFINITY, f64::max);
        perto(x0, min[0]) && perto(x1, max[0]) && perto(z0, min[2]) && perto(z1, max[2])
    })
}

#[test]
fn fundo_nao_risca_nenhum_ponto_nem_trecho() {
    let mut divergentes: Vec<String> = Vec::new();
    for partida in PontoDePartida::TODOS {
        let (s, m) = montar(partida, "MDF-B18", false);
        for trecho in 0..partida.trechos() {
            let v = vista(s.projeto(), m, trecho as u8);
            let mut sem = s.projeto().clone();
            let fundos: Vec<Id<Chapa>> = sem
                .chapas_do_movel(m)
                .filter(|(_, c)| c.papel == Papel::Fundo)
                .map(|(id, _)| id)
                .collect();
            sem.transacao("tirar o fundo", |tx| {
                for id in &fundos {
                    tx.remover(*id).map(|_| ())?;
                }
                Ok(())
            })
            .expect("tirar fundo");
            let sem_v = vista(&sem, m, trecho as u8);
            let com = segmentos_da_chapa(&v);
            let sem_segs = segmentos_da_chapa(&sem_v);
            // Lado aberto (trecho B dos diagonais): a borda esquerda do fundo aparece de verdade.
            let lado_aberto = partida.diagonal() && trecho == 1;
            if !lado_aberto {
                if com != sem_segs {
                    divergentes.push(format!("{partida:?} trecho {trecho}"));
                }
                continue;
            }
            let (extras, faltam) = diferenca_de_segmentos(&com, &sem_segs);
            let (_, _, caixas) = faces_do_trecho(s.projeto(), m, trecho as u8);
            let x_fundo = caixas
                .iter()
                .filter(|(papel, _, _)| *papel == Papel::Fundo)
                .map(|(_, mn, _)| (mn[0] * 1000.0).round() as i64)
                .next();
            let Some(x_fundo) = x_fundo else {
                divergentes.push(format!("{partida:?} trecho {trecho}: sem fundo"));
                continue;
            };
            // Só segmentos novos, verticais, na borda do fundo, fora da altura das peças horizontais.
            let horizontais: Vec<(i64, i64)> = caixas
                .iter()
                .filter(|(papel, _, _)| {
                    matches!(
                        papel,
                        Papel::Base
                            | Papel::Tampo
                            | Papel::PrateleiraFixa
                            | Papel::PrateleiraRegulavel
                            | Papel::TravessaFrontal
                            | Papel::TravessaTraseira
                            | Papel::Rodape
                    )
                })
                .map(|(_, mn, mx)| {
                    (
                        (mn[2] * 1000.0).round() as i64,
                        (mx[2] * 1000.0).round() as i64,
                    )
                })
                .collect();
            let tol_um = (TOL * 1000.0).round() as i64;
            let ok_segmentos = !extras.is_empty()
                && faltam.is_empty()
                && extras.iter().all(|[x1, z1, x2, z2]| {
                    let (zlo, zhi) = ((*z1).min(*z2), (*z1).max(*z2));
                    x1 == x2
                        && *x1 == x_fundo
                        && zlo < zhi
                        && horizontais
                            .iter()
                            .all(|(hmin, hmax)| zhi <= hmin + tol_um || zlo >= hmax - tol_um)
                });
            if !ok_segmentos {
                divergentes.push(format!(
                    "{partida:?} trecho {trecho}: novos {extras:?}, faltam {faltam:?}"
                ));
            }
            // BalcaoDiagonal (caixa de 18): exatamente um segmento, de z 118 a 802 na borda x = 11.
            if partida == PontoDePartida::BalcaoDiagonal {
                assert_eq!(
                    extras,
                    vec![[11_000, 802_000, 11_000, 118_000]],
                    "BalcaoDiagonal trecho B: o segmento do fundo"
                );
            }
        }
    }
    assert!(
        divergentes.is_empty(),
        "o fundo mudou o desenho em: {divergentes:?}"
    );
}

/// A diferença entre duas listas de segmentos, como multiconjunto: os de `a` que não estão em `b`
/// e os de `b` que não estão em `a`.
fn diferenca_de_segmentos(a: &[[i64; 4]], b: &[[i64; 4]]) -> (Vec<[i64; 4]>, Vec<[i64; 4]>) {
    let mut sobra_b = b.to_vec();
    let mut so_a = Vec::new();
    for s in a {
        match sobra_b.iter().position(|x| x == s) {
            Some(i) => {
                sobra_b.remove(i);
            }
            None => so_a.push(*s),
        }
    }
    (so_a, sobra_b)
}

#[test]
fn nenhum_cotas_incompletas_em_nenhum_ponto_de_partida() {
    // Todo ponto de partida e todo trecho, com as duas espessuras, diagonais incluídos: nenhuma
    // cota incompleta e nenhum pânico (a vista volta sempre).
    for partida in PontoDePartida::TODOS {
        for caixa in ["MDF-B18", "MDF-B155"] {
            let (s, m) = montar(partida, caixa, true);
            let p = s.projeto();
            for trecho in 0..partida.trechos() {
                let v = vista(p, m, trecho as u8);
                assert!(
                    !v.avisos
                        .iter()
                        .any(|a| a.codigo == CodigoDeAviso::CotasIncompletas),
                    "{partida:?} {caixa} trecho {trecho}: {:?}",
                    v.avisos
                );
            }
        }
    }
}

#[test]
fn tamponamento_do_balcao_sai_com_os_numeros_do_contrato() {
    let (mut s, m) = montar(PontoDePartida::Balcao, "MDF-B18", false);
    // O Balcão aceita três tamponamentos; a recusa do quarto lado é normal.
    let aceitos = LadoDoTamponamento::TODOS
        .into_iter()
        .filter(|lado| s.alternar_tamponamento(m, 0, *lado).is_ok())
        .count();
    assert_eq!(aceitos, 3, "tamponamentos aceitos no Balcão");
    let v = vista(s.projeto(), m, 0);
    let (h, ht) = leitura(&v, false);
    let (vv, vt) = leitura(&v, true);
    assert!(h.contains(&"18|18|764|18|18".to_string()), "{h:?}");
    assert_eq!(ht, "836", "{h:?}");
    assert_eq!(h.len(), 2, "a cadeia com os tamponamentos e o total: {h:?}");
    assert!(
        vv.contains(&"100|18|333|18|333|18|18".to_string()),
        "{vv:?}"
    );
    assert_eq!(vt, "838", "{vv:?}");
    assert_eq!(
        vv.len(),
        2,
        "a cadeia com os tamponamentos e o total: {vv:?}"
    );
}

#[test]
fn arremate_do_balcao_tem_cotas_de_40_e_os_totais_nao_mudam() {
    let (mut s, m) = montar(PontoDePartida::Balcao, "MDF-B18", false);
    // O Balcão aceita os três arremates.
    let aceitos = LadoDoArremate::TODOS
        .into_iter()
        .filter(|lado| s.alternar_arremate(m, 0, *lado, None).is_ok())
        .count();
    assert_eq!(aceitos, 3, "arremates aceitos no Balcão");
    let v = vista(s.projeto(), m, 0);
    // O total divide a linha com o arremate, então o total de `leitura` sai vazio aqui.
    let (h, _) = leitura(&v, false);
    let (vv, _) = leitura(&v, true);
    assert_eq!(h, vec!["40|800|40", "18|764|18"], "horizontal");
    assert_eq!(vv, vec!["820|40", "100|18|333|18|333|18"], "vertical");
    // Três cotas de 40: as duas laterais (embaixo) e a de cima (à esquerda), pelas pontas.
    let quarenta: Vec<&Cota> = cotas(&v)
        .into_iter()
        .filter(|c| texto_da_cota(&v.documento, c) == "40")
        .collect();
    assert_eq!(quarenta.len(), 3, "cotas de 40: {:?}", textos_de(&v));
    for (a, b) in [(-40.0, 0.0), (800.0, 840.0), (820.0, 860.0)] {
        assert!(
            quarenta.iter().any(|c| {
                let (x, y) = pontas(c);
                perto(x, a) && perto(y, b)
            }),
            "falta a cota de 40 de {a} a {b}"
        );
    }
    // Cada uma com o texto movido para fora da cadeia, na posição do arremate.
    for (x, y) in [(-20.0, -242.5), (820.0, -242.5), (-357.5, 840.0)] {
        assert!(
            quarenta.iter().all(|c| c.texto_movido)
                && quarenta
                    .iter()
                    .any(|c| { perto(c.ponto_texto.x, x) && perto(c.ponto_texto.y, y) }),
            "texto de 40 fora de ({x}, {y})"
        );
    }
}

fn textos_de(v: &Vista) -> Vec<String> {
    cotas(v)
        .into_iter()
        .map(|c| texto_da_cota(&v.documento, c))
        .collect()
}

#[test]
fn titulo_do_balcao_fica_abaixo_da_ultima_cota() {
    // O título é um texto só, "INTERNA", abaixo da linha de cota mais funda (a 1:20).
    let (s, m) = montar(PontoDePartida::Balcao, "MDF-B18", false);
    let v = vista(s.projeto(), m, 0);
    let titulos: Vec<&Texto> = v
        .documento
        .modelo
        .iter()
        .filter_map(|e| match &e.forma {
            Forma2D::Texto(t) => Some(t),
            _ => None,
        })
        .collect();
    assert_eq!(titulos.len(), 1, "{titulos:?}");
    assert_eq!(titulos[0].valor, "INTERNA");
    assert!(
        perto(titulos[0].ponto_alinhamento.x, 400.0),
        "{:?}",
        titulos[0].ponto_alinhamento
    );
    assert!(
        perto(titulos[0].ponto_alinhamento.y, -430.0),
        "{:?}",
        titulos[0].ponto_alinhamento
    );
    assert!(
        perto(titulos[0].altura, 50.0),
        "altura {}",
        titulos[0].altura
    );
}

#[test]
fn balcao_diagonal_a_avisa_a_linha_que_nao_se_oculta() {
    let (s, m) = montar(PontoDePartida::BalcaoDiagonal, "MDF-B18", false);
    let v = vista(s.projeto(), m, 0);
    assert_eq!(v.avisos.len(), 1, "{:?}", v.avisos);
    assert_eq!(v.avisos[0].codigo, CodigoDeAviso::LinhaNaoOcultada);
    assert!(
        v.avisos[0].mensagem.starts_with("1 peça(s)"),
        "{}",
        v.avisos[0].mensagem
    );
}
