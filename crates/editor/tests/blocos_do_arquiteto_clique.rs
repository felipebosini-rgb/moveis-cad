//! Clique no modelo do arquiteto com o painel aberto (B3a-c): o id decide (móvel, referência, linha livre),
//! uma coisa escolhida por vez (bloco ou móvel), Esc, caixa de seleção, edição de móvel, remessa sem
//! desenho e painel fechado. Os GLB são montados aqui, com dados inventados. Tudo em milímetros.

use std::collections::BTreeSet;

use catalogo::CatalogoDaEmpresa;
use editor::blocos_do_arquiteto::FiltroDosBlocos;
use editor::sessao::blocos_do_arquiteto::SituacaoDosBlocos;
use editor::sessao::{Alvo, TirarDoArquiteto};
use editor::{DadosDaRemessa, Item, Modificadores, PedidoDeInsercao, PontoDePartida, Sessao};
use importador::Opcoes;
use importador::candidatas::Triangulo;
use importador::cena::{CenaBruta, Eixo, Formato, Malha, NoBruto, montar};
use importador::escrita_glb::escrever_glb;
use importador::recursos::SemRecursos;
use modelo::{Id, Material, Medida, ObjetoMalha, Remessa, TipoMaterial, Transformacao};
use vista3d::ReferenciaObjeto;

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

/// O id, na cena, do objeto que é a malha da remessa (todas as peças dela são o mesmo objeto).
fn id_da_malha(s: &mut Sessao, r: Id<Remessa>) -> u32 {
    let malha = malha_da_remessa(s, r);
    let cena = s.cena();
    cena.objetos
        .iter()
        .find(|o| matches!(o.referencia, ReferenciaObjeto::Decoracao { malha: m } if m == malha))
        .expect("a malha está na cena")
        .id
}

fn decoracao_selecionada(s: &Sessao, r: Id<Remessa>) -> bool {
    s.selecao().contem(Item::Decoracao(malha_da_remessa(s, r)))
}

fn situacao(s: &Sessao) -> SituacaoDosBlocos {
    s.blocos_abertos().expect("o painel está aberto")
}

/// O pixel do centro do topo da peça do bloco `nome`, na vista atual (como em `clique_no_topo_de_cada_armario`).
fn pixel_do_topo(s: &mut Sessao, r: Id<Remessa>, nome: &str) -> (f64, f64) {
    let bloco = bloco_de(s, r, nome);
    let no = s.indice_da_remessa(r).expect("índice").blocos[bloco as usize].no;
    let malha = malha_da_remessa(s, r);
    let cena = s.cena();
    // O objeto é o da malha desta remessa: outra remessa pode ter o mesmo número de nó.
    let o = cena
        .objetos
        .iter()
        .find(|o| matches!(o.referencia, ReferenciaObjeto::Decoracao { malha: m } if m == malha))
        .expect("a malha está na cena");
    let peca = o.pecas.iter().find(|p| p.no == no).expect("peça do bloco");
    let mut vertices = Vec::new();
    for i in peca.triangulos.clone() {
        vertices.extend(o.malha.vertices_do_triangulo(i as usize));
    }
    let z_max = vertices.iter().map(|v| v[2]).fold(f64::MIN, f64::max);
    let topo: Vec<[f64; 3]> = vertices
        .iter()
        .copied()
        .filter(|v| v[2] >= z_max - 1e-3)
        .collect();
    let n = topo.len() as f64;
    let centro = [
        topo.iter().map(|v| v[0]).sum::<f64>() / n,
        topo.iter().map(|v| v[1]).sum::<f64>() / n,
        z_max,
    ];
    let (w, h) = s.viewport();
    let (x, y, _) = s
        .camera_vista()
        .projetar(centro, w, h)
        .expect("o topo do bloco está na vista");
    (x, y)
}

/// Um clique com a ferramenta de seleção no topo do bloco `nome`.
fn clicar_em_bloco(s: &mut Sessao, r: Id<Remessa>, nome: &str) {
    let (x, y) = pixel_do_topo(s, r, nome);
    let id = id_da_malha(s, r);
    s.clicar_em(id, x, y, Modificadores::default());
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

/// Um clique com o modificador dado no topo do bloco `nome`.
fn clicar_em_bloco_com(s: &mut Sessao, r: Id<Remessa>, nome: &str, mods: Modificadores) {
    let (x, y) = pixel_do_topo(s, r, nome);
    let id = id_da_malha(s, r);
    s.clicar_em(id, x, y, mods);
}

/// A caixa (mm) que cobre todas as chapas do móvel na cena.
fn caixa_do_movel(s: &mut Sessao, movel: Id<modelo::Movel>) -> ([f64; 3], [f64; 3]) {
    let cena = s.cena();
    let mut min = [f64::MAX; 3];
    let mut max = [f64::MIN; 3];
    for o in cena
        .objetos
        .iter()
        .filter(|o| matches!(o.referencia, ReferenciaObjeto::Chapa { movel: m, .. } if m == movel))
    {
        for k in 0..3 {
            min[k] = min[k].min(o.caixa.min[k]);
            max[k] = max[k].max(o.caixa.max[k]);
        }
    }
    (min, max)
}

/// O pixel do centro da face de cima do móvel, na vista atual.
fn pixel_no_topo_do_movel(s: &mut Sessao, movel: Id<modelo::Movel>) -> (f64, f64) {
    let (min, max) = caixa_do_movel(s, movel);
    let centro = [(min[0] + max[0]) / 2.0, (min[1] + max[1]) / 2.0, max[2]];
    let (w, h) = s.viewport();
    let (x, y, _) = s
        .camera_vista()
        .projetar(centro, w, h)
        .expect("o móvel está na vista");
    (x, y)
}

/// Um GLB com uma caixa só, de `dx` x `dy` x `dz` mm, com o canto em (x0, y0, 0). Um nó raiz e o bloco.
fn glb_de_uma_caixa_em(x0: f64, y0: f64, dx: f64, dy: f64, dz: f64) -> Vec<u8> {
    let nos = vec![
        no(Some("Raiz"), vec![1], IDENTIDADE, None),
        no(Some("Bloco"), vec![], em(x0, y0, 0.0), Some(0)),
    ];
    cena_para_glb(nos, vec![malha_de(0, caixa(dx, dy, dz))])
}

/// Um móvel de balcão, e a remessa destravada logo em cima dele: a face de cima do bloco fica 1 mm
/// acima da face de cima do móvel. O bloco cobre o móvel inteiro, no mesmo (x, y). Vista de cima.
fn cena_do_movel_1_mm_atras_do_bloco() -> (Sessao, Id<Remessa>, Id<modelo::Movel>) {
    let mut s = sessao_de_topo();
    let movel = s
        .inserir_movel_de_partida(&pedido(PontoDePartida::Balcao), &catalogo())
        .expect("móvel");
    let (min, max) = caixa_do_movel(&mut s, movel);
    let bytes = glb_de_uma_caixa_em(
        min[0],
        min[1],
        max[0] - min[0],
        max[1] - min[1],
        max[2] + 1.0,
    );
    let r = importar_glb(&mut s, &bytes);
    // A importação não deixa o bloco sobre o móvel: o encaixe na origem põe os dois no mesmo lugar.
    encaixar_em(&mut s, r, 0.0, 0.0, 0.0);
    s.destravar_do_arquiteto(r).expect("destravar");
    let (min, max) = caixa_do_movel(&mut s, movel);
    let id = id_da_malha(&mut s, r);
    let bloco = s
        .cena()
        .objetos
        .iter()
        .find(|o| o.id == id)
        .expect("objeto")
        .caixa;
    for k in 0..2 {
        assert!(
            bloco.min[k] <= min[k] + 0.1 && bloco.max[k] >= max[k] - 0.1,
            "o bloco cobre o móvel no eixo {k}: bloco {:?} a {:?}, móvel {min:?} a {max:?}",
            bloco.min,
            bloco.max
        );
    }
    let folga = bloco.max[2] - max[2];
    assert!(
        (folga - 1.0).abs() <= 0.1,
        "o topo do bloco fica 1 mm acima do topo do móvel (folga {folga} mm)"
    );
    s.enquadrar_tudo();
    (s, r, movel)
}

#[test]
fn id_do_movel_com_o_bloco_na_frente_seleciona_o_movel_e_solta_o_bloco() {
    let (mut s, r, movel) = cena_do_movel_1_mm_atras_do_bloco();
    assert!(s.abrir_blocos(r));
    clicar_em_bloco(&mut s, r, "Bloco");
    assert!(
        situacao(&s).escolhido.is_some(),
        "precondição: o bloco está escolhido"
    );
    let (x, y) = pixel_no_topo_do_movel(&mut s, movel);
    let (_, _, id) = pixel_do_movel(&mut s, movel);
    s.clicar_em(id, x, y, Modificadores::default());
    assert!(
        s.selecao().contem(Item::Movel(movel)),
        "o id do móvel seleciona o móvel"
    );
    assert_eq!(situacao(&s).escolhido, None, "e solta o bloco");

    // Numa sessão montada igual, o mesmo pixel com o id da malha escolheria o bloco: o id decide.
    let (mut outra, r2, movel2) = cena_do_movel_1_mm_atras_do_bloco();
    assert!(outra.abrir_blocos(r2));
    let (x2, y2) = pixel_no_topo_do_movel(&mut outra, movel2);
    let id_malha = id_da_malha(&mut outra, r2);
    outra.clicar_em(id_malha, x2, y2, Modificadores::default());
    assert_eq!(
        situacao(&outra).escolhido,
        Some(bloco_de(&outra, r2, "Bloco")),
        "com o id da malha, o mesmo pixel escolhe o bloco"
    );
}

#[test]
fn linha_solta_na_frente_do_bloco_solta_o_bloco_escolhido() {
    let mut s = sessao_de_topo();
    let r = importar_glb(&mut s, &glb_de_uma_caixa_em(0.0, 0.0, 600.0, 600.0, 720.0));
    encaixar_em(&mut s, r, 0.0, 0.0, 0.0);
    s.destravar_do_arquiteto(r).expect("destravar");
    s.enquadrar_tudo();
    assert!(s.abrir_blocos(r));
    // Antes da linha: o centro do topo do bloco cai onde a linha vai passar.
    clicar_em_bloco(&mut s, r, "Bloco");
    assert!(
        situacao(&s).escolhido.is_some(),
        "precondição: o bloco está escolhido"
    );
    // Uma linha solta de 400 mm, 180 mm acima do topo do bloco, no meio dele (como em tests/desenho_livre.rs).
    // A geometria do modelo livre é em metros.
    let mut linha = modelo_livre::seguro::ModeloLivre::novo();
    modelo_livre::desenho::desenhar_linha(
        &mut linha,
        None,
        modelo_livre::DVec3::new(0.1, 0.3, 0.9),
        modelo_livre::DVec3::new(0.5, 0.3, 0.9),
        None,
    )
    .expect("linha solta");
    let geometria = modelo_livre::para_geometria(&linha).expect("a geometria grava");
    let objeto = s.inserir_modelo_livre().expect("modelo livre");
    s.aplicar_no_projeto(|p| {
        p.transacao("linha solta de teste", |tx| {
            tx.alterar(objeto, |o| {
                o.geometria = geometria;
                o.posicao = Transformacao::rotacao_z(0.0);
                o.posicao.translacao = [0.0; 3];
            })
        })
    })
    .expect("linha solta");
    s.enquadrar_tudo();
    let (w, h) = s.viewport();
    let (x, y, _) = s
        .camera_vista()
        .projetar([300.0, 300.0, 900.0], w, h)
        .expect("a linha está na vista");
    let id = s
        .cena()
        .id_de(ReferenciaObjeto::ModeloLivre { objeto })
        .expect("o modelo livre está na cena");
    s.clicar_em(id, x, y, Modificadores::default());
    assert_eq!(
        situacao(&s).escolhido,
        None,
        "a linha na frente do bloco solta o bloco escolhido"
    );
}

/// O pixel (400, 40) mm, no topo do móvel: a travessa de cima da frente do balcão. O centro do topo é vão (o
/// balcão não tem tampo ali), e a travessa tem a face de cima na altura do topo do móvel. Confere isso na cena.
fn pixel_na_travessa_de_cima(s: &mut Sessao, movel: Id<modelo::Movel>) -> (f64, f64) {
    let (_, max) = caixa_do_movel(s, movel);
    let ponto = [400.0, 40.0, max[2]];
    let cena = s.cena();
    let na_travessa = cena.objetos.iter().any(|o| {
        matches!(o.referencia, ReferenciaObjeto::Chapa { movel: m, .. } if m == movel)
            && (o.caixa.max[2] - max[2]).abs() < 1e-3
            && (o.caixa.min[0]..=o.caixa.max[0]).contains(&ponto[0])
            && (o.caixa.min[1]..=o.caixa.max[1]).contains(&ponto[1])
    });
    assert!(na_travessa, "uma chapa de cima do móvel está no ponto");
    let (w, h) = s.viewport();
    let (x, y, _) = s
        .camera_vista()
        .projetar(ponto, w, h)
        .expect("a travessa está na vista");
    (x, y)
}

#[test]
fn remessa_destravada_com_o_movel_1_mm_atras_escolhe_o_bloco_e_o_cursor_nao() {
    let (mut s, r, movel) = cena_do_movel_1_mm_atras_do_bloco();
    assert!(s.abrir_blocos(r));
    let (x, y) = pixel_na_travessa_de_cima(&mut s, movel);
    assert_eq!(
        s.bloco_sob_o_cursor(x, y),
        None,
        "o móvel a 1 mm atrás ganha o empate de 2 mm: o cursor sozinho não acha o bloco"
    );
    let id = id_da_malha(&mut s, r);
    s.clicar_em(id, x, y, Modificadores::default());
    assert_eq!(
        situacao(&s).escolhido,
        Some(bloco_de(&s, r, "Bloco")),
        "com o id da referência, o clique escolhe o bloco"
    );
}

#[test]
fn caixa_que_pega_o_movel_tira_o_bloco_e_caixa_vazia_deixa_o_bloco() {
    let mut s = sessao_de_topo();
    let movel = s
        .inserir_movel_de_partida(&pedido(PontoDePartida::Balcao), &catalogo())
        .expect("móvel");
    let r = importar_glb(&mut s, &glb_do_arquiteto());
    s.enquadrar_tudo();
    assert!(s.abrir_blocos(r));
    clicar_em_bloco(&mut s, r, "Armário A");
    assert!(
        situacao(&s).escolhido.is_some(),
        "precondição: bloco escolhido"
    );
    let (w, h) = s.viewport();
    s.selecionar_caixa((0.0, 0.0), (w, h), Modificadores::default());
    assert!(
        s.selecao().contem(Item::Movel(movel)),
        "a caixa pega o móvel"
    );
    assert_eq!(
        situacao(&s).escolhido,
        None,
        "com a seleção comum não vazia, o bloco sai"
    );
    clicar_em_bloco(&mut s, r, "Armário B");
    let escolhido = situacao(&s).escolhido;
    assert!(escolhido.is_some(), "precondição: o B está escolhido");
    s.selecionar_caixa((1.0, 1.0), (2.0, 2.0), Modificadores::default());
    assert_eq!(
        situacao(&s).escolhido,
        escolhido,
        "caixa vazia: o bloco fica"
    );
}

#[test]
fn dentro_do_movel_escolher_bloco_volta_a_raiz_e_o_esc_solta_o_bloco() {
    let mut s = sessao_de_topo();
    let movel = s
        .inserir_movel_de_partida(&pedido(PontoDePartida::Balcao), &catalogo())
        .expect("móvel");
    let r = importar_glb(&mut s, &glb_do_arquiteto());
    s.enquadrar_tudo();
    assert!(s.abrir_blocos(r));
    let (x, y, id) = pixel_do_movel(&mut s, movel);
    s.duplo_clique_em(id, x, y);
    clicar_em_bloco(&mut s, r, "Armário A");
    assert!(situacao(&s).escolhido.is_some(), "o bloco foi escolhido");
    s.tecla_esc();
    assert_eq!(situacao(&s).escolhido, None, "o Esc seguinte solta o bloco");
    assert!(
        !s.selecao().contem(Item::Movel(movel)),
        "e não seleciona o móvel"
    );
}

#[test]
fn na_edicao_do_movel_a_malha_sai_de_vista_e_o_painel_fica_como_estava() {
    let mut s = sessao_de_topo();
    let movel = s
        .inserir_movel_de_partida(&pedido(PontoDePartida::Balcao), &catalogo())
        .expect("móvel");
    let r = importar_glb(&mut s, &glb_do_arquiteto());
    s.enquadrar_tudo();
    assert!(s.abrir_blocos(r));
    let (x, y, id) = pixel_do_movel(&mut s, movel);
    s.clicar_em(id, x, y, Modificadores::default());
    // O pixel e o id da malha do arquiteto, tirados antes de entrar na edição.
    let (xb, yb) = pixel_do_topo(&mut s, r, "Armário B");
    let id_ref = id_da_malha(&mut s, r);
    let malha = malha_da_remessa(&s, r);
    let antes = situacao(&s);
    assert!(s.entrar_na_edicao_do_movel(), "o móvel entra na edição");
    assert!(
        !s.cena().objetos.iter().any(
            |o| matches!(o.referencia, ReferenciaObjeto::Decoracao { malha: m } if m == malha)
        ),
        "na edição do móvel, a malha do arquiteto sai de vista"
    );
    s.clicar_em(id_ref, xb, yb, Modificadores::default());
    assert_eq!(
        situacao(&s),
        antes,
        "clicar na edição, com o id de antes, não mexe no painel"
    );
    s.sair_da_edicao_do_movel();
    assert!(
        s.cena().objetos.iter().any(
            |o| matches!(o.referencia, ReferenciaObjeto::Decoracao { malha: m } if m == malha)
        ),
        "ao sair, a malha volta à cena"
    );
    assert_eq!(
        s.blocos_abertos(),
        Some(antes),
        "ao sair, o painel está como estava"
    );
}

#[test]
fn shift_e_ctrl_no_clique_do_bloco_escolhem_so_aquele() {
    for mods in [
        Modificadores {
            shift: true,
            ..Modificadores::default()
        },
        Modificadores {
            ctrl: true,
            ..Modificadores::default()
        },
    ] {
        let mut s = sessao_de_topo();
        let r = importar_glb(&mut s, &glb_do_arquiteto());
        s.enquadrar_tudo();
        assert!(s.abrir_blocos(r));
        clicar_em_bloco(&mut s, r, "Armário A");
        clicar_em_bloco_com(&mut s, r, "Armário B", mods);
        assert_eq!(
            situacao(&s).escolhido,
            Some(bloco_de(&s, r, "Armário B")),
            "o B é o escolhido"
        );
        assert!(
            !decoracao_selecionada(&s, r),
            "o clique com modificador não junta a remessa na seleção"
        );
    }
}

#[test]
fn remessa_sem_desenho_abre_o_painel_e_a_lista_sem_caixas() {
    let mut s = sessao_de_topo();
    let r = importar_glb(&mut s, &glb_do_arquiteto());
    s.tirar_do_arquiteto(r, TirarDoArquiteto::SoODesenho)
        .expect("tirar o desenho");
    assert!(s.abrir_blocos(r), "o painel abre sem desenho");
    let abertos = BTreeSet::new();
    let filtro = FiltroDosBlocos {
        abertos: &abertos,
        busca: "",
        so_marcados: false,
    };
    assert!(
        !s.linhas_dos_blocos(&filtro).is_empty(),
        "a lista mostra os blocos"
    );
    assert!(
        s.anotacoes().is_empty(),
        "nenhum bloco marcado: nenhuma caixa verde"
    );
}

#[test]
fn painel_fechado_travada_nao_muda_a_mensagem_e_destravada_arrasta_e_solta() {
    let mut s = sessao_de_topo();
    let r = importar_glb(&mut s, &glb_do_arquiteto());
    s.enquadrar_tudo();
    s.travar_do_arquiteto(r).expect("travar");
    let antes = s.mensagem().to_owned();
    let (w, h) = s.viewport();
    s.selecionar_caixa((0.0, 0.0), (w, h), Modificadores::default());
    assert!(!decoracao_selecionada(&s, r), "a caixa não pega a travada");
    assert_eq!(
        s.mensagem(),
        antes,
        "sem mensagem nova com o painel fechado"
    );
    s.destravar_do_arquiteto(r).expect("destravar");
    clicar_em_bloco(&mut s, r, "Armário A");
    assert!(decoracao_selecionada(&s, r), "destravada seleciona");
    let id = id_da_malha(&mut s, r);
    let alvo = s.alvo_arrastavel_no_id(id).expect("destravada arrasta");
    assert_eq!(alvo, Alvo::Decoracao(malha_da_remessa(&s, r)));
    let (x, y) = pixel_do_topo(&mut s, r, "Armário A");
    let caixa_antes = s
        .cena()
        .objetos
        .iter()
        .find(|o| o.id == id)
        .expect("objeto")
        .caixa;
    s.iniciar_arrasto(alvo, x, y).expect("inicia o arrasto");
    s.atualizar_arrasto_decoracao(x + 120.0, y - 80.0);
    assert!(s.finalizar_arrasto_decoracao().expect("solta"));
    let caixa_depois = s
        .cena()
        .objetos
        .iter()
        .find(|o| o.id == id)
        .expect("objeto")
        .caixa;
    assert_ne!(caixa_antes, caixa_depois, "o arrasto moveu a malha");
}
