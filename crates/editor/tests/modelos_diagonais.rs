//! Os três modelos de canto diagonal da onda 3 (balcão, aéreo e roupeiro, a 45°): saem com o canto
//! diagonal de verdade (uma porta girada fora de 90°) e só a pendência da dobradiça de ângulo; a
//! porta tem dobradiça e puxador; as medidas digitadas valem ou são recusadas com frase; a planta
//! do balcão é o pentágono, também virado; e a virada troca o lado da porta de A, com a dobradiça
//! na lateral de P.

use catalogo::CatalogoDaEmpresa;
use editor::{EdicaoDoMovel, ErroEdicao, PedidoDeInsercao, PontoDePartida, Sessao};
use modelo::{
    Canto, Conteudo, Id, Item, ItemFerragem, Lado, LadoPorta, Material, Medida, Movel,
    OrigemUsinagem, Papel, Passa, Projeto, Receita, RegraFuracao, TipoDeCanto, TipoFrente,
    TipoMaterial, Transformacao, Usinagem,
};

/// Os três pontos diagonais, na ordem de `PontoDePartida::TODOS` (os últimos).
const DIAGONAIS: [PontoDePartida; 3] = [
    PontoDePartida::BalcaoDiagonal,
    PontoDePartida::AereoDiagonal,
    PontoDePartida::RoupeiroDiagonal,
];

fn chapa(codigo: &str, nome: &str, espessura_mm: i32, veio: bool) -> Material {
    Material {
        nome: nome.into(),
        codigo: codigo.into(),
        revisao: 1,
        codigos_externos: Default::default(),
        tipo: TipoMaterial::Chapa {
            espessura: Medida::de_decimos(espessura_mm * 10),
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

fn catalogo() -> CatalogoDaEmpresa {
    CatalogoDaEmpresa {
        materiais: vec![
            chapa("MDF-B18", "MDF Branco 18", 18, false),
            chapa("MDF-B06", "MDF Branco 6", 6, false),
            chapa("MDF-M18", "MDF Madeirado 18", 18, true),
            fita("FITA-B"),
        ],
        itens: vec![
            item("MINIFIX", RegraFuracao::minifix()),
            item("CAVILHA", RegraFuracao::cavilha()),
            item("SUPORTE", RegraFuracao::suporte_prateleira()),
            item("DOB-35", RegraFuracao::dobradica_caneco()),
            item("PUX-128", RegraFuracao::puxador()),
        ],
        ..CatalogoDaEmpresa::default()
    }
}

/// O pedido de fábrica do ponto, com as larguras dadas (`[None; 3]` = as de fábrica).
fn pedido_com(partida: PontoDePartida, larguras: [Option<Medida>; 3]) -> PedidoDeInsercao {
    PedidoDeInsercao {
        partida,
        nome: None,
        ambiente: None,
        material_caixa: "MDF-B18".into(),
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
        pistao: None,
        trilho: None,
        roldanas: None,
        ligacao: None,
        ferragem_de_canto: None,
        corredica: None,
        larguras,
    }
}

fn mm(v: f64) -> Medida {
    Medida::de_mm(v).unwrap()
}

/// Insere o ponto com as larguras e as medidas dadas e devolve a sessão, o móvel e as pendências
/// do motor (como texto).
fn inserido_com(
    partida: PontoDePartida,
    larguras: [Option<Medida>; 3],
) -> (Sessao, Id<Movel>, Vec<String>) {
    let mut s = Sessao::nova();
    let (m, r) = s
        .inserir_movel_com_medidas(&pedido_com(partida, larguras), &catalogo(), [None; 2])
        .unwrap();
    let pendencias = r.pendencias().iter().map(ToString::to_string).collect();
    (s, m, pendencias)
}

fn achados_de(s: &Sessao, m: Id<Movel>) -> Vec<chapas::Achado> {
    chapas::verificar(s.projeto())
        .into_iter()
        .filter(|a| a.movel == Some(m))
        .collect()
}

fn receita_de(s: &Sessao, m: Id<Movel>) -> Receita {
    s.projeto().obter(m).unwrap().receita.clone().unwrap()
}

/// Se a peça gira fora dos eixos da planta: algum eixo local horizontal não é paralelo a X nem a Y
/// (a porta a 45° do canto diagonal; as peças retas não).
fn gira_fora_de_90(t: &Transformacao) -> bool {
    (0..3).any(|j| {
        let (c, s) = (t.rotacao[0][j], t.rotacao[1][j]);
        let n = c.hypot(s);
        n > 1e-9 && c.abs().min(s.abs()) > 1e-9 * n
    })
}

/// Se a pendência é uma das que o canto diagonal do motor dá: a do ângulo da porta (a dobradiça de
/// ângulo, ou a frente fora de 45°) e a da união da base e do tampo de B com os de A na ponta de
/// canto. O motor dá a da união em todo canto diagonal (`chapas`, `pendencia_da_base_do_diagonal`),
/// sem lateral nem reforço para ligar; por isso ela não é recusa do canto. Qualquer outra pendência
/// seria um sinal de que o motor caiu no aberto ou de outro problema.
fn pendencia_do_diagonal(p: &str) -> bool {
    p.contains("dobradiça de ângulo")
        || p.contains("frente do canto diagonal ficou a")
        || p.contains("não têm ligação com os de")
}

/// As chapas do móvel com o papel dado que têm a rotação fora de 90°.
fn portas_giradas(s: &Sessao, m: Id<Movel>) -> usize {
    s.projeto()
        .chapas_do_movel(m)
        .filter(|(_, c)| c.papel == Papel::Porta && gira_fora_de_90(&c.posicao))
        .count()
}

/// Os furos das dobradiças que caem nas laterais do trecho dado, por papel de lateral (esquerda
/// e direita). A dobradiça de caneco do A é a da porta do canto diagonal.
fn laterais_com_dobradica(s: &Sessao, m: Id<Movel>, trecho: u8) -> (usize, usize) {
    let ids: Vec<_> =
        s.projeto()
            .ferragens_do_movel(m)
            .filter(|(_, f)| {
                s.projeto().itens_ferragem().iter().any(|(id, i)| {
                    id == f.item && matches!(i.regra, RegraFuracao::DobradicaCaneco(_))
                })
            })
            .map(|(id, _)| id)
            .collect();
    let furos = |papel: Papel| -> usize {
        s.projeto()
            .chapas_do_movel(m)
            .filter(|(_, c)| {
                c.papel == papel && c.chave().is_some_and(|k| k.trecho == trecho)
            })
            .map(|(_, c)| {
                c.usinagens
                    .iter()
                    .filter(|u| {
                        matches!(u, Usinagem::Furo { origem: OrigemUsinagem::Ferragem(f), .. } if ids.contains(f))
                    })
                    .count()
            })
            .sum()
    };
    (furos(Papel::LateralEsquerda), furos(Papel::LateralDireita))
}

fn contar_prateleiras(r: &Receita, trecho: usize) -> Option<u8> {
    let Conteudo::Livre(itens) = &r.trechos[trecho].interior.conteudo else {
        return None;
    };
    itens.iter().find_map(|it| match it {
        Item::PrateleirasRegulaveis { quantidade, .. } => Some(*quantidade),
        _ => None,
    })
}

/// O contorno da planta do móvel (camada do móvel, ou a de cima quando o móvel é suspenso, como o
/// aéreo), como vértices (x, y) em mm: um só laço.
fn contorno_do_movel(s: &Sessao, m: Id<Movel>) -> Vec<(f64, f64)> {
    contorno_no_projeto(s.projeto(), m)
}

/// O contorno da planta de um móvel num projeto (ver `contorno_do_movel`).
fn contorno_no_projeto(p: &Projeto, m: Id<Movel>) -> Vec<(f64, f64)> {
    use cad2d::vistas::{Escopo, ParametrosVista, gerar_planta};
    use modelo::Forma2D;
    let amb = p.obter(m).unwrap().ambiente;
    let v = gerar_planta(p, Escopo::Ambiente(amb), &ParametrosVista::default());
    let mut laços: Vec<Vec<(f64, f64)>> = v
        .documento
        .modelo
        .iter()
        .filter(|e| is_camada_do_movel(&e.comuns.camada))
        .filter_map(|e| match &e.forma {
            Forma2D::Polilinha(pl) => Some(pl.vertices.iter().map(|p| (p.x, p.y)).collect()),
            _ => None,
        })
        .collect();
    assert_eq!(laços.len(), 1, "{m:?}: um laço só");
    laços.remove(0)
}

fn tem_vertice(laco: &[(f64, f64)], p: (f64, f64)) -> bool {
    laco.iter()
        .any(|q| (q.0 - p.0).abs() < 1e-3 && (q.1 - p.1).abs() < 1e-3)
}

/// Os três saem com o canto diagonal de verdade: há uma porta girada fora de 90°, as pendências
/// são só as do canto diagonal (a da dobradiça de ângulo e a da união de B com A, ver
/// `pendencia_do_diagonal`), e a verificação não acha erro, nem sobreposição, nem atravessamento,
/// nem furo.
#[test]
fn os_tres_saem_com_o_canto_diagonal_e_so_as_pendencias_do_diagonal() {
    for partida in DIAGONAIS {
        let (s, m, pendencias) = inserido_com(partida, [None; 3]);
        assert!(
            pendencias.iter().any(|p| p.contains("dobradiça de ângulo")),
            "{}: a dobradiça de ângulo devia aparecer: {pendencias:?}",
            partida.nome()
        );
        for p in &pendencias {
            assert!(
                pendencia_do_diagonal(p),
                "{}: pendência que não é do canto diagonal: {p}",
                partida.nome()
            );
        }
        assert!(
            portas_giradas(&s, m) > 0,
            "{}: sem porta girada, o motor caiu no aberto",
            partida.nome()
        );
        let achados = achados_de(&s, m);
        let erros: Vec<_> = achados
            .iter()
            .filter(|a| a.nivel == chapas::verificacao::Nivel::Erro)
            .collect();
        assert!(erros.is_empty(), "{}: {erros:?}", partida.nome());
        // Avisos aceitos: a verificação não acusa sobreposição, atravessamento nem furo no canto.
        for a in &achados {
            let proibido = matches!(
                a.codigo,
                chapas::verificacao::Codigo::ChapasSeAtravessam
                    | chapas::verificacao::Codigo::UsinagensSobrepostas
                    | chapas::verificacao::Codigo::UsinagemForaDaPeca
                    | chapas::verificacao::Codigo::FuroPertoDaBorda
                    | chapas::verificacao::Codigo::FuroDeBordaEmChapaFina
            );
            assert!(!proibido, "{}: {}", partida.nome(), a.mensagem);
        }
        assert_eq!(receita_de(&s, m).cantos[0].tipo, TipoDeCanto::Diagonal);
    }
}

/// O aéreo fica com a base a 1500 mm; o roupeiro tem 4 prateleiras no A; e a porta de cada um tem
/// dobradiça e puxador.
#[test]
fn aereo_a_1500_roupeiro_com_4_prateleiras_e_porta_com_dobradica_e_puxador() {
    let (s, m, _) = inserido_com(PontoDePartida::AereoDiagonal, [None; 3]);
    assert_eq!(s.projeto().obter(m).unwrap().posicao.translacao[2], 1500.0);

    let (s, m, _) = inserido_com(PontoDePartida::RoupeiroDiagonal, [None; 3]);
    assert_eq!(contar_prateleiras(&receita_de(&s, m), 0), Some(4));

    for partida in DIAGONAIS {
        let (s, m, _) = inserido_com(partida, [None; 3]);
        let r = receita_de(&s, m);
        let frente = &r.trechos[0].frentes;
        assert_eq!(frente.len(), 1, "{}", partida.nome());
        assert!(
            matches!(
                frente[0].tipo,
                TipoFrente::Porta {
                    lado: LadoPorta::Esquerda
                }
            ),
            "{}: a porta de A é de uma folha, dobradiça na esquerda",
            partida.nome()
        );
        assert!(frente[0].dobradica.is_some(), "{}", partida.nome());
        assert!(frente[0].puxador.is_some(), "{}", partida.nome());
        assert!(r.trechos[1].frentes.is_empty(), "{}", partida.nome());
    }
}

/// Medidas digitadas: o balcão de 1000 + 400 vale, com a pendência do ângulo e nada de
/// `ReceitaAdaptada`; A de 500 (t ≤ 0) e B de 80 são recusados com erro de canto, sem mudar o
/// projeto.
#[test]
fn medidas_digitadas_do_balcao_diagonal() {
    let (s, m, pendencias) = inserido_com(
        PontoDePartida::BalcaoDiagonal,
        [Some(mm(1000.0)), Some(mm(400.0)), None],
    );
    assert!(pendencias.iter().any(|p| p.contains("dobradiça de ângulo")));
    assert!(
        pendencias.iter().all(|p| pendencia_do_diagonal(p)),
        "{pendencias:?}"
    );
    assert_eq!(receita_de(&s, m).trechos[0].caixa.largura, mm(1000.0));
    assert_eq!(receita_de(&s, m).trechos[1].caixa.largura, mm(400.0));
    assert!(portas_giradas(&s, m) > 0, "ainda diagonal");

    for larguras in [[Some(mm(500.0)), None, None], [None, Some(mm(80.0)), None]] {
        let mut s = Sessao::nova();
        let antes = s.projeto().moveis().len();
        let e = match s.inserir_movel_com_medidas(
            &pedido_com(PontoDePartida::BalcaoDiagonal, larguras),
            &catalogo(),
            [None; 2],
        ) {
            Err(e) => e,
            Ok(_) => panic!("o pedido devia ser recusado: {larguras:?}"),
        };
        assert!(matches!(e, ErroEdicao::Canto(_)), "{e:?}");
        assert_eq!(s.projeto().moveis().len(), antes);
    }
}

/// O balcão diagonal sai como pentágono: Pp e Ps (no mundo) são vértices, não há vértice em
/// (t, 0) = (340, 0), e virado à esquerda o pentágono é o espelho (x → 900 − x).
#[test]
fn planta_do_balcao_diagonal_e_o_pentagono_e_o_espelho_na_virada() {
    let (mut s, m, _) = inserido_com(PontoDePartida::BalcaoDiagonal, [None; 3]);
    let posicao = s.projeto().obter(m).unwrap().posicao;
    let mundo = |p: (f64, f64)| {
        let q = posicao.aplicar([p.0, p.1, 0.0]);
        (q[0], q[1])
    };
    let laco = contorno_do_movel(&s, m);
    assert_eq!(laco.len(), 5, "{laco:?}");
    let (pp, ps) = (mundo((0.0, 0.0)), mundo((340.0, -340.0)));
    assert!(tem_vertice(&laco, pp), "Pp {pp:?} em {laco:?}");
    assert!(tem_vertice(&laco, ps), "Ps {ps:?} em {laco:?}");
    assert!(!tem_vertice(&laco, mundo((340.0, 0.0))), "{laco:?}");

    let novos = vec![Canto {
        virada: Lado::Esquerda,
        ..receita_de(&s, m).cantos[0]
    }];
    s.editar_movel(m, EdicaoDoMovel::Cantos(novos)).unwrap();
    let espelhado = contorno_do_movel(&s, m);
    assert_eq!(espelhado.len(), 5, "{espelhado:?}");
    // Com a posição do móvel em x = 0 (obra vazia), o espelho é x → 900 − x no mundo.
    assert_eq!(posicao.translacao[0], 0.0);
    for (x, y) in &laco {
        assert!(
            espelhado
                .iter()
                .any(|q| (q.0 - (900.0 - x)).abs() < 1e-3 && (q.1 - y).abs() < 1e-3),
            "({x}, {y}) não tem espelho em {espelhado:?}"
        );
    }
}

/// Trocar a virada do balcão diagonal troca o lado da porta de A, gera sem `ReceitaAdaptada`, e
/// a dobradiça fica na lateral de P (na virada Esquerda, a lateral direita do A); trocar de novo
/// devolve a receita original.
#[test]
fn virada_troca_o_lado_da_porta_de_a_e_a_dobradica_fica_na_lateral_de_p() {
    let (mut s, m, _) = inserido_com(PontoDePartida::BalcaoDiagonal, [None; 3]);
    let original = receita_de(&s, m);
    let lado_antes = match original.trechos[0].frentes[0].tipo {
        TipoFrente::Porta { lado } => lado,
        _ => panic!("a porta de A é Porta"),
    };
    // Virada Direita: P é a ponta esquerda de A, então a dobradiça tem de estar só na lateral
    // esquerda (a de P). Um `||` aqui deixaria passar a dobradiça na lateral de S.
    let (esq_antes, dir_antes) = laterais_com_dobradica(&s, m, 0);
    assert!(
        esq_antes > 0 && dir_antes == 0,
        "antes da troca, a dobradiça na lateral de P: esq {esq_antes}, dir {dir_antes}"
    );

    let trocado = vec![Canto {
        virada: Lado::Esquerda,
        ..original.cantos[0]
    }];
    let resultado = s.editar_movel(m, EdicaoDoMovel::Cantos(trocado)).unwrap();
    // Gera o canto diagonal (não cai no aberto): as pendências são só as do diagonal.
    let pendencias: Vec<String> = resultado
        .pendencias()
        .iter()
        .map(ToString::to_string)
        .collect();
    assert!(
        pendencias.iter().all(|p| pendencia_do_diagonal(p)),
        "{pendencias:?}"
    );
    assert!(portas_giradas(&s, m) > 0, "ainda diagonal");
    let lado_depois = match receita_de(&s, m).trechos[0].frentes[0].tipo {
        TipoFrente::Porta { lado } => lado,
        _ => panic!("a porta de A é Porta"),
    };
    assert_ne!(lado_depois, lado_antes);
    // A dobradiça de caneco vai para a lateral de P, que na virada Esquerda é a direita.
    let (esq, dir) = laterais_com_dobradica(&s, m, 0);
    assert!(dir > 0 && esq == 0, "esq {esq}, dir {dir}");

    // Trocar de novo devolve a receita original.
    s.editar_movel(m, EdicaoDoMovel::Cantos(original.cantos.clone()))
        .unwrap();
    assert_eq!(receita_de(&s, m), original);
}

/// Os três não têm vão largo para dividir (o vão de P no canto é o de canto, e o de B também não
/// se divide), e a edição de dividir não mexe neles.
#[test]
fn diagonais_nao_tem_vao_largo_e_dividir_nao_mexe() {
    for partida in DIAGONAIS {
        let (mut s, m, _) = inserido_com(partida, [None; 3]);
        let antes = receita_de(&s, m);
        let parametros = s.parametros_do_movel(m).unwrap();
        assert_eq!(parametros.vaos_largos, 0, "{}", partida.nome());
        // Com zero vãos largos a edição pode recusar ou não fazer nada; em qualquer caso a
        // receita fica igual.
        let _ = s.editar_movel(m, EdicaoDoMovel::DividirVaosLargos);
        assert_eq!(receita_de(&s, m), antes, "{}", partida.nome());
    }
}

/// A camada da planta em que sai o móvel: a do chão ou a de cima (o móvel suspenso).
fn is_camada_do_movel(camada: &str) -> bool {
    use cad2d::vistas::camadas;
    camada == camadas::MOVEL || camada == camadas::MOVEL_ACIMA
}

/// As marcas de frente da planta do móvel: as linhas da camada do móvel, como pares de pontos (x, y).
fn marcas_da_frente(s: &Sessao, m: Id<Movel>) -> Vec<((f64, f64), (f64, f64))> {
    marcas_no_projeto(s.projeto(), m)
}

fn marcas_no_projeto(p: &Projeto, m: Id<Movel>) -> Vec<((f64, f64), (f64, f64))> {
    use cad2d::vistas::{Escopo, ParametrosVista, gerar_planta};
    use modelo::Forma2D;
    let amb = p.obter(m).unwrap().ambiente;
    let v = gerar_planta(p, Escopo::Ambiente(amb), &ParametrosVista::default());
    v.documento
        .modelo
        .iter()
        .filter(|e| is_camada_do_movel(&e.comuns.camada))
        .filter_map(|e| match &e.forma {
            Forma2D::Linha(l) => Some(((l.inicio.x, l.inicio.y), (l.fim.x, l.fim.y))),
            _ => None,
        })
        .collect()
}

/// Sem a porta (a frente tirada com `RemoverFrente`), o canto diagonal continua: a base e o tampo
/// de S vêm recortados. A planta do balcão e do aéreo segue o pentágono, com uma marca só da
/// frente, paralela a Pp–Ps (direção (340, −340) no balcão; o aéreo tem a mesma reta).
#[test]
fn diagonal_sem_porta_continua_pentagono_com_uma_marca() {
    for partida in [
        PontoDePartida::BalcaoDiagonal,
        PontoDePartida::AereoDiagonal,
    ] {
        let (mut s, m, _) = inserido_com(partida, [None; 3]);
        let no = receita_de(&s, m).trechos[0].frentes[0].no;
        s.editar_movel(m, EdicaoDoMovel::RemoverFrente { no })
            .unwrap();
        assert_eq!(portas_giradas(&s, m), 0, "{}: sem porta", partida.nome());
        assert_eq!(receita_de(&s, m).cantos[0].tipo, TipoDeCanto::Diagonal);
        let laco = contorno_do_movel(&s, m);
        assert_eq!(laco.len(), 5, "{}: {laco:?}", partida.nome());
        let marcas = marcas_da_frente(&s, m);
        assert_eq!(marcas.len(), 1, "{}: {marcas:?}", partida.nome());
        let ((x0, y0), (x1, y1)) = marcas[0];
        let (dx, dy) = (x1 - x0, y1 - y0);
        assert!(
            (dx + dy).abs() < 1e-3,
            "{}: a marca não é paralela a Pp–Ps: {marcas:?}",
            partida.nome()
        );
    }
}

/// I2: o canto diagonal pede t = A − profundidade de pelo menos 150 mm e a frente entre 30° e 60°.
/// A 580 com B 340 (t 20) e A 561 (t 1) são recusados com erro de canto, e o projeto não muda. Com
/// B 200 (frente a 24,4°) também. A 560,04 é recusado: ao décimo é 560, e t = 0 (M3). O balcão de
/// A 1000 com B 400 (42,3°) vale.
#[test]
fn larguras_do_diagonal_pedem_t_de_150_e_frente_entre_30_e_60_graus() {
    let recusados = [
        (
            [Some(mm(580.0)), Some(mm(340.0)), None],
            "passa da profundidade",
        ),
        (
            [Some(mm(561.0)), Some(mm(340.0)), None],
            "passa da profundidade",
        ),
        (
            [Some(mm(1000.0)), Some(mm(200.0)), None],
            "a frente do canto diagonal ficaria a 24,4°",
        ),
        (
            [Some(mm(560.04)), None, None],
            "precisa passar da profundidade",
        ),
        ([Some(mm(709.9)), Some(mm(340.0)), None], "em só 149,9 mm"),
    ];
    for (larguras, frase) in recusados {
        let mut s = Sessao::nova();
        let antes = s.projeto().moveis().len();
        let e = match s.inserir_movel_com_medidas(
            &pedido_com(PontoDePartida::BalcaoDiagonal, larguras),
            &catalogo(),
            [None; 2],
        ) {
            Err(e) => e,
            Ok(_) => panic!("o pedido devia ser recusado: {larguras:?}"),
        };
        match &e {
            ErroEdicao::Canto(texto) => assert!(
                texto.contains(frase),
                "{larguras:?}: a frase devia ter {frase:?}, saiu {texto:?}"
            ),
            outro => panic!("{larguras:?}: erro de canto esperado, saiu {outro:?}"),
        }
        assert_eq!(s.projeto().moveis().len(), antes, "{larguras:?}");
    }

    let (s, m, _) = inserido_com(
        PontoDePartida::BalcaoDiagonal,
        [Some(mm(1000.0)), Some(mm(400.0)), None],
    );
    assert!(portas_giradas(&s, m) > 0, "A 1000 com B 400 é diagonal");
}

/// M3: a planta usa as medidas ao décimo, como o motor. Com A 900,04 digitado, as chapas ficam em
/// 900,0; o vértice Ps tem de sair em (340, −340), e não em (340,04, −340).
#[test]
fn planta_do_diagonal_usa_as_medidas_ao_decimo_como_o_motor() {
    let (s, m, _) = inserido_com(
        PontoDePartida::BalcaoDiagonal,
        [Some(mm(900.04)), None, None],
    );
    let posicao = s.projeto().obter(m).unwrap().posicao;
    let mundo = |p: (f64, f64)| {
        let q = posicao.aplicar([p.0, p.1, 0.0]);
        (q[0], q[1])
    };
    let laco = contorno_do_movel(&s, m);
    assert_eq!(laco.len(), 5, "{laco:?}");
    assert!(tem_vertice(&laco, mundo((0.0, 0.0))), "Pp em {laco:?}");
    assert!(tem_vertice(&laco, mundo((340.0, -340.0))), "Ps em {laco:?}");
}

/// O balcão diagonal com P no trecho B (`Passa::Segundo`), na virada dada: os trechos trocados (B,
/// de 900, passa; A, de 340, para) e o canto que passa o B. Montado à mão e recalculado, como
/// `projeto_com_receita` em `cantos.rs`.
fn balcao_diagonal_com_passa_segundo(virada: Lado) -> (Projeto, Id<Movel>) {
    let (s, m, _) = inserido_com(PontoDePartida::BalcaoDiagonal, [None; 3]);
    let mut nova = receita_de(&s, m);
    nova.trechos.swap(0, 1);
    nova.cantos[0].passa = Passa::Segundo;
    nova.cantos[0].virada = virada;
    let mut p: Projeto = s.projeto().clone();
    p.transacao("balcão com P no trecho B", |tx| {
        tx.alterar(m, |mv: &mut Movel| mv.receita = Some(nova.clone()))
            .map(drop)
    })
    .unwrap();
    let mut ids = chapas::IdsSequenciais::novo(0x7000_0000);
    chapas::recalcular_movel(&mut p, m, &mut ids).unwrap();
    (p, m)
}

/// Com `Passa::Segundo` (P é o trecho B, de 900; S é A, de 340) o canto diagonal sai como o
/// pentágono: na virada Direita, (340, −340), (900, −340), (900, 560), (0, 560) e (0, 0); na
/// Esquerda, o espelho (x → 900 − x). A frente é uma marca só, paralela a Pp–Ps (a reta de Pp a Ps
/// de cada virada: (340, −340) na Direita, (−340, −340) na Esquerda).
#[test]
fn planta_com_passa_segundo_e_pentagono_com_uma_marca_da_frente() {
    // (virada, Pp, Ps, vértices do pentágono), no sistema do móvel.
    let casos = [
        (
            Lado::Direita,
            (0.0, 0.0),
            (340.0, -340.0),
            [
                (340.0, -340.0),
                (900.0, -340.0),
                (900.0, 560.0),
                (0.0, 560.0),
                (0.0, 0.0),
            ],
        ),
        (
            Lado::Esquerda,
            (900.0, 0.0),
            (560.0, -340.0),
            [
                (560.0, -340.0),
                (0.0, -340.0),
                (0.0, 560.0),
                (900.0, 560.0),
                (900.0, 0.0),
            ],
        ),
    ];
    for (virada, pp, ps, vertices) in casos {
        let (p, m) = balcao_diagonal_com_passa_segundo(virada);
        assert_eq!(
            p.obter(m).unwrap().receita.as_ref().unwrap().cantos[0].tipo,
            TipoDeCanto::Diagonal,
            "{virada:?}: o diagonal tem de valer com P no B"
        );
        assert!(
            p.chapas_do_movel(m)
                .any(|(_, c)| c.papel == Papel::Porta && gira_fora_de_90(&c.posicao)),
            "{virada:?}: sem porta girada"
        );

        let posicao = p.obter(m).unwrap().posicao;
        let mundo = |q: (f64, f64)| {
            let r = posicao.aplicar([q.0, q.1, 0.0]);
            (r[0], r[1])
        };
        let laco = contorno_no_projeto(&p, m);
        assert_eq!(laco.len(), 5, "{virada:?}: {laco:?}");
        for v in vertices {
            assert!(
                tem_vertice(&laco, mundo(v)),
                "{virada:?}: {v:?} em {laco:?}"
            );
        }

        let marcas = marcas_no_projeto(&p, m);
        assert_eq!(
            marcas.len(),
            1,
            "{virada:?}: uma marca da frente: {marcas:?}"
        );
        let ((x0, y0), (x1, y1)) = marcas[0];
        let (a, b) = (mundo(pp), mundo(ps));
        let (ux, uy) = (b.0 - a.0, b.1 - a.1);
        let (dx, dy) = (x1 - x0, y1 - y0);
        // Paralela: o produto vetorial das duas direções é zero (com a escala da reta).
        let cruzado = ux * dy - uy * dx;
        assert!(
            cruzado.abs() < 1e-3 * (ux.hypot(uy) * dx.hypot(dy)),
            "{virada:?}: a marca não é paralela a Pp–Ps: {marcas:?}"
        );
    }
}

/// Edita a largura do trecho `trecho` pelo painel e devolve a frase do erro de canto (a troca tem
/// de ser recusada).
fn erro_de_canto_no_painel(s: &mut Sessao, m: Id<Movel>, trecho: usize, largura_mm: f64) -> String {
    let edicao = EdicaoDoMovel::Dimensoes {
        trecho,
        largura: Some(mm(largura_mm)),
        altura: None,
        profundidade: None,
    };
    match s.editar_movel(m, edicao) {
        Err(ErroEdicao::Canto(texto)) => texto,
        Err(outro) => panic!("erro de canto esperado, saiu {outro:?}"),
        Ok(_) => panic!("a troca pelo painel devia ser recusada: A {largura_mm}"),
    }
}

/// I2 no painel: a troca de A de um balcão diagonal (B 340, profundidade 560) usa a mesma regra da
/// inserção. Com t < 150 mm a troca é recusada com a frase, e a receita fica como estava.
#[test]
fn painel_recusa_a_troca_de_a_que_deixa_t_menor_que_150() {
    let (mut s, m, _) = inserido_com(
        PontoDePartida::BalcaoDiagonal,
        [Some(mm(900.0)), Some(mm(340.0)), None],
    );
    let antes = receita_de(&s, m);
    for a in [560.1, 580.0, 709.0] {
        let texto = erro_de_canto_no_painel(&mut s, m, 0, a);
        assert!(texto.contains("em só"), "A {a}: {texto}");
        assert!(texto.contains("pelo menos 150 mm"), "A {a}: {texto}");
    }
    let texto = erro_de_canto_no_painel(&mut s, m, 0, 560.04);
    assert!(texto.contains("precisa passar da profundidade"), "{texto}");
    assert_eq!(receita_de(&s, m), antes);
}

/// I2 no painel, no ângulo: A 710 (t = 150) com B 340 tem a frente a 66°, fora de 30° a 60°, e é
/// recusado. Com B 259,8 (59,99°) é aceito; com B 259,9 (60,01°) é recusado.
#[test]
fn painel_recusa_a_frente_fora_de_30_e_60_graus_e_aceita_o_limite() {
    let (mut s, m, _) = inserido_com(
        PontoDePartida::BalcaoDiagonal,
        [Some(mm(900.0)), Some(mm(340.0)), None],
    );
    let texto = erro_de_canto_no_painel(&mut s, m, 0, 710.0);
    assert!(texto.contains("ficaria a 66"), "{texto}");

    let (mut s, m, _) = inserido_com(
        PontoDePartida::BalcaoDiagonal,
        [Some(mm(900.0)), Some(mm(259.8)), None],
    );
    let aceito = s.editar_movel(
        m,
        EdicaoDoMovel::Dimensoes {
            trecho: 0,
            largura: Some(mm(710.0)),
            altura: None,
            profundidade: None,
        },
    );
    assert!(aceito.is_ok(), "A 710 com B 259,8 devia valer");
    assert!(portas_giradas(&s, m) > 0, "ainda diagonal");

    let (mut s, m, _) = inserido_com(
        PontoDePartida::BalcaoDiagonal,
        [Some(mm(900.0)), Some(mm(259.9)), None],
    );
    let texto = erro_de_canto_no_painel(&mut s, m, 0, 710.0);
    assert!(texto.contains("ficaria a 60"), "{texto}");
}

/// M1: diagonal → aberto → virar → diagonal põe a dobradiça só na lateral de P, nas duas viradas, e
/// dá a mesma porta que trocar a virada direto no diagonal. Sem virar, a ida e a volta devolvem a
/// receita igual.
#[test]
fn diagonal_aberto_virar_e_diagonal_poe_a_dobradica_na_lateral_de_p() {
    // Começa virado à direita (a inserção). Vira no aberto e volta a diagonal, agora à esquerda.
    let (mut s, m, _) = inserido_com(PontoDePartida::BalcaoDiagonal, [None; 3]);
    let original = receita_de(&s, m).cantos[0];
    let canto = |tipo: TipoDeCanto, virada: Lado| Canto {
        tipo,
        virada,
        ..original
    };
    editar_canto(&mut s, m, canto(TipoDeCanto::Aberto, Lado::Direita));
    editar_canto(&mut s, m, canto(TipoDeCanto::Aberto, Lado::Esquerda));
    editar_canto(&mut s, m, canto(TipoDeCanto::Diagonal, Lado::Esquerda));
    let (esq, dir) = laterais_com_dobradica(&s, m, 0);
    assert!(dir > 0 && esq == 0, "virada Esquerda: esq {esq}, dir {dir}");

    let (mut direto, md, _) = inserido_com(PontoDePartida::BalcaoDiagonal, [None; 3]);
    editar_canto(
        &mut direto,
        md,
        canto(TipoDeCanto::Diagonal, Lado::Esquerda),
    );
    assert_eq!(lado_da_porta_de_a(&s, m), lado_da_porta_de_a(&direto, md));

    // Virada Esquerda, então volta a Direita pelo aberto: a dobradiça tem de ir para a lateral de P
    // da virada Direita (a esquerda).
    editar_canto(&mut s, m, canto(TipoDeCanto::Aberto, Lado::Esquerda));
    editar_canto(&mut s, m, canto(TipoDeCanto::Aberto, Lado::Direita));
    editar_canto(&mut s, m, canto(TipoDeCanto::Diagonal, Lado::Direita));
    let (esq, dir) = laterais_com_dobradica(&s, m, 0);
    assert!(esq > 0 && dir == 0, "virada Direita: esq {esq}, dir {dir}");

    // Ida e volta sem virar: a receita volta igual.
    let (mut ida, mi, _) = inserido_com(PontoDePartida::BalcaoDiagonal, [None; 3]);
    let antes = receita_de(&ida, mi);
    editar_canto(&mut ida, mi, canto(TipoDeCanto::Aberto, Lado::Direita));
    editar_canto(&mut ida, mi, canto(TipoDeCanto::Diagonal, Lado::Direita));
    assert_eq!(receita_de(&ida, mi), antes);
}

fn editar_canto(s: &mut Sessao, m: Id<Movel>, canto: Canto) {
    let resultado = s.editar_movel(m, EdicaoDoMovel::Cantos(vec![canto]));
    assert!(resultado.is_ok(), "{canto:?}: {:?}", resultado.err());
}

fn lado_da_porta_de_a(s: &Sessao, m: Id<Movel>) -> LadoPorta {
    match receita_de(s, m).trechos[0].frentes[0].tipo {
        TipoFrente::Porta { lado } => lado,
        _ => panic!("a porta de A é Porta"),
    }
}

/// I4: a porta girada a 45° conta a folha inteira. O balcão diagonal com A 1200 e B 400 tem a folha
/// de 711,7 mm (|D| = 754,7 menos os recuos de 12,75 em P e 30,3 em S), acima do limite da porta;
/// a caixa envolvente dela dá menos que isso, e o aviso tem de sair com a medida real da folha.
#[test]
fn porta_larga_mede_a_folha_real_da_porta_girada() {
    let (s, m, _) = inserido_com(
        PontoDePartida::BalcaoDiagonal,
        [Some(mm(1200.0)), Some(mm(400.0)), None],
    );
    let achados = achados_de(&s, m);
    let larga: Vec<_> = achados
        .iter()
        .filter(|a| a.codigo == chapas::verificacao::Codigo::PortaLarga)
        .collect();
    assert!(!larga.is_empty(), "{achados:?}");
    assert!(
        larga.iter().any(|a| a.mensagem.contains("711,7 mm")),
        "a mensagem devia dar a medida real da folha: {larga:?}"
    );
}

/// m4: a fronteira de 30° com B 340. Com A = t + 560 (a profundidade de B), t 588,8 (30,0041°) vale
/// e t 588,9 (29,9999°) é recusado pela frente. A fronteira exata é t = 340 / tan 30° ≈ 588,897.
#[test]
fn fronteira_de_30_graus_com_b_340() {
    let com_a = |a: f64| {
        pedido_com(
            PontoDePartida::BalcaoDiagonal,
            [Some(mm(a)), Some(mm(340.0)), None],
        )
    };
    let mut dentro = Sessao::nova();
    if let Err(e) = dentro.inserir_movel_com_medidas(&com_a(1148.8), &catalogo(), [None; 2]) {
        panic!("t 588,8 (30,0005°) devia valer: {e:?}");
    }
    let mut fora = Sessao::nova();
    match fora.inserir_movel_com_medidas(&com_a(1148.9), &catalogo(), [None; 2]) {
        Err(ErroEdicao::Canto(texto)) => assert!(
            texto.contains("frente do canto diagonal ficaria a"),
            "{texto}"
        ),
        Err(outro) => panic!("erro de canto esperado, saiu {outro:?}"),
        Ok(_) => panic!("t 588,9 (29,9998°) devia ser recusado pela frente"),
    }
}

/// m4 e I3: trocar o canto de Aberto para Diagonal com t = 90 é recusado, e a receita fica como
/// estava (o estado não muda, então não há passo de desfazer).
#[test]
fn trocar_aberto_para_diagonal_fora_da_regra_e_recusado() {
    let (mut s, m, _) = inserido_com(PontoDePartida::BalcaoDiagonal, [None; 3]);
    let mut aberto = receita_de(&s, m).cantos.clone();
    aberto[0].tipo = TipoDeCanto::Aberto;
    s.editar_movel(m, EdicaoDoMovel::Cantos(aberto)).unwrap();
    s.editar_movel(
        m,
        EdicaoDoMovel::Dimensoes {
            trecho: 0,
            largura: Some(mm(650.0)),
            altura: None,
            profundidade: None,
        },
    )
    .unwrap();
    let antes = receita_de(&s, m);
    let mut diagonal = antes.cantos.clone();
    diagonal[0].tipo = TipoDeCanto::Diagonal;
    match s.editar_movel(m, EdicaoDoMovel::Cantos(diagonal)) {
        Err(ErroEdicao::Canto(texto)) => {
            assert!(texto.contains("em só 90 mm"), "{texto}");
        }
        Err(outro) => panic!("erro de canto esperado, saiu {outro:?}"),
        Ok(_) => panic!("o diagonal com t 90 devia ser recusado"),
    }
    assert_eq!(receita_de(&s, m), antes);
}

/// I3: um diagonal que estava dentro da regra e passa a ficar fora com a edição é recusado (A 650
/// faz t = 90).
#[test]
fn diagonal_dentro_da_regra_que_sai_dela_com_a_edicao_e_recusado() {
    let (mut s, m, _) = inserido_com(PontoDePartida::BalcaoDiagonal, [None; 3]);
    let antes = receita_de(&s, m);
    match s.editar_movel(
        m,
        EdicaoDoMovel::Dimensoes {
            trecho: 0,
            largura: Some(mm(650.0)),
            altura: None,
            profundidade: None,
        },
    ) {
        Err(ErroEdicao::Canto(texto)) => assert!(texto.contains("em só 90 mm"), "{texto}"),
        Err(outro) => panic!("erro de canto esperado, saiu {outro:?}"),
        Ok(_) => panic!("A 650 (t 90) devia ser recusado"),
    }
    assert_eq!(receita_de(&s, m), antes);
}

/// Um balcão em L com A 760 e B 500 (t 200, 68,2°): um diagonal fora da regra que o motor ainda
/// gera (a inserção e o painel é que o recusam). Feito direto no projeto, como um arquivo antigo.
fn sessao_com_diagonal_legado() -> (Sessao, Id<Movel>) {
    let (s, m, _) = inserido_com(PontoDePartida::BalcaoDiagonal, [None; 3]);
    let mut nova = receita_de(&s, m);
    nova.trechos[0].caixa.largura = mm(760.0);
    nova.trechos[1].caixa.largura = mm(500.0);
    let mut p: Projeto = s.projeto().clone();
    p.transacao("diagonal legado", |tx| {
        tx.alterar(m, |mv: &mut Movel| mv.receita = Some(nova.clone()))
            .map(drop)
    })
    .unwrap();
    let mut ids = chapas::IdsSequenciais::novo(0x7100_0000);
    chapas::recalcular_movel(&mut p, m, &mut ids).unwrap();
    (Sessao::com_projeto(p), m)
}

/// I3: um diagonal legado, já fora da regra (68,2°), aceita as edições que não o tornam
/// válido→inválido: a altura de A, a profundidade de B (que melhora o ângulo) e a virada.
#[test]
fn diagonal_legado_fora_da_regra_aceita_as_edicoes_que_nao_o_pioram() {
    let (mut s, m) = sessao_com_diagonal_legado();
    s.editar_movel(
        m,
        EdicaoDoMovel::AlturaTotal {
            trecho: 0,
            altura: mm(700.0),
        },
    )
    .expect("a altura de A devia valer");
    s.editar_movel(
        m,
        EdicaoDoMovel::Dimensoes {
            trecho: 1,
            largura: None,
            altura: None,
            profundidade: Some(mm(500.0)),
        },
    )
    .expect("a profundidade de B devia valer (melhora o ângulo)");
    let mut cantos = receita_de(&s, m).cantos.clone();
    cantos[0].virada = Lado::Esquerda;
    s.editar_movel(m, EdicaoDoMovel::Cantos(cantos))
        .expect("trocar a virada devia valer");
    assert_eq!(
        receita_de(&s, m).cantos[0].tipo,
        TipoDeCanto::Diagonal,
        "ainda diagonal"
    );
}

/// I3-b: o legado a 68,2° está fora só pelo ângulo, e o motor ainda o gera como diagonal. As edições
/// que o motor derrubaria para aberto (uma medida fora da regra) são recusadas, com a frase da
/// medida, e a receita fica como estava: A 700 (t 140), A 600 (t 40), B 100 (abaixo de 120) e a
/// troca de `passa` para Segundo (wP 500 não passa de dS 560).
#[test]
fn diagonal_legado_a_68_graus_recusa_a_edicao_que_sai_da_medida() {
    let (mut s, m) = sessao_com_diagonal_legado();
    let antes = receita_de(&s, m);
    let dimensoes = |trecho: usize, largura: f64| EdicaoDoMovel::Dimensoes {
        trecho,
        largura: Some(mm(largura)),
        altura: None,
        profundidade: None,
    };
    let mut passa_segundo = antes.cantos.clone();
    passa_segundo[0].passa = Passa::Segundo;
    let casos = [
        (dimensoes(0, 700.0), "em só 140 mm"),
        (dimensoes(0, 600.0), "em só 40 mm"),
        (dimensoes(1, 100.0), "pelo menos 120 mm"),
        (
            EdicaoDoMovel::Cantos(passa_segundo),
            "precisa passar da profundidade",
        ),
    ];
    for (edicao, frase) in casos {
        match s.editar_movel(m, edicao) {
            Err(ErroEdicao::Canto(texto)) => {
                assert!(
                    texto.contains(frase),
                    "a frase devia ter {frase:?}: {texto}"
                );
            }
            Err(outro) => panic!("erro de canto esperado ({frase:?}), saiu {outro:?}"),
            Ok(_) => panic!("a edição devia ser recusada ({frase:?})"),
        }
        assert_eq!(receita_de(&s, m), antes, "{frase:?}: a receita mudou");
    }
}

/// m4: com P no trecho B (`Passa::Segundo`) e a virada Direita, a dobradiça do diagonal fica só na
/// lateral esquerda de P. Com a virada Esquerda a dobradiça de P some (0, 0): é o resíduo m2 do
/// parecer (a porta do diagonal com a dobradiça do lado de S, fora do escopo deste PR), por isso
/// esse caso não é testado aqui.
#[test]
fn passa_segundo_poe_a_dobradica_so_na_lateral_esquerda_de_p_na_virada_direita() {
    let (p, m) = balcao_diagonal_com_passa_segundo(Lado::Direita);
    let s = Sessao::com_projeto(p);
    let (esq, dir) = laterais_com_dobradica(&s, m, 1);
    assert!(esq > 0 && dir == 0, "esq {esq}, dir {dir}");
}
