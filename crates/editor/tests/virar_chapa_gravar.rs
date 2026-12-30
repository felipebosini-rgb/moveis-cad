//! Virar chapa, a gravação (V2b, sentada A): a transação que troca o desenho pela chapa. Medidas inventadas, em
//! milímetros; a tolerância é de 0,001 mm, salvo onde o teste diz outra. Os ajudantes são os de `tests/virar_chapa.rs`.

use std::collections::BTreeSet;

use arquivo::{Abertura, Configuracao as ConfigArquivo, Documento};
use editor::Ferramenta;
use editor::Modificadores;
use editor::Sessao;
use editor::inferencia::mundo_de_metros;
use editor::selecao::Item;
use editor::virar_chapa::{Conversao, DestinoDaConversao, ErroVirarChapa, ResultadoDaConversao};
use modelo::{
    Ambiente, CODIGO_A_DEFINIR_DESENHO, Chapa, Etiqueta, Fitas, Id, Material, Medida, Movel, Nivel,
    ObjetoLivre, Origem, Papel, Projeto, Receita, TipoMaterial, Transformacao, Veio,
};
use modelo_livre::guias::guias;
use modelo_livre::pintar::{Quais, Tinta, pintar};
use modelo_livre::{
    AlvoRef, DMat4, DVec3, ModeloLivre, de_geometria, desenho, para_geometria, puxar,
};
use vista3d::ReferenciaObjeto;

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

/// Posição de teste do objeto: fora da origem e girada 30 graus em Z.
fn posicao_de_teste() -> Transformacao {
    Transformacao {
        translacao: [1000.0, 200.0, 850.0],
        ..Transformacao::rotacao_z(30.0)
    }
}

/// Um móvel que a cena põe no projeto antes de a sessão abrir.
struct MovelDeTeste {
    nome: &'static str,
    /// No ambiente "Quarto", e não no da sala do desenho.
    outro_ambiente: bool,
    posicao: Transformacao,
    receita: Option<Receita>,
    /// Uma chapa do móvel, com este material (chapa de 18 × 600 × 400 mm, inventada).
    chapa: Option<Id<Material>>,
}

/// A cena de um teste: a sessão, o objeto do desenho, a sala, os móveis e as chapas que os móveis trazem.
struct Cena {
    sessao: Sessao,
    objeto: Id<ObjetoLivre>,
    sala: Id<Ambiente>,
    moveis: Vec<Id<Movel>>,
    chapas: Vec<Id<Chapa>>,
}

/// Abre a sessão do projeto `p` com o objeto livre `m` (na posição `posicao`, com a etiqueta "Cozinha") e os `moveis`.
/// Com `nivel_mm`, a sala fica nesse nível.
fn cena(
    mut p: Projeto,
    m: &ModeloLivre,
    posicao: Transformacao,
    moveis: Vec<MovelDeTeste>,
    nivel_mm: Option<f64>,
) -> Cena {
    let geometria = para_geometria(m).expect("geometria");
    let ((objeto, sala, ids_moveis, ids_chapas), _) = p
        .transacao("cena", |tx| {
            let nivel = nivel_mm.map(|elevacao| {
                tx.inserir(Nivel {
                    nome: "Térreo".into(),
                    elevacao,
                    pe_direito: 2700.0,
                    ordem: 0,
                    etiquetas: vec![],
                })
            });
            let sala = tx.inserir(Ambiente {
                codigo: 0,
                nome: "Sala".into(),
                pe_direito: 2700.0,
                ordem: 0,
                nivel,
                etiquetas: vec![],
            });
            let quarto = tx.inserir(Ambiente {
                codigo: 0,
                nome: "Quarto".into(),
                pe_direito: 2700.0,
                ordem: 1,
                nivel: None,
                etiquetas: vec![],
            });
            let cozinha = tx.inserir(Etiqueta {
                nome: "Cozinha".into(),
                cor: [1, 2, 3],
                visivel: true,
            });
            let objeto = tx.inserir(ObjetoLivre {
                ambiente: sala,
                nome: "Caixa".into(),
                posicao,
                geometria: geometria.clone(),
                etiquetas: vec![cozinha],
            });
            let mut ids_moveis = Vec::new();
            let mut ids_chapas = Vec::new();
            for mv in moveis {
                let movel = tx.inserir_movel(Movel {
                    proximo_numero_peca: 1,
                    ambiente: if mv.outro_ambiente { quarto } else { sala },
                    nome: mv.nome.into(),
                    posicao: mv.posicao,
                    receita: mv.receita,
                    ajustes: vec![],
                    encostado_em: None,
                    etiquetas: vec![],
                    numero: 0,
                    bancada: None,
                });
                if let Some(material) = mv.chapa {
                    ids_chapas.push(tx.inserir(Chapa {
                        numero: 0,
                        movel,
                        nome: None,
                        origem: Origem::Manual,
                        papel: Papel::Outro("Lateral".into()),
                        comprimento: Medida::de_mm(600.0).expect("medida"),
                        largura: Medida::de_mm(400.0).expect("medida"),
                        espessura: Medida::de_mm(18.0).expect("medida"),
                        material,
                        veio: Veio::Indiferente,
                        fitas: Fitas::default(),
                        usinagens: vec![],
                        posicao: Transformacao::identidade(),
                        etiquetas: vec![],
                    }));
                }
                ids_moveis.push(movel);
            }
            Ok((objeto, sala, ids_moveis, ids_chapas))
        })
        .expect("cena");
    Cena {
        sessao: Sessao::com_projeto(p),
        objeto,
        sala,
        moveis: ids_moveis,
        chapas: ids_chapas,
    }
}

/// Os vértices da peça (do modelo `m`) levados à obra pela posição `obra_do_objeto`, em milímetros.
fn pecas_na_obra(m: &ModeloLivre, obra_do_objeto: &Transformacao) -> Vec<[f64; 3]> {
    m.modelo()
        .vertices
        .values()
        .map(|v| obra_do_objeto.aplicar([v.p.x * 1000.0, v.p.y * 1000.0, v.p.z * 1000.0]))
        .collect()
}

/// A distância (mm) do ponto `q` ao vértice da peça mais perto.
fn distancia_ao_mais_perto(pecas: &[[f64; 3]], q: [f64; 3]) -> f64 {
    pecas
        .iter()
        .map(|v| ((v[0] - q[0]).powi(2) + (v[1] - q[1]).powi(2) + (v[2] - q[2]).powi(2)).sqrt())
        .fold(f64::INFINITY, f64::min)
}

/// Os oito cantos de uma chapa de `comp` × `larg` × `esp` mm, em coordenadas locais.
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

/// O projeto do exemplo, com a receita de um móvel dele e um material (de onde a receita vem).
fn projeto_do_exemplo() -> (Projeto, Receita, Id<Material>) {
    let p = editor::exemplo::projeto_de_exemplo();
    let receita = p
        .moveis()
        .iter()
        .find_map(|(_, mv)| mv.receita.clone())
        .expect("o exemplo tem um móvel com receita");
    let material = p
        .materiais()
        .iter()
        .next()
        .map(|(id, _)| id)
        .expect("o exemplo tem material");
    (p, receita, material)
}

/// O projeto como texto, para ver se uma recusa deixou tudo igual.
fn texto_do_projeto(s: &Sessao) -> String {
    serde_json::to_string(s.projeto()).expect("projeto em texto")
}

#[test]
fn caixa_600_400_18_sozinha_vira_movel_com_chapa_e_o_objeto_some() {
    let (p, ids) = projeto_com(vec![chapa("Chapa branca", Medida::de_decimos(180), false)]);
    let mut m = caixa(600.0, 400.0, 18.0);
    pinta_tudo(&mut m, ids[0]);
    let mut c = cena(p, &m, posicao_de_teste(), vec![], None);
    let s = &mut c.sessao;
    let objeto = s
        .projeto()
        .modelos_livres()
        .obter(c.objeto)
        .expect("objeto");
    let (ambiente, etiquetas) = (objeto.ambiente, objeto.etiquetas.clone());
    assert_eq!(etiquetas.len(), 1, "o objeto tem a etiqueta da cena");
    let conv: Conversao = s.preparar_virar_chapa(c.objeto, None).expect("prepara");
    s.entrar_na_edicao_livre(c.objeto).expect("entra na edição");

    let r = s
        .virar_chapa(&conv, DestinoDaConversao::MovelNovo, None)
        .expect("vira chapa");

    let movel = s.projeto().moveis().obter(r.movel).expect("móvel novo");
    assert_ne!(movel.numero, 0, "o móvel leva número fixo");
    assert_eq!(movel.nome, "Caixa", "o nome do desenho");
    assert_eq!(movel.ambiente, ambiente, "o ambiente do desenho");
    assert_eq!(
        movel.etiquetas, etiquetas,
        "a etiqueta do desenho vai para o móvel"
    );
    assert_eq!(r.chapas.len(), 1);
    let chapa_gravada = s.projeto().chapas().obter(r.chapas[0]).expect("chapa");
    assert_ne!(chapa_gravada.numero, 0, "a chapa leva número de peça");
    assert_eq!(chapa_gravada.comprimento.um(), 600_000);
    assert_eq!(chapa_gravada.largura.um(), 400_000);
    assert_eq!(chapa_gravada.espessura.um(), 18_000);
    assert!(
        s.projeto().modelos_livres().obter(c.objeto).is_none(),
        "o objeto livre some"
    );
    assert!(r.desenho_acabou);
    assert!(s.editando_livre().is_none(), "o modo fecha");
    let selecionados: Vec<Item> = s.selecao().itens().collect();
    assert_eq!(
        selecionados,
        vec![Item::Movel(r.movel)],
        "só o móvel fica selecionado"
    );
}

#[test]
fn oito_cantos_da_chapa_na_obra_sao_os_da_peca_com_cota_do_nivel() {
    // A sala no nível de 2800 mm: a posição do móvel na obra soma a cota.
    let (p, ids) = projeto_com(vec![chapa("Chapa branca", Medida::de_decimos(180), false)]);
    for esp_mm in [18.0, 18.04] {
        let mut m = caixa(600.0, 400.0, esp_mm);
        pinta_tudo(&mut m, ids[0]);
        let mut c = cena(p.clone(), &m, posicao_de_teste(), vec![], Some(2800.0));
        let s = &mut c.sessao;
        let obra_do_objeto = s.projeto().posicao_do_modelo_livre_na_obra(
            s.projeto()
                .modelos_livres()
                .obter(c.objeto)
                .expect("objeto"),
        );
        let pecas = pecas_na_obra(&m, &obra_do_objeto);
        let conv = s.preparar_virar_chapa(c.objeto, None).expect("prepara");
        let r = s
            .virar_chapa(&conv, DestinoDaConversao::MovelNovo, None)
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

        for [x, y, z] in cantos_da_chapa(600.0, 400.0, 18.0) {
            let canto = na_obra.aplicar([x, y, z]);
            let d = distancia_ao_mais_perto(&pecas, canto);
            if esp_mm == 18.0 || z == 18.0 {
                // A face principal fica no lugar (e com 18 mm, todos os cantos).
                assert!(
                    d <= 0.001,
                    "canto {canto:?} longe da peça {d} mm, espessura {esp_mm}"
                );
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
    let mut c = cena(p, &m, posicao_de_teste(), vec![], None);
    c.sessao.definir_viewport(1000.0, 800.0);
    let objeto = c.objeto;
    let s = &mut c.sessao;
    entrar_na_edicao(s, objeto);
    let todas = s.preparar_virar_chapa(c.objeto, None).expect("prepara");
    assert_eq!(todas.linhas().len(), 3, "três peças");
    let antes: Vec<Vec<Vec<[i64; 3]>>> = todas.linhas()[1..]
        .iter()
        .map(|l| l.faces.iter().map(|f| assinatura_da_face(&m, *f)).collect())
        .collect();

    clicar_no_ponto(s, objeto, v(0.3, 0.2, 0.018));
    let escolhidos = s.escolhidos_livres();
    assert!(!escolhidos.is_empty(), "o clique escolhe a peça");
    let escolha = s
        .preparar_virar_chapa(c.objeto, Some(&escolhidos))
        .expect("prepara a escolha");
    assert_eq!(escolha.linhas().len(), 1, "a escolha pega uma peça");
    let r = s
        .virar_chapa(&escolha, DestinoDaConversao::MovelNovo, None)
        .expect("vira chapa");
    assert_eq!(r.chapas.len(), 1);
    assert!(!r.desenho_acabou, "sobram duas peças");

    let depois_geometria = s
        .projeto()
        .modelos_livres()
        .obter(c.objeto)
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
    assert_eq!(depois.modelo().faces.len(), 12, "sobram 12 faces");
    assert_eq!(depois.modelo().edges.len(), 24, "24 arestas");
    assert_eq!(depois.modelo().vertices.len(), 16, "16 vértices");
    assert!(
        s.escolhidos_livres().is_empty(),
        "a escolha some com a conversão"
    );
}

#[test]
fn movel_de_destino_existente_recebe_a_chapa_nos_mesmos_cantos_com_numero_novo() {
    let (p, ids) = projeto_com(vec![chapa("Chapa branca", Medida::de_decimos(180), false)]);
    let mut m = caixa(600.0, 400.0, 18.0);
    pinta_tudo(&mut m, ids[0]);
    // O móvel de destino: girado 90 graus em Z e deslocado, com uma chapa que já tem.
    let posicao_movel = Transformacao {
        translacao: [-500.0, 900.0, 0.0],
        ..Transformacao::rotacao_z(90.0)
    };
    let moveis = vec![MovelDeTeste {
        nome: "Balcão",
        outro_ambiente: false,
        posicao: posicao_movel,
        receita: None,
        chapa: Some(ids[0]),
    }];
    let mut c = cena(p, &m, posicao_de_teste(), moveis, None);
    let s = &mut c.sessao;
    let movel_do_teste = c.moveis[0];
    let antes = s
        .projeto()
        .moveis()
        .obter(movel_do_teste)
        .expect("móvel")
        .clone();
    let chapa_antiga = c.chapas[0];
    let numero_chapa_antiga = s
        .projeto()
        .chapas()
        .obter(chapa_antiga)
        .expect("chapa")
        .numero;

    let obra_do_objeto = s.projeto().posicao_do_modelo_livre_na_obra(
        s.projeto()
            .modelos_livres()
            .obter(c.objeto)
            .expect("objeto"),
    );
    let pecas = pecas_na_obra(&m, &obra_do_objeto);
    let conv = s.preparar_virar_chapa(c.objeto, None).expect("prepara");
    let r = s
        .virar_chapa(&conv, DestinoDaConversao::Movel(movel_do_teste), None)
        .expect("vira chapa no móvel");

    assert_eq!(
        r.movel, movel_do_teste,
        "a chapa vai para o móvel escolhido"
    );
    let depois = s.projeto().moveis().obter(movel_do_teste).expect("móvel");
    assert_eq!(depois.posicao, antes.posicao, "o móvel mantém a posição");
    assert_eq!(depois.numero, antes.numero, "o móvel mantém o número");
    let chapa_velha = s
        .projeto()
        .chapas()
        .obter(chapa_antiga)
        .expect("a chapa de antes continua");
    assert_eq!(
        chapa_velha.numero, numero_chapa_antiga,
        "a chapa de antes mantém o número"
    );

    let nova = s.projeto().chapas().obter(r.chapas[0]).expect("chapa nova");
    assert_eq!(nova.movel, movel_do_teste);
    assert_ne!(
        nova.numero, numero_chapa_antiga,
        "o número de peça não repete"
    );
    assert_ne!(nova.numero, 0);

    let movel_na_obra = s.projeto().posicao_do_movel_na_obra(depois);
    let na_obra = movel_na_obra.compor(&nova.posicao);
    for [x, y, z] in cantos_da_chapa(600.0, 400.0, 18.0) {
        let canto = na_obra.aplicar([x, y, z]);
        let d = distancia_ao_mais_perto(&pecas, canto);
        assert!(d <= 0.001, "canto {canto:?} longe da peça: {d} mm");
    }
}

#[test]
fn destino_que_nao_serve_recusa_e_o_projeto_fica_igual_byte_a_byte() {
    // A receita do exemplo aponta para os materiais dele: a cena se monta sobre o projeto do exemplo.
    let (p, receita, material) = projeto_do_exemplo();
    let mut m = caixa(600.0, 400.0, 18.0);
    pinta_tudo(&mut m, material);
    let moveis = vec![
        MovelDeTeste {
            nome: "Com receita",
            outro_ambiente: false,
            posicao: Transformacao::identidade(),
            receita: Some(receita),
            chapa: None,
        },
        MovelDeTeste {
            nome: "De outro ambiente",
            outro_ambiente: true,
            posicao: Transformacao::identidade(),
            receita: None,
            chapa: None,
        },
    ];
    let mut c = cena(p, &m, posicao_de_teste(), moveis, None);
    let s = &mut c.sessao;
    let conv = s.preparar_virar_chapa(c.objeto, None).expect("prepara");
    let antes = texto_do_projeto(s);

    for destino in [
        DestinoDaConversao::Movel(c.moveis[0]),
        DestinoDaConversao::Movel(c.moveis[1]),
        DestinoDaConversao::Movel(Id::novo()),
    ] {
        let erro = s.virar_chapa(&conv, destino, None).expect_err("não serve");
        assert_eq!(erro, ErroVirarChapa::DestinoNaoServe, "{destino:?}");
        assert_eq!(
            texto_do_projeto(s),
            antes,
            "{destino:?}: o projeto fica igual"
        );
    }
}

#[test]
fn desenho_mudado_material_apagado_ou_nada_marcado_e_somente_leitura_recusam() {
    let (p, ids) = projeto_com(vec![chapa("Chapa branca", Medida::de_decimos(180), false)]);
    let mut m = caixa(600.0, 400.0, 18.0);
    pinta_tudo(&mut m, ids[0]);
    let c = cena(p, &m, posicao_de_teste(), vec![], None);
    let conv = c
        .sessao
        .preparar_virar_chapa(c.objeto, None)
        .expect("prepara");
    let projeto_de_antes = c.sessao.projeto().clone();

    // O desenho mudou desde a conferência: o objeto tem outra geometria.
    let mut p_mudado = projeto_de_antes.clone();
    let outra = para_geometria(&caixa(700.0, 400.0, 18.0)).expect("geometria");
    p_mudado
        .transacao("mudar o desenho", |tx| {
            tx.alterar(c.objeto, |o: &mut ObjetoLivre| o.geometria = outra.clone())
        })
        .expect("muda");
    let mut s = Sessao::com_projeto(p_mudado);
    let texto = texto_do_projeto(&s);
    assert_eq!(
        s.virar_chapa(&conv, DestinoDaConversao::MovelNovo, None),
        Err(ErroVirarChapa::Mudou)
    );
    assert_eq!(
        texto_do_projeto(&s),
        texto,
        "o desenho mudado: o projeto fica igual"
    );

    // O material escolhido foi apagado do projeto.
    let mut p_sem_material = projeto_de_antes.clone();
    p_sem_material
        .transacao("apagar material", |tx| tx.remover(ids[0]).map(|_| ()))
        .expect("apaga");
    let mut s = Sessao::com_projeto(p_sem_material);
    let texto = texto_do_projeto(&s);
    assert_eq!(
        s.virar_chapa(&conv, DestinoDaConversao::MovelNovo, None),
        Err(ErroVirarChapa::Mudou)
    );
    assert_eq!(
        texto_do_projeto(&s),
        texto,
        "material apagado: o projeto fica igual"
    );

    // O material ficou com outra espessura (19 mm, e a peça tem 18).
    let mut p_outra_espessura = projeto_de_antes.clone();
    p_outra_espessura
        .transacao("trocar a espessura", |tx| {
            tx.alterar(ids[0], |mat: &mut Material| {
                mat.tipo = TipoMaterial::Chapa {
                    espessura: Medida::de_decimos(190),
                    comprimento: Medida::de_decimos(27500),
                    largura: Medida::de_decimos(18500),
                    tem_veio: false,
                    refilo: Medida::ZERO,
                };
            })
        })
        .expect("troca");
    let mut s = Sessao::com_projeto(p_outra_espessura);
    let texto = texto_do_projeto(&s);
    assert_eq!(
        s.virar_chapa(&conv, DestinoDaConversao::MovelNovo, None),
        Err(ErroVirarChapa::Mudou)
    );
    assert_eq!(
        texto_do_projeto(&s),
        texto,
        "espessura trocada: o projeto fica igual"
    );

    // Nenhuma peça marcada.
    let mut conv_desmarcada = conv.clone();
    assert!(conv_desmarcada.marcar(0, false), "a peça desmarca");
    let mut s = Sessao::com_projeto(projeto_de_antes.clone());
    let texto = texto_do_projeto(&s);
    assert_eq!(
        s.virar_chapa(&conv_desmarcada, DestinoDaConversao::MovelNovo, None),
        Err(ErroVirarChapa::NadaMarcado)
    );
    assert_eq!(
        texto_do_projeto(&s),
        texto,
        "nada marcado: o projeto fica igual"
    );

    // Somente leitura.
    let mut s = Sessao::com_projeto(projeto_de_antes);
    s.definir_somente_leitura(true);
    let texto = texto_do_projeto(&s);
    assert_eq!(
        s.virar_chapa(&conv, DestinoDaConversao::MovelNovo, None),
        Err(ErroVirarChapa::SomenteLeitura)
    );
    assert_eq!(
        texto_do_projeto(&s),
        texto,
        "somente leitura: o projeto fica igual"
    );
}

#[test]
fn moveis_para_virar_chapa_so_os_livres_do_ambiente_em_ordem_de_numero() {
    let (p, receita, _) = projeto_do_exemplo();
    let m = caixa(600.0, 400.0, 18.0);
    let moveis = vec![
        MovelDeTeste {
            nome: "Balcão",
            outro_ambiente: false,
            posicao: Transformacao::identidade(),
            receita: None,
            chapa: None,
        },
        MovelDeTeste {
            nome: "Do quarto",
            outro_ambiente: true,
            posicao: Transformacao::identidade(),
            receita: None,
            chapa: None,
        },
        MovelDeTeste {
            nome: "Com receita",
            outro_ambiente: false,
            posicao: Transformacao::identidade(),
            receita: Some(receita),
            chapa: None,
        },
        MovelDeTeste {
            nome: "Armário",
            outro_ambiente: false,
            posicao: Transformacao::identidade(),
            receita: None,
            chapa: None,
        },
    ];
    let c = cena(p, &m, posicao_de_teste(), moveis, None);
    let lista = c.sessao.moveis_para_virar_chapa(c.objeto);
    let esperado = vec![
        (c.moveis[0], c.sessao.nome_com_numero(c.moveis[0])),
        (c.moveis[3], c.sessao.nome_com_numero(c.moveis[3])),
    ];
    assert_eq!(lista, esperado, "só os livres da sala, em ordem de número");
    assert_eq!(lista.len(), 2);
    assert!(
        c.sessao
            .projeto()
            .moveis()
            .obter(c.moveis[0])
            .is_some_and(|mv| mv.ambiente == c.sala)
    );
}

/// Um ponto em metros do objeto (o mesmo que `pm`, sem a conversão para metros no argumento).
fn v(x: f64, y: f64, z: f64) -> DVec3 {
    DVec3::new(x, y, z)
}

/// Pinta as `faces` com o material `mat` do projeto.
fn pinta_faces(m: &mut ModeloLivre, faces: &[u32], mat: Id<Material>) {
    pintar(
        m,
        faces,
        Some(&Tinta::do_projeto(mat, [10, 20, 30])),
        Quais::Todas,
        None,
    )
    .expect("pinta");
}

/// Põe uma caixa de `comp` × `larg` × `esp` mm, com o canto em (`x0`, 0, 0), e devolve as faces dela.
fn caixa_em(m: &mut ModeloLivre, x0: f64, comp: f64, larg: f64, esp: f64) -> Vec<u32> {
    let antes: BTreeSet<u32> = m.modelo().faces.keys().copied().collect();
    let cantos = [
        pm(x0, 0.0, 0.0),
        pm(x0 + comp, 0.0, 0.0),
        pm(x0 + comp, larg, 0.0),
        pm(x0, larg, 0.0),
    ];
    let f = desenho::desenhar_retangulo(m, None, cantos, None)
        .expect("retângulo")
        .faces[0];
    puxa_para_cima(m, f, esp);
    m.modelo()
        .faces
        .keys()
        .copied()
        .filter(|f| !antes.contains(f))
        .collect()
}

/// O objeto de um desenho novo no projeto da sessão `s`, na sala de `c` e com a geometria de `m`.
fn outro_objeto_igual(
    s: &Sessao,
    sala: Id<Ambiente>,
    m: &ModeloLivre,
) -> (Projeto, Id<ObjetoLivre>) {
    let mut p = s.projeto().clone();
    let geometria = para_geometria(m).expect("geometria");
    let (id, _) = p
        .transacao("outro desenho igual", |tx| {
            Ok(tx.inserir(ObjetoLivre {
                ambiente: sala,
                nome: "Caixa".into(),
                posicao: posicao_de_teste(),
                geometria: geometria.clone(),
                etiquetas: vec![],
            }))
        })
        .expect("objeto");
    (p, id)
}

/// Os materiais do projeto de `s` que são provisórios (código "a definir do desenho").
fn provisorios(s: &Sessao) -> Vec<Id<Material>> {
    s.projeto()
        .materiais()
        .iter()
        .filter(|(_, m)| m.codigo == CODIGO_A_DEFINIR_DESENHO)
        .map(|(id, _)| id)
        .collect()
}

/// O material de uma chapa gravada.
fn material_da_chapa(s: &Sessao, chapa: Id<Chapa>) -> Id<Material> {
    s.projeto().chapas().obter(chapa).expect("chapa").material
}

/// Converte o objeto de `c` inteiro num móvel novo e devolve o resultado.
fn virar_tudo(c: &mut Cena) -> ResultadoDaConversao {
    let conv = c
        .sessao
        .preparar_virar_chapa(c.objeto, None)
        .expect("prepara");
    c.sessao
        .virar_chapa(&conv, DestinoDaConversao::MovelNovo, None)
        .expect("vira chapa")
}

#[test]
fn provisorios_um_por_origem_nome_espessura_e_veio_e_reusam_o_que_ja_existe() {
    // MDF de 18 com cor (e sem veio): duas peças de 25 mm pintadas com ele, e uma terceira sem pintura.
    let (p, ids) = projeto_com(vec![chapa("MDF", Medida::de_decimos(180), false)]);
    let mut m = ModeloLivre::novo();
    let a = caixa_em(&mut m, 0.0, 600.0, 400.0, 25.0);
    let b = caixa_em(&mut m, 1000.0, 600.0, 400.0, 25.0);
    caixa_em(&mut m, 2000.0, 600.0, 400.0, 25.0);
    pinta_faces(&mut m, &a, ids[0]);
    pinta_faces(&mut m, &b, ids[0]);
    let mut c = cena(p, &m, posicao_de_teste(), vec![], None);
    let r = virar_tudo(&mut c);

    assert_eq!(provisorios(&c.sessao).len(), 2, "o do MDF e o sem material");
    let do_mdf = c
        .sessao
        .projeto()
        .materiais()
        .obter(material_da_chapa(&c.sessao, r.chapas[0]))
        .expect("material");
    assert_eq!(do_mdf.codigo, CODIGO_A_DEFINIR_DESENHO);
    assert_eq!(do_mdf.nome, "Desenho · MDF · 25 mm (a definir)");
    assert_eq!(do_mdf.cor, Some([10, 20, 30]), "a cor do MDF");
    assert_eq!(do_mdf.textura, None);
    assert_eq!(do_mdf.aparencia, None);
    let sem = c
        .sessao
        .projeto()
        .materiais()
        .obter(material_da_chapa(&c.sessao, r.chapas[2]))
        .expect("material");
    assert_eq!(sem.nome, "Desenho · Sem material · 25 mm (a definir)");
    assert_eq!(sem.cor, None);

    // Outro desenho igual, no mesmo projeto: reusa os dois, e não cria mais material.
    let (p2, objeto2) = outro_objeto_igual(&c.sessao, c.sala, &m);
    let mut s2 = Sessao::com_projeto(p2);
    let conv2 = s2.preparar_virar_chapa(objeto2, None).expect("prepara");
    let r2 = s2
        .virar_chapa(&conv2, DestinoDaConversao::MovelNovo, None)
        .expect("vira");
    assert_eq!(
        provisorios(&s2).len(),
        2,
        "o desenho igual não cria material novo"
    );
    assert_eq!(
        material_da_chapa(&s2, r2.chapas[0]),
        material_da_chapa(&c.sessao, r.chapas[0])
    );
    assert_eq!(
        material_da_chapa(&s2, r2.chapas[2]),
        material_da_chapa(&c.sessao, r.chapas[2])
    );

    // Dois materiais de origem com o mesmo nome e cores diferentes: dois provisórios, com nomes diferentes.
    let (p, ids) = projeto_com(vec![
        chapa("MDF", Medida::de_decimos(180), false),
        Material {
            codigo: "MDF-2".into(),
            cor: Some([200, 0, 0]),
            ..chapa("MDF", Medida::de_decimos(180), false)
        },
    ]);
    let mut m = ModeloLivre::novo();
    let a = caixa_em(&mut m, 0.0, 600.0, 400.0, 25.0);
    let b = caixa_em(&mut m, 1000.0, 600.0, 400.0, 25.0);
    pinta_faces(&mut m, &a, ids[0]);
    pinta_faces(&mut m, &b, ids[1]);
    let mut c = cena(p, &m, posicao_de_teste(), vec![], None);
    let r = virar_tudo(&mut c);
    let nomes: Vec<String> = provisorios(&c.sessao)
        .into_iter()
        .map(|id| {
            c.sessao
                .projeto()
                .materiais()
                .obter(id)
                .expect("material")
                .nome
                .clone()
        })
        .collect();
    assert_eq!(nomes.len(), 2, "dois de origem diferente: {nomes:?}");
    assert_ne!(nomes[0], nomes[1], "com nomes diferentes");
    assert_ne!(
        material_da_chapa(&c.sessao, r.chapas[0]),
        material_da_chapa(&c.sessao, r.chapas[1])
    );

    // Veio diferente (mesmo nome, mesma cor): outro material.
    let (p, ids) = projeto_com(vec![
        Material {
            codigo: "MDF-VEIO".into(),
            ..chapa("MDF", Medida::de_decimos(180), true)
        },
        Material {
            codigo: "MDF-SEM".into(),
            ..chapa("MDF", Medida::de_decimos(180), false)
        },
    ]);
    let mut m = ModeloLivre::novo();
    let a = caixa_em(&mut m, 0.0, 600.0, 400.0, 25.0);
    let b = caixa_em(&mut m, 1000.0, 600.0, 400.0, 25.0);
    pinta_faces(&mut m, &a, ids[0]);
    pinta_faces(&mut m, &b, ids[1]);
    let mut c = cena(p, &m, posicao_de_teste(), vec![], None);
    let r = virar_tudo(&mut c);
    let com_veio: Vec<bool> = provisorios(&c.sessao)
        .into_iter()
        .map(|id| {
            matches!(
                c.sessao
                    .projeto()
                    .materiais()
                    .obter(id)
                    .expect("material")
                    .tipo,
                TipoMaterial::Chapa { tem_veio: true, .. }
            )
        })
        .collect();
    assert_eq!(com_veio.len(), 2, "veio diferente cria outro material");
    assert!(
        com_veio.contains(&true) && com_veio.contains(&false),
        "{com_veio:?}"
    );
    assert_ne!(
        material_da_chapa(&c.sessao, r.chapas[0]),
        material_da_chapa(&c.sessao, r.chapas[1])
    );
}

#[test]
fn gravar_e_abrir_devolve_o_movel_as_chapas_e_os_materiais_iguais() {
    let (p, ids) = projeto_com(vec![chapa("MDF", Medida::de_decimos(180), false)]);
    let mut m = caixa(600.0, 400.0, 25.0);
    pinta_tudo(&mut m, ids[0]);
    let mut c = cena(p, &m, posicao_de_teste(), vec![], None);
    let r = virar_tudo(&mut c);
    let s = &c.sessao;
    let materiais: Vec<Id<Material>> = provisorios(s);
    let movel_antes =
        serde_json::to_string(s.projeto().moveis().obter(r.movel).expect("móvel")).expect("texto");
    let chapas_antes: Vec<String> = r
        .chapas
        .iter()
        .map(|id| {
            serde_json::to_string(s.projeto().chapas().obter(*id).expect("chapa")).expect("texto")
        })
        .collect();
    let materiais_antes: Vec<String> = materiais
        .iter()
        .map(|id| {
            serde_json::to_string(s.projeto().materiais().obter(*id).expect("material"))
                .expect("texto")
        })
        .collect();

    let pasta = std::env::temp_dir().join(format!(
        "axiordos-virar-chapa-{}-{}",
        std::process::id(),
        modelo::Uuid::new_v4().simple()
    ));
    std::fs::create_dir_all(&pasta).expect("pasta temporária");
    let caminho = pasta.join("obra.axarq");
    let mut doc = Documento::novo(s.projeto(), ConfigArquivo::padrao()).expect("doc novo");
    doc.salvar_como(&caminho, s.projeto()).expect("salvar");
    doc.fechar().expect("fechar o documento que gravou");
    let aberto = match Documento::abrir(&caminho, ConfigArquivo::padrao()).expect("abrir") {
        Abertura::Aberto(a) => a,
        _ => panic!("esperava Abertura::Aberto"),
    };
    let lido = aberto.projeto;
    let _ = std::fs::remove_dir_all(&pasta);

    assert_eq!(
        serde_json::to_string(lido.moveis().obter(r.movel).expect("móvel")).expect("texto"),
        movel_antes
    );
    for (id, antes) in r.chapas.iter().zip(&chapas_antes) {
        assert_eq!(
            serde_json::to_string(lido.chapas().obter(*id).expect("chapa")).expect("texto"),
            *antes
        );
    }
    for (id, antes) in materiais.iter().zip(&materiais_antes) {
        assert_eq!(
            serde_json::to_string(lido.materiais().obter(*id).expect("material")).expect("texto"),
            *antes
        );
    }
}

#[test]
fn linha_solta_presa_por_uma_ponta_fica_e_aresta_que_divide_a_face_sai_junto() {
    // Uma linha com uma ponta no canto de cima da caixa e a outra fora dela: a peça sai, a linha fica.
    let mut m = caixa(600.0, 400.0, 18.0);
    desenho::desenhar_linha(
        &mut m,
        None,
        pm(0.0, 0.0, 18.0),
        pm(-300.0, -300.0, 40.0),
        None,
    )
    .expect("linha solta");
    let mut c = cena(projeto_com(vec![]).0, &m, posicao_de_teste(), vec![], None);
    let r = virar_tudo(&mut c);
    assert!(!r.desenho_acabou, "a linha solta fica no desenho");
    let o = c
        .sessao
        .projeto()
        .modelos_livres()
        .obter(c.objeto)
        .expect("o objeto fica com a linha");
    let (depois, _) = de_geometria(&o.geometria).expect("abre");
    assert_eq!(depois.modelo().edges.len(), 1, "só a linha solta sobra");
    let pontas: Vec<DVec3> = depois.modelo().vertices.values().map(|v| v.p).collect();
    assert!(
        pontas
            .iter()
            .any(|p| (*p - v(-0.3, -0.3, 0.04)).length() < 1e-9),
        "a ponta de fora fica"
    );

    // A aresta que divide a face de cima sai junto com a peça: o desenho acaba.
    let mut m = caixa(600.0, 400.0, 18.0);
    desenho::desenhar_linha(
        &mut m,
        None,
        pm(0.0, 200.0, 18.0),
        pm(600.0, 200.0, 18.0),
        None,
    )
    .expect("divisória");
    let mut c = cena(projeto_com(vec![]).0, &m, posicao_de_teste(), vec![], None);
    let r = virar_tudo(&mut c);
    assert!(r.desenho_acabou, "a divisória sai com a peça");
}

/// Entra no modo de edição do objeto, como o duplo clique da pessoa; o enquadramento é o da seleção.
fn entrar_na_edicao(s: &mut Sessao, objeto: Id<ObjetoLivre>) {
    let cid = s
        .cena()
        .id_de(ReferenciaObjeto::ModeloLivre { objeto })
        .expect("o modelo livre está na cena");
    s.duplo_clique(cid);
    assert_eq!(
        s.editando_livre(),
        Some(objeto),
        "o duplo clique entra no modo"
    );
    s.enquadrar_selecao();
}

/// O pixel de um ponto (em metros, no objeto) na vista da sessão.
fn pixel_do_ponto(s: &mut Sessao, objeto: Id<ObjetoLivre>, p_m: DVec3) -> (f64, f64) {
    let o = s.projeto().modelos_livres().obter(objeto).expect("objeto");
    let t = vista3d::cena::posicao_do_modelo_livre(s.projeto(), o);
    let mm = mundo_de_metros(&t, p_m);
    let (w, h) = s.viewport();
    let matriz = s.camera_vista().matriz_visao_projecao(w / h);
    let (x, y, _) = vista3d::projetar_com(&matriz, mm, w, h).expect("ponto visível");
    (x, y)
}

/// Move o cursor até o ponto e clica nele, como a tela.
fn clicar_no_ponto(s: &mut Sessao, objeto: Id<ObjetoLivre>, p_m: DVec3) {
    let (x, y) = pixel_do_ponto(s, objeto, p_m);
    s.fita_mover(x, y);
    let cid = s
        .cena()
        .id_de(ReferenciaObjeto::ModeloLivre { objeto })
        .expect("o modelo livre está na cena");
    s.clicar_em(cid, x, y, Modificadores::default());
}

#[test]
fn desfazer_leva_o_projeto_de_volta_byte_a_byte_nos_quatro_casos() {
    for (nome, em_edicao, parte) in [
        ("desenho inteiro, fora do modo", false, false),
        ("desenho inteiro, no modo", true, false),
        ("uma peça, fora do modo", false, true),
        ("uma peça, no modo", true, true),
    ] {
        let mut c = cena(
            projeto_com(vec![]).0,
            &tres_caixas(),
            posicao_de_teste(),
            vec![],
            None,
        );
        c.sessao.definir_viewport(1000.0, 800.0);
        let objeto = c.objeto;
        let s = &mut c.sessao;
        if em_edicao {
            entrar_na_edicao(s, objeto);
        }
        let todas = s.preparar_virar_chapa(objeto, None).expect("prepara");
        let primeira = todas.linhas()[0].faces[0];
        let alvos: Option<Vec<AlvoRef>> = match (parte, em_edicao) {
            (false, _) => None,
            (true, false) => Some(vec![AlvoRef::Face(primeira)]),
            (true, true) => {
                clicar_no_ponto(s, objeto, v(0.3, 0.2, 0.018));
                let escolhidos = s.escolhidos_livres();
                assert!(!escolhidos.is_empty(), "{nome}: o clique escolhe a peça");
                Some(escolhidos)
            }
        };
        let conv = s
            .preparar_virar_chapa(objeto, alvos.as_deref())
            .expect("prepara a conversão");
        assert_eq!(conv.linhas().len(), if parte { 1 } else { 3 }, "{nome}");
        let antes = texto_do_projeto(s);
        let pode_antes = s.pode_desfazer();
        s.virar_chapa(&conv, DestinoDaConversao::MovelNovo, None)
            .expect("vira chapa");
        let depois = texto_do_projeto(s);
        assert_ne!(depois, antes, "{nome}: a conversão mudou o projeto");

        assert_eq!(s.desfazer().as_deref(), Some("Virar chapa"), "{nome}");
        assert_eq!(
            texto_do_projeto(s),
            antes,
            "{nome}: desfazer devolve o projeto igual"
        );
        assert_eq!(
            s.pode_desfazer(),
            pode_antes,
            "{nome}: não sobra passo a mais"
        );

        assert_eq!(s.refazer().as_deref(), Some("Virar chapa"), "{nome}");
        assert_eq!(
            texto_do_projeto(s),
            depois,
            "{nome}: refazer leva ao mesmo projeto"
        );
    }
}

#[test]
fn com_linha_guia_antes_da_conversao_cada_desfazer_tira_um_passo() {
    let mut c = cena(
        projeto_com(vec![]).0,
        &caixa(600.0, 400.0, 18.0),
        posicao_de_teste(),
        vec![],
        None,
    );
    c.sessao.definir_viewport(1000.0, 800.0);
    let objeto = c.objeto;
    let s = &mut c.sessao;
    entrar_na_edicao(s, objeto);
    let antes_da_guia = texto_do_projeto(s);

    // Dois cliques com a fita métrica sobre a face de cima guardam uma guia (um passo).
    s.definir_ferramenta(Ferramenta::FitaMetrica);
    clicar_no_ponto(s, objeto, v(0.2, 0.1, 0.018));
    clicar_no_ponto(s, objeto, v(0.4, 0.3, 0.018));
    let com_guia = texto_do_projeto(s);
    assert_ne!(com_guia, antes_da_guia, "a fita guarda a guia");
    let contar_guias = |s: &Sessao| -> usize {
        let o = s.projeto().modelos_livres().obter(objeto).expect("objeto");
        let (m, _) = de_geometria(&o.geometria).expect("abre");
        guias(m.modelo()).len()
    };
    assert_eq!(contar_guias(s), 1, "uma guia");

    let conv = s.preparar_virar_chapa(objeto, None).expect("prepara");
    s.virar_chapa(&conv, DestinoDaConversao::MovelNovo, None)
        .expect("vira chapa");
    let depois = texto_do_projeto(s);

    assert_eq!(s.desfazer().as_deref(), Some("Virar chapa"));
    assert_eq!(
        texto_do_projeto(s),
        com_guia,
        "o primeiro desfazer tira só a conversão"
    );
    assert_eq!(contar_guias(s), 1, "a guia continua");

    assert!(s.desfazer().is_some(), "o segundo desfazer tira a guia");
    assert_eq!(
        texto_do_projeto(s),
        antes_da_guia,
        "o segundo desfazer tira só a guia"
    );
    assert_eq!(contar_guias(s), 0);

    assert!(s.refazer().is_some());
    assert_eq!(texto_do_projeto(s), com_guia);
    assert!(s.refazer().is_some());
    assert_eq!(texto_do_projeto(s), depois);
}

#[test]
fn recusas_com_o_modo_aberto_e_escolhido_nao_mexem_no_modo_nem_na_escolha() {
    let (p, ids) = projeto_com(vec![chapa("Chapa branca", Medida::de_decimos(180), false)]);
    let mut m = caixa(600.0, 400.0, 18.0);
    pinta_tudo(&mut m, ids[0]);
    let c = cena(p.clone(), &m, posicao_de_teste(), vec![], None);
    let conv = c
        .sessao
        .preparar_virar_chapa(c.objeto, None)
        .expect("prepara");

    // Mudou: o projeto tem outra geometria para o mesmo objeto, e o modo está aberto com uma face escolhida.
    let mut p_mudado = c.sessao.projeto().clone();
    let outra = para_geometria(&caixa(700.0, 400.0, 18.0)).expect("geometria");
    p_mudado
        .transacao("mudar o desenho", |tx| {
            tx.alterar(c.objeto, |o: &mut ObjetoLivre| o.geometria = outra.clone())
        })
        .expect("muda");
    let mut s = Sessao::com_projeto(p_mudado);
    s.definir_viewport(1000.0, 800.0);
    entrar_na_edicao(&mut s, c.objeto);
    clicar_no_ponto(&mut s, c.objeto, v(0.3, 0.2, 0.018));
    assert!(
        !s.escolhidos_livres().is_empty(),
        "há escolha antes da recusa"
    );
    let (pode, editando, escolha, texto) = (
        s.pode_desfazer(),
        s.editando_livre(),
        s.escolhidos_livres(),
        texto_do_projeto(&s),
    );
    assert_eq!(
        s.virar_chapa(&conv, DestinoDaConversao::MovelNovo, None),
        Err(ErroVirarChapa::Mudou)
    );
    assert_eq!(s.pode_desfazer(), pode, "Mudou: pode_desfazer igual");
    assert_eq!(s.editando_livre(), editando, "Mudou: o modo igual");
    assert_eq!(s.escolhidos_livres(), escolha, "Mudou: a escolha igual");
    assert_eq!(texto_do_projeto(&s), texto, "Mudou: o projeto igual");

    // NadaMarcado: o projeto é o de antes, o modo está aberto com uma face escolhida.
    let mut c = cena(p, &m, posicao_de_teste(), vec![], None);
    c.sessao.definir_viewport(1000.0, 800.0);
    let objeto = c.objeto;
    let mut conv = c
        .sessao
        .preparar_virar_chapa(objeto, None)
        .expect("prepara");
    assert!(conv.marcar(0, false), "a peça desmarca");
    let s = &mut c.sessao;
    entrar_na_edicao(s, objeto);
    clicar_no_ponto(s, objeto, v(0.3, 0.2, 0.018));
    assert!(
        !s.escolhidos_livres().is_empty(),
        "há escolha antes da recusa"
    );
    let (pode, editando, escolha, texto) = (
        s.pode_desfazer(),
        s.editando_livre(),
        s.escolhidos_livres(),
        texto_do_projeto(s),
    );
    assert_eq!(
        s.virar_chapa(&conv, DestinoDaConversao::MovelNovo, None),
        Err(ErroVirarChapa::NadaMarcado)
    );
    assert_eq!(s.pode_desfazer(), pode, "NadaMarcado: pode_desfazer igual");
    assert_eq!(s.editando_livre(), editando, "NadaMarcado: o modo igual");
    assert_eq!(
        s.escolhidos_livres(),
        escolha,
        "NadaMarcado: a escolha igual"
    );
    assert_eq!(texto_do_projeto(s), texto, "NadaMarcado: o projeto igual");
}

#[test]
fn conversao_tira_do_modo_o_outro_objeto_que_ficou_vazio() {
    let (p, _) = projeto_com(vec![]);
    let m = caixa(600.0, 400.0, 18.0);
    let c = cena(p, &m, posicao_de_teste(), vec![], None);
    // B: um objeto livre sem geometria, no ambiente da sala.
    let mut p2 = c.sessao.projeto().clone();
    let vazio = para_geometria(&ModeloLivre::novo()).expect("geometria vazia");
    let (b, _) = p2
        .transacao("objeto vazio", |tx| {
            Ok(tx.inserir(ObjetoLivre {
                ambiente: c.sala,
                nome: "Vazio".into(),
                posicao: Transformacao::identidade(),
                geometria: vazio.clone(),
                etiquetas: vec![],
            }))
        })
        .expect("vazio");
    let mut s = Sessao::com_projeto(p2);
    s.definir_viewport(1000.0, 800.0);
    s.atualizar_modelos_livres();
    s.entrar_na_edicao_livre(b).expect("entra no modo de B");
    let conv = s.preparar_virar_chapa(c.objeto, None).expect("prepara A");
    s.virar_chapa(&conv, DestinoDaConversao::MovelNovo, None)
        .expect("vira A");
    assert!(
        s.projeto().modelos_livres().obter(b).is_none(),
        "B vazio não fica no projeto"
    );
    assert!(s.editando_livre().is_none(), "o modo sai de B");
}

/// As arestas que apareceram no modelo desde `antes` (ids que não estavam em `antes`).
fn arestas_novas(m: &ModeloLivre, antes: &BTreeSet<u32>) -> Vec<u32> {
    m.modelo()
        .edges
        .keys()
        .copied()
        .filter(|e| !antes.contains(e))
        .collect()
}

/// Põe as `arestas` na mesma curva `curva` (é o que um círculo faz: as arestas dele levam o mesmo id de curva). Se o
/// núcleo recusasse a conta, o teste cairia aqui, e o desenho teria de sair de `desenho::circulo`.
fn marcar_curva(m: &mut ModeloLivre, arestas: &[u32], curva: u32) {
    m.operar(None, |modelo| {
        for id in arestas {
            if let Some(e) = modelo.edges.get_mut(id) {
                e.curve = Some(curva);
            }
        }
        Ok(())
    })
    .expect("marca a curva");
}

/// Imita um círculo que cruza a borda do topo de uma caixa: a aresta que divide o topo (dentro) e a aresta solta de
/// fora levam a mesma curva. Converter a caixa não pode levar a aresta de fora.
#[test]
fn curva_que_cruza_a_borda_nao_leva_as_arestas_de_fora_da_peca() {
    let mut m = caixa(600.0, 400.0, 18.0);
    let antes = m.modelo().edges.keys().copied().collect::<BTreeSet<u32>>();
    desenho::desenhar_linha(
        &mut m,
        None,
        pm(0.0, 200.0, 18.0),
        pm(600.0, 200.0, 18.0),
        None,
    )
    .expect("divisória");
    let dentro = arestas_novas(&m, &antes);
    let antes = m.modelo().edges.keys().copied().collect::<BTreeSet<u32>>();
    desenho::desenhar_linha(
        &mut m,
        None,
        pm(800.0, 100.0, 18.0),
        pm(900.0, 300.0, 18.0),
        None,
    )
    .expect("solta");
    let fora = arestas_novas(&m, &antes);
    marcar_curva(&mut m, &dentro, 7);
    marcar_curva(&mut m, &fora, 7);

    let mut c = cena(projeto_com(vec![]).0, &m, posicao_de_teste(), vec![], None);
    let r = virar_tudo(&mut c);
    assert!(!r.desenho_acabou, "a aresta de fora fica");
    let o = c
        .sessao
        .projeto()
        .modelos_livres()
        .obter(c.objeto)
        .expect("o objeto fica");
    let (depois, _) = de_geometria(&o.geometria).expect("abre");
    assert_eq!(
        depois.modelo().edges.len(),
        fora.len(),
        "só as arestas de fora sobram"
    );
    let pontas: Vec<DVec3> = depois.modelo().vertices.values().map(|v| v.p).collect();
    assert!(
        pontas
            .iter()
            .any(|p| (*p - v(0.8, 0.1, 0.018)).length() < 1e-9),
        "a ponta de fora fica"
    );
}

/// Imita um círculo que cruza os topos de duas caixas separadas: as duas têm arestas na mesma curva. Converter só a
/// caixa 1 não pode mexer na caixa 2, que fica com as mesmas faces.
#[test]
fn curva_de_uma_peca_nao_mexe_na_outra_peca_que_fica() {
    let mut m = ModeloLivre::novo();
    caixa_em(&mut m, 0.0, 600.0, 400.0, 18.0);
    caixa_em(&mut m, 1000.0, 600.0, 400.0, 18.0);
    let antes = m.modelo().edges.keys().copied().collect::<BTreeSet<u32>>();
    desenho::desenhar_linha(
        &mut m,
        None,
        pm(0.0, 200.0, 18.0),
        pm(600.0, 200.0, 18.0),
        None,
    )
    .expect("divisória 1");
    let dentro_1 = arestas_novas(&m, &antes);
    let antes = m.modelo().edges.keys().copied().collect::<BTreeSet<u32>>();
    desenho::desenhar_linha(
        &mut m,
        None,
        pm(1000.0, 200.0, 18.0),
        pm(1600.0, 200.0, 18.0),
        None,
    )
    .expect("divisória 2");
    let dentro_2 = arestas_novas(&m, &antes);
    marcar_curva(&mut m, &dentro_1, 7);
    marcar_curva(&mut m, &dentro_2, 7);

    let mut c = cena(projeto_com(vec![]).0, &m, posicao_de_teste(), vec![], None);
    let todas = c
        .sessao
        .preparar_virar_chapa(c.objeto, None)
        .expect("prepara");
    assert_eq!(todas.linhas().len(), 2, "duas peças");
    let faces_da_outra = todas.linhas()[1].faces.clone();
    let assinaturas_antes: Vec<Vec<[i64; 3]>> = faces_da_outra
        .iter()
        .map(|f| assinatura_da_face(&m, *f))
        .collect();

    let so_a_primeira = c
        .sessao
        .preparar_virar_chapa(c.objeto, Some(&[AlvoRef::Face(todas.linhas()[0].faces[0])]))
        .expect("prepara a primeira");
    assert_eq!(so_a_primeira.linhas().len(), 1, "só a caixa 1");
    c.sessao
        .virar_chapa(&so_a_primeira, DestinoDaConversao::MovelNovo, None)
        .expect("vira a caixa 1");

    let depois_geometria = c
        .sessao
        .projeto()
        .modelos_livres()
        .obter(c.objeto)
        .expect("o objeto fica")
        .geometria
        .clone();
    let (depois, _) = de_geometria(&depois_geometria).expect("abre");
    let assinaturas_depois: Vec<Vec<[i64; 3]>> = faces_da_outra
        .iter()
        .map(|f| {
            assert!(
                depois.modelo().faces.contains_key(f),
                "a face {f} da caixa 2 sumiu"
            );
            assinatura_da_face(&depois, *f)
        })
        .collect();
    assert_eq!(
        assinaturas_antes, assinaturas_depois,
        "a caixa 2 fica com as mesmas faces"
    );
}

/// Uma peça num grupo de topo (sem pai nem filho), montado à mão no modelo, com outra peça sobrando: a chapa sai certa,
/// a outra peça fica igual, e o arquivo grava e reabre sem avisos. Não afirma que o grupo vazio fica no modelo.
#[test]
fn peca_em_grupo_proprio_converte_e_a_outra_fica_e_o_arquivo_reabre() {
    let mut m = ModeloLivre::novo();
    let antes = m.modelo().edges.keys().copied().collect::<BTreeSet<u32>>();
    let primeira = caixa_em(&mut m, 0.0, 600.0, 400.0, 18.0);
    let arestas_da_primeira = arestas_novas(&m, &antes);
    caixa_em(&mut m, 1000.0, 600.0, 400.0, 18.0);
    m.operar(None, |modelo| {
        modelo.next_id = modelo.next_id.checked_add(1).expect("id livre");
        let grupo = modelo.next_id;
        modelo.groups.insert(grupo, Default::default());
        if let Some(g) = modelo.groups.get_mut(&grupo) {
            g.name = "Grupo".into();
        }
        for f in &primeira {
            if let Some(face) = modelo.faces.get_mut(f) {
                face.group = Some(grupo);
            }
        }
        for e in &arestas_da_primeira {
            if let Some(aresta) = modelo.edges.get_mut(e) {
                aresta.group = Some(grupo);
            }
        }
        Ok(())
    })
    .expect("monta o grupo de topo");

    let mut c = cena(projeto_com(vec![]).0, &m, posicao_de_teste(), vec![], None);
    let todas = c
        .sessao
        .preparar_virar_chapa(c.objeto, None)
        .expect("prepara");
    assert_eq!(todas.linhas().len(), 2, "duas peças");
    let faces_da_outra = todas.linhas()[1].faces.clone();
    let antes_da_outra: Vec<Vec<[i64; 3]>> = faces_da_outra
        .iter()
        .map(|f| assinatura_da_face(&m, *f))
        .collect();

    let so_a_primeira = c
        .sessao
        .preparar_virar_chapa(c.objeto, Some(&[AlvoRef::Face(todas.linhas()[0].faces[0])]))
        .expect("prepara a primeira");
    let r = c
        .sessao
        .virar_chapa(&so_a_primeira, DestinoDaConversao::MovelNovo, None)
        .expect("vira a primeira");
    let chapa = c
        .sessao
        .projeto()
        .chapas()
        .obter(r.chapas[0])
        .expect("chapa");
    assert_eq!(chapa.comprimento.um(), 600_000);
    assert_eq!(chapa.largura.um(), 400_000);
    assert_eq!(chapa.espessura.um(), 18_000);

    let geometria = c
        .sessao
        .projeto()
        .modelos_livres()
        .obter(c.objeto)
        .expect("o objeto fica")
        .geometria
        .clone();
    let (depois, _) = de_geometria(&geometria).expect("abre");
    let agora: Vec<Vec<[i64; 3]>> = faces_da_outra
        .iter()
        .map(|f| assinatura_da_face(&depois, *f))
        .collect();
    assert_eq!(antes_da_outra, agora, "a outra peça fica igual");

    let pasta = std::env::temp_dir().join(format!(
        "axiordos-grupo-de-topo-{}-{}",
        std::process::id(),
        modelo::Uuid::new_v4().simple()
    ));
    std::fs::create_dir_all(&pasta).expect("pasta temporária");
    let caminho = pasta.join("obra.axarq");
    let mut doc = Documento::novo(c.sessao.projeto(), ConfigArquivo::padrao()).expect("doc novo");
    doc.salvar_como(&caminho, c.sessao.projeto())
        .expect("grava");
    doc.fechar().expect("fecha");
    let reaberto = Documento::abrir(&caminho, ConfigArquivo::padrao()).expect("reabre");
    let _ = std::fs::remove_dir_all(&pasta);
    match reaberto {
        Abertura::Aberto(aberto) => assert!(aberto.avisos.is_empty(), "sem avisos ao reabrir"),
        _ => panic!("esperava Abertura::Aberto"),
    }
}

/// Uma caixa de 600 × 400 × 40 mm com um vazio dentro: uma caixa de 100 × 100 × 20 mm, em z de 10 a 30 mm, com as faces
/// viradas para dentro. Os dois estão num mesmo grupo, como em `placa.rs`. A linha não sai marcada, com o motivo de
/// espessura que varia, e a conversão não tem o que virar.
#[test]
fn caixa_oca_com_vazio_dentro_nao_sai_marcada() {
    let mut m = ModeloLivre::novo();
    let fora = caixa_em(&mut m, 0.0, 600.0, 400.0, 40.0);
    // O vazio é desenhado longe e levado para dentro: puxar não cava dentro de sólido.
    let vazio = caixa_em(&mut m, 3000.0, 100.0, 100.0, 20.0);
    let alvos: Vec<AlvoRef> = vazio.iter().map(|f| AlvoRef::Face(*f)).collect();
    modelo_livre::transformar::transformar(
        &mut m,
        &alvos,
        DMat4::from_translation(DVec3::new(-2.8, 0.15, 0.01)),
        None,
    )
    .expect("leva o vazio para dentro");
    m.operar(None, |x| {
        for f in &vazio {
            x.faces.get_mut(f).expect("face do vazio").reverse();
        }
        Ok(())
    })
    .expect("vira o vazio");
    let todas: Vec<u32> = fora.iter().chain(vazio.iter()).copied().collect();
    m.operar(None, |x| {
        x.group(&todas, "Peca".into())?;
        Ok(())
    })
    .expect("agrupa a caixa e o vazio");

    let mut c = cena(projeto_com(vec![]).0, &m, posicao_de_teste(), vec![], None);
    let conv = c
        .sessao
        .preparar_virar_chapa(c.objeto, None)
        .expect("prepara");
    let linha = &conv.linhas()[0];
    let motivo = modelo_livre::placa::MotivoDeFicar::EspessuraVaria.to_string();
    let recusa = c
        .sessao
        .virar_chapa(&conv, DestinoDaConversao::MovelNovo, None)
        .err();
    assert_eq!(
        (linha.marcada, linha.motivo.as_deref(), recusa),
        (
            false,
            Some(motivo.as_str()),
            Some(ErroVirarChapa::NadaMarcado)
        )
    );
}
