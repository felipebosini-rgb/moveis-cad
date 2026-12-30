//! Virar chapa, o realce na 3D (sentada A da V3a): a linha escolhida na janela aparece em azul, fora e dentro do
//! modo de edição. Medidas inventadas, em milímetros; o nível fica em 850 mm. Os ajudantes imitam os de
//! `tests/virar_chapa.rs`.

use std::collections::BTreeSet;

use editor::Modificadores;
use editor::Sessao;
use editor::virar_chapa::DestinoDaConversao;
use modelo::{
    Ambiente, Id, Material, Medida, Nivel, ObjetoLivre, Projeto, TipoMaterial, Transformacao,
};
use modelo_livre::pintar::{Quais, Tinta, pintar};
use modelo_livre::{AlvoRef, DVec3, ModeloLivre, desenho, para_geometria, puxar};
use vista3d::ReferenciaObjeto;
use vista3d::matematica::V3;

/// A cor do realce da conversão (`AZUL_DO_REALCE` no código): mais forte que a da face escolhida.
const AZUL: [u8; 4] = [40, 100, 230, 170];

/// A cor da face escolhida (`AZUL_DA_FACE` no código), que o realce não usa.
const AZUL_DA_FACE: [u8; 4] = [40, 100, 230, 70];

/// A cor das arestas do realce e da aresta escolhida (`AZUL_DA_ARESTA` no código).
const AZUL_DA_ARESTA: [u8; 4] = [30, 100, 255, 255];

/// Triângulos do realce de uma caixa: as 6 faces (12 triângulos) e as 12 arestas do contorno delas (24 triângulos).
const DESTAQUES_DO_REALCE: usize = 36;

/// Elevação do nível da sala, em mm (inventada): a cota que a posição do objeto soma.
const NIVEL_MM: f64 = 850.0;

/// Ponto em milímetros, convertido para metros (o núcleo trabalha em metros).
fn pm(x: f64, y: f64, z: f64) -> DVec3 {
    DVec3::new(x, y, z) / 1000.0
}

/// A chapa do projeto: 18 mm, 2750 × 1850 mm (inventada), sem veio.
fn chapa() -> Material {
    Material {
        nome: "Chapa de teste".into(),
        codigo: "CHT-18".into(),
        revisao: 1,
        codigos_externos: Default::default(),
        tipo: TipoMaterial::Chapa {
            espessura: Medida::de_mm(18.0).expect("medida"),
            comprimento: Medida::de_decimos(27500),
            largura: Medida::de_decimos(18500),
            tem_veio: false,
            refilo: Medida::ZERO,
        },
        cor: Some([10, 20, 30]),
        textura: None,
        aparencia: None,
    }
}

/// Uma caixa de 600 × 400 × 18 mm com o canto em (`x_mm`, 0, 0), puxada para cima. Devolve as faces dela.
fn caixa_em(m: &mut ModeloLivre, x_mm: f64) -> Vec<u32> {
    let antes: BTreeSet<u32> = m.modelo().faces.keys().copied().collect();
    let cantos = [
        pm(x_mm, 0.0, 0.0),
        pm(x_mm + 600.0, 0.0, 0.0),
        pm(x_mm + 600.0, 400.0, 0.0),
        pm(x_mm, 400.0, 0.0),
    ];
    let f = desenho::desenhar_retangulo(m, None, cantos, None)
        .expect("retângulo")
        .faces[0];
    let s = if m.modelo().normal(f).z > 0.0 {
        0.018
    } else {
        -0.018
    };
    puxar::puxar(m, f, s, None).expect("puxa");
    let depois: BTreeSet<u32> = m.modelo().faces.keys().copied().collect();
    depois.difference(&antes).copied().collect()
}

/// Pinta todas as faces de `m` com `mat` do projeto.
fn pinta_tudo(m: &mut ModeloLivre, mat: Id<Material>) {
    let faces: Vec<u32> = m.modelo().faces.keys().copied().collect();
    pintar(
        m,
        &faces,
        Some(&Tinta::do_projeto(mat, [10, 20, 30])),
        Quais::Todas,
        None,
    )
    .expect("pinta");
}

/// A sessão de um projeto com o objeto livre `m` na posição `posicao`, numa sala do nível de 850 mm.
fn sessao_do_objeto(
    mut p: Projeto,
    m: &ModeloLivre,
    posicao: Transformacao,
) -> (Sessao, Id<ObjetoLivre>) {
    let geometria = para_geometria(m).expect("geometria");
    let (id, _) = p
        .transacao("objeto", |tx| {
            let nivel = tx.inserir(Nivel {
                nome: "Térreo".into(),
                elevacao: NIVEL_MM,
                pe_direito: 2700.0,
                ordem: 0,
                etiquetas: vec![],
            });
            let ambiente = tx.inserir(Ambiente {
                codigo: 0,
                nome: "Sala".into(),
                pe_direito: 2700.0,
                ordem: 0,
                nivel: Some(nivel),
                etiquetas: vec![],
            });
            Ok(tx.inserir(ObjetoLivre {
                ambiente,
                nome: "Caixa".into(),
                posicao,
                geometria: geometria.clone(),
                etiquetas: Vec::new(),
            }))
        })
        .expect("objeto");
    (Sessao::com_projeto(p), id)
}

/// Um projeto com a chapa, e o id dela.
fn projeto_com_chapa() -> (Projeto, Id<Material>) {
    let mut p = Projeto::novo("Teste");
    let (mat, _) = p
        .transacao("materiais", |tx| Ok(tx.inserir(chapa())))
        .expect("material");
    (p, mat)
}

/// Uma caixa pintada na posição (1000, 200, 0) mm: a obra põe o canto em (1000, 200, 850).
fn sessao_com_caixa() -> (Sessao, Id<ObjetoLivre>, Vec<u32>) {
    let (p, mat) = projeto_com_chapa();
    let mut m = ModeloLivre::novo();
    let faces = caixa_em(&mut m, 0.0);
    pinta_tudo(&mut m, mat);
    let posicao = Transformacao {
        translacao: [1000.0, 200.0, 0.0],
        ..Transformacao::identidade()
    };
    let (mut s, id) = sessao_do_objeto(p, &m, posicao);
    s.definir_viewport(1000.0, 800.0);
    s.enquadrar_selecao();
    (s, id, faces)
}

/// Pixel de um ponto da obra na vista atual da sessão.
fn pixel(s: &mut Sessao, p: V3) -> (f64, f64) {
    let (w, h) = s.viewport();
    let m = s.camera_vista().matriz_visao_projecao(w / h);
    let (x, y, _) = vista3d::projetar_com(&m, p, w, h).expect("ponto visível");
    (x, y)
}

#[test]
fn fora_do_modo_seis_faces_realcadas_dao_doze_triangulos_azuis_na_obra() {
    let (mut s, id, faces) = sessao_com_caixa();
    assert_eq!(s.editando_livre(), None, "fora do modo");
    assert!(s.destaques_livres().is_empty(), "sem realce, sem destaque");

    s.realcar_conversao(id, &faces);
    let d = s.destaques_livres();
    assert_eq!(d.len(), DESTAQUES_DO_REALCE, "faces e arestas: {d:?}");
    let das_faces: Vec<_> = d.iter().filter(|t| t.cor == AZUL).collect();
    assert_eq!(
        das_faces.len(),
        12,
        "seis faces, dois triângulos cada: {d:?}"
    );
    let das_arestas = d.iter().filter(|t| t.cor == AZUL_DA_ARESTA).count();
    assert_eq!(das_arestas, 24, "12 arestas, dois triângulos cada: {d:?}");

    // A caixa, na obra: x de 1000 a 1600, y de 200 a 600, z de 850 a 868 mm. A folga é a da face (0,5 mm).
    // As arestas saem uns 3 px para fora da caixa, por isso a conferência é só das faces.
    let perto_de_um_dos_dois = |v: f64, a: f64, b: f64| (v - a).abs().min((v - b).abs());
    for t in das_faces.iter() {
        for v in [t.a, t.b, t.c] {
            assert!(
                perto_de_um_dos_dois(v[0], 1000.0, 1600.0) <= 0.6,
                "x fora da caixa: {v:?}"
            );
            assert!(
                perto_de_um_dos_dois(v[1], 200.0, 600.0) <= 0.6,
                "y fora da caixa: {v:?}"
            );
            assert!(
                perto_de_um_dos_dois(v[2], NIVEL_MM, NIVEL_MM + 18.0) <= 0.6,
                "z fora da caixa: {v:?}"
            );
        }
    }
    let zs: Vec<f64> = d.iter().flat_map(|t| [t.a[2], t.b[2], t.c[2]]).collect();
    assert!(
        zs.iter().any(|z| (z - NIVEL_MM).abs() <= 0.6),
        "fundo no nível"
    );
    assert!(
        zs.iter().any(|z| (z - (NIVEL_MM + 18.0)).abs() <= 0.6),
        "topo no nível"
    );
}

#[test]
fn tirar_o_realce_volta_a_zero_e_lista_vazia_tambem_tira() {
    let (mut s, id, faces) = sessao_com_caixa();
    s.realcar_conversao(id, &faces);
    assert_eq!(s.destaques_livres().len(), DESTAQUES_DO_REALCE);
    s.tirar_realce_da_conversao();
    assert!(s.destaques_livres().is_empty(), "tirado: zero");
    s.realcar_conversao(id, &faces);
    s.realcar_conversao(id, &[]);
    assert!(s.destaques_livres().is_empty(), "lista vazia tira");
}

#[test]
fn no_modo_so_o_realce_aparece_e_a_escolha_volta_quando_ele_sai() {
    let (mut s, id, faces) = sessao_com_caixa();
    s.entrar_na_edicao_livre(id).expect("entra");
    s.enquadrar_selecao();

    // Clique no centro da face de cima (a de maior altura da caixa), visível pela câmera da sessão.
    let cid = s
        .cena()
        .id_de(ReferenciaObjeto::ModeloLivre { objeto: id })
        .expect("na cena");
    let caixa = s.cena().objeto(cid).expect("objeto").caixa;
    let topo = [
        (caixa.min[0] + caixa.max[0]) / 2.0,
        (caixa.min[1] + caixa.max[1]) / 2.0,
        caixa.max[2],
    ];
    let p = pixel(&mut s, topo);
    s.clicar_na_edicao_livre(p, Modificadores::default(), 1);
    assert_eq!(s.escolhidos_livres().len(), 1, "o clique escolheu uma face");
    let escolha = s.escolhidos_livres();
    assert_eq!(s.destaques_livres().len(), 2, "a escolha: dois triângulos");

    s.realcar_conversao(id, &faces);
    let com_realce = s.destaques_livres();
    assert_eq!(
        com_realce.len(),
        DESTAQUES_DO_REALCE,
        "com o realce, só o realce: a escolha não aparece"
    );
    assert!(
        com_realce.iter().all(|t| t.cor != AZUL_DA_FACE),
        "a face escolhida não aparece com o realce"
    );

    s.tirar_realce_da_conversao();
    assert_eq!(s.destaques_livres().len(), 2, "sem realce, a escolha volta");
    assert_eq!(s.escolhidos_livres(), escolha, "a escolha continua a mesma");
}

#[test]
fn realcar_nao_muda_o_projeto_nem_o_historico() {
    let (mut s, id, faces) = sessao_com_caixa();
    let versao = s.versao_do_projeto();
    let pode_desfazer = s.pode_desfazer();
    s.realcar_conversao(id, &faces);
    s.tirar_realce_da_conversao();
    assert_eq!(s.versao_do_projeto(), versao, "o projeto não mudou");
    assert_eq!(s.pode_desfazer(), pode_desfazer, "o histórico não mudou");
    assert!(s.projeto().modelos_livres().obter(id).is_some());
}

#[test]
fn objeto_que_saiu_ou_face_que_nao_existe_nao_da_nada_e_nao_da_panic() {
    let (mut s, id, faces) = sessao_com_caixa();
    s.realcar_conversao(id, &[9999]);
    assert!(s.destaques_livres().is_empty(), "face que não existe: nada");

    s.apagar_modelo_livre(id).expect("apagar");
    s.realcar_conversao(id, &faces);
    assert!(
        s.destaques_livres().is_empty(),
        "objeto que saiu do projeto: nada"
    );
}

#[test]
fn converter_tira_o_realce_mesmo_com_o_objeto_que_sobra() {
    // Duas caixas no mesmo objeto: realça a segunda e converte só a primeira. A segunda continua no desenho, e o
    // realce não pode sobreviver à conversão.
    let (p, mat) = projeto_com_chapa();
    let mut m = ModeloLivre::novo();
    let primeira = caixa_em(&mut m, 0.0);
    let segunda = caixa_em(&mut m, 1000.0);
    pinta_tudo(&mut m, mat);
    let (mut s, id) = sessao_do_objeto(p, &m, Transformacao::identidade());

    s.realcar_conversao(id, &segunda);
    assert_eq!(
        s.destaques_livres().len(),
        DESTAQUES_DO_REALCE,
        "a segunda caixa realçada"
    );

    let conv = s
        .preparar_virar_chapa(id, Some(&[AlvoRef::Face(primeira[0])]))
        .expect("prepara a primeira caixa");
    s.virar_chapa(&conv, DestinoDaConversao::MovelNovo, None)
        .expect("vira chapa");
    assert!(
        s.projeto().modelos_livres().obter(id).is_some(),
        "o objeto ficou: a segunda caixa sobrou"
    );
    assert!(
        s.destaques_livres().is_empty(),
        "a conversão tirou o realce"
    );
}

#[test]
fn com_realce_o_objeto_nao_leva_contorno_e_tirado_o_realce_ele_volta() {
    let (mut s, id, faces) = sessao_com_caixa();
    let cid = s
        .cena()
        .id_de(ReferenciaObjeto::ModeloLivre { objeto: id })
        .expect("na cena");
    s.clicar(cid, Modificadores::default());
    assert!(
        s.ids_destacados().contains(&cid),
        "selecionado: leva contorno"
    );

    s.realcar_conversao(id, &faces);
    assert!(
        !s.ids_destacados().contains(&cid),
        "com o realce, o id do objeto some"
    );

    s.tirar_realce_da_conversao();
    assert!(
        s.ids_destacados().contains(&cid),
        "tirado o realce, o id volta"
    );
}
