//! Revisão da parte sem tela (B3a-c): marcar não refaz a cena, travar, mover e tirar sim, desmarcar
//! tira o item da ponte e o desfazer volta exato, e o realce não sai acima de 50 000 triângulos. Os
//! GLB são montados aqui, com dados inventados, em milímetros. Os ajudantes são os de
//! `blocos_do_arquiteto_escolha.rs`, copiados.

use std::collections::BTreeSet;
use std::time::{Duration, Instant};

use catalogo::CatalogoDaEmpresa;
use editor::blocos_do_arquiteto::{FiltroDosBlocos, GeometriaDosBlocos, linhas};
use editor::sessao::TirarDoArquiteto;
use editor::sessao::blocos_do_arquiteto::SituacaoDosBlocos;
use editor::{
    COR_DO_BLOCO_MARCADO, DadosDaRemessa, Item, Modificadores, PedidoDeInsercao, PontoDePartida,
    Sessao,
};
use importador::Opcoes;
use importador::candidatas::Triangulo;
use importador::cena::{CenaBruta, Eixo, Formato, Malha, NoBruto, montar};
use importador::escrita_glb::escrever_glb;
use importador::recursos::SemRecursos;
use modelo::{
    AlvoDaJustificativa, BlocoDoArquiteto, Id, IndiceDeBlocos, ItemDaPonte, JustificativaDaPonte,
    Material, Medida, ObjetoMalha, PontoPlanta, RefBloco, Remessa, TipoDeDiferenca, TipoMaterial,
    Transformacao,
};
use vista3d::{Linha3d, ReferenciaObjeto};

type Mat = [f64; 16];

const IDENTIDADE: Mat = [
    1.0, 0.0, 0.0, 0.0, //
    0.0, 1.0, 0.0, 0.0, //
    0.0, 0.0, 1.0, 0.0, //
    0.0, 0.0, 0.0, 1.0,
];

/// Translação (mm), sem giro.
fn em(x: f64, y: f64, z: f64) -> Mat {
    let mut m = IDENTIDADE;
    m[12] = x;
    m[13] = y;
    m[14] = z;
    m
}

/// Uma caixa de `dx` x `dy` x `dz` mm, com um canto na origem.
fn caixa(dx: f64, dy: f64, dz: f64) -> Vec<Triangulo> {
    let v = [
        [0.0, 0.0, 0.0],
        [dx, 0.0, 0.0],
        [dx, dy, 0.0],
        [0.0, dy, 0.0],
        [0.0, 0.0, dz],
        [dx, 0.0, dz],
        [dx, dy, dz],
        [0.0, dy, dz],
    ];
    let faces = [
        [0, 1, 2],
        [0, 2, 3],
        [4, 6, 5],
        [4, 7, 6],
        [0, 4, 5],
        [0, 5, 1],
        [1, 5, 6],
        [1, 6, 2],
        [2, 6, 7],
        [2, 7, 3],
        [3, 7, 4],
        [3, 4, 0],
    ];
    faces
        .iter()
        .map(|f| Triangulo {
            posicoes: [v[f[0]], v[f[1]], v[f[2]]],
            uvs: None,
            material: None,
            uv_para_veio: true,
        })
        .collect()
}

fn no(nome: Option<&str>, filhos: Vec<usize>, matriz: Mat, malha: Option<usize>) -> NoBruto {
    NoBruto {
        nome: nome.map(Into::into),
        filhos,
        matriz_local: matriz,
        malha,
        extras: None,
    }
}

fn cena_para_glb(nos: Vec<NoBruto>, malhas: Vec<Malha>) -> Vec<u8> {
    let bruta = CenaBruta {
        formato: Formato::Glb,
        nos,
        raizes: vec![0],
        malhas,
        materiais: vec![],
        texturas: vec![],
        mm_por_unidade: 1.0,
        unidade_informada: true,
        eixo_para_cima: Eixo::Z,
        avisos: vec![],
        ocorrencias: vec![],
        gerador: Some("TesteEditor".into()),
        extras: None,
    };
    let cena = montar(bruta, &Opcoes::default()).expect("montar a cena");
    escrever_glb(&cena).expect("escrever o GLB")
}

fn malha_de(i: usize, triangulos: Vec<Triangulo>) -> Malha {
    Malha {
        nome: Some(format!("Malha {i}")),
        triangulos,
        extras: None,
    }
}

/// O modelo do arquiteto como GLB. Nós: 0 raiz, 1 grupo, 2 Armário A (com 6 Porta, ao lado dele, e 7
/// Gaveta, dentro), 3 Armário B, 4 armário sem nome, 5 Vazio (sem geometria).
fn glb_do_arquiteto() -> Vec<u8> {
    let nos = vec![
        no(Some("Raiz"), vec![1], IDENTIDADE, None),
        no(Some("Grupo"), vec![2, 3, 4, 5], IDENTIDADE, None),
        no(Some("Armário A"), vec![6, 7], em(0.0, 0.0, 0.0), Some(0)),
        no(Some("Armário B"), vec![], em(2000.0, 0.0, 0.0), Some(1)),
        no(None, vec![], em(4000.0, 0.0, 0.0), Some(2)),
        no(Some("Vazio"), vec![], em(6000.0, 0.0, 0.0), None),
        no(Some("Porta"), vec![], em(600.0, 10.0, 0.0), Some(3)),
        no(Some("Gaveta"), vec![], em(10.0, 10.0, 10.0), Some(4)),
    ];
    let malhas = vec![
        caixa(600.0, 600.0, 720.0),
        caixa(600.0, 400.0, 720.0),
        caixa(500.0, 500.0, 500.0),
        caixa(20.0, 580.0, 700.0),
        caixa(580.0, 200.0, 150.0),
    ]
    .into_iter()
    .enumerate()
    .map(|(i, t)| malha_de(i, t))
    .collect();
    cena_para_glb(nos, malhas)
}

fn dados() -> DadosDaRemessa {
    DadosDaRemessa {
        data: "2027-01-01".into(),
        de_quem: "Escritório Exemplo".into(),
        observacao: String::new(),
    }
}

/// Importa um GLB como remessa do arquiteto.
fn importar_glb(s: &mut Sessao, bytes: &[u8]) -> Id<Remessa> {
    let imp = s
        .preparar_importacao(bytes, "modelo.glb", &SemRecursos)
        .expect("preparar");
    s.confirmar_importacao_do_arquiteto(&imp, &dados())
        .expect("importar do arquiteto")
        .remessa
        .expect("remessa criada")
}

/// Uma sessão na vista de cima, com a tela de 1000 x 700 pixels.
fn sessao_de_topo() -> Sessao {
    let mut s = Sessao::nova();
    s.definir_viewport(1000.0, 700.0);
    s.definir_elevacao_da_camera(90.0);
    s
}

/// A posição, no índice da remessa, do bloco com este nome.
fn bloco_de(s: &Sessao, r: Id<Remessa>, nome: &str) -> u32 {
    let indice = s.indice_da_remessa(r).expect("índice da remessa");
    indice
        .blocos
        .iter()
        .position(|b| b.nome == nome)
        .unwrap_or_else(|| panic!("bloco {nome} no índice")) as u32
}

fn malha_da_remessa(s: &Sessao, r: Id<Remessa>) -> Id<ObjetoMalha> {
    s.projeto()
        .remessas()
        .obter(r)
        .expect("remessa")
        .malha
        .expect("malha")
}

fn decoracao_selecionada(s: &Sessao, r: Id<Remessa>) -> bool {
    s.selecao().contem(Item::Decoracao(malha_da_remessa(s, r)))
}

fn situacao(s: &Sessao) -> SituacaoDosBlocos {
    s.blocos_abertos().expect("o painel está aberto")
}

/// O pixel do centro do móvel (a caixa do objeto, no topo) e o id dele na cena.
fn pixel_do_movel(s: &mut Sessao, movel: Id<modelo::Movel>) -> (f64, f64, u32) {
    let cena = s.cena();
    let o = cena
        .objetos
        .iter()
        .find(|o| matches!(o.referencia, ReferenciaObjeto::Chapa { movel: m, .. } if m == movel))
        .expect("uma chapa do móvel está na cena");
    let centro = [
        (o.caixa.min[0] + o.caixa.max[0]) / 2.0,
        (o.caixa.min[1] + o.caixa.max[1]) / 2.0,
        o.caixa.max[2],
    ];
    let (w, h) = s.viewport();
    let (x, y, _) = s
        .camera_vista()
        .projetar(centro, w, h)
        .expect("o móvel está na vista");
    (x, y, o.id)
}

/// Encaixa a remessa com uma translação (mm), sem giro.
fn encaixar_em(s: &mut Sessao, r: Id<Remessa>, x: f64, y: f64, z: f64) {
    let mut encaixe = Transformacao::rotacao_z(0.0);
    encaixe.translacao = [x, y, z];
    s.aplicar_no_projeto(|p| {
        p.transacao("encaixe de teste", |tx| {
            tx.alterar(r, |rem| {
                rem.encaixe = Some(encaixe);
                // Só a remessa travada acompanha o encaixe.
                rem.travada = true;
            })
        })
    })
    .expect("encaixar");
}

// Ajudantes de catálogo copiados de tests/vista_da_referencia.rs (mesmas linhas, sem mudança).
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

fn item(codigo: &str, regra: modelo::RegraFuracao) -> modelo::ItemFerragem {
    modelo::ItemFerragem {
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
            item("MINIFIX", modelo::RegraFuracao::minifix()),
            item("CAVILHA", modelo::RegraFuracao::cavilha()),
            item("SUPORTE", modelo::RegraFuracao::suporte_prateleira()),
            item("DOB-35", modelo::RegraFuracao::dobradica_caneco()),
            item("PUX-128", modelo::RegraFuracao::puxador()),
            item("COR-45", modelo::RegraFuracao::corredica_telescopica()),
            item("PIS-80", modelo::RegraFuracao::pistao()),
            item("TRILHO-2", modelo::RegraFuracao::trilho()),
            item("ROLDANA", modelo::RegraFuracao::sem_usinagem()),
            item("LIGACAO", modelo::RegraFuracao::dobradica_de_ligacao()),
            item("CARROSSEL", modelo::RegraFuracao::carrossel()),
            item("CANTO-MAGICO", modelo::RegraFuracao::canto_magico()),
        ],
        ..CatalogoDaEmpresa::default()
    }
}

fn pedido(partida: PontoDePartida) -> PedidoDeInsercao {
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

/// A cor do contorno de seleção, com alfa cheio (como em `blocos_do_arquiteto_lista.rs`).
fn cor_da_selecao() -> [u8; 4] {
    let c = vista3d::COR_DO_CONTORNO_DE_SELECAO;
    [c[0], c[1], c[2], 255]
}

/// As linhas do desenho dos blocos estão em `anotacoes()`, que lê a cena guardada: a cena se refaz antes.
fn linhas_na_cor(s: &mut Sessao, cor: [u8; 4]) -> Vec<Linha3d> {
    let _ = s.cena();
    s.anotacoes().into_iter().filter(|l| l.cor == cor).collect()
}

/// Um GLB com a raiz e um bloco chamado `nome`, cuja malha tem estes triângulos (mm).
fn glb_de_triangulos(nome: &str, triangulos: Vec<Triangulo>) -> Vec<u8> {
    let nos = vec![
        no(Some("Raiz"), vec![1], IDENTIDADE, None),
        no(Some(nome), vec![], IDENTIDADE, Some(0)),
    ];
    cena_para_glb(nos, vec![malha_de(0, triangulos)])
}

/// `n` caixas de 600 x 600 x 720 mm numa grade de 65 colunas, com passo de 700 mm: nenhuma coincide
/// com outra, para o importador não tirar triângulo repetido.
fn caixas_em_grade(n: usize) -> Vec<Triangulo> {
    (0..n)
        .flat_map(|i| {
            let (dx, dy) = (((i % 65) * 700) as f64, ((i / 65) * 700) as f64);
            caixa(600.0, 600.0, 720.0).into_iter().map(move |mut t| {
                for p in &mut t.posicoes {
                    p[0] += dx;
                    p[1] += dy;
                }
                t
            })
        })
        .collect()
}

#[test]
fn marcar_desmarcar_desfazer_e_refazer_nao_mudam_a_versao_da_cena() {
    let mut s = sessao_de_topo();
    let r = importar_glb(&mut s, &glb_do_arquiteto());
    s.enquadrar_tudo();
    assert!(s.abrir_blocos(r));
    let a = bloco_de(&s, r, "Armário A");
    let versao = s.versao_da_cena();
    let sem_marca = linhas_na_cor(&mut s, COR_DO_BLOCO_MARCADO).len();
    s.marcar_bloco(r, a, true).expect("marcar o A");
    assert_eq!(s.versao_da_cena(), versao, "marcar não refaz a cena");
    let com_marca = linhas_na_cor(&mut s, COR_DO_BLOCO_MARCADO).len();
    assert!(com_marca > sem_marca, "a caixa verde aparece");
    s.marcar_bloco(r, a, false).expect("desmarcar o A");
    assert_eq!(s.versao_da_cena(), versao, "desmarcar não refaz a cena");
    assert_eq!(
        linhas_na_cor(&mut s, COR_DO_BLOCO_MARCADO).len(),
        sem_marca,
        "a caixa verde sai"
    );
    assert!(s.desfazer().is_some(), "desfaz o desmarcar");
    assert_eq!(s.versao_da_cena(), versao, "desfazer não refaz a cena");
    assert_eq!(
        linhas_na_cor(&mut s, COR_DO_BLOCO_MARCADO).len(),
        com_marca,
        "desfazer põe a caixa verde"
    );
    assert!(s.refazer().is_some(), "refaz o desmarcar");
    assert_eq!(s.versao_da_cena(), versao, "refazer não refaz a cena");
    assert_eq!(
        linhas_na_cor(&mut s, COR_DO_BLOCO_MARCADO).len(),
        sem_marca,
        "refazer tira a caixa verde de novo"
    );
}

#[test]
fn travar_mover_e_tirar_continuam_mudando_a_versao_da_cena() {
    let mut s = sessao_de_topo();
    let r = importar_glb(&mut s, &glb_do_arquiteto());
    s.enquadrar_tudo();
    let v0 = s.versao_da_cena();
    s.travar_do_arquiteto(r).expect("travar");
    let v1 = s.versao_da_cena();
    assert_ne!(v1, v0, "travar muda a cena");
    encaixar_em(&mut s, r, 500.0, 0.0, 0.0);
    let v2 = s.versao_da_cena();
    assert_ne!(v2, v1, "mover muda a cena");
    s.tirar_do_arquiteto(r, TirarDoArquiteto::Tudo)
        .expect("tirar");
    assert_ne!(s.versao_da_cena(), v2, "tirar muda a cena");
}

#[test]
fn escolher_bloco_tira_a_selecao_comum() {
    let mut s = sessao_de_topo();
    let r = importar_glb(&mut s, &glb_do_arquiteto());
    s.enquadrar_tudo();
    assert!(s.abrir_blocos(r));
    let malha = malha_da_remessa(&s, r);
    s.selecionar_blocos(&[malha]);
    assert!(
        decoracao_selecionada(&s, r),
        "precondição: a malha está selecionada"
    );
    let a = bloco_de(&s, r, "Armário A");
    assert!(s.escolher_bloco(a));
    assert!(
        !decoracao_selecionada(&s, r),
        "escolher um bloco limpa a seleção comum"
    );
    assert_eq!(situacao(&s).escolhido, Some(a));
}

#[test]
fn desmarcar_bloco_com_item_da_ponte_desfaz_exato_e_refazer_volta() {
    let mut s = sessao_de_topo();
    let movel = s
        .inserir_movel_de_partida(&pedido(PontoDePartida::Balcao), &catalogo())
        .expect("móvel");
    let r = importar_glb(&mut s, &glb_do_arquiteto());
    s.enquadrar_tudo();
    assert!(s.abrir_blocos(r));
    let a = bloco_de(&s, r, "Armário A");
    let b = bloco_de(&s, r, "Armário B");
    let c = bloco_de(&s, r, "");
    for bloco in [a, b, c] {
        s.marcar_bloco(r, bloco, true).expect("marcar");
    }
    s.aplicar_no_projeto(|p| {
        p.transacao("itens e justificativas da ponte", |tx| {
            let item_a = tx.inserir(ItemDaPonte {
                blocos: vec![RefBloco {
                    remessa: r,
                    bloco: a,
                }],
                moveis: vec![movel],
            });
            tx.inserir(ItemDaPonte {
                blocos: vec![
                    RefBloco {
                        remessa: r,
                        bloco: b,
                    },
                    RefBloco {
                        remessa: r,
                        bloco: c,
                    },
                ],
                moveis: vec![],
            });
            tx.inserir(JustificativaDaPonte {
                alvo: AlvoDaJustificativa::Item { item: item_a },
                diferenca: TipoDeDiferenca::Medida {
                    eixo: modelo::Eixo::X,
                },
                impressao: "item do A".into(),
                texto: "Conferido na obra".into(),
                data: "2027-01-01".into(),
                por: "Ana".into(),
            });
            tx.inserir(JustificativaDaPonte {
                alvo: AlvoDaJustificativa::Bloco {
                    remessa: r,
                    bloco: a,
                },
                diferenca: TipoDeDiferenca::FaltaFazer,
                impressao: "bloco A".into(),
                texto: "Conferido na obra".into(),
                data: "2027-01-01".into(),
                por: "Ana".into(),
            });
            tx.inserir(JustificativaDaPonte {
                alvo: AlvoDaJustificativa::Bloco {
                    remessa: r,
                    bloco: b,
                },
                diferenca: TipoDeDiferenca::FaltaFazer,
                impressao: "bloco B".into(),
                texto: "Conferido na obra".into(),
                data: "2027-01-01".into(),
                por: "Ana".into(),
            });
            Ok(((), ()))
        })
    })
    .expect("itens e justificativas");
    let antes = s.projeto().clone();
    s.marcar_bloco(r, a, false).expect("desmarcar o A");
    let itens = s.projeto().vista().itens_da_ponte().iter().count();
    assert_eq!(itens, 1, "o item que só tinha o A some; o de B e C fica");
    let alvos: Vec<AlvoDaJustificativa> = s
        .projeto()
        .vista()
        .justificativas_da_ponte()
        .iter()
        .map(|(_, j)| j.alvo)
        .collect();
    assert_eq!(
        alvos,
        vec![AlvoDaJustificativa::Bloco {
            remessa: r,
            bloco: b
        }],
        "somem as justificativas do A e do item dele"
    );
    let depois = s.projeto().clone();
    assert!(s.desfazer().is_some(), "desfaz o desmarcar");
    assert_eq!(*s.projeto(), antes, "desfazer volta o projeto exato");
    assert!(s.refazer().is_some(), "refaz o desmarcar");
    assert_eq!(*s.projeto(), depois, "refazer volta o projeto exato");
}

#[test]
fn bloco_com_mais_de_50_mil_triangulos_nao_realca_mas_a_caixa_fica() {
    let mut s = sessao_de_topo();
    // 4 167 caixas de 12 triângulos: 50 004 triângulos, acima do teto de 50 000.
    let grossa = caixas_em_grade(4_167);
    let r = importar_glb(&mut s, &glb_de_triangulos("Grosso", grossa));
    s.enquadrar_tudo();
    assert!(s.abrir_blocos(r));
    let grosso = bloco_de(&s, r, "Grosso");
    assert!(s.escolher_bloco(grosso));
    assert!(
        s.destaques_livres().is_empty(),
        "acima de 50 000 triângulos o realce não sai"
    );
    assert!(
        !linhas_na_cor(&mut s, cor_da_selecao()).is_empty(),
        "a caixa do bloco escolhido continua"
    );
}

#[test]
fn bloco_pequeno_tem_realce_quando_escolhido() {
    let mut s = sessao_de_topo();
    let r = importar_glb(&mut s, &glb_do_arquiteto());
    s.enquadrar_tudo();
    assert!(s.abrir_blocos(r));
    let a = bloco_de(&s, r, "Armário A");
    assert!(s.escolher_bloco(a));
    assert!(
        !s.destaques_livres().is_empty(),
        "abaixo do teto o realce sai (controle do teste de cima)"
    );
}

#[test]
#[cfg_attr(debug_assertions, ignore = "rodada diária: velocidade em release")]
fn vinte_mil_blocos_de_64_pontos_geometria_e_lista_em_tempo() {
    let blocos: Vec<BlocoDoArquiteto> = (0..20_000u32)
        .map(|i| {
            let (x, y) = (f64::from(i % 200) * 1000.0, f64::from(i / 200) * 1000.0);
            let contorno = (0..64)
                .map(|k| {
                    let ang = f64::from(k) * std::f64::consts::TAU / 64.0;
                    PontoPlanta {
                        x: x + 250.0 + 240.0 * ang.cos(),
                        y: y + 250.0 + 240.0 * ang.sin(),
                    }
                })
                .collect();
            BlocoDoArquiteto {
                no: i,
                pai: None,
                nome: format!("Bloco {i}"),
                guid: None,
                definicao: None,
                etiqueta: None,
                material: None,
                contorno,
                z_min: 0.0,
                z_max: 500.0,
                triangulos: 12,
                impressao: "caixa".into(),
            }
        })
        .collect();
    let indice = IndiceDeBlocos { versao: 1, blocos };
    let inicio = Instant::now();
    let geometria = GeometriaDosBlocos::nova(&indice);
    let gasto = inicio.elapsed();
    assert!(
        gasto < Duration::from_secs(1),
        "a geometria levou {gasto:?}"
    );
    let abertos: BTreeSet<u32> = BTreeSet::new();
    let filtro = FiltroDosBlocos {
        abertos: &abertos,
        busca: "",
        so_marcados: false,
    };
    let inicio = Instant::now();
    let lista = linhas(&indice, &geometria, &[], None, &filtro);
    let gasto = inicio.elapsed();
    assert_eq!(lista.len(), 20_000, "todos à vista, na raiz");
    assert!(gasto < Duration::from_millis(50), "a lista levou {gasto:?}");
    let filtro_busca = FiltroDosBlocos {
        abertos: &abertos,
        busca: "Bloco 1999",
        so_marcados: false,
    };
    let inicio = Instant::now();
    let _ = linhas(&indice, &geometria, &[], None, &filtro_busca);
    let gasto = inicio.elapsed();
    assert!(gasto < Duration::from_millis(50), "a busca levou {gasto:?}");
}

#[test]
fn abrir_o_painel_tira_a_selecao_comum_da_malha() {
    let mut s = sessao_de_topo();
    let r = importar_glb(&mut s, &glb_do_arquiteto());
    s.enquadrar_tudo();
    let malha = malha_da_remessa(&s, r);
    s.selecionar_blocos(&[malha]);
    assert!(
        decoracao_selecionada(&s, r),
        "precondição: a malha está selecionada"
    );
    assert!(s.abrir_blocos(r));
    assert!(
        !decoracao_selecionada(&s, r),
        "abrir o painel tira a malha da seleção comum"
    );
}

#[test]
fn dentro_do_armario_clique_no_movel_e_esc_solta_o_movel() {
    let mut s = sessao_de_topo();
    let movel = s
        .inserir_movel_de_partida(&pedido(PontoDePartida::Balcao), &catalogo())
        .expect("móvel");
    let r = importar_glb(&mut s, &glb_do_arquiteto());
    s.enquadrar_tudo();
    assert!(s.abrir_blocos(r));
    let armario = bloco_de(&s, r, "Armário A");
    assert!(
        s.escolher_bloco(bloco_de(&s, r, "Gaveta")),
        "entra dentro do Armário A"
    );
    assert_eq!(situacao(&s).nivel, Some(armario), "o nível é o Armário A");
    let (x, y, id) = pixel_do_movel(&mut s, movel);
    s.clicar_em(id, x, y, Modificadores::default());
    assert!(
        s.selecao().contem(Item::Movel(movel)),
        "o móvel é o selecionado"
    );
    assert_eq!(
        situacao(&s).escolhido,
        None,
        "o clique no móvel solta o bloco"
    );
    assert_eq!(
        situacao(&s).nivel,
        Some(armario),
        "e o nível continua o Armário A"
    );
    s.tecla_esc();
    assert!(!s.selecao().contem(Item::Movel(movel)), "Esc solta o móvel");
    assert_eq!(
        situacao(&s).nivel,
        Some(armario),
        "o 1º Esc não sobe o nível"
    );
    s.tecla_esc();
    assert!(
        !situacao(&s).pode_subir,
        "o 2º Esc sobe ao nível inicial (dali não se sobe mais)"
    );
    assert_ne!(situacao(&s).nivel, Some(armario), "e sai do Armário A");
    assert_eq!(
        situacao(&s).escolhido,
        Some(armario),
        "com o Armário A escolhido"
    );
}

#[test]
fn bloco_escolhido_nao_conta_com_outra_coisa_selecionada_e_o_esc_solta_a_selecao() {
    let mut s = sessao_de_topo();
    let r = importar_glb(&mut s, &glb_do_arquiteto());
    s.enquadrar_tudo();
    assert!(s.abrir_blocos(r));
    let a = bloco_de(&s, r, "Armário A");
    assert!(s.escolher_bloco(a));
    assert_eq!(
        situacao(&s).escolhido,
        Some(a),
        "precondição: o bloco está escolhido"
    );
    assert!(
        !s.destaques_livres().is_empty(),
        "precondição: o realce sai"
    );
    let nivel = situacao(&s).nivel;
    let malha = malha_da_remessa(&s, r);
    s.selecionar_blocos(&[malha]);
    assert!(
        decoracao_selecionada(&s, r),
        "precondição: a malha está selecionada"
    );
    assert_eq!(
        situacao(&s).escolhido,
        None,
        "com outra coisa selecionada o bloco escolhido não conta"
    );
    assert!(
        s.destaques_livres().is_empty(),
        "com outra coisa selecionada não há realce do bloco"
    );
    s.tecla_esc();
    assert!(
        !decoracao_selecionada(&s, r),
        "o 1º Esc solta a seleção comum"
    );
    assert_eq!(situacao(&s).nivel, nivel, "e não mexe no nível");
}

/// Trava: a cena (`vista3d`) não lê as marcas do arquiteto. `so_muda_a_ponte` (a_conferir.rs) pula a cena
/// quando só a ponte muda; se a cena passar a ler as marcas, esse atalho deixa de valer.
#[test]
fn a_cena_nao_le_as_marcas_do_arquiteto() {
    fn varrer(dir: &std::path::Path, lidos: &mut usize, citam: &mut Vec<String>) {
        let entradas = std::fs::read_dir(dir).expect("pasta do vista3d");
        for entrada in entradas {
            let caminho = entrada.expect("entrada da pasta").path();
            if caminho.is_dir() {
                varrer(&caminho, lidos, citam);
            } else if caminho.extension().is_some_and(|e| e == "rs") {
                *lidos += 1;
                let texto = std::fs::read_to_string(&caminho).expect("ler o .rs");
                if texto.contains("blocos_da_marcenaria") || texto.contains("itens_da_ponte") {
                    citam.push(caminho.display().to_string());
                }
            }
        }
    }
    let pasta = std::path::Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../vista3d/src"));
    let (mut lidos, mut citam) = (0usize, Vec::new());
    varrer(pasta, &mut lidos, &mut citam);
    assert!(lidos > 0, "a varredura achou os .rs do vista3d");
    assert!(
        citam.is_empty(),
        "a cena passou a ler as marcas: `so_muda_a_ponte` (a_conferir.rs) não pode mais pular a cena ({citam:?})"
    );
}
