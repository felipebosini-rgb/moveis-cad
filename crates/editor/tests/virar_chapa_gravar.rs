//! Virar chapa, a gravação (V2b, sentada A): a transação que troca o desenho pela chapa. Medidas inventadas, em
//! milímetros; a tolerância é de 0,001 mm, salvo onde o teste diz outra. Os ajudantes são os de `tests/virar_chapa.rs`.

use editor::Sessao;
use editor::virar_chapa::{Conversao, DestinoDaConversao, ErroVirarChapa};
use modelo::{
    Ambiente, Chapa, Etiqueta, Fitas, Id, Material, Medida, Movel, Nivel, ObjetoLivre, Origem,
    Papel, Projeto, Receita, TipoMaterial, Transformacao, Veio,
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
        .virar_chapa(&conv, DestinoDaConversao::MovelNovo)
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
    let selecionados: Vec<_> = s.selecao().itens().collect();
    assert_eq!(
        selecionados.len(),
        1,
        "só o móvel fica selecionado: {selecionados:?}"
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
    let s = &mut c.sessao;
    let todas = s.preparar_virar_chapa(c.objeto, None).expect("prepara");
    assert_eq!(todas.linhas().len(), 3, "três peças");
    let antes: Vec<Vec<Vec<[i64; 3]>>> = todas.linhas()[1..]
        .iter()
        .map(|l| l.faces.iter().map(|f| assinatura_da_face(&m, *f)).collect())
        .collect();

    let primeira = todas.linhas()[0].faces[0];
    let escolha = s
        .preparar_virar_chapa(c.objeto, Some(&[AlvoRef::Face(primeira)]))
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
    assert!(s.escolhidos_livres().is_empty(), "a escolha some");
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
        .virar_chapa(&conv, DestinoDaConversao::Movel(movel_do_teste))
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
        let erro = s.virar_chapa(&conv, destino).expect_err("não serve");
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
        s.virar_chapa(&conv, DestinoDaConversao::MovelNovo),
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
        s.virar_chapa(&conv, DestinoDaConversao::MovelNovo),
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
        s.virar_chapa(&conv, DestinoDaConversao::MovelNovo),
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
        s.virar_chapa(&conv_desmarcada, DestinoDaConversao::MovelNovo),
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
        s.virar_chapa(&conv, DestinoDaConversao::MovelNovo),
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
