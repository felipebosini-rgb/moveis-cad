//! Ajudantes dos testes de móvel na planta (`M`, `S`, o encosto e a caixa do móvel), compartilhados
//! por `planta_mover_movel.rs` e `planta_parede_leva_movel.rs`. Cada arquivo usa um pedaço, por isso
//! o `dead_code` fica permitido aqui.

#![allow(dead_code)]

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
pub const TOL: f64 = 0.01;

pub fn perto(a: f64, b: f64) -> bool {
    (a - b).abs() <= TOL
}

pub fn chapa(codigo: &str, nome: &str, espessura_mm: i32, veio: bool) -> Material {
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

pub fn fita(codigo: &str) -> Material {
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

pub fn item(codigo: &str, regra: RegraFuracao) -> ItemFerragem {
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

pub fn catalogo() -> CatalogoDaEmpresa {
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

pub fn pedido(partida: PontoDePartida, ambiente: Id<Ambiente>) -> PedidoDeInsercao {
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

pub fn parede(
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
pub enum Extra {
    OutroAmbiente,
    Demolir,
    MesmaSala,
    Empate,
    OutroAndar,
}

pub struct Cena {
    pub s: Sessao,
    pub ambiente: Id<Ambiente>,
    pub sul: Id<Parede>,
    pub oeste: Id<Parede>,
    /// As paredes extras, na ordem em que foram postas (o Id não segue essa ordem).
    pub extras: Vec<Id<Parede>>,
    pub balcao: Id<Movel>,
}

/// A sala com o balcão encaixado no canto da origem (parede de baixo `sul` e da esquerda `oeste`),
/// já selecionado. `partida` escolhe o móvel (balcão ou aéreo).
pub fn cena_com(extra: Option<Extra>, partida: PontoDePartida) -> Cena {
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

pub fn cena() -> Cena {
    cena_com(None, PontoDePartida::Balcao)
}

/// Desliga a captura e o ortogonal e o polar: o clique tem de cair no ponto que o teste pediu.
pub fn sem_capturas(s: &mut Sessao) {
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

pub fn linhas(s: &mut Sessao, textos: &[&str]) {
    s.planta_com(|p, m| {
        for t in textos {
            p.linha_enter(m, t);
        }
    });
}

pub fn clicar(s: &mut Sessao, x: f64, y: f64) {
    s.planta_com(|p, m| p.clicar_em(m, Ponto2D::novo(x, y), Modificadores::NENHUM));
}

/// `M` com o mouse: o primeiro clique é a base e o segundo, o destino (mm).
pub fn mover_com_o_mouse(s: &mut Sessao, de: (f64, f64), ate: (f64, f64)) {
    linhas(s, &["M"]);
    clicar(s, de.0, de.1);
    clicar(s, ate.0, ate.1);
}

pub fn desfazer(s: &mut Sessao) {
    s.planta_com(|p, m| {
        p.tecla(m, TeclaDeComando::CtrlZ);
    });
}

pub fn mensagens(s: &Sessao) -> String {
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
pub fn caixas_de_cada_chapa(s: &Sessao, m: Id<Movel>) -> Vec<((f64, f64), (f64, f64))> {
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
pub fn caixa_do_movel(s: &Sessao, m: Id<Movel>) -> ((f64, f64), (f64, f64)) {
    let mut x = (f64::INFINITY, f64::NEG_INFINITY);
    let mut y = (f64::INFINITY, f64::NEG_INFINITY);
    for (cx, cy) in caixas_de_cada_chapa(s, m) {
        x = (x.0.min(cx.0), x.1.max(cx.1));
        y = (y.0.min(cy.0), y.1.max(cy.1));
    }
    (x, y)
}

/// A posição (translação) do móvel no mundo.
pub fn translacao(s: &Sessao, m: Id<Movel>) -> [f64; 3] {
    s.projeto()
        .moveis()
        .obter(m)
        .expect("o móvel")
        .posicao
        .translacao
}

/// A parede a que o móvel está encostado (`None` se não está).
pub fn vinculo(s: &Sessao, m: Id<Movel>) -> Option<Id<Parede>> {
    s.projeto().moveis().obter(m).expect("o móvel").encostado_em
}

/// Gira o móvel em torno de Z (graus), por transação; a translação fica igual.
pub fn girar(s: &mut Sessao, m: Id<Movel>, graus: f64) {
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
