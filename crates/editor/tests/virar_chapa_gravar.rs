//! Virar chapa, a gravação (V2b, sentada A): a transação que troca o desenho pela chapa. Medidas inventadas, em
//! milímetros; a tolerância é de 0,001 mm, salvo onde o teste diz outra. Os ajudantes são os de `tests/virar_chapa.rs`.

use editor::Sessao;
use editor::virar_chapa::{Conversao, DestinoDaConversao};
use modelo::{
    Ambiente, Id, Material, Medida, Nivel, ObjetoLivre, Projeto, TipoMaterial, Transformacao,
};
use modelo_livre::pintar::{Quais, Tinta, pintar};
use modelo_livre::{AlvoRef, ModeloLivre, desenho, para_geometria, puxar};

/// Ponto em milímetros, convertido para metros (o núcleo trabalha em metros).
fn pm(x: f64, y: f64, z: f64) -> modelo_livre::DVec3 {
    modelo_livre::DVec3::new(x, y, z) / 1000.0
}

fn perto(a: f64, b: f64, tol: f64) -> bool {
    (a - b).abs() <= tol
}

/// Uma chapa do projeto: espessura `espessura`, comprimento 2750 e largura 1850 mm (inventados).
fn chapa(nome: &str, espessura: Medida, tem_veio: bool) -> Material {
    Material {
        nome: nome.into(),
        codigo: nome.into(),
        revisao: 1,
        codigos_externos: Default::default(),
        tipo: TipoMaterial::Chapa {
            espessura,
            comprimento: Medida::de_decimos(27500),
            largura: Medida::de_decimos(18500),
            tem_veio,
            refilo: Medida::ZERO,
        },
        cor: Some([10, 20, 30]),
        textura: None,
        aparencia: None,
    }
}

/// Um projeto com os `materiais` dados, e os ids deles na mesma ordem.
fn projeto_com(materiais: Vec<Material>) -> (Projeto, Vec<Id<Material>>) {
    let mut p = Projeto::novo("Teste");
    let (ids, _) = p
        .transacao("materiais", |tx| {
            Ok(materiais
                .into_iter()
                .map(|mat| tx.inserir(mat))
                .collect::<Vec<_>>())
        })
        .expect("materiais");
    (p, ids)
}

/// Puxa a face `f` para cima por `esp_mm` (a face de baixo do desenho fica no chão).
fn puxa_para_cima(m: &mut ModeloLivre, f: u32, esp_mm: f64) {
    let s = if m.modelo().normal(f).z > 0.0 {
        esp_mm / 1000.0
    } else {
        -esp_mm / 1000.0
    };
    puxar::puxar(m, f, s, None).expect("puxa");
}

/// Caixa no chão, `comp` × `larg` mm, com o canto em (0, 0, 0), puxada `esp_mm` para cima.
fn caixa(comp: f64, larg: f64, esp_mm: f64) -> ModeloLivre {
    let mut m = ModeloLivre::novo();
    let cantos = [
        pm(0.0, 0.0, 0.0),
        pm(comp, 0.0, 0.0),
        pm(comp, larg, 0.0),
        pm(0.0, larg, 0.0),
    ];
    let f = desenho::desenhar_retangulo(&mut m, None, cantos, None)
        .expect("retângulo")
        .faces[0];
    puxa_para_cima(&mut m, f, esp_mm);
    m
}

/// Três caixas separadas (600 × 400 × 18 mm), cada uma 1000 mm à direita da anterior.
fn tres_caixas() -> ModeloLivre {
    let mut m = ModeloLivre::novo();
    for i in 0..3 {
        let x = f64::from(i) * 1000.0;
        let cantos = [
            pm(x, 0.0, 0.0),
            pm(x + 600.0, 0.0, 0.0),
            pm(x + 600.0, 400.0, 0.0),
            pm(x, 400.0, 0.0),
        ];
        let f = desenho::desenhar_retangulo(&mut m, None, cantos, None)
            .expect("retângulo")
            .faces[0];
        puxa_para_cima(&mut m, f, 18.0);
    }
    m
}

/// Pinta todas as faces do modelo com o material `mat` do projeto.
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

/// Posição de teste: fora da origem e girada 30 graus em Z.
fn posicao_de_teste() -> Transformacao {
    Transformacao {
        translacao: [1000.0, 200.0, 850.0],
        ..Transformacao::rotacao_z(30.0)
    }
}

/// A sessão do projeto `p` com o objeto livre `m` na posição `posicao`, no nível de elevação `nivel_mm` se há. Devolve
/// a sessão e o id do objeto.
fn sessao_com_objeto(
    mut p: Projeto,
    m: &ModeloLivre,
    posicao: Transformacao,
    nivel_mm: Option<f64>,
) -> (Sessao, Id<ObjetoLivre>) {
    let geometria = para_geometria(m).expect("geometria");
    let (id, _) = p
        .transacao("objeto", |tx| {
            let nivel = nivel_mm.map(|elevacao| {
                tx.inserir(Nivel {
                    nome: "Térreo".into(),
                    elevacao,
                    pe_direito: 2700.0,
                    ordem: 0,
                    etiquetas: vec![],
                })
            });
            let ambiente = tx.inserir(Ambiente {
                codigo: 0,
                nome: "Sala".into(),
                pe_direito: 2700.0,
                ordem: 0,
                nivel,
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

/// A assinatura de uma face: a posição (em nanômetros, arredondada) de cada vértice do laço externo.
fn assinatura_da_face(m: &ModeloLivre, f: u32) -> Vec<[i64; 3]> {
    let modelo = m.modelo();
    let face = modelo.faces.get(&f).expect("face");
    face.outer
        .iter()
        .map(|v| {
            let p = modelo.vertices[v].p;
            [p.x, p.y, p.z].map(|c| (c * 1e9).round() as i64)
        })
        .collect()
}

/// Os cantos da chapa na obra, e os vértices da peça na obra, para comparar.
fn cantos_da_chapa(comp: f64, larg: f64, esp: f64) -> Vec<[f64; 3]> {
    let mut saida = Vec::new();
    for x in [0.0, comp] {
        for y in [0.0, larg] {
            for z in [0.0, esp] {
                saida.push([x, y, z]);
            }
        }
    }
    saida
}

#[test]
fn caixa_600_400_18_sozinha_vira_movel_com_chapa_e_o_objeto_some() {
    let (p, ids) = projeto_com(vec![chapa("Chapa branca", Medida::de_decimos(180), false)]);
    let mut m = caixa(600.0, 400.0, 18.0);
    pinta_tudo(&mut m, ids[0]);
    let (mut s, objeto) = sessao_com_objeto(p, &m, posicao_de_teste(), None);
    let ambiente = s
        .projeto()
        .modelos_livres()
        .obter(objeto)
        .expect("objeto")
        .ambiente;
    let conv: Conversao = s.preparar_virar_chapa(objeto, None).expect("prepara");
    s.entrar_na_edicao_livre(objeto).expect("entra na edição");

    let r = s
        .virar_chapa(&conv, DestinoDaConversao::MovelNovo)
        .expect("vira chapa");

    let movel = s.projeto().moveis().obter(r.movel).expect("móvel novo");
    assert_ne!(movel.numero, 0, "o móvel leva número fixo");
    assert_eq!(movel.nome, "Caixa", "o nome do desenho");
    assert_eq!(movel.ambiente, ambiente, "o ambiente do desenho");
    assert_eq!(r.chapas.len(), 1);
    let chapa_gravada = s.projeto().chapas().obter(r.chapas[0]).expect("chapa");
    assert_ne!(chapa_gravada.numero, 0, "a chapa leva número de peça");
    assert_eq!(chapa_gravada.comprimento.um(), 600_000);
    assert_eq!(chapa_gravada.largura.um(), 400_000);
    assert_eq!(chapa_gravada.espessura.um(), 18_000);
    assert!(
        s.projeto().modelos_livres().obter(objeto).is_none(),
        "o objeto livre some"
    );
    assert!(r.desenho_acabou);
    assert!(s.editando_livre().is_none(), "o modo fecha");
    let selecionados: Vec<_> = s.selecao().itens().collect();
    assert_eq!(
        selecionados.len(),
        1,
        "só o móvel fica selecionado: {selecionados:?}"
    );
}

#[test]
fn oito_cantos_da_chapa_na_obra_sao_os_da_peca_com_cota_do_nivel() {
    // Ambiente no nível de 2800 mm: a posição do móvel na obra soma a cota.
    let (p, ids) = projeto_com(vec![chapa("Chapa branca", Medida::de_decimos(180), false)]);
    for esp_mm in [18.0, 18.04] {
        let mut m = caixa(600.0, 400.0, esp_mm);
        pinta_tudo(&mut m, ids[0]);
        let (mut s, objeto) = sessao_com_objeto(p.clone(), &m, posicao_de_teste(), Some(2800.0));
        let obra_do_objeto = s.projeto().posicao_do_modelo_livre_na_obra(
            s.projeto().modelos_livres().obter(objeto).expect("objeto"),
        );
        let pecas: Vec<[f64; 3]> = m
            .modelo()
            .vertices
            .values()
            .map(|v| obra_do_objeto.aplicar([v.p.x * 1000.0, v.p.y * 1000.0, v.p.z * 1000.0]))
            .collect();
        let conv = s.preparar_virar_chapa(objeto, None).expect("prepara");
        let r = s
            .virar_chapa(&conv, DestinoDaConversao::MovelNovo)
            .expect("vira chapa");

        let movel = s.projeto().moveis().obter(r.movel).expect("móvel");
        let movel_na_obra = s.projeto().posicao_do_movel_na_obra(movel);
        let chapa_gravada = s.projeto().chapas().obter(r.chapas[0]).expect("chapa");
        let na_obra = movel_na_obra.compor(&chapa_gravada.posicao);
        let normal = na_obra.aplicar_vetor([0.0, 0.0, 1.0]);
        assert!(
            normal[2] > 0.999,
            "a normal da chapa sai para cima: {normal:?}"
        );

        let distancia_ao_mais_perto = |q: [f64; 3]| {
            pecas
                .iter()
                .map(|v| {
                    ((v[0] - q[0]).powi(2) + (v[1] - q[1]).powi(2) + (v[2] - q[2]).powi(2)).sqrt()
                })
                .fold(f64::INFINITY, f64::min)
        };
        for [x, y, z] in cantos_da_chapa(600.0, 400.0, 18.0) {
            let canto = na_obra.aplicar([x, y, z]);
            let d = distancia_ao_mais_perto(canto);
            if esp_mm == 18.0 {
                assert!(d <= 0.001, "canto {canto:?} longe da peça {d} mm");
            } else if z == 18.0 {
                // A face principal fica no lugar: 18,04 mm, sem desvio.
                assert!(d <= 0.001, "face principal {canto:?} longe da peça {d} mm");
            } else {
                // O verso sobe 0,04 mm, a diferença de espessura.
                assert!(
                    perto(d, 0.04, 0.001),
                    "verso {canto:?} a {d} mm da peça, devia 0,04"
                );
            }
        }
    }
}

#[test]
fn converter_uma_de_tres_pecas_deixa_as_outras_como_estavam() {
    let (p, _) = projeto_com(vec![]);
    let m = tres_caixas();
    let (mut s, objeto) = sessao_com_objeto(p, &m, posicao_de_teste(), None);
    let todas = s.preparar_virar_chapa(objeto, None).expect("prepara");
    assert_eq!(todas.linhas().len(), 3, "três peças");
    let antes: Vec<Vec<Vec<[i64; 3]>>> = todas.linhas()[1..]
        .iter()
        .map(|l| l.faces.iter().map(|f| assinatura_da_face(&m, *f)).collect())
        .collect();

    let primeira = todas.linhas()[0].faces[0];
    let escolha = s
        .preparar_virar_chapa(objeto, Some(&[AlvoRef::Face(primeira)]))
        .expect("prepara a escolha");
    assert_eq!(escolha.linhas().len(), 1, "a escolha pega uma peça");
    let r = s
        .virar_chapa(&escolha, DestinoDaConversao::MovelNovo)
        .expect("vira chapa");
    assert_eq!(r.chapas.len(), 1);
    assert!(!r.desenho_acabou, "sobram duas peças");

    let depois_geometria = s
        .projeto()
        .modelos_livres()
        .obter(objeto)
        .expect("o objeto continua")
        .geometria
        .clone();
    let (depois, _) = modelo_livre::de_geometria(&depois_geometria).expect("abre");
    let depois_das_outras: Vec<Vec<Vec<[i64; 3]>>> = todas.linhas()[1..]
        .iter()
        .map(|l| {
            l.faces
                .iter()
                .map(|f| assinatura_da_face(&depois, *f))
                .collect()
        })
        .collect();
    assert_eq!(
        antes, depois_das_outras,
        "as duas peças que ficam têm as mesmas faces e vértices"
    );
    assert!(s.escolhidos_livres().is_empty(), "a escolha some");
}
