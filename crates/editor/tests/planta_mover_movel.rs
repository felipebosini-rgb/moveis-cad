//! `M` com um móvel na planta: cola na parede perto com o mouse, não cola com o digitado, e um
//! Ctrl+Z volta posição e vínculo. Cenário: sala de 4000 × 3000 com quatro paredes de espessura 150
//! (eixo no centro) e um balcão encaixado no canto da origem: as costas em y = 75 (a face de dentro
//! da parede de baixo) e a lateral em x = 75. A montagem da planta é a de `planta_mover_ponto.rs`; o
//! catálogo e o pedido são os de `planta_esc_movel.rs`.

use cad2d::vistas::Escopo;
use catalogo::CatalogoDaEmpresa;
use chapas::geometria::caixa_envolvente;
use editor::planta::{ModoAlternavel, OpcaoDeVista, QueMostrar, TeclaDeComando};
use editor::selecao::ModoSelecao;
use editor::{Item, Modificadores, PedidoDeInsercao, PontoDePartida, Sessao};
use modelo::{
    Abertura, Ambiente, Fase, Id, IdQualquer, ItemFerragem, LadoReferencia, Material, Medida,
    Movel, Nivel, Parede, Ponto2D, PontoPlanta, Projeto, RegraFuracao, TipoAbertura, TipoMaterial,
    Transformacao,
};

/// Tolerância (mm) das contas de posição.
const TOL: f64 = 0.01;

fn perto(a: f64, b: f64) -> bool {
    (a - b).abs() <= TOL
}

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
            item("PIS-80", RegraFuracao::pistao()),
            item("COR-45", RegraFuracao::corredica_telescopica()),
        ],
        ..CatalogoDaEmpresa::default()
    }
}

fn pedido(partida: PontoDePartida, ambiente: Id<Ambiente>) -> PedidoDeInsercao {
    PedidoDeInsercao {
        partida,
        nome: None,
        ambiente: Some(ambiente),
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
        pistao: Some("PIS-80".into()),
        corredica: Some("COR-45".into()),
        trilho: None,
        ligacao: None,
        ferragem_de_canto: None,
        roldanas: None,
        larguras: [None; 3],
    }
}

fn parede(
    ambiente: Id<Ambiente>,
    nivel: Id<Nivel>,
    a: (f64, f64),
    b: (f64, f64),
    fase: Fase,
) -> Parede {
    Parede {
        ambiente,
        nivel: Some(nivel),
        inicio: PontoPlanta::novo(a.0, a.1),
        fim: PontoPlanta::novo(b.0, b.1),
        espessura: 150.0,
        altura: 2700.0,
        lado_referencia: LadoReferencia::Centro,
        fase,
        etiquetas: Vec::new(),
        material_face_esquerda: None,
        material_face_direita: None,
    }
}

/// Paredes extras que o cenário põe na mesma linha da parede de baixo (7 mm acima dela, face de dentro
/// em y = 82). `OutroAmbiente` e `Demolir` provam que a regra (ambiente, fase) as deixa de fora;
/// `MesmaSala` é a de 5 mm que vence a de 12; `Empate` põe duas iguais; `OutroAndar` põe uma no piso
/// de cima.
#[derive(Clone, Copy)]
enum Extra {
    OutroAmbiente,
    Demolir,
    MesmaSala,
    Empate,
    OutroAndar,
}

struct Cena {
    s: Sessao,
    ambiente: Id<Ambiente>,
    sul: Id<Parede>,
    oeste: Id<Parede>,
    /// As paredes extras, na ordem em que foram postas (o Id não segue essa ordem).
    extras: Vec<Id<Parede>>,
    balcao: Id<Movel>,
}

/// A sala com o balcão encaixado no canto da origem (parede de baixo `sul` e da esquerda `oeste`),
/// já selecionado. `partida` escolhe o móvel (balcão ou aéreo).
fn cena_com(extra: Option<Extra>, partida: PontoDePartida) -> Cena {
    let mut projeto = Projeto::novo("teste");
    let ((((ambiente, sul, oeste), extras), nivel_terreo), _) = projeto
        .transacao("cena", |tx| {
            let nivel = tx.inserir(Nivel {
                nome: "Térreo".into(),
                elevacao: 0.0,
                pe_direito: 2700.0,
                ordem: 0,
                etiquetas: Vec::new(),
            });
            let ambiente = tx.inserir(Ambiente {
                nome: "Sala".into(),
                pe_direito: 2700.0,
                ordem: 0,
                nivel: Some(nivel),
                etiquetas: Vec::new(),
                codigo: 1,
            });
            let mut extras = Vec::new();
            if let Some(extra) = extra {
                let (amb, fase, andar, quantas) = match extra {
                    Extra::OutroAmbiente => {
                        let outro = tx.inserir(Ambiente {
                            nome: "Outra".into(),
                            pe_direito: 2700.0,
                            ordem: 1,
                            nivel: Some(nivel),
                            etiquetas: Vec::new(),
                            codigo: 2,
                        });
                        (outro, Fase::Existente, nivel, 1)
                    }
                    Extra::Demolir => (ambiente, Fase::Demolir, nivel, 1),
                    Extra::MesmaSala => (ambiente, Fase::Existente, nivel, 1),
                    Extra::Empate => (ambiente, Fase::Existente, nivel, 2),
                    Extra::OutroAndar => {
                        let piso = tx.inserir(Nivel {
                            nome: "Piso 2".into(),
                            elevacao: 2700.0,
                            pe_direito: 2700.0,
                            ordem: 1,
                            etiquetas: Vec::new(),
                        });
                        (ambiente, Fase::Existente, piso, 1)
                    }
                };
                // 7 mm acima da parede de baixo: a face de dentro fica em y = 82, 5 mm da costa
                // (que vai a 87 no mouse), contra 12 mm da parede da sala. Sem o filtro, esta vence
                // por distância, sem depender da ordem dos Ids.
                for _ in 0..quantas {
                    extras.push(tx.inserir(parede(amb, andar, (0.0, 7.0), (4000.0, 7.0), fase)));
                }
            }
            let sul = tx.inserir(parede(
                ambiente,
                nivel,
                (0.0, 0.0),
                (4000.0, 0.0),
                Fase::Existente,
            ));
            tx.inserir(parede(
                ambiente,
                nivel,
                (4000.0, 0.0),
                (4000.0, 3000.0),
                Fase::Existente,
            ));
            tx.inserir(parede(
                ambiente,
                nivel,
                (4000.0, 3000.0),
                (0.0, 3000.0),
                Fase::Existente,
            ));
            let oeste = tx.inserir(parede(
                ambiente,
                nivel,
                (0.0, 3000.0),
                (0.0, 0.0),
                Fase::Existente,
            ));
            tx.inserir(modelo::Comodo {
                nome: "Sala".into(),
                nivel,
                ambiente: Some(ambiente),
                contorno: vec![
                    PontoPlanta::novo(0.0, 0.0),
                    PontoPlanta::novo(4000.0, 0.0),
                    PontoPlanta::novo(4000.0, 3000.0),
                    PontoPlanta::novo(0.0, 3000.0),
                ],
                pe_direito: None,
                etiquetas: Vec::new(),
                medidas_travadas: Vec::new(),
            });
            Ok((((ambiente, sul, oeste), extras), nivel))
        })
        .unwrap();
    let mut s = Sessao::com_projeto(projeto);
    s.planta_com(|p, _| p.definir_tamanho(1000.0, 700.0));
    // O térreo é o que a transação criou; o piso de cima (Extra::OutroAndar) não entra na planta.
    let nivel = nivel_terreo;
    s.planta_com(|p, m| {
        p.escolher_vista(m, OpcaoDeVista::Planta, None).unwrap();
        p.mostrar(QueMostrar::Planta(Escopo::Nivel(Some(nivel))));
    });
    let m = s
        .inserir_movel_de_partida(&pedido(partida, ambiente), &catalogo())
        .unwrap();
    if matches!(partida, PontoDePartida::Balcao) {
        let e = s
            .encaixes_no_canto(m)
            .into_iter()
            .find(|e| e.parede_do_fundo == sul && e.parede_do_lado == oeste)
            .expect("o canto da origem");
        s.encaixar_no_canto(m, e.parede_do_fundo, e.parede_do_lado)
            .expect("encaixa no canto");
    }
    s.selecionar_objeto_a_definir(IdQualquer::de(m))
        .expect("seleciona o móvel");
    sem_capturas(&mut s);
    Cena {
        s,
        ambiente,
        sul,
        oeste,
        extras,
        balcao: m,
    }
}

fn cena() -> Cena {
    cena_com(None, PontoDePartida::Balcao)
}

/// Desliga a captura e o ortogonal e o polar: o clique tem de cair no ponto que o teste pediu.
fn sem_capturas(s: &mut Sessao) {
    s.planta_com(|p, m| {
        for modo in [
            ModoAlternavel::Captura,
            ModoAlternavel::Ortogonal,
            ModoAlternavel::Polar,
        ] {
            if p.modo_ligado(modo) {
                let tecla = match modo {
                    ModoAlternavel::Captura => TeclaDeComando::F3,
                    ModoAlternavel::Ortogonal => TeclaDeComando::F8,
                    _ => TeclaDeComando::F10,
                };
                p.tecla(m, tecla);
            }
        }
    });
    s.planta_com(|p, _| {
        assert!(!p.modo_ligado(ModoAlternavel::Captura), "captura desligada");
        assert!(
            !p.modo_ligado(ModoAlternavel::Ortogonal),
            "ortogonal desligado"
        );
        assert!(!p.modo_ligado(ModoAlternavel::Polar), "polar desligado");
    });
}

fn linhas(s: &mut Sessao, textos: &[&str]) {
    s.planta_com(|p, m| {
        for t in textos {
            p.linha_enter(m, t);
        }
    });
}

fn clicar(s: &mut Sessao, x: f64, y: f64) {
    s.planta_com(|p, m| p.clicar_em(m, Ponto2D::novo(x, y), Modificadores::NENHUM));
}

/// `M` com o mouse: o primeiro clique é a base e o segundo, o destino (mm).
fn mover_com_o_mouse(s: &mut Sessao, de: (f64, f64), ate: (f64, f64)) {
    linhas(s, &["M"]);
    clicar(s, de.0, de.1);
    clicar(s, ate.0, ate.1);
}

fn desfazer(s: &mut Sessao) {
    s.planta_com(|p, m| {
        p.tecla(m, TeclaDeComando::CtrlZ);
    });
}

fn mensagens(s: &Sessao) -> String {
    s.planta()
        .linha_de_comando()
        .linhas()
        .iter()
        .map(|l| l.texto.as_str())
        .collect::<Vec<_>>()
        .join(" | ")
}

/// A caixa de cada chapa do móvel no mundo: ((xmin, xmax), (ymin, ymax)), em mm. A caixa de cada
/// chapa sai no sistema do móvel; os oito cantos vão para o mundo pela posição do móvel.
fn caixas_de_cada_chapa(s: &Sessao, m: Id<Movel>) -> Vec<((f64, f64), (f64, f64))> {
    let t = s.projeto().moveis().obter(m).expect("o móvel").posicao;
    let r = t.rotacao;
    s.projeto()
        .chapas_do_movel(m)
        .map(|(_, c)| {
            let b = caixa_envolvente(c).expect("a caixa da chapa");
            let (lo, hi) = (
                [b.min[0].mm(), b.min[1].mm(), b.min[2].mm()],
                [b.max[0].mm(), b.max[1].mm(), b.max[2].mm()],
            );
            let mut x = (f64::INFINITY, f64::NEG_INFINITY);
            let mut y = (f64::INFINITY, f64::NEG_INFINITY);
            for ix in 0..2 {
                for iy in 0..2 {
                    for iz in 0..2 {
                        let p = [
                            if ix == 0 { lo[0] } else { hi[0] },
                            if iy == 0 { lo[1] } else { hi[1] },
                            if iz == 0 { lo[2] } else { hi[2] },
                        ];
                        let w = [
                            r[0][0] * p[0] + r[0][1] * p[1] + r[0][2] * p[2] + t.translacao[0],
                            r[1][0] * p[0] + r[1][1] * p[1] + r[1][2] * p[2] + t.translacao[1],
                        ];
                        x = (x.0.min(w[0]), x.1.max(w[0]));
                        y = (y.0.min(w[1]), y.1.max(w[1]));
                    }
                }
            }
            (x, y)
        })
        .collect()
}

/// A caixa de todas as chapas do móvel no mundo: ((xmin, xmax), (ymin, ymax)), em mm.
fn caixa_do_movel(s: &Sessao, m: Id<Movel>) -> ((f64, f64), (f64, f64)) {
    let mut x = (f64::INFINITY, f64::NEG_INFINITY);
    let mut y = (f64::INFINITY, f64::NEG_INFINITY);
    for (cx, cy) in caixas_de_cada_chapa(s, m) {
        x = (x.0.min(cx.0), x.1.max(cx.1));
        y = (y.0.min(cy.0), y.1.max(cy.1));
    }
    (x, y)
}

/// A posição (translação) do móvel no mundo.
fn translacao(s: &Sessao, m: Id<Movel>) -> [f64; 3] {
    s.projeto()
        .moveis()
        .obter(m)
        .expect("o móvel")
        .posicao
        .translacao
}

/// A parede a que o móvel está encostado (`None` se não está).
fn vinculo(s: &Sessao, m: Id<Movel>) -> Option<Id<Parede>> {
    s.projeto().moveis().obter(m).expect("o móvel").encostado_em
}

/// Gira o móvel em torno de Z (graus), por transação; a translação fica igual.
fn girar(s: &mut Sessao, m: Id<Movel>, graus: f64) {
    s.aplicar_no_projeto(|pr| {
        pr.transacao("gira o móvel", |tx| {
            tx.alterar(m, |mv: &mut Movel| {
                let t = mv.posicao.translacao;
                mv.posicao = Transformacao::rotacao_z(graus);
                mv.posicao.translacao = t;
            })
        })
    })
    .expect("o móvel gira");
}

// ------------------------------------------------------------------------------------ cola

/// 1. Com o mouse, o balcão anda 500 em X e 12 em Y, e cola na parede de baixo: a costa volta a
///    y = 75 e o vínculo fica na parede de baixo.
#[test]
fn com_o_mouse_o_balcao_cola_na_parede_perto() {
    let mut c = cena();
    let ((x0, _), (y0, _)) = caixa_do_movel(&c.s, c.balcao);
    assert!(perto(y0, 75.0), "encaixado: costas em y = 75 ({y0})");
    assert_eq!(vinculo(&c.s, c.balcao), Some(c.sul));

    mover_com_o_mouse(&mut c.s, (100.0, 100.0), (600.0, 112.0));
    let ((x1, _), (y1, _)) = caixa_do_movel(&c.s, c.balcao);
    assert!(perto(x1, x0 + 500.0), "X {x1} devia ser {x0} mais 500");
    assert!(perto(y1, 75.0), "a costa cola em y = 75 ({y1})");
    assert_eq!(vinculo(&c.s, c.balcao), Some(c.sul));
}

/// 2. Digitado `@500,12`: o balcão anda 500 e 12, a costa fica em y = 87 e o vínculo cai.
#[test]
fn digitado_nao_cola_mesmo_com_a_parede_a_12_mm() {
    let mut c = cena();
    let ((x0, _), (_, _)) = caixa_do_movel(&c.s, c.balcao);
    linhas(&mut c.s, &["M", "0,0", "@500,12"]);
    let ((x1, _), (y1, _)) = caixa_do_movel(&c.s, c.balcao);
    assert!(perto(x1, x0 + 500.0), "X {x1}: {}", mensagens(&c.s));
    assert!(perto(y1, 87.0), "digitado não cola: costa em y = 87 ({y1})");
    assert_eq!(vinculo(&c.s, c.balcao), None, "{}", mensagens(&c.s));
}

/// 3. Um Ctrl+Z depois do M com o mouse volta a posição e o vínculo.
#[test]
fn desfazer_volta_posicao_e_vinculo() {
    let mut c = cena();
    let antes = caixa_do_movel(&c.s, c.balcao);
    let t_antes = translacao(&c.s, c.balcao);
    mover_com_o_mouse(&mut c.s, (100.0, 100.0), (600.0, 112.0));
    desfazer(&mut c.s);
    assert_eq!(caixa_do_movel(&c.s, c.balcao), antes);
    assert_eq!(translacao(&c.s, c.balcao), t_antes);
    assert_eq!(vinculo(&c.s, c.balcao), Some(c.sul));
}

/// 4. Com o mouse, 20 mm de afastamento cola; 21 mm solta (o limite é ALCANCE_DA_COLA_MM).
#[test]
fn mouse_a_20_mm_cola_e_a_21_solta() {
    let mut c = cena();
    mover_com_o_mouse(&mut c.s, (100.0, 100.0), (600.0, 120.0));
    let ((_, _), (y1, _)) = caixa_do_movel(&c.s, c.balcao);
    assert!(perto(y1, 75.0), "20 mm cola ({y1})");
    assert_eq!(vinculo(&c.s, c.balcao), Some(c.sul));

    let mut c = cena();
    mover_com_o_mouse(&mut c.s, (100.0, 100.0), (600.0, 121.0));
    let ((_, _), (y2, _)) = caixa_do_movel(&c.s, c.balcao);
    assert!(perto(y2, 96.0), "21 mm solta: costa em 96 ({y2})");
    assert_eq!(vinculo(&c.s, c.balcao), None);
}

/// 5. `Enter` no segundo ponto vale o primeiro: o primeiro clique é (500, 12), pelo mouse; o
///    `Enter` usa esse ponto como deslocamento e cola.
#[test]
fn enter_com_o_primeiro_ponto_pelo_mouse_cola() {
    let mut c = cena();
    let ((x0, _), _) = caixa_do_movel(&c.s, c.balcao);
    linhas(&mut c.s, &["M"]);
    clicar(&mut c.s, 500.0, 12.0);
    linhas(&mut c.s, &[""]);
    let ((x1, _), (y1, _)) = caixa_do_movel(&c.s, c.balcao);
    assert!(perto(x1, x0 + 500.0), "X {x1}: {}", mensagens(&c.s));
    assert!(perto(y1, 75.0), "o Enter com o mouse cola ({y1})");
    assert_eq!(vinculo(&c.s, c.balcao), Some(c.sul));
}

/// Sinal negativo: o móvel está 8 mm para dentro da parede (costa em y = 67). O mouse o devolve à
/// face (y = 75), e o vínculo fica.
#[test]
fn movel_8_mm_dentro_da_parede_volta_a_face_pelo_mouse() {
    let mut c = cena();
    c.s.aplicar_no_projeto(|pr| {
        pr.transacao("entra na parede", |tx| {
            tx.alterar(c.balcao, |mv: &mut Movel| mv.posicao.translacao[1] -= 8.0)
        })
    })
    .expect("o móvel anda para dentro");
    let ((_, _), (y0, _)) = caixa_do_movel(&c.s, c.balcao);
    assert!(perto(y0, 67.0), "costa em 67 antes do M ({y0})");
    let ((x0, _), _) = caixa_do_movel(&c.s, c.balcao);
    mover_com_o_mouse(&mut c.s, (100.0, 100.0), (600.0, 100.0));
    let ((x1, _), _) = caixa_do_movel(&c.s, c.balcao);
    assert!(perto(x1, x0 + 500.0), "anda 500 em X ({x1})");
    let ((_, _), (y1, _)) = caixa_do_movel(&c.s, c.balcao);
    assert!(perto(y1, 75.0), "volta à face em 75 ({y1})");
    assert_eq!(vinculo(&c.s, c.balcao), Some(c.sul));
}

// ---------------------------------------------------------------------- o que não vale

/// Parede de outro ambiente, na mesma linha e no mesmo lugar: não vale; o vínculo é a da sala.
#[test]
fn parede_de_outro_ambiente_nao_vale() {
    let mut c = cena_com(Some(Extra::OutroAmbiente), PontoDePartida::Balcao);
    let ((x0, _), _) = caixa_do_movel(&c.s, c.balcao);
    mover_com_o_mouse(&mut c.s, (100.0, 100.0), (600.0, 112.0));
    let ((x1, _), (y1, _)) = caixa_do_movel(&c.s, c.balcao);
    assert!(perto(x1, x0 + 500.0), "X {x1}: {}", mensagens(&c.s));
    assert!(perto(y1, 75.0), "y {y1}");
    assert_eq!(vinculo(&c.s, c.balcao), Some(c.sul), "{}", mensagens(&c.s));
}

/// Parede a demolir, na mesma linha e no mesmo lugar: não vale.
#[test]
fn parede_a_demolir_nao_vale() {
    let mut c = cena_com(Some(Extra::Demolir), PontoDePartida::Balcao);
    mover_com_o_mouse(&mut c.s, (100.0, 100.0), (600.0, 112.0));
    assert_eq!(vinculo(&c.s, c.balcao), Some(c.sul), "{}", mensagens(&c.s));
    let _ = c.ambiente;
}

/// Costas fora do comprimento da parede: o balcão sai de x = 0 a 4000 e não encosta na parede de
/// baixo (a costa fica de x = -3725 a -2925).
#[test]
fn costas_fora_do_comprimento_da_parede_nao_encosta() {
    let mut c = cena();
    mover_com_o_mouse(&mut c.s, (1000.0, 100.0), (-2800.0, 100.0));
    assert_eq!(vinculo(&c.s, c.balcao), None, "{}", mensagens(&c.s));
}

// ------------------------------------------------------------------- o que não muda

/// Altura do aéreo: o móvel suspenso anda em X e Y e a altura (z) fica igual.
#[test]
fn altura_do_aereo_fica_igual() {
    let mut c = cena_com(None, PontoDePartida::Aereo);
    let z0 = translacao(&c.s, c.balcao)[2];
    mover_com_o_mouse(&mut c.s, (100.0, 100.0), (600.0, 112.0));
    assert_eq!(translacao(&c.s, c.balcao)[2], z0, "z intacto");
}

/// As chapas do móvel são as mesmas (medidas) antes e depois de andar.
#[test]
fn chapas_do_movel_iguais_antes_e_depois() {
    let mut c = cena();
    let medidas = |s: &Sessao| -> Vec<[f64; 3]> {
        s.projeto()
            .chapas_do_movel(c.balcao)
            .map(|(_, ch)| {
                let b = caixa_envolvente(ch).expect("a caixa");
                [
                    b.max[0].mm() - b.min[0].mm(),
                    b.max[1].mm() - b.min[1].mm(),
                    b.max[2].mm() - b.min[2].mm(),
                ]
            })
            .collect()
    };
    let antes = medidas(&c.s);
    mover_com_o_mouse(&mut c.s, (100.0, 100.0), (600.0, 112.0));
    let depois = medidas(&c.s);
    assert_eq!(antes.len(), depois.len());
    for (a, d) in antes.iter().zip(&depois) {
        for k in 0..3 {
            assert!(perto(a[k], d[k]), "medida {k}: {} != {}", a[k], d[k]);
        }
    }
}

/// Projeto só para leitura: recusa com a mensagem e nada muda.
#[test]
fn somente_leitura_recusa_e_nada_muda() {
    let mut c = cena();
    let t = translacao(&c.s, c.balcao);
    c.s.definir_somente_leitura(true);
    mover_com_o_mouse(&mut c.s, (100.0, 100.0), (600.0, 112.0));
    assert_eq!(translacao(&c.s, c.balcao), t, "{}", mensagens(&c.s));
    assert!(
        mensagens(&c.s).contains("O projeto está aberto somente para leitura."),
        "{}",
        mensagens(&c.s)
    );
}

// ------------------------------------------------- duas paredes e o piso de cima

/// 1. Duas paredes servindo: a de 5 mm (face em y = 82) vence a de 12 mm (face em y = 75). Com o
///    mouse, o balcão cola na de 5: a costa vai a 82 e o vínculo é essa parede.
#[test]
fn entre_duas_paredes_vale_a_de_5_mm() {
    let mut c = cena_com(Some(Extra::MesmaSala), PontoDePartida::Balcao);
    let de_5_mm = c.extras[0];
    mover_com_o_mouse(&mut c.s, (100.0, 100.0), (600.0, 112.0));
    let ((_, _), (y1, _)) = caixa_do_movel(&c.s, c.balcao);
    assert!(
        perto(y1, 82.0),
        "cola na de 5 mm: costa em 82 ({y1}): {}",
        mensagens(&c.s)
    );
    assert_eq!(
        vinculo(&c.s, c.balcao),
        Some(de_5_mm),
        "{}",
        mensagens(&c.s)
    );
}

/// 1b. Empate exato: duas paredes iguais na mesma linha (face em y = 82). Vale a de menor Id.
#[test]
fn empate_exato_vale_a_de_menor_id() {
    let mut c = cena_com(Some(Extra::Empate), PontoDePartida::Balcao);
    // Os Ids são sorteados (não crescem com a ordem de criação): o esperado é o menor deles.
    let menor = *c.extras.iter().min().expect("duas paredes");
    let maior = *c.extras.iter().max().expect("duas paredes");
    assert_ne!(menor, maior, "dois Ids diferentes");
    mover_com_o_mouse(&mut c.s, (100.0, 100.0), (600.0, 112.0));
    let ((_, _), (y1, _)) = caixa_do_movel(&c.s, c.balcao);
    assert!(perto(y1, 82.0), "costa em 82 ({y1}): {}", mensagens(&c.s));
    assert_eq!(vinculo(&c.s, c.balcao), Some(menor), "{}", mensagens(&c.s));
}

/// 2. Parede no mesmo lugar, no piso de cima, mais perto (face em y = 82): não vale. O balcão cola
///    na de baixo, a 12 mm, e a costa volta a y = 75.
#[test]
fn parede_do_andar_de_cima_nao_vale() {
    let mut c = cena_com(Some(Extra::OutroAndar), PontoDePartida::Balcao);
    let ((x0, _), _) = caixa_do_movel(&c.s, c.balcao);
    mover_com_o_mouse(&mut c.s, (100.0, 100.0), (600.0, 112.0));
    let ((x1, _), (y1, _)) = caixa_do_movel(&c.s, c.balcao);
    assert!(perto(x1, x0 + 500.0), "X {x1}: {}", mensagens(&c.s));
    assert!(perto(y1, 75.0), "cola na de baixo: costa em 75 ({y1})");
    assert_eq!(vinculo(&c.s, c.balcao), Some(c.sul), "{}", mensagens(&c.s));
}

/// 3. Girado 90 graus (anti-horário, o sentido de `rotacao_z`), com a parede do lado a 12 mm: cola
///    nela, e a caixa volta a x = 75. Medido antes: com -90, a mesma posição não cola.
#[test]
fn girado_90_graus_cola_na_parede_do_lado() {
    let mut c = cena();
    girar(&mut c.s, c.balcao, 90.0);
    // Girado em torno da origem, a caixa sai do canto: leva também em Y, para dentro do trecho da
    // parede do oeste (y de 0 a 3000). Depois do movimento, a caixa começa em y = 75.
    let ((x0, _), (y0, _)) = caixa_do_movel(&c.s, c.balcao);
    mover_com_o_mouse(
        &mut c.s,
        (100.0, 100.0),
        (100.0 + 87.0 - x0, 100.0 + 75.0 - y0),
    );
    let ((x1, _), _) = caixa_do_movel(&c.s, c.balcao);
    assert!(
        perto(x1, 75.0),
        "cola na face do oeste em x = 75 ({x1}): {}",
        mensagens(&c.s)
    );
    assert_eq!(
        vinculo(&c.s, c.balcao),
        Some(c.oeste),
        "{}",
        mensagens(&c.s)
    );
}

/// 3b. Girado 0,6 grau não cola na parede de baixo, a 12 mm: a tolerância de paralelismo é 0,5 grau.
#[test]
fn girado_06_grau_nao_cola_na_parede_de_baixo() {
    let mut c = cena();
    girar(&mut c.s, c.balcao, 0.6);
    let ((_, _), (y0, _)) = caixa_do_movel(&c.s, c.balcao);
    mover_com_o_mouse(&mut c.s, (100.0, 100.0), (100.0, 100.0 + 87.0 - y0));
    assert_eq!(vinculo(&c.s, c.balcao), None, "{}", mensagens(&c.s));
}

/// 4. Balcão em L: todas as chapas andam 500 em X e nada em Y (digitado, então não cola).
#[test]
fn balcao_em_l_anda_inteiro() {
    let mut c = cena_com(None, PontoDePartida::BalcaoEmL);
    let antes = caixas_de_cada_chapa(&c.s, c.balcao);
    assert!(antes.len() > 1, "um L tem mais de uma chapa");
    linhas(&mut c.s, &["M", "0,0", "@500,0"]);
    let depois = caixas_de_cada_chapa(&c.s, c.balcao);
    assert_eq!(antes.len(), depois.len(), "{}", mensagens(&c.s));
    for (a, d) in antes.iter().zip(&depois) {
        assert!(perto(d.0.0, a.0.0 + 500.0), "xmin {:?} -> {:?}", a, d);
        assert!(perto(d.0.1, a.0.1 + 500.0), "xmax {:?} -> {:?}", a, d);
        assert!(perto(d.1.0, a.1.0), "ymin {:?} -> {:?}", a, d);
        assert!(perto(d.1.1, a.1.1), "ymax {:?} -> {:?}", a, d);
    }
}

/// 5. Um segundo balcão encostado ao lado do primeiro: o primeiro anda e o vizinho não.
#[test]
fn vizinho_encostado_ao_lado_nao_anda() {
    let mut c = cena();
    let ((_, xmax1), (ymin1, _)) = caixa_do_movel(&c.s, c.balcao);
    let vizinho =
        c.s.inserir_movel_de_partida(&pedido(PontoDePartida::Balcao, c.ambiente), &catalogo())
            .expect("o vizinho");
    let ((xmin2, _), (ymin2, _)) = caixa_do_movel(&c.s, vizinho);
    // Encosta o vizinho no lado direito do primeiro, na mesma linha de costas.
    let (dx, dy) = (xmax1 - xmin2, ymin1 - ymin2);
    c.s.aplicar_no_projeto(|pr| {
        pr.transacao("encosta o vizinho", |tx| {
            tx.alterar(vizinho, |mv: &mut Movel| {
                mv.posicao.translacao[0] += dx;
                mv.posicao.translacao[1] += dy;
            })
        })
    })
    .expect("encosta o vizinho");
    c.s.selecionar_objeto_a_definir(IdQualquer::de(c.balcao))
        .expect("seleciona o primeiro");
    let antes = translacao(&c.s, vizinho);
    linhas(&mut c.s, &["M", "0,0", "@500,0"]);
    assert_eq!(translacao(&c.s, vizinho), antes, "{}", mensagens(&c.s));
}

/// 6. Parede de baixo e balcão selecionados juntos: `M`, `0,0`, `@0,-300` anda o móvel 300 uma vez
///    (a translação em Y cai 300, não 600) e o vínculo fica; a parede anda junto.
#[test]
fn parede_e_movel_juntos_andam_uma_vez_e_mantem_o_vinculo() {
    let mut c = cena();
    let sul = c.sul;
    let antes = translacao(&c.s, c.balcao);
    c.s.planta_com(|_, m| {
        if let Some(sel) = m.selecao_do_modelo.as_deref_mut() {
            sel.combinar([Item::Parede(sul)], ModoSelecao::Somar);
        }
    });
    linhas(&mut c.s, &["M", "0,0", "@0,-300"]);
    let depois = translacao(&c.s, c.balcao);
    assert!(
        perto(depois[1], antes[1] - 300.0),
        "anda 300 uma vez: {} -> {}",
        antes[1],
        depois[1]
    );
    assert!(
        perto(depois[0], antes[0]),
        "X não muda: {} -> {}",
        antes[0],
        depois[0]
    );
    assert_eq!(vinculo(&c.s, c.balcao), Some(c.sul), "{}", mensagens(&c.s));
    let y_parede =
        c.s.projeto()
            .paredes()
            .obter(sul)
            .expect("a parede")
            .inicio
            .y;
    assert!(perto(y_parede, -300.0), "a parede anda junto: y {y_parede}");
}

/// 8. Distância direta: base `0,0`, cursor à direita (+X), digitar `500`. Com as costas a 12 mm da
///    parede de baixo, o balcão anda 500 em X, a costa fica em y = 87 e não cola (é digitado).
#[test]
fn distancia_direta_digitada_nao_cola() {
    let mut c = cena();
    linhas(&mut c.s, &["M", "0,0", "@0,12"]);
    let ((x0, _), (y0, _)) = caixa_do_movel(&c.s, c.balcao);
    assert!(perto(y0, 87.0), "costa em 87 antes ({y0})");
    linhas(&mut c.s, &["M", "0,0"]);
    c.s.planta_com(|p, m| {
        let cursor = p.visao().para_tela(Ponto2D::novo(600.0, 0.0));
        p.mover_mouse(m, cursor, Modificadores::NENHUM);
    });
    linhas(&mut c.s, &["500"]);
    let ((x1, _), (y1, _)) = caixa_do_movel(&c.s, c.balcao);
    assert!(perto(x1, x0 + 500.0), "X {x1}: {}", mensagens(&c.s));
    assert!(perto(y1, 87.0), "não cola: costa em 87 ({y1})");
    assert_eq!(vinculo(&c.s, c.balcao), None, "{}", mensagens(&c.s));
}

/// Seleciona o móvel e confere que ficou selecionado (senão o `M` do teste não faz nada).
fn selecionar(s: &mut Sessao, m: Id<Movel>) {
    s.selecionar_objeto_a_definir(IdQualquer::de(m))
        .expect("seleciona o móvel");
    assert!(s.selecao().contem(Item::Movel(m)), "o móvel selecionado");
}

/// Conta os passos de desfazer e refaz todos, para deixar o histórico como estava.
fn passos_no_historico(s: &mut Sessao) -> usize {
    let mut n = 0;
    while s.desfazer().is_some() {
        n += 1;
    }
    for _ in 0..n {
        let _ = s.refazer();
    }
    n
}

/// 9. `M` sem mudança (distância zero, digitada ou pelo mouse) não gera passo de desfazer, e a
///    translação fica igual. Um `M` que muda gera um passo (controle, para o contador não ser vazio).
#[test]
fn movimento_sem_mudanca_nao_gera_passo_de_desfazer() {
    let mut c = cena();
    let t0 = translacao(&c.s, c.balcao);
    let antes = passos_no_historico(&mut c.s);
    // Contar passos desfaz e refaz, e isso tira a seleção: o móvel volta a ser o selecionado.
    selecionar(&mut c.s, c.balcao);
    linhas(&mut c.s, &["M", "0,0", "@0,0"]);
    mover_com_o_mouse(&mut c.s, (100.0, 100.0), (100.0, 100.0));
    assert_eq!(translacao(&c.s, c.balcao), t0, "{}", mensagens(&c.s));
    assert_eq!(passos_no_historico(&mut c.s), antes, "{}", mensagens(&c.s));
}

/// Controle da 9: um `M` que muda a posição gera exatamente um passo a mais.
#[test]
fn movimento_que_muda_gera_um_passo() {
    let mut c = cena();
    let antes = passos_no_historico(&mut c.s);
    selecionar(&mut c.s, c.balcao);
    mover_com_o_mouse(&mut c.s, (100.0, 100.0), (600.0, 112.0));
    assert_eq!(
        passos_no_historico(&mut c.s),
        antes + 1,
        "{}",
        mensagens(&c.s)
    );
}

/// 7. Móvel e uma porta de outra parede (a de cima, y = 3000) selecionados juntos: `M`, `0,0`,
///    `@500,0` anda o móvel 500 em X e a porta anda ao longo da sua parede (a posição dela muda 500).
#[test]
fn movel_e_porta_de_outra_parede_andam_juntos() {
    let mut c = cena();
    let norte =
        c.s.projeto()
            .paredes()
            .iter()
            .find(|(_, w)| w.inicio.y == 3000.0 && w.fim.y == 3000.0)
            .map(|(id, _)| id)
            .expect("a parede de cima");
    let porta =
        c.s.aplicar_no_projeto(|pr| {
            pr.transacao("porta na parede de cima", |tx| {
                Ok(tx.inserir(Abertura {
                    parede: norte,
                    tipo: TipoAbertura::Porta,
                    posicao: 1000.0,
                    largura: 800.0,
                    altura: 2100.0,
                    peitoril: 0.0,
                    sentido: None,
                    detalhe: None,
                    fase: Fase::Existente,
                    etiquetas: Vec::new(),
                }))
            })
        })
        .expect("a porta");
    let posicao_antes =
        c.s.projeto()
            .aberturas()
            .obter(porta)
            .expect("a porta")
            .posicao;
    let x_antes = translacao(&c.s, c.balcao)[0];
    c.s.planta_com(|_, m| {
        if let Some(sel) = m.selecao_do_modelo.as_deref_mut() {
            sel.combinar([Item::Abertura(porta)], ModoSelecao::Somar);
        }
    });
    linhas(&mut c.s, &["M", "0,0", "@500,0"]);
    assert!(
        perto(translacao(&c.s, c.balcao)[0], x_antes + 500.0),
        "{}",
        mensagens(&c.s)
    );
    let posicao_depois =
        c.s.projeto()
            .aberturas()
            .obter(porta)
            .expect("a porta")
            .posicao;
    assert!(
        perto((posicao_depois - posicao_antes).abs(), 500.0),
        "a porta anda 500 ao longo da parede: {posicao_antes} -> {posicao_depois}"
    );
}
