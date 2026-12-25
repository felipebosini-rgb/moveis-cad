//! Detalhamento de marcenaria, M3, com o motor: o corte de cada ponto de partida, por trecho, sai com
//! as cadeias e os totais da tabela do contrato no plano padrão, com uma frente cortada; a soma dos
//! textos de cada cadeia fecha, com chapa de 18 e de 15,5 mm, com e sem tamponamento e arremate;
//! cada cota de profundidade é a diferença entre duas bordas de seção calculadas no teste; o tubo do
//! cabideiro sai no lugar; e nenhum ponto de partida dá pânico.

use cad2d::cotas::texto_da_cota;
use cad2d::vistas::{
    CodigoDeAviso, ParametrosVista, ProjecaoDaVista, Vista, camadas, gerar_detalhe_de_marcenaria,
    religar_cotas,
};
use catalogo::CatalogoDaEmpresa;
use editor::{EdicaoDoMovel, PedidoDeInsercao, PontoDePartida, Sessao};
use modelo::{
    Chapa, Conteudo, ConteudoDaMarcenaria, Cota, Forma2D, Id, ItemFerragem, LadoDoArremate,
    LadoDoTamponamento, Material, Medida, Movel, Papel, Projeto, Receita, RegraFuracao, Sentido,
    TipoMaterial, Transformacao, Vao,
};

/// Tolerância para comparar coordenadas de desenho (mm).
const TOL: f64 = 1e-3;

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

/// O corte do trecho, com a posição dada (`None` é a posição vazia, o plano padrão).
fn corte(p: &Projeto, m: Id<Movel>, trecho: u8, posicao: Option<f64>) -> Vista {
    gerar_detalhe_de_marcenaria(
        p,
        m,
        ConteudoDaMarcenaria::Corte {
            trecho,
            posicao: posicao.map(|v| Medida::de_mm(v).expect("mm")),
        },
        &params(),
    )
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

/// A linha de uma cota (pela direção do desenho): v na horizontal, h na vertical.
fn linha(c: &Cota) -> f64 {
    if e_vertical(c) {
        c.ponto_definicao.x
    } else {
        c.ponto_definicao.y
    }
}

/// As pontas de uma cota ao longo do desenho, em ordem.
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

/// As cadeias de uma orientação: cada linha de cota com os textos dela, "|" entre eles.
fn cadeias(v: &Vista, vertical: bool) -> Vec<String> {
    let mut linhas: std::collections::BTreeMap<i64, Vec<(f64, String)>> =
        std::collections::BTreeMap::new();
    for c in cotas(v) {
        if e_vertical(c) != vertical {
            continue;
        }
        // Horizontal: h é -y, então y crescente (da frente para o fundo) é h decrescente.
        let ordem = if vertical { pontas(c).0 } else { -pontas(c).1 };
        linhas
            .entry((linha(c) * 1000.0).round() as i64)
            .or_default()
            .push((ordem, texto_da_cota(&v.documento, c)));
    }
    linhas
        .into_values()
        .map(|mut g| {
            g.sort_by(|x, y| x.0.total_cmp(&y.0));
            g.into_iter().map(|x| x.1).collect::<Vec<_>>().join("|")
        })
        .collect()
}

/// Os textos de todas as cotas de uma orientação.
fn textos(v: &Vista, vertical: bool) -> Vec<String> {
    cotas(v)
        .into_iter()
        .filter(|c| e_vertical(c) == vertical)
        .map(|c| texto_da_cota(&v.documento, c))
        .collect()
}

fn perto(a: f64, b: f64) -> bool {
    (a - b).abs() <= TOL
}

/// As caixas das chapas de um trecho no sistema reto dele: papel, mínimo e máximo (mm).
fn caixas_do_trecho(p: &Projeto, m: Id<Movel>, trecho: u8) -> Vec<(Papel, [f64; 3], [f64; 3])> {
    let inversa = match p.obter(m).and_then(|mv| mv.receita.as_ref()) {
        Some(r) => r.transformacao_do_trecho(usize::from(trecho)).inversa(),
        None => Transformacao::identidade(),
    };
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
        caixas.push((c.papel.clone(), mn, mx));
    }
    caixas
}

/// Uma cota é de arremate quando as duas pontas são as faces de um fechamento que está fora da
/// caixa na altura (a cota de altura do fechamento de cima).
fn e_arremate(c: &Cota, fechamentos_fora: &[([f64; 3], [f64; 3])]) -> bool {
    let (a, b) = pontas(c);
    fechamentos_fora
        .iter()
        .any(|(mn, mx)| perto(a, mn[2]) && perto(b, mx[2]))
}

/// Os fechamentos do trecho que estão fora da caixa no eixo Z (faces de cada um).
fn fechamentos_fora_da_caixa(caixas: &[(Papel, [f64; 3], [f64; 3])]) -> Vec<([f64; 3], [f64; 3])> {
    let outras: Vec<([f64; 3], [f64; 3])> = caixas
        .iter()
        .filter(|(papel, _, _)| *papel != Papel::Fechamento)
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
        .iter()
        .filter(|(papel, _, _)| *papel == Papel::Fechamento)
        .filter(|(_, mn, mx)| mx[2] <= cmin[2] + TOL || mn[2] >= cmax[2] - TOL)
        .map(|(_, mn, mx)| (*mn, *mx))
        .collect()
}

/// A chapa está inclinada: algum eixo dela não é paralelo a um eixo do móvel.
fn inclinada(c: &Chapa) -> bool {
    let r = &c.posicao.rotacao;
    (0..3).any(|k| {
        let coluna = [r[0][k], r[1][k], r[2][k]];
        !coluna.iter().any(|x| (x.abs() - 1.0).abs() <= 1e-6)
    })
}

/// O retângulo (h0, v0, h1, v1) da seção de cada chapa alinhada do trecho no plano x = `plano`: a
/// caixa dos pontos em que o contorno real dela (com recorte e chanfro) cruza o plano. É a conta
/// feita de novo, sem usar o desenho: a caixa da chapa inteira daria a medida errada no L.
fn secoes_do_trecho(p: &Projeto, m: Id<Movel>, trecho: u8, plano: f64) -> Vec<(Papel, [f64; 4])> {
    let inversa = match p.obter(m).and_then(|mv| mv.receita.as_ref()) {
        Some(r) => r.transformacao_do_trecho(usize::from(trecho)).inversa(),
        None => Transformacao::identidade(),
    };
    let mut secoes = Vec::new();
    for (_, c) in p.chapas_do_movel(m) {
        if c.chave().map_or(0, |k| k.trecho) != trecho || inclinada(c) {
            continue;
        }
        let mut caixa = [
            f64::INFINITY,
            f64::INFINITY,
            f64::NEG_INFINITY,
            f64::NEG_INFINITY,
        ];
        let mut cruzar = |a: [f64; 3], b: [f64; 3]| {
            let (a, b) = if a[0] <= b[0] { (a, b) } else { (b, a) };
            if a[0] < plano && plano < b[0] {
                let t = (plano - a[0]) / (b[0] - a[0]);
                let (h, v) = (-(a[1] + (b[1] - a[1]) * t), a[2] + (b[2] - a[2]) * t);
                caixa = [
                    caixa[0].min(h),
                    caixa[1].min(v),
                    caixa[2].max(h),
                    caixa[3].max(v),
                ];
            }
        };
        for parte in c.partes_poligonais() {
            let no_trecho = |k: usize, z: f64| {
                let q = &parte[k % parte.len()];
                inversa.aplicar(c.posicao.aplicar([q.x.mm(), q.y.mm(), z]))
            };
            let e = c.espessura.mm();
            for k in 0..parte.len() {
                cruzar(no_trecho(k, 0.0), no_trecho(k + 1, 0.0));
                cruzar(no_trecho(k, e), no_trecho(k + 1, e));
                cruzar(no_trecho(k, 0.0), no_trecho(k, e));
            }
        }
        if caixa[0] < caixa[2] {
            secoes.push((c.papel.clone(), caixa));
        }
    }
    secoes
}

/// As linhas do contorno das seções (a camada do móvel), como (x0, y0, x1, y1).
fn linhas_de_secao(v: &Vista) -> Vec<[f64; 4]> {
    linhas_da_camada(v, camadas::MOVEL)
}

fn linhas_da_camada(v: &Vista, camada: &str) -> Vec<[f64; 4]> {
    v.documento
        .modelo
        .iter()
        .filter(|e| e.comuns.camada == camada)
        .filter_map(|e| match &e.forma {
            Forma2D::Linha(l) => Some([l.inicio.x, l.inicio.y, l.fim.x, l.fim.y]),
            _ => None,
        })
        .collect()
}

/// O retângulo dado está no contorno das seções, com os quatro lados inteiros.
fn tem_secao(v: &Vista, [h0, v0, h1, v1]: [f64; 4]) -> bool {
    let linhas = linhas_de_secao(v);
    let lado = |a: [f64; 4]| {
        let b = [a[2], a[3], a[0], a[1]];
        linhas
            .iter()
            .any(|l| [a, b].iter().any(|x| (0..4).all(|i| perto(x[i], l[i]))))
    };
    lado([h0, v0, h1, v0])
        && lado([h1, v0, h1, v1])
        && lado([h0, v1, h1, v1])
        && lado([h0, v0, h0, v1])
}

/// As caixas dos contornos de cada hachura do desenho, na ordem dele.
fn hachuras(v: &Vista) -> Vec<Vec<[f64; 4]>> {
    v.documento
        .modelo
        .iter()
        .filter_map(|e| match &e.forma {
            Forma2D::Hachura(h) => Some(
                h.contornos
                    .iter()
                    .map(|c| {
                        c.vertices.iter().fold(
                            [
                                f64::INFINITY,
                                f64::INFINITY,
                                f64::NEG_INFINITY,
                                f64::NEG_INFINITY,
                            ],
                            |k, p| [k[0].min(p.x), k[1].min(p.y), k[2].max(p.x), k[3].max(p.y)],
                        )
                    })
                    .collect(),
            ),
            _ => None,
        })
        .collect()
}

fn mesma_caixa(a: &[f64; 4], b: &[f64; 4]) -> bool {
    (0..4).all(|i| perto(a[i], b[i]))
}

/// Uma linha da tabela do corte: TODAS as linhas de cota do desenho, com os totais, e o plano padrão
/// do ponto de partida. As de profundidade (`h`) de baixo para cima no papel; as de altura (`v`) da
/// esquerda para a direita, o total primeiro.
struct LinhaDoCorte {
    partida: PontoDePartida,
    trecho: u8,
    plano: f64,
    h: &'static [&'static str],
    v: &'static [&'static str],
}

/// A tabela da seção 6 do contrato, 1:20, chapa de 18 e fundo de 6. Os textos têm vírgula.
fn tabela() -> Vec<LinhaDoCorte> {
    use PontoDePartida as P;
    let linha = |partida, trecho, plano, h, v| LinhaDoCorte {
        partida,
        trecho,
        plano,
        h,
        v,
    };
    let balcao: &[&str] = &["560", "50|18|492", "20|515,8", "18|535,8|6|18,2", "578"];
    let altura: &[&str] = &["820", "100|18|333|18|333|18"];
    vec![
        linha(P::Balcao, 0, 406.5, balcao, altura),
        linha(
            P::Torre,
            0,
            300.0,
            balcao,
            &[
                "2200",
                "100|18|398,4|18|398,4|18|398,4|18|398,4|18|398,4|18",
            ],
        ),
        linha(
            P::Gaveteiro,
            0,
            300.0,
            &["560", "50|18|492", "500", "18|535,8|6|18,2", "578"],
            &["820", "100|18|684|18"],
        ),
        linha(P::BalcaoMisto, 0, 254.5, balcao, altura),
        linha(
            P::RoupeiroDeCorrer,
            0,
            454.5,
            &[
                "560",
                "50|18|492",
                "50|485,8",
                "24,5|18|493,3|6|18,2",
                "560",
            ],
            &["2500", "100|18|776|18|776|18|776|18"],
        ),
        linha(P::BalcaoEmL, 0, 461.0, balcao, altura),
        linha(P::BalcaoEmL, 1, 506.5, balcao, altura),
        linha(
            P::ClosetEmL,
            0,
            262.5,
            &["550", "50|18|482", "525,8", "525,8|6|18,2", "550"],
            &["2400", "100|18|1846|18|400|18"],
        ),
        linha(
            P::ClosetEmL,
            1,
            304.5,
            &["550", "50|18|482", "525,8|6|18,2", "550"],
            &["2400", "100|18|2264|18"],
        ),
        linha(
            P::BalcaoDeCantoPortaEmL,
            0,
            450.0,
            &["560", "50|18|492", "321|535,8", "535,8|6|18,2", "560"],
            altura,
        ),
        linha(
            P::BalcaoDiagonal,
            0,
            450.0,
            &["560", "321|535,8", "535,8|6|18,2", "560"],
            altura,
        ),
        // Daqui para baixo a seção não é a caixa da chapa (decisão 12). A prateleira em L, no plano
        // 300, já passou da aba: 20, e não 231 à frente.
        linha(
            P::AereoDeCantoPortaEmL,
            0,
            300.0,
            &["350", "20|305,8", "325,8|6|18,2", "350"],
            &["700", "18|209,3|18|209,3|18|209,4|18"],
        ),
        // O chanfro da base e do tampo: a frente recua com o plano.
        linha(
            P::BalcaoDiagonal,
            1,
            161.0,
            &["739", "714,8|6|18,2", "739"],
            &["720", "18|684|18"],
        ),
        linha(
            P::AereoDiagonal,
            1,
            116.0,
            &["484", "459,8|6|18,2", "484"],
            &["700", "18|664|18"],
        ),
        linha(
            P::RoupeiroDiagonal,
            1,
            191.0,
            &["809", "784,8|6|18,2", "809"],
            &["2200", "18|2164|18"],
        ),
    ]
}

#[test]
fn tabela_do_corte_sai_com_as_cadeias_os_totais_e_o_plano_padrao() {
    for l in tabela() {
        let (s, m) = montar(l.partida, "MDF-B18", false);
        let p = s.projeto();
        let nome = format!("{:?} trecho {}", l.partida, l.trecho);
        let v = corte(p, m, l.trecho, None);
        assert!(v.avisos.is_empty(), "{nome}: {:?}", v.avisos);
        assert_eq!(cadeias(&v, false), l.h, "{nome}: profundidade");
        assert_eq!(cadeias(&v, true), l.v, "{nome}: altura");
        // O plano padrão é o da coluna Plano: o mesmo desenho com esse plano dado à mão, e cada cota
        // sai das seções nesse plano. O número exato é do teste de unidade do `corte.rs`.
        let com_plano = corte(p, m, l.trecho, Some(l.plano));
        assert_eq!(cadeias(&com_plano, false), l.h, "{nome}: {}", l.plano);
        assert_eq!(linhas_de_secao(&com_plano), linhas_de_secao(&v), "{nome}");
        conferir_secoes(p, m, l.trecho, &v, l.plano, &nome);
    }
}

#[test]
fn plano_padrao_corta_uma_frente_em_todo_ponto_de_partida_reto_com_frente() {
    let mut conferidos = 0;
    for partida in PontoDePartida::TODOS {
        if partida.trechos() != 1 || partida.diagonal() {
            continue;
        }
        let (s, m) = montar(partida, "MDF-B18", false);
        let v = corte(s.projeto(), m, 0, None);
        let frentes: Vec<[f64; 4]> = caixas_do_trecho(s.projeto(), m, 0)
            .into_iter()
            .filter(|(papel, _, _)| {
                matches!(
                    papel,
                    Papel::Porta | Papel::PortaCorrer | Papel::FrenteGaveta | Papel::FrenteFixa
                )
            })
            .map(|(_, mn, mx)| [-mx[1], mn[2], -mn[1], mx[2]])
            .collect();
        if frentes.is_empty() {
            continue;
        }
        conferidos += 1;
        assert!(
            frentes.iter().any(|f| tem_secao(&v, *f)),
            "{partida:?}: nenhuma frente cortada"
        );
    }
    assert!(conferidos >= 8, "só {conferidos} com frente");
}

#[test]
fn balcao_em_l_trecho_b_nas_posicoes_do_contrato() {
    // A régua vai de x -50 a 0 e o trecho acaba em 1050.
    let (s, m) = montar(PontoDePartida::BalcaoEmL, "MDF-B18", false);
    let p = s.projeto();
    let codigos = |v: &Vista| v.avisos.iter().map(|a| a.codigo).collect::<Vec<_>>();
    for fora in [-60.0, -50.0, 1050.0] {
        let v = corte(p, m, 1, Some(fora));
        assert_eq!(codigos(&v), [CodigoDeAviso::VistaInvalida], "{fora}");
        assert!(v.documento.modelo.is_empty(), "{fora}");
    }
    for na_regua in [-49.9, -25.0] {
        let v = corte(p, m, 1, Some(na_regua));
        let h = hachuras(&v);
        assert_eq!(h.len(), 1, "{na_regua}: {h:?}");
        assert_eq!(h[0].len(), 1, "{na_regua}: {h:?}");
        assert!(mesma_caixa(&h[0][0], &[0.0, 100.0, 18.0, 820.0]), "{h:?}");
        // A régua não tem medida de profundidade no corte: o aviso diz.
        assert!(cadeias(&v, false).is_empty(), "{na_regua}");
        assert_eq!(codigos(&v), [CodigoDeAviso::CotasIncompletas], "{na_regua}");
    }
    // Na face: nada cortado, só o que está atrás, e nenhum aviso.
    let v = corte(p, m, 1, Some(0.0));
    assert!(hachuras(&v).is_empty());
    assert!(!linhas_da_camada(&v, camadas::CHAPA).is_empty());
    assert!(v.avisos.is_empty(), "{:?}", v.avisos);
    // Dentro da lateral: ela, o rodapé e a porta.
    let v = corte(p, m, 1, Some(9.0));
    assert_eq!(hachuras(&v).len(), 3);
    for secao in [
        [-560.0, 100.0, 0.0, 820.0],
        [-68.0, 0.0, -50.0, 100.0],
        [0.0, 101.5, 18.0, 818.5],
    ] {
        assert!(tem_secao(&v, secao), "{secao:?}");
    }
}

#[test]
fn secoes_do_motor_no_balcao_em_l_b_e_hachuras_que_nao_se_sobrepoem() {
    let (s, m) = montar(PontoDePartida::BalcaoEmL, "MDF-B18", false);
    let h = hachuras(&corte(s.projeto(), m, 1, None));
    let tem = |caixas: &[[f64; 4]]| {
        h.iter().any(|x| {
            x.len() == caixas.len() && caixas.iter().all(|c| x.iter().any(|y| mesma_caixa(c, y)))
        })
    };
    // A base com o rasgo do fundo (6,5 mm, centrado) e o fundo de 6 dentro dele.
    assert!(
        tem(&[
            [-560.0, 100.0, 0.0, 110.0],
            [-560.0, 110.0, -542.05, 118.0],
            [-535.55, 110.0, 0.0, 118.0],
        ]),
        "base: {h:?}"
    );
    assert!(tem(&[[-541.8, 111.0, -535.8, 809.0]]), "fundo: {h:?}");
    // Em nenhum ponto de partida a hachura de uma chapa entra na de outra.
    for partida in PontoDePartida::TODOS {
        let (s, m) = montar(partida, "MDF-B18", false);
        for trecho in 0..partida.trechos() {
            let h = hachuras(&corte(s.projeto(), m, trecho as u8, None));
            for (i, a) in h.iter().enumerate() {
                for b in &h[i + 1..] {
                    for (x, y) in a.iter().flat_map(|x| b.iter().map(move |y| (x, y))) {
                        let largura = x[2].min(y[2]) - x[0].max(y[0]);
                        let altura = x[3].min(y[3]) - x[1].max(y[1]);
                        assert!(
                            largura <= TOL || altura <= TOL,
                            "{partida:?} trecho {trecho}: {x:?} sobre {y:?}"
                        );
                    }
                }
            }
        }
    }
}

#[test]
fn aba_da_prateleira_em_l_aparece_atras_e_religar_sem_mudanca_nao_mexe_no_desenho() {
    // Aéreo de canto com porta em L, plano 300: a prateleira de baixo (z 227,3 a 245,3) sai cortada
    // de h -325,8 a -20, e a aba dela aparece atrás, de -20 até 231.
    let (s, m) = montar(PontoDePartida::AereoDeCantoPortaEmL, "MDF-B18", false);
    let mut v = corte(s.projeto(), m, 0, None);
    assert!(tem_secao(&v, [-325.8, 227.3, -20.0, 245.3]));
    let atras = linhas_da_camada(&v, camadas::CHAPA);
    let borda = atras
        .iter()
        .any(|l| perto(l[0], 231.0) && perto(l[2], 231.0) && perto((l[1] - l[3]).abs(), 18.0));
    assert!(borda, "borda da aba em h 231: {atras:?}");
    let antes = v.documento.clone();
    let projecao = ProjecaoDaVista::DetalheDeMarcenaria {
        movel: m,
        conteudo: ConteudoDaMarcenaria::Corte {
            trecho: 0,
            posicao: None,
        },
    };
    let avisos = religar_cotas(s.projeto(), &mut v.documento, &projecao, &params());
    assert!(avisos.is_empty(), "{avisos:?}");
    assert_eq!(v.documento, antes);
}

#[test]
fn balcao_com_tamponamento_em_cima_e_torre_aninhada_do_contrato() {
    // Balcão com tamponamento em cima: 2|18|535,8|6|18,2 = 580 em cima, 838 de altura.
    let (mut s, m) = montar(PontoDePartida::Balcao, "MDF-B18", false);
    s.alternar_tamponamento(m, 0, LadoDoTamponamento::Superior)
        .expect("tamponamento em cima");
    let v = corte(s.projeto(), m, 0, None);
    assert!(
        cadeias(&v, false).contains(&"2|18|535,8|6|18,2".to_string()),
        "{:?}",
        cadeias(&v, false)
    );
    assert!(
        textos(&v, false).contains(&"580".to_string()),
        "{:?}",
        textos(&v, false)
    );
    assert!(
        textos(&v, true).contains(&"838".to_string()),
        "{:?}",
        textos(&v, true)
    );
}

/// A torre de fábrica sem prateleiras, dividida na horizontal (1000 mm de cima) e com os vãos de
/// cima e de baixo divididos e com prateleiras, como o contrato da seção 6.
fn torre_aninhada() -> (Sessao, Id<Movel>) {
    let (mut s, m) = montar(PontoDePartida::Torre, "MDF-B18", false);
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
    .expect("vão sem prateleira");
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
    (s, m)
}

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
fn torre_aninhada_tem_o_plano_118_a_linha_de_535_8_e_a_altura_do_contrato() {
    let (s, m) = torre_aninhada();
    let p = s.projeto();
    let v = corte(p, m, 0, None);
    assert!(v.avisos.is_empty(), "{:?}", v.avisos);
    // O plano sai em 118 (a posição dada à mão dá o mesmo desenho).
    assert_eq!(
        textos(&v, false),
        textos(&corte(p, m, 0, Some(118.0)), false)
    );
    let h = cadeias(&v, false);
    assert!(h.contains(&"535,8".to_string()), "{h:?}");
    assert!(h.contains(&"20|515,8".to_string()), "{h:?}");
    let hv = cadeias(&v, true);
    assert!(
        hv.contains(&"100|18|1000|18|336,7|18|336,7|18|336,6|18".to_string()),
        "{hv:?}"
    );
    assert!(
        textos(&v, true).contains(&"2200".to_string()),
        "{:?}",
        textos(&v, true)
    );
}

#[test]
fn balcao_posicoes_dos_textos_do_contrato() {
    // Balcão: em cima a linha está em v 960; "18" em (9, 997,5), "6" em (-538,8, 922,5), "18,2" em
    // (-550,9, 997,5); a prateleira (z 451 a 469) tem a linha em v 569.
    let (s, m) = montar(PontoDePartida::Balcao, "MDF-B18", false);
    let v = corte(s.projeto(), m, 0, None);
    let em = |texto: &str, x: f64, y: f64| {
        cotas(&v).iter().any(|c| {
            texto_da_cota(&v.documento, c) == texto
                && (c.ponto_texto.x - x).abs() <= 0.05
                && (c.ponto_texto.y - y).abs() <= 0.05
        })
    };
    assert!(em("18", 9.0, 997.5), "18 em (9; 997,5)");
    assert!(em("6", -538.8, 922.5), "6 em (-538,8; 922,5)");
    assert!(em("18,2", -550.9, 997.5), "18,2 em (-550,9; 997,5)");
    assert!(
        cotas(&v)
            .iter()
            .any(|c| !e_vertical(c) && (c.ponto_definicao.y - 960.0).abs() <= 0.05),
        "linha de cima em v 960"
    );
    assert!(
        cotas(&v)
            .iter()
            .any(|c| !e_vertical(c) && (c.ponto_definicao.y - 569.0).abs() <= 0.05),
        "linha da prateleira em v 569"
    );
}

/// O texto de cada cota é a distância entre as pontas dela, e cada ponta de cota de profundidade cai
/// numa borda de seção desenhada. As de altura caem numa face de chapa do trecho.
fn conferir_pontas(p: &Projeto, m: Id<Movel>, trecho: u8, v: &Vista, nome: &str) {
    let bordas_h: Vec<f64> = linhas_de_secao(v)
        .iter()
        .flat_map(|l| [l[0], l[2]])
        .collect();
    let faces_v: Vec<f64> = caixas_do_trecho(p, m, trecho)
        .iter()
        .flat_map(|(_, mn, mx)| [mn[2], mx[2]])
        .collect();
    for c in cotas(v) {
        let (a, b) = pontas(c);
        let bordas = if e_vertical(c) { &faces_v } else { &bordas_h };
        assert!(
            [a, b].iter().all(|x| bordas.iter().any(|f| perto(*f, *x))),
            "{nome}: ponta de cota fora das bordas ({a}, {b})"
        );
        let diferenca_um = ((b - a) * 1000.0).round() as i64;
        let texto = texto_da_cota(&v.documento, c);
        assert!(
            (micrometros(&texto) - diferenca_um).abs() <= 1,
            "{nome}: cota {texto} não é a diferença {diferenca_um} µm"
        );
    }
}

/// Um caminho que não usa o desenho: as pontas de profundidade são bordas das seções calculadas no
/// teste, no plano dado, e nada fora delas é cotado.
fn conferir_secoes(p: &Projeto, m: Id<Movel>, trecho: u8, v: &Vista, plano: f64, nome: &str) {
    let secoes = secoes_do_trecho(p, m, trecho, plano);
    for c in cotas(v).into_iter().filter(|c| !e_vertical(c)) {
        let (a, b) = pontas(c);
        assert!(
            [a, b].iter().all(|x| secoes
                .iter()
                .any(|(_, s)| perto(s[0], *x) || perto(s[2], *x))),
            "{nome}: ponta ({a}, {b}) fora das seções no plano {plano}"
        );
    }
}

/// A soma de cada cadeia (duas ou mais cotas encostadas) fecha. Na altura e na profundidade de fora
/// (em cima e embaixo do desenho) o total com as mesmas pontas TEM de existir, em outra linha do
/// mesmo lado, e o texto dele é a soma. Nas linhas de dentro (prateleira), que não têm total, a soma
/// é a distância entre as pontas. Sem o arremate, que está na faixa do total de altura.
fn conferir_somas(p: &Projeto, m: Id<Movel>, trecho: u8, v: &Vista, nome: &str) {
    conferir_pontas(p, m, trecho, v, nome);
    let fora_z = fechamentos_fora_da_caixa(&caixas_do_trecho(p, m, trecho));
    let alturas: Vec<f64> = [camadas::MOVEL, camadas::CHAPA]
        .iter()
        .flat_map(|k| linhas_da_camada(v, k))
        .flat_map(|l| [l[1], l[3]])
        .collect();
    let z0 = alturas.iter().copied().fold(f64::INFINITY, f64::min);
    let z1 = alturas.iter().copied().fold(f64::NEG_INFINITY, f64::max);
    // De que lado do desenho a linha está: -1 embaixo, 0 dentro, 1 em cima. A vertical é uma só.
    let lado = |c: &Cota| match linha(c) {
        _ if e_vertical(c) => 1,
        y if y < z0 => -1,
        y if y > z1 => 1,
        _ => 0,
    };
    let sem_arremate: Vec<&Cota> = cotas(v)
        .into_iter()
        .filter(|c| !(e_vertical(c) && e_arremate(c, &fora_z)))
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
            for cadeia in grupo.chunk_by(|x, y| perto(pontas(x).1, pontas(y).0)) {
                if cadeia.len() < 2 {
                    continue;
                }
                let (a, b) = (pontas(cadeia[0]).0, pontas(cadeia[cadeia.len() - 1]).1);
                let soma: i64 = cadeia
                    .iter()
                    .map(|c| micrometros(&texto_da_cota(&v.documento, c)))
                    .sum();
                if lado(cadeia[0]) == 0 {
                    let distancia = ((b - a) * 1000.0).round() as i64;
                    assert!(
                        (soma - distancia).abs() <= 1,
                        "{nome}: a soma {soma} não é a distância {distancia} entre as pontas"
                    );
                    continue;
                }
                let total = sem_arremate
                    .iter()
                    .find(|c| {
                        e_vertical(c) == vertical
                            && lado(c) == lado(cadeia[0])
                            && !perto(linha(c), linha(cadeia[0]))
                            && perto(pontas(c).0, a)
                            && perto(pontas(c).1, b)
                    })
                    .unwrap_or_else(|| panic!("{nome}: cadeia de {a} a {b} sem o total"));
                assert_eq!(
                    soma,
                    micrometros(&texto_da_cota(&v.documento, total)),
                    "{nome}: a soma da cadeia não fecha no total"
                );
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
        for lado in LadoDoArremate::TODOS {
            let _ = s.alternar_arremate(m, trecho, lado, None);
        }
    }
}

#[test]
fn a_soma_dos_textos_do_corte_fecha_em_todo_ponto_de_partida_trecho_e_espessura() {
    for partida in PontoDePartida::TODOS {
        for caixa in ["MDF-B18", "MDF-B155"] {
            for trecho in 0..partida.trechos() {
                for estado in 0..4 {
                    let (mut s, m) = montar(partida, caixa, true);
                    aplicar_estado(&mut s, m, trecho, estado);
                    let p = s.projeto();
                    let v = corte(p, m, trecho as u8, None);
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

#[test]
fn em_planos_quaisquer_cada_cota_de_profundidade_e_de_uma_secao_do_plano() {
    // Fora do plano padrão o corte passa na aba do L, no vazio do recorte e em alturas diferentes do
    // chanfro: um quarto, meio e três quartos da largura do trecho.
    for partida in PontoDePartida::TODOS {
        let (mut s, m) = montar(partida, "MDF-B18", true);
        for trecho in 0..partida.trechos() {
            aplicar_estado(&mut s, m, trecho, 2);
        }
        let p = s.projeto();
        for trecho in 0..partida.trechos() as u8 {
            let caixas = caixas_do_trecho(p, m, trecho);
            let x0 = caixas.iter().map(|c| c.1[0]).fold(f64::INFINITY, f64::min);
            let x1 = caixas
                .iter()
                .map(|c| c.2[0])
                .fold(f64::NEG_INFINITY, f64::max);
            for parte in [0.25, 0.5, 0.75] {
                let plano = (x0 + (x1 - x0) * parte).round() + 0.3;
                let v = corte(p, m, trecho, Some(plano));
                let nome = format!("{partida:?} trecho {trecho} plano {plano}");
                conferir_secoes(p, m, trecho, &v, plano, &nome);
                conferir_somas(p, m, trecho, &v, &nome);
            }
        }
    }
}

#[test]
fn tubo_do_cabideiro_do_closet_a_sai_no_retangulo_do_contrato() {
    let (s, m) = montar(PontoDePartida::ClosetEmL, "MDF-B155", true);
    let v = corte(s.projeto(), m, 0, None);
    // h de -277,9 a -247,9 e altura de 1901,5 a 1916,5 (caixa de 15,5 mm).
    let achou = v.documento.modelo.iter().any(|e| {
        let Forma2D::Polilinha(pl) = &e.forma else {
            return false;
        };
        if e.comuns.camada != camadas::MOVEL || !pl.fechada || pl.vertices.len() != 4 {
            return false;
        }
        let h0 = pl
            .vertices
            .iter()
            .map(|q| q.x)
            .fold(f64::INFINITY, f64::min);
        let h1 = pl
            .vertices
            .iter()
            .map(|q| q.x)
            .fold(f64::NEG_INFINITY, f64::max);
        let v0 = pl
            .vertices
            .iter()
            .map(|q| q.y)
            .fold(f64::INFINITY, f64::min);
        let v1 = pl
            .vertices
            .iter()
            .map(|q| q.y)
            .fold(f64::NEG_INFINITY, f64::max);
        perto(h0, -277.9) && perto(h1, -247.9) && perto(v0, 1901.5) && perto(v1, 1916.5)
    });
    assert!(achou, "tubo do ClosetEmL A fora do retângulo do contrato");
}

#[test]
fn nenhum_ponto_de_partida_da_panico_no_corte() {
    for partida in PontoDePartida::TODOS {
        for caixa in ["MDF-B18", "MDF-B155"] {
            let (s, m) = montar(partida, caixa, true);
            let p = s.projeto();
            let tem_inclinada = p.chapas_do_movel(m).any(|(_, c)| inclinada(c));
            for trecho in 0..partida.trechos() {
                // Posições dadas à mão, inclusive as que dão aviso: não podem dar pânico.
                for posicao in [Some(450.0), Some(-10.0), Some(9.0)] {
                    let _ = corte(p, m, trecho as u8, posicao);
                }
                // Posição vazia: nos retos sem peça inclinada, nenhuma cota fica incompleta.
                let v = corte(p, m, trecho as u8, None);
                if partida.diagonal() || tem_inclinada {
                    continue;
                }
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
