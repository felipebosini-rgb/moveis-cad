//! Escolha de blocos do modelo do arquiteto (B3a-a2): painel aberto e fechado, duplo clique, Esc, lista,
//! caixa de seleção, remessa tirada, desfazer e corte. Os GLB são montados aqui, com dados inventados:
//! uma raiz, um grupo que embrulha tudo, três armários (o A com uma porta ao lado e uma gaveta dentro,
//! o B e um sem nome) e um nó sem geometria. Tudo sem giro, em milímetros.

use catalogo::CatalogoDaEmpresa;
use editor::sessao::TirarDoArquiteto;
use editor::sessao::blocos_do_arquiteto::SituacaoDosBlocos;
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

/// Um GLB com um nó raiz e uma caixa por parte, sem giro, cada uma com o canto na posição dada pelo encaixe.
fn glb_de_caixas(partes: &[(&str, [f64; 3])]) -> Vec<u8> {
    let mut nos = vec![no(
        Some("Raiz"),
        (1..=partes.len()).collect(),
        IDENTIDADE,
        None,
    )];
    let mut malhas = Vec::new();
    for (i, (nome, [dx, dy, dz])) in partes.iter().enumerate() {
        nos.push(no(Some(nome), vec![], IDENTIDADE, Some(i)));
        malhas.push(malha_de(i, caixa(*dx, *dy, *dz)));
    }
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

/// Um duplo clique no topo do bloco `nome`.
fn duplo_em_bloco(s: &mut Sessao, r: Id<Remessa>, nome: &str) {
    let (x, y) = pixel_do_topo(s, r, nome);
    let id = id_da_malha(s, r);
    s.duplo_clique_em(id, x, y);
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

#[test]
fn painel_aberto_clique_duplo_e_esc_andam_um_nivel_por_vez() {
    let mut s = sessao_de_topo();
    let r = importar_glb(&mut s, &glb_do_arquiteto());
    s.enquadrar_tudo();
    let grupo = bloco_de(&s, r, "Grupo");
    let a = bloco_de(&s, r, "Armário A");
    let porta = bloco_de(&s, r, "Porta");
    assert!(s.abrir_blocos(r), "a remessa existe");
    let inicial = situacao(&s);
    assert_eq!(
        (inicial.nivel, inicial.escolhido, inicial.pode_subir),
        (Some(grupo), None, false),
        "abre no nível inicial, sem bloco escolhido"
    );
    let versao = s.versao_do_projeto();
    clicar_em_bloco(&mut s, r, "Armário A");
    let no_a = situacao(&s);
    assert_eq!(
        (no_a.nivel, no_a.escolhido, no_a.pode_subir),
        (Some(grupo), Some(a), false),
        "clique no A escolhe o A no nível do grupo"
    );
    duplo_em_bloco(&mut s, r, "Porta");
    let na_porta = situacao(&s);
    assert_eq!(
        (na_porta.nivel, na_porta.escolhido, na_porta.pode_subir),
        (Some(a), Some(porta), true),
        "duplo clique na porta entra no nível do A e escolhe a porta"
    );
    duplo_em_bloco(&mut s, r, "Porta");
    assert_eq!(
        situacao(&s),
        na_porta,
        "a porta é folha: outro duplo clique não muda nada"
    );
    s.tecla_esc();
    let subiu = situacao(&s);
    assert_eq!(
        (subiu.nivel, subiu.escolhido, subiu.pode_subir),
        (Some(grupo), Some(a), false),
        "Esc volta ao Armário A"
    );
    s.tecla_esc();
    let solto = situacao(&s);
    assert_eq!(
        (solto.nivel, solto.escolhido, solto.pode_subir),
        (Some(grupo), None, false),
        "Esc no nível inicial solta o bloco"
    );
    let malha = malha_da_remessa(&s, r);
    s.selecionar_blocos(&[malha]);
    s.tecla_esc();
    assert!(
        !decoracao_selecionada(&s, r),
        "o Esc de sempre limpa a seleção comum"
    );
    assert_eq!(
        s.versao_do_projeto(),
        versao,
        "nada disso sobe a versão do projeto"
    );
}

#[test]
fn dentro_do_armario_a_clique_no_b_volta_ao_nivel_inicial_e_escolhe_o_b() {
    let mut s = sessao_de_topo();
    let r = importar_glb(&mut s, &glb_do_arquiteto());
    s.enquadrar_tudo();
    let grupo = bloco_de(&s, r, "Grupo");
    let b = bloco_de(&s, r, "Armário B");
    assert!(s.abrir_blocos(r));
    clicar_em_bloco(&mut s, r, "Armário A");
    duplo_em_bloco(&mut s, r, "Porta");
    clicar_em_bloco(&mut s, r, "Armário B");
    let situ = situacao(&s);
    assert_eq!(
        (situ.nivel, situ.escolhido, situ.pode_subir),
        (Some(grupo), Some(b), false),
        "o B não está dentro do A: volta ao nível inicial e escolhe o B"
    );
}

#[test]
fn lista_escolhe_o_bloco_pelo_pai_e_recusa_a_raiz_e_o_grupo() {
    let mut s = sessao_de_topo();
    let r = importar_glb(&mut s, &glb_do_arquiteto());
    s.enquadrar_tudo();
    let raiz = bloco_de(&s, r, "Raiz");
    let grupo = bloco_de(&s, r, "Grupo");
    let a = bloco_de(&s, r, "Armário A");
    let gaveta = bloco_de(&s, r, "Gaveta");
    assert!(s.abrir_blocos(r));
    let malha = malha_da_remessa(&s, r);
    s.selecionar_blocos(&[malha]);
    assert!(
        s.escolher_bloco(gaveta),
        "a gaveta está abaixo do nível inicial"
    );
    let situ = situacao(&s);
    assert_eq!(
        (situ.nivel, situ.escolhido, situ.pode_subir),
        (Some(a), Some(gaveta), true),
        "o nível vai para o pai da gaveta, o A"
    );
    assert!(
        !decoracao_selecionada(&s, r),
        "escolher pela lista limpa a seleção comum"
    );
    assert!(!s.escolher_bloco(raiz), "a raiz é recusada");
    assert!(!s.escolher_bloco(grupo), "o grupo é recusado");
    assert_eq!(situacao(&s), situ, "a recusa não muda nada");
}

#[test]
fn clique_numa_segunda_remessa_abre_a_segunda() {
    let mut s = sessao_de_topo();
    let r1 = importar_glb(&mut s, &glb_do_arquiteto());
    let r2 = importar_glb(&mut s, &glb_de_caixas(&[("Caixa", [600.0, 600.0, 800.0])]));
    encaixar_em(&mut s, r2, 3000.0, 0.0, 0.0);
    s.enquadrar_tudo();
    assert!(s.abrir_blocos(r1));
    clicar_em_bloco(&mut s, r1, "Armário A");
    assert_eq!(situacao(&s).remessa, r1, "o painel é da primeira");
    clicar_em_bloco(&mut s, r2, "Caixa");
    let situ = situacao(&s);
    assert_eq!(situ.remessa, r2, "o clique na outra remessa abre a outra");
    assert_eq!(
        situ.escolhido,
        Some(bloco_de(&s, r2, "Caixa")),
        "e escolhe o bloco clicado"
    );
}

#[test]
fn tirar_tudo_do_arquiteto_fecha_o_painel() {
    let mut s = sessao_de_topo();
    let r = importar_glb(&mut s, &glb_do_arquiteto());
    assert!(s.abrir_blocos(r));
    s.tirar_do_arquiteto(r, TirarDoArquiteto::Tudo)
        .expect("tirar tudo");
    assert!(
        s.blocos_abertos().is_none(),
        "a remessa saiu do projeto: o painel fecha"
    );
}

#[test]
fn desfazer_a_importacao_fecha_o_painel_e_o_refazer_nao_reabre() {
    let mut s = sessao_de_topo();
    let r = importar_glb(&mut s, &glb_do_arquiteto());
    assert!(s.abrir_blocos(r));
    s.desfazer().expect("desfazer a importação");
    assert!(
        s.blocos_abertos().is_none(),
        "sem a remessa, o painel fecha"
    );
    s.refazer().expect("refazer a importação");
    assert!(
        s.blocos_abertos().is_none(),
        "refazer a remessa não reabre o painel"
    );
}

#[test]
fn com_o_painel_fechado_a_travada_nao_seleciona_e_a_mensagem_e_exata() {
    let mut s = sessao_de_topo();
    let r = importar_glb(&mut s, &glb_do_arquiteto());
    s.enquadrar_tudo();
    s.travar_do_arquiteto(r).expect("travar");
    clicar_em_bloco(&mut s, r, "Armário A");
    assert!(
        !decoracao_selecionada(&s, r),
        "o clique não seleciona a travada"
    );
    assert_eq!(
        s.mensagem(),
        "Este é o modelo do arquiteto. No menu Exibir, abra Modelo do arquiteto para escolher um bloco."
    );
    duplo_em_bloco(&mut s, r, "Armário A");
    assert!(
        !decoracao_selecionada(&s, r),
        "o duplo clique não seleciona"
    );
    let id = id_da_malha(&mut s, r);
    s.duplo_clique(id);
    assert!(
        !decoracao_selecionada(&s, r),
        "o duplo clique sem pixel não seleciona"
    );
    let (w, h) = s.viewport();
    s.selecionar_caixa((0.0, 0.0), (w, h), Modificadores::default());
    assert!(!decoracao_selecionada(&s, r), "a caixa não pega a travada");
    assert!(s.blocos_abertos().is_none(), "nada abriu o painel");
}

#[test]
fn com_o_painel_fechado_a_destravada_seleciona_arrasta_e_a_caixa_pega_como_antes() {
    let mut s = sessao_de_topo();
    let r = importar_glb(&mut s, &glb_do_arquiteto());
    s.enquadrar_tudo();
    clicar_em_bloco(&mut s, r, "Armário A");
    assert!(decoracao_selecionada(&s, r), "destravada seleciona");
    let id = id_da_malha(&mut s, r);
    assert!(s.alvo_arrastavel_no_id(id).is_some(), "destravada arrasta");
    s.tecla_esc();
    let (w, h) = s.viewport();
    s.selecionar_caixa((0.0, 0.0), (w, h), Modificadores::default());
    assert!(
        decoracao_selecionada(&s, r),
        "com o painel fechado a caixa pega a destravada"
    );
}

#[test]
fn com_o_painel_aberto_a_caixa_nao_pega_a_destravada_mas_pega_o_movel() {
    let mut s = sessao_de_topo();
    let r = importar_glb(&mut s, &glb_do_arquiteto());
    let movel = s
        .inserir_movel_de_partida(&pedido(PontoDePartida::Balcao), &catalogo())
        .expect("móvel");
    s.enquadrar_tudo();
    assert!(s.abrir_blocos(r));
    let (w, h) = s.viewport();
    s.selecionar_caixa((0.0, 0.0), (w, h), Modificadores::default());
    assert!(
        !decoracao_selecionada(&s, r),
        "o painel aberto não deixa a caixa pegar a destravada"
    );
    assert!(
        s.selecao().contem(Item::Movel(movel)),
        "a caixa pega o móvel"
    );
}

#[test]
fn movel_na_frente_clique_seleciona_o_movel_e_solta_o_bloco() {
    let mut s = sessao_de_topo();
    let r = importar_glb(&mut s, &glb_do_arquiteto());
    let movel = s
        .inserir_movel_de_partida(&pedido(PontoDePartida::Balcao), &catalogo())
        .expect("móvel");
    s.enquadrar_tudo();
    assert!(s.abrir_blocos(r));
    clicar_em_bloco(&mut s, r, "Armário A");
    assert_eq!(
        situacao(&s).escolhido,
        Some(bloco_de(&s, r, "Armário A")),
        "precondição: o A está escolhido"
    );
    let (x, y, id) = pixel_do_movel(&mut s, movel);
    s.clicar_em(id, x, y, Modificadores::default());
    assert_eq!(
        situacao(&s).escolhido,
        None,
        "o clique no móvel solta o bloco"
    );
    assert!(
        s.selecao().contem(Item::Movel(movel)),
        "o móvel é o selecionado"
    );
}

#[test]
fn com_corte_ligado_o_plano_de_cima_deixa_o_de_baixo_ganhar_o_topo() {
    let mut s = sessao_de_topo();
    let de_baixo = importar_glb(
        &mut s,
        &glb_de_caixas(&[("Armário", [600.0, 600.0, 800.0])]),
    );
    let de_cima = importar_glb(
        &mut s,
        &glb_de_caixas(&[("Armário", [600.0, 600.0, 800.0])]),
    );
    encaixar_em(&mut s, de_cima, 0.0, 0.0, 1000.0);
    s.enquadrar_tudo();
    // O topo do armário de cima, na vista: a mesma posição (x, y) serve para o de baixo, que tem a mesma base.
    let (x, y) = pixel_do_topo(&mut s, de_cima, "Armário");
    let topo = |s: &mut Sessao| s.bloco_sob_o_cursor(x, y).map(|(r, _)| r);
    assert_eq!(
        topo(&mut s),
        Some(de_cima),
        "sem corte, o clique no topo pega a remessa de cima"
    );
    s.alternar_corte_3d();
    assert!(s.definir_altura_corte_3d(900.0), "a cota 900 mm é aceita");
    assert_eq!(
        topo(&mut s),
        Some(de_baixo),
        "com o corte em 900 mm, o plano mantém o de baixo e ele ganha o clique"
    );
}
