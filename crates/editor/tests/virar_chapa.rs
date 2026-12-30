//! Virar chapa (V1b): a sugestão de linhas a partir de um modelo livre do projeto.
//! Medidas inventadas, em milímetros; a tolerância é de 0,001 mm, salvo onde o teste diz outra. Imita os ajudantes de
//! `tests/pintar_livre.rs`.

use std::collections::BTreeSet;
use std::fs;
use std::path::PathBuf;
use std::sync::Arc;

use acervo::Acervos;
use catalogo::CatalogoDaEmpresa;
use editor::Sessao;
use editor::chapa_livre::OrigemDaOpcao;
use editor::virar_chapa::{
    ChapaSugerida, Conversao, DestinoDaConversao, ErroVirarChapa, LinhaDeConversao,
    MaterialDaLinha, texto_da_medida,
};
use importador::candidatas::{Tolerancias, Triangulo, medir};
use modelo::{
    Ambiente, CODIGO_A_DEFINIR, GeometriaLivre, Id, Material, Medida, ObjetoLivre, Projeto,
    TipoMaterial, Transformacao, Veio,
};
use modelo::{AparenciaMaterial, OrigemAcervo};
use modelo_livre::pintar::{Quais, Tinta, pintar};
use modelo_livre::placa::MotivoDeFicar;
use modelo_livre::{
    AlvoRef, AlvosLivres, DMat4, DVec3, ModeloLivre, desenho, malha_do_modelo, para_geometria,
    puxar, transformar,
};

/// Ponto em milímetros, convertido para metros (o núcleo trabalha em metros).
fn pm(x: f64, y: f64, z: f64) -> DVec3 {
    DVec3::new(x, y, z) / 1000.0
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

/// Um material que não é chapa (tipo `Outro`).
fn outro(nome: &str) -> Material {
    Material {
        tipo: TipoMaterial::Outro,
        ..chapa(nome, Medida::ZERO, false)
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
    let s = if m.modelo().normal(f).z > 0.0 {
        esp_mm / 1000.0
    } else {
        -esp_mm / 1000.0
    };
    puxar::puxar(&mut m, f, s, None).expect("puxa");
    m
}

/// Pinta as `faces` do modelo com o material `mat` do projeto.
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

/// Pinta todas as faces do modelo com o material `mat` do projeto.
fn pinta_tudo(m: &mut ModeloLivre, mat: Id<Material>) {
    let faces: Vec<u32> = m.modelo().faces.keys().copied().collect();
    pinta_faces(m, &faces, mat);
}

/// A sessão do projeto `p` com o objeto livre `m` na posição `posicao`. Devolve a sessão e o id do objeto.
fn sessao_do_objeto(
    mut p: Projeto,
    m: &ModeloLivre,
    posicao: Transformacao,
) -> (Sessao, Id<ObjetoLivre>) {
    let geometria = para_geometria(m).expect("geometria");
    let (id, _) = p
        .transacao("objeto", |tx| {
            let ambiente = tx.inserir(Ambiente {
                codigo: 0,
                nome: "Sala".into(),
                pe_direito: 2700.0,
                ordem: 0,
                nivel: None,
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

/// A chapa da única linha da conversão, que tem de estar marcada.
fn chapa_unica(conv: &Conversao) -> ChapaSugerida {
    assert_eq!(conv.linhas().len(), 1, "uma linha: {:?}", conv.linhas());
    let linha = &conv.linhas()[0];
    assert!(
        linha.marcada,
        "a linha devia estar marcada: {:?}",
        linha.motivo
    );
    linha.chapa.clone().expect("a linha tem chapa")
}

/// Prepara a caixa `m` (pintada com `mat`, ou sem pintura) no objeto da posição identidade, e devolve a chapa.
fn chapa_da_caixa(p: Projeto, m: &ModeloLivre) -> ChapaSugerida {
    let (s, id) = sessao_do_objeto(p, m, Transformacao::identidade());
    let conv = s.preparar_virar_chapa(id, None).expect("prepara");
    chapa_unica(&conv)
}

#[test]
fn caixa_600_400_18_pintada_com_chapa_de_18_com_veio_vira_chapa_do_projeto() {
    let (p, ids) = projeto_com(vec![chapa("Chapa branca", Medida::de_decimos(180), true)]);
    let mut m = caixa(600.0, 400.0, 18.0);
    pinta_tudo(&mut m, ids[0]);
    let (s, id) = sessao_do_objeto(p, &m, Transformacao::identidade());
    let conv = s.preparar_virar_chapa(id, None).expect("prepara");
    let c = chapa_unica(&conv);
    assert_eq!(c.comprimento.um(), 600_000);
    assert_eq!(c.largura.um(), 400_000);
    assert_eq!(c.espessura.um(), 18_000);
    assert_eq!(c.material, MaterialDaLinha::DoProjeto(ids[0]));
    // Veio: o material tem veio e a pintura não tem direção, então corre no comprimento.
    assert_eq!(c.veio, Veio::Comprimento);
    // A face de cima é a principal, no lugar (z = 18 mm); a translação leva ao canto de baixo, (0, 0, 0).
    for (obtido, esperado) in c.posicao.translacao.iter().zip([0.0, 0.0, 0.0]) {
        assert!(
            perto(*obtido, esperado, 0.001),
            "translação {:?}",
            c.posicao.translacao
        );
    }
}

#[test]
fn objeto_girado_e_deslocado_leva_os_cantos_da_chapa_aos_da_peca() {
    // Um giro de 30 graus em Z e um espelhamento por rotação de 180 graus em X, cada um com deslocamento. Em X 180,
    // a face de cima da obra é a de baixo do objeto: a normal da chapa tem de sair para cima na obra.
    let posicoes = [
        Transformacao {
            translacao: [1200.0, -800.0, 300.0],
            ..Transformacao::rotacao_z(30.0)
        },
        Transformacao {
            translacao: [-500.0, 900.0, 0.0],
            rotacao: [[1.0, 0.0, 0.0], [0.0, -1.0, 0.0], [0.0, 0.0, -1.0]],
        },
    ];
    for posicao in posicoes {
        let (p, ids) = projeto_com(vec![chapa("Chapa branca", Medida::de_decimos(180), false)]);
        let mut m = caixa(600.0, 400.0, 18.0);
        pinta_tudo(&mut m, ids[0]);
        let (s, id) = sessao_do_objeto(p, &m, posicao);
        let conv = s.preparar_virar_chapa(id, None).expect("prepara");
        let c = chapa_unica(&conv);
        assert_eq!(c.comprimento.um(), 600_000, "posição {posicao:?}");
        assert_eq!(c.largura.um(), 400_000, "posição {posicao:?}");
        assert_eq!(c.espessura.um(), 18_000, "posição {posicao:?}");

        // Os 8 cantos da chapa, levados à obra (objeto ∘ chapa), são os 8 cantos da peça na obra, até 0,001 mm.
        let chapa_na_obra = posicao.compor(&c.posicao);
        let (comp, larg, esp) = (600.0, 400.0, 18.0);
        let pecas: Vec<[f64; 3]> = m
            .modelo()
            .vertices
            .values()
            .map(|v| posicao.aplicar([v.p.x * 1000.0, v.p.y * 1000.0, v.p.z * 1000.0]))
            .collect();
        for x in [0.0, comp] {
            for y in [0.0, larg] {
                for z in [0.0, esp] {
                    let canto = chapa_na_obra.aplicar([x, y, z]);
                    let achou = pecas
                        .iter()
                        .any(|q| (0..3).all(|i| perto(canto[i], q[i], 0.001)));
                    assert!(
                        achou,
                        "canto {canto:?} da chapa não é canto da peça; posição {posicao:?}"
                    );
                }
            }
        }
        // A normal da chapa (eixo Z local) sai para cima na obra.
        let normal_na_obra = chapa_na_obra.aplicar_vetor([0.0, 0.0, 1.0]);
        assert!(
            normal_na_obra[2] > 0.999,
            "a normal tem de sair para cima na obra: {normal_na_obra:?}; posição {posicao:?}"
        );
    }
}

#[test]
fn espessura_que_bate_com_a_chapa_grava_a_do_material_e_a_face_de_cima_fica() {
    // 18,04 mm: o material de 18 mm serve (folga de 0,05 mm). Grava 18000 µm; a face de cima fica onde estava
    // (18,04 mm), e a de baixo sobe 0,04 mm.
    let (p, ids) = projeto_com(vec![chapa("Chapa branca", Medida::de_decimos(180), false)]);
    let mut m = caixa(600.0, 400.0, 18.04);
    pinta_tudo(&mut m, ids[0]);
    let c = chapa_da_caixa(p, &m);
    assert_eq!(c.espessura.um(), 18_000);
    assert_eq!(c.material, MaterialDaLinha::DoProjeto(ids[0]));
    let topo = c.posicao.aplicar([0.0, 0.0, 18.0]);
    assert!(
        perto(topo[0], 0.0, 0.001) && perto(topo[1], 0.0, 0.001),
        "topo {topo:?}"
    );
    assert!(
        perto(topo[2], 18.04, 0.001),
        "a face de cima fica em 18,04 mm: {topo:?}"
    );
    assert!(
        perto(c.posicao.translacao[2], 0.04, 0.001),
        "a face de baixo sobe 0,04 mm: {:?}",
        c.posicao.translacao
    );
}

#[test]
fn espessura_fora_da_folga_vira_provisorio_e_dentro_grava_a_do_material() {
    let (p, ids) = projeto_com(vec![chapa("Chapa branca", Medida::de_decimos(180), false)]);
    let casos = [
        (18.06, false, 18_060),
        (17.95, true, 18_000),
        (17.94, false, 17_940),
    ];
    for (esp_mm, serve, gravada) in casos {
        let mut m = caixa(600.0, 400.0, esp_mm);
        pinta_tudo(&mut m, ids[0]);
        let c = chapa_da_caixa(p.clone(), &m);
        assert_eq!(c.espessura.um(), gravada, "espessura desenhada {esp_mm} mm");
        if serve {
            assert_eq!(
                c.material,
                MaterialDaLinha::DoProjeto(ids[0]),
                "{esp_mm} mm"
            );
        } else {
            let texto = texto_da_medida(Medida::de_mm(esp_mm).expect("medida"));
            assert_eq!(
                c.material,
                MaterialDaLinha::Provisorio {
                    nome: format!("Desenho · Chapa branca · {texto} mm (a definir)"),
                    origem: Some(ids[0]),
                },
                "{esp_mm} mm"
            );
        }
    }
}

#[test]
fn fora_dos_limites_da_empresa_fica_travada_com_a_frase_e_nos_limites_serve() {
    let (p, ids) = projeto_com(vec![chapa("Chapa branca", Medida::de_decimos(180), false)]);
    // Abaixo do mínimo (3 mm) e acima do máximo (40 mm): travadas, com a frase dos limites.
    for (esp_mm, texto) in [(2.9, "2,9"), (40.1, "40,1")] {
        let mut m = caixa(600.0, 400.0, esp_mm);
        pinta_tudo(&mut m, ids[0]);
        let (s, id) = sessao_do_objeto(p.clone(), &m, Transformacao::identidade());
        let conv = s.preparar_virar_chapa(id, None).expect("prepara");
        let linha = &conv.linhas()[0];
        assert!(!linha.marcada, "{esp_mm} mm fica de fora");
        assert_eq!(
            linha.motivo.as_deref(),
            Some(format!("tem {texto} mm de espessura; chapa vai de 3 a 40 mm").as_str())
        );
    }
    // Nos limites (3 e 40 mm): servem, como provisórias (a chapa do projeto tem 18 mm).
    for (esp_mm, texto, gravada) in [(3.0, "3", 3_000), (40.0, "40", 40_000)] {
        let mut m = caixa(600.0, 400.0, esp_mm);
        pinta_tudo(&mut m, ids[0]);
        let c = chapa_da_caixa(p.clone(), &m);
        assert_eq!(c.espessura.um(), gravada, "{esp_mm} mm");
        assert_eq!(
            c.material,
            MaterialDaLinha::Provisorio {
                nome: format!("Desenho · Chapa branca · {texto} mm (a definir)"),
                origem: Some(ids[0]),
            },
            "{esp_mm} mm"
        );
    }
}

#[test]
fn sem_pintura_ou_com_material_que_nao_e_chapa_ou_apagado_fica_provisorio() {
    let (p, ids) = projeto_com(vec![outro("Carvalho")]);
    // Sem pintura: "Sem material", sem origem e sem veio.
    let sem = chapa_da_caixa(p.clone(), &caixa(600.0, 400.0, 18.0));
    assert_eq!(
        sem.material,
        MaterialDaLinha::Provisorio {
            nome: "Desenho · Sem material · 18 mm (a definir)".into(),
            origem: None,
        }
    );
    assert_eq!(sem.veio, Veio::Indiferente);
    assert_eq!(sem.espessura.um(), 18_000);

    // Pintada com material que não é chapa: provisório com o nome dele e a origem.
    let mut m = caixa(600.0, 400.0, 18.0);
    pinta_tudo(&mut m, ids[0]);
    let com_outro = chapa_da_caixa(p, &m);
    assert_eq!(
        com_outro.material,
        MaterialDaLinha::Provisorio {
            nome: "Desenho · Carvalho · 18 mm (a definir)".into(),
            origem: Some(ids[0]),
        }
    );
    assert_eq!(com_outro.veio, Veio::Indiferente);

    // Pintada com material que não está no projeto (apagado): "Sem material", sem origem.
    let (_, fantasma) = projeto_com(vec![chapa("Fantasma", Medida::de_decimos(180), false)]);
    let (p_sem, _) = projeto_com(vec![chapa("Outro", Medida::de_decimos(180), false)]);
    let mut apagada = caixa(600.0, 400.0, 18.0);
    pinta_tudo(&mut apagada, fantasma[0]);
    let (s, id) = sessao_do_objeto(p_sem, &apagada, Transformacao::identidade());
    let conv = s.preparar_virar_chapa(id, None).expect("prepara");
    let c = chapa_unica(&conv);
    assert_eq!(
        conv.perdem_pintura(),
        1,
        "a pintura apagada se perde, e a janela avisa"
    );
    assert_eq!(
        c.material,
        MaterialDaLinha::Provisorio {
            nome: "Desenho · Sem material · 18 mm (a definir)".into(),
            origem: None,
        }
    );
}

/// Um projeto com um objeto livre para cada modelo de `ms`, na posição identidade. Devolve a sessão e os ids.
fn sessao_com_objetos(ms: &[ModeloLivre]) -> (Sessao, Vec<Id<ObjetoLivre>>) {
    let mut p = Projeto::novo("Teste");
    let geometrias: Vec<GeometriaLivre> = ms
        .iter()
        .map(|m| para_geometria(m).expect("geometria"))
        .collect();
    let (ids, _) = p
        .transacao("objetos", |tx| {
            let ambiente = tx.inserir(Ambiente {
                codigo: 0,
                nome: "Sala".into(),
                pe_direito: 2700.0,
                ordem: 0,
                nivel: None,
                etiquetas: vec![],
            });
            Ok(geometrias
                .iter()
                .map(|g| {
                    tx.inserir(ObjetoLivre {
                        ambiente,
                        nome: "Caixa".into(),
                        posicao: Transformacao::identidade(),
                        geometria: g.clone(),
                        etiquetas: Vec::new(),
                    })
                })
                .collect::<Vec<_>>())
        })
        .expect("objetos");
    (Sessao::com_projeto(p), ids)
}

/// Acrescenta ao modelo uma caixa de 600 × 400 × 18 mm no chão, em `x_mm`, sem grupo. Devolve as faces novas.
fn caixa_solta_em(m: &mut ModeloLivre, x_mm: f64) -> Vec<u32> {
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
    m.modelo()
        .faces
        .keys()
        .copied()
        .filter(|f| !antes.contains(f))
        .collect()
}

/// A caixa de `caixa_solta_em` num grupo do usuário `nome`. Devolve o grupo e as faces dela.
fn caixa_no_grupo(m: &mut ModeloLivre, x_mm: f64, nome: &str) -> (u32, Vec<u32>) {
    let faces = caixa_solta_em(m, x_mm);
    let grupo = m
        .operar(None, |x| x.group(&faces, nome.to_string()))
        .expect("grupo");
    (grupo, faces)
}

/// Os nomes das linhas, na ordem.
fn nomes(conv: &Conversao) -> Vec<String> {
    conv.linhas().iter().map(|l| l.nome.clone()).collect()
}

#[test]
fn veio_gira_entre_comprimento_e_largura_e_sem_veio_nao_gira() {
    // Seis tiras de 100 × 400 mm pintadas com chapa que tem veio: o veio corre nos 400, então sai Largura.
    let (p, ids) = projeto_com(vec![chapa("Chapa com veio", Medida::de_decimos(180), true)]);
    let mut m = caixa(600.0, 400.0, 18.0);
    for x in [100.0, 200.0, 300.0, 400.0, 500.0] {
        desenho::desenhar_linha(&mut m, None, pm(x, 0.0, 18.0), pm(x, 400.0, 18.0), None)
            .expect("linha da tira");
    }
    let topo: Vec<u32> = m
        .modelo()
        .faces
        .keys()
        .copied()
        .filter(|f| m.modelo().normal(*f).z > 0.99)
        .collect();
    assert_eq!(topo.len(), 6, "seis tiras na face de cima");
    pinta_faces(&mut m, &topo, ids[0]);
    let (s, id) = sessao_do_objeto(p, &m, Transformacao::identidade());
    let mut conv = s.preparar_virar_chapa(id, None).expect("prepara");
    let veio = |conv: &Conversao| conv.linhas()[0].chapa.as_ref().expect("chapa").veio;
    assert_eq!(veio(&conv), Veio::Largura);
    assert!(conv.girar_veio(0), "gira o veio");
    assert_eq!(veio(&conv), Veio::Comprimento);
    assert!(conv.girar_veio(0), "gira de volta");
    assert_eq!(veio(&conv), Veio::Largura);

    // Sem pintura, o veio é Indiferente e não gira.
    let (s2, id2) = sessao_do_objeto(
        projeto_com(vec![]).0,
        &caixa(600.0, 400.0, 18.0),
        Transformacao::identidade(),
    );
    let mut sem = s2.preparar_virar_chapa(id2, None).expect("prepara");
    assert_eq!(veio(&sem), Veio::Indiferente);
    assert!(!sem.girar_veio(0), "sem veio não gira");
}

#[test]
fn escolha_pega_face_aresta_grupo_e_recusa_o_que_nao_e_peca() {
    let mut m = ModeloLivre::novo();
    let (ga, _) = caixa_no_grupo(&mut m, 0.0, "A");
    let (_, fb) = caixa_no_grupo(&mut m, 1000.0, "B");
    let (gc, _) = caixa_no_grupo(&mut m, 2000.0, "C");
    let aresta_de_c = AlvosLivres::de_modelo(&m)
        .arestas_escolheveis()
        .find(|a| a.grupo == Some(gc))
        .expect("uma aresta de C")
        .id;
    let (p, _) = projeto_com(vec![]);
    let (s, id) = sessao_do_objeto(p, &m, Transformacao::identidade());

    let tudo = s.preparar_virar_chapa(id, None).expect("o desenho inteiro");
    assert_eq!(nomes(&tudo), vec!["A", "B", "C"]);
    let por_face = s
        .preparar_virar_chapa(id, Some(&[AlvoRef::Face(fb[0])]))
        .expect("uma face de B");
    assert_eq!(nomes(&por_face), vec!["B"]);
    let por_aresta = s
        .preparar_virar_chapa(id, Some(&[AlvoRef::Aresta(aresta_de_c)]))
        .expect("uma aresta de C");
    assert_eq!(nomes(&por_aresta), vec!["C"]);
    let por_grupo = s
        .preparar_virar_chapa(id, Some(&[AlvoRef::Grupo(ga)]))
        .expect("o grupo A");
    assert_eq!(nomes(&por_grupo), vec!["A"]);
    assert_eq!(
        s.preparar_virar_chapa(id, Some(&[])).unwrap_err(),
        ErroVirarChapa::NadaEscolhido,
        "lista vazia"
    );

    // Grupo do usuário com duas peças: duas linhas.
    let mut duas = ModeloLivre::novo();
    let mut faces_duas = caixa_solta_em(&mut duas, 0.0);
    faces_duas.extend(caixa_solta_em(&mut duas, 1000.0));
    let g_duas = duas
        .operar(None, |x| x.group(&faces_duas, "Conjunto".to_string()))
        .expect("grupo");
    let (p2, _) = projeto_com(vec![]);
    let (s2, id2) = sessao_do_objeto(p2, &duas, Transformacao::identidade());
    let do_grupo = s2
        .preparar_virar_chapa(id2, Some(&[AlvoRef::Grupo(g_duas)]))
        .expect("as duas peças do grupo");
    assert_eq!(do_grupo.linhas().len(), 2, "duas peças no grupo");

    // Desenho só com uma face solta: não há peça.
    let mut so_face = ModeloLivre::novo();
    desenho::desenhar_retangulo(
        &mut so_face,
        None,
        [
            pm(0.0, 0.0, 0.0),
            pm(600.0, 0.0, 0.0),
            pm(600.0, 400.0, 0.0),
            pm(0.0, 400.0, 0.0),
        ],
        None,
    )
    .expect("retângulo");
    let (p3, _) = projeto_com(vec![]);
    let (s3, id3) = sessao_do_objeto(p3, &so_face, Transformacao::identidade());
    assert_eq!(
        s3.preparar_virar_chapa(id3, None).unwrap_err(),
        ErroVirarChapa::NadaEscolhido,
        "face solta não é peça"
    );
}

#[test]
fn objeto_fora_do_projeto_e_projeto_so_leitura_recusam() {
    let m = caixa(600.0, 400.0, 18.0);
    let (p, _) = projeto_com(vec![]);
    let (mut s, id) = sessao_do_objeto(p, &m, Transformacao::identidade());
    // Um objeto de outro projeto: o id não está neste.
    let (_, de_outro) = sessao_do_objeto(projeto_com(vec![]).0, &m, Transformacao::identidade());
    assert_eq!(
        s.preparar_virar_chapa(de_outro, None).unwrap_err(),
        ErroVirarChapa::Inexistente
    );
    s.definir_somente_leitura(true);
    assert_eq!(
        s.preparar_virar_chapa(id, None).unwrap_err(),
        ErroVirarChapa::SomenteLeitura,
        "só leitura recusa até o objeto que existe"
    );
}

#[test]
fn peca_que_nao_serve_fica_desmarcada_com_motivo_e_nao_marca() {
    // Uma caixa e um cilindro de raio 15 mm e altura 600 mm: o cilindro tem borda inclinada e não serve.
    let mut m = caixa(600.0, 400.0, 18.0);
    let d = desenho::desenhar_circulo(
        &mut m,
        None,
        pm(2000.0, 0.0, 0.0),
        DVec3::Z,
        DVec3::X,
        0.015,
        24,
        None,
    )
    .expect("círculo");
    let base = d.faces[0];
    let altura = if m.modelo().normal(base).z > 0.0 {
        0.6
    } else {
        -0.6
    };
    puxar::puxar(&mut m, base, altura, None).expect("puxa o cilindro");
    let (p, _) = projeto_com(vec![]);
    let (s, id) = sessao_do_objeto(p, &m, Transformacao::identidade());
    let mut conv = s.preparar_virar_chapa(id, None).expect("prepara");
    assert_eq!(conv.linhas().len(), 2, "a caixa e o cilindro");
    let i = conv
        .linhas()
        .iter()
        .position(|l| l.chapa.is_none())
        .expect("o cilindro não serve");
    let linha = &conv.linhas()[i];
    assert!(!linha.marcada, "o cilindro começa desmarcado");
    assert_eq!(
        linha.motivo.as_deref(),
        Some(MotivoDeFicar::BordaInclinada.to_string().as_str())
    );
    assert!(!conv.marcar(i, true), "peça que não serve não marca");
    conv.marcar_todas(true);
    assert!(
        !conv.linhas()[i].marcada,
        "marcar_todas não marca a que não serve"
    );
    assert_eq!(conv.marcadas(), 1, "só a caixa");
    assert!(!conv.marcar(9, true), "índice inválido não marca");
}

#[test]
fn materiais_que_servem_em_ordem_e_troca_de_material() {
    let (p, ids) = projeto_com(vec![
        chapa("Branca", Medida::de_decimos(180), false),
        chapa("Cinza", Medida::de_decimos(150), false),
        Material {
            codigo: CODIGO_A_DEFINIR.into(),
            ..chapa("A definir", Medida::de_decimos(180), false)
        },
        Material {
            tipo: TipoMaterial::Fita {
                largura: Medida::de_decimos(200),
                espessura: Medida::de_decimos(180),
                combina_com: None,
            },
            ..chapa("Fita", Medida::ZERO, false)
        },
        chapa("azul", Medida::de_decimos(180), false),
    ]);
    let m = caixa(600.0, 400.0, 18.04);
    let (s, id) = sessao_do_objeto(p.clone(), &m, Transformacao::identidade());
    let mut conv = s.preparar_virar_chapa(id, None).expect("prepara");
    assert_eq!(
        conv.materiais_que_servem(&p, None, 0),
        vec![
            (OrigemDaOpcao::Projeto(ids[4]), "azul".to_string()),
            (OrigemDaOpcao::Projeto(ids[0]), "Branca".to_string())
        ],
        "18 entra, em ordem de nome; 15, a definir e fita não"
    );

    assert!(
        !conv.trocar_material(&p, None, 0, Some(&OrigemDaOpcao::Projeto(ids[1]))),
        "15 mm não serve"
    );
    assert!(
        !conv.trocar_material(&p, None, 0, Some(&OrigemDaOpcao::Projeto(ids[3]))),
        "fita não serve"
    );
    assert!(
        conv.trocar_material(&p, None, 0, Some(&OrigemDaOpcao::Projeto(ids[4]))),
        "chapa de 18 serve"
    );
    let c = conv.linhas()[0].chapa.clone().expect("chapa");
    assert_eq!(c.material, MaterialDaLinha::DoProjeto(ids[4]));
    assert_eq!(c.espessura.um(), 18_000);
    assert!(
        perto(c.posicao.translacao[2], 0.04, 0.001),
        "a base sobe 0,04 mm"
    );

    assert!(conv.trocar_material(&p, None, 0, None), "volta à sugestão");
    let volta = conv.linhas()[0].chapa.clone().expect("chapa");
    assert!(matches!(volta.material, MaterialDaLinha::Provisorio { .. }));
    assert_eq!(volta.espessura.um(), 18_040);
}

#[test]
fn nome_vem_do_grupo_ou_e_peca_com_a_posicao() {
    let mut m = ModeloLivre::novo();
    caixa_no_grupo(&mut m, 0.0, "Lateral");
    caixa_solta_em(&mut m, 1000.0);
    let (p, _) = projeto_com(vec![]);
    let (s, id) = sessao_do_objeto(p, &m, Transformacao::identidade());
    let conv = s.preparar_virar_chapa(id, None).expect("prepara");
    assert_eq!(nomes(&conv), vec!["Lateral", "Peça 2"]);
}

/// As 20 caixas da conferência: comprimento, largura e espessura (mm), e a rotação em X e em Z (graus). Fixas.
const CAIXAS_DA_CONFERENCIA: [(f64, f64, f64, f64, f64); 20] = [
    (600.0, 400.0, 18.0, 0.0, 0.0),
    (720.0, 560.0, 18.0, 0.0, 30.0),
    (300.0, 150.0, 16.0, 90.0, 0.0),
    (900.0, 350.0, 25.0, 0.0, 77.5),
    (450.0, 450.0, 36.0, 20.0, 0.0),
    (1200.0, 300.0, 18.0, 45.0, 15.0),
    (250.0, 800.0, 18.0, 0.0, -40.0),
    (640.0, 320.0, 16.0, 90.0, 60.0),
    (980.0, 610.0, 25.0, 33.0, 0.0),
    (150.0, 120.0, 18.0, 0.0, 10.0),
    (700.0, 210.0, 36.0, 0.0, 0.0),
    (415.0, 380.0, 18.0, 12.5, 72.0),
    (1000.0, 500.0, 16.0, 0.0, 5.0),
    (330.0, 290.0, 18.0, 90.0, 90.0),
    (560.0, 240.0, 25.0, 60.0, 0.0),
    (870.0, 430.0, 18.0, 0.0, 45.0),
    (205.0, 165.0, 18.0, 25.0, -20.0),
    (640.0, 640.0, 36.0, 0.0, 0.0),
    (1150.0, 275.0, 16.0, 0.0, 135.0),
    (480.0, 330.0, 18.0, 70.0, 22.0),
];

#[test]
fn medidas_batem_com_o_importador_em_20_caixas() {
    let mut modelos = Vec::new();
    for (comp, larg, esp, rx, rz) in CAIXAS_DA_CONFERENCIA {
        let mut m = caixa(comp, larg, esp);
        let alvos: Vec<AlvoRef> = m.modelo().faces.keys().map(|f| AlvoRef::Face(*f)).collect();
        let giro =
            DMat4::from_rotation_x(rx.to_radians()) * DMat4::from_rotation_z(rz.to_radians());
        transformar::transformar(&mut m, &alvos, giro, None).expect("gira a caixa");
        modelos.push(m);
    }
    let (s, ids) = sessao_com_objetos(&modelos);
    for (i, m) in modelos.iter().enumerate() {
        let conv = s.preparar_virar_chapa(ids[i], None).expect("prepara");
        let c = chapa_unica(&conv);
        let malha = malha_do_modelo(m);
        let triangulos: Vec<Triangulo> = malha
            .triangulos
            .iter()
            .map(|t| Triangulo {
                posicoes: t.vertices.map(|v| malha.vertices[v as usize]),
                uvs: None,
                uv_para_veio: true,
                material: None,
            })
            .collect();
        let cand = medir(&triangulos, &Tolerancias::default())
            .unwrap_or_else(|| panic!("caixa {i} sem candidata"));
        let pares = [
            ("comprimento", c.comprimento.mm(), cand.comprimento_mm),
            ("largura", c.largura.mm(), cand.largura_mm),
            ("espessura", c.espessura.mm(), cand.espessura_mm),
        ];
        for (nome, obtido, do_importador) in pares {
            assert!(
                perto(obtido, do_importador, 0.1),
                "caixa {i} ({nome}): {obtido} mm, importador {do_importador} mm"
            );
        }
    }
}

/// A única linha da conversão de `m` no projeto `p`, mesmo que travada.
fn linha_unica(p: Projeto, m: &ModeloLivre) -> LinhaDeConversao {
    let (s, id) = sessao_do_objeto(p, m, Transformacao::identidade());
    let conv = s.preparar_virar_chapa(id, None).expect("prepara");
    assert_eq!(conv.linhas().len(), 1, "uma linha");
    conv.linhas()[0].clone()
}

/// Caixa de 600 × 400 mm com `esp` mm, com a face de cima cortada em seis tiras de 100 × 400, todas pintadas de
/// `mat`. O veio das tiras corre nos 400: sai Largura.
fn caixa_em_tiras(esp: f64, mat: Id<Material>) -> ModeloLivre {
    let mut m = caixa(600.0, 400.0, esp);
    for x in [100.0, 200.0, 300.0, 400.0, 500.0] {
        desenho::desenhar_linha(&mut m, None, pm(x, 0.0, esp), pm(x, 400.0, esp), None)
            .expect("linha da tira");
    }
    let topo: Vec<u32> = m
        .modelo()
        .faces
        .keys()
        .copied()
        .filter(|f| m.modelo().normal(*f).z > 0.99)
        .collect();
    assert_eq!(topo.len(), 6, "seis tiras na face de cima");
    pinta_faces(&mut m, &topo, mat);
    m
}

#[test]
fn limite_vale_para_a_espessura_gravada_e_nao_a_desenhada() {
    // Padrão de 3 a 40 mm: a espessura que entra no limite é a que será gravada.
    let (p, ids) = projeto_com(vec![chapa("Chapa 40", Medida::de_decimos(400), false)]);
    let mut m = caixa(600.0, 400.0, 40.03);
    pinta_tudo(&mut m, ids[0]);
    let c = linha_unica(p.clone(), &m);
    assert!(c.marcada, "40,03 pintada com chapa de 40 serve");
    let chapa_40 = c.chapa.expect("chapa");
    assert_eq!(chapa_40.espessura.um(), 40_000);
    assert_eq!(chapa_40.material, MaterialDaLinha::DoProjeto(ids[0]));

    let sem_pintura = linha_unica(p.clone(), &caixa(600.0, 400.0, 40.03));
    assert!(!sem_pintura.marcada, "40,03 sem pintura fica travada");
    assert_eq!(
        sem_pintura.motivo.as_deref(),
        Some("tem 40,03 mm de espessura; chapa vai de 3 a 40 mm")
    );

    let (p3, ids3) = projeto_com(vec![chapa("Chapa 3", Medida::de_decimos(30), false)]);
    let mut m3 = caixa(600.0, 400.0, 2.97);
    pinta_tudo(&mut m3, ids3[0]);
    let c3 = linha_unica(p3, &m3);
    assert!(c3.marcada, "2,97 pintada com chapa de 3 serve");
    assert_eq!(c3.chapa.expect("chapa").espessura.um(), 3_000);

    // Chapa de catálogo de 45 mm numa peça de 45 mm: a gravada está fora do padrão, então fica travada.
    let (p45, ids45) = projeto_com(vec![chapa("Chapa 45", Medida::de_decimos(450), false)]);
    let mut m45 = caixa(600.0, 400.0, 45.0);
    pinta_tudo(&mut m45, ids45[0]);
    let travada = linha_unica(p45, &m45);
    assert!(!travada.marcada, "45 mm fica travada");
    assert_eq!(
        travada.motivo.as_deref(),
        Some("tem 45 mm de espessura; chapa vai de 3 a 40 mm")
    );
}

#[test]
fn padrao_da_empresa_trocado_trava_a_chapa_de_18() {
    let (p, ids) = projeto_com(vec![chapa("Chapa 18", Medida::de_decimos(180), false)]);
    let mut m = caixa(600.0, 400.0, 18.0);
    pinta_tudo(&mut m, ids[0]);
    let (mut s, id) = sessao_do_objeto(p, &m, Transformacao::identidade());
    let mut padrao = modelo::PadraoConstrutivo::default();
    padrao.limites.espessura_minima_chapa = Medida::de_decimos(200);
    s.definir_padrao_da_empresa(padrao);
    let conv = s.preparar_virar_chapa(id, None).expect("prepara");
    let linha = &conv.linhas()[0];
    assert!(!linha.marcada, "18 mm fica de fora com o mínimo de 20 mm");
    assert_eq!(
        linha.motivo.as_deref(),
        Some("tem 18 mm de espessura; chapa vai de 20 a 40 mm")
    );
}

#[test]
fn peca_de_25_pintada_com_chapa_de_18_com_veio_vira_provisorio_com_o_veio_da_pintura() {
    let (p, ids) = projeto_com(vec![chapa("Veio A", Medida::de_decimos(180), true)]);
    // Veio no comprimento (pintura inteira): provisório com Comprimento.
    let mut inteira = caixa(600.0, 400.0, 25.0);
    pinta_tudo(&mut inteira, ids[0]);
    let c = linha_unica(p.clone(), &inteira).chapa.expect("chapa");
    assert!(
        matches!(c.material, MaterialDaLinha::Provisorio { .. }),
        "25 não bate com 18"
    );
    assert_eq!(c.veio, Veio::Comprimento);
    // Veio na largura (tiras de 400): provisório com Largura.
    let tiras = caixa_em_tiras(25.0, ids[0]);
    let c2 = linha_unica(p, &tiras).chapa.expect("chapa");
    assert!(matches!(c2.material, MaterialDaLinha::Provisorio { .. }));
    assert_eq!(c2.veio, Veio::Largura);
}

#[test]
fn trocar_material_com_veio_segue_a_pintura_e_zera_o_giro() {
    let (p, ids) = projeto_com(vec![
        chapa("Veio A", Medida::de_decimos(180), true),
        chapa("Veio B", Medida::de_decimos(180), true),
        chapa("Liso", Medida::de_decimos(180), false),
    ]);
    let (a, b, liso) = (ids[0], ids[1], ids[2]);
    let (s, id) = sessao_do_objeto(
        p.clone(),
        &caixa(600.0, 400.0, 18.0),
        Transformacao::identidade(),
    );
    let mut sem = s.preparar_virar_chapa(id, None).expect("prepara");
    assert!(sem.trocar_material(&p, None, 0, Some(&OrigemDaOpcao::Projeto(b))));
    assert_eq!(
        sem.linhas()[0].chapa.as_ref().expect("chapa").veio,
        Veio::Comprimento,
        "sem pintura corre no comprimento"
    );
    assert!(
        sem.trocar_material(&p, None, 0, Some(&OrigemDaOpcao::Projeto(liso))),
        "liso de 18 também serve"
    );
    assert_eq!(
        sem.linhas()[0].chapa.as_ref().expect("chapa").veio,
        Veio::Indiferente
    );

    // Pintura com veio na largura: a sugestão sai Largura; girar põe Comprimento; trocar devolve Largura e zera o giro.
    let (s2, id2) = sessao_do_objeto(
        p.clone(),
        &caixa_em_tiras(18.0, a),
        Transformacao::identidade(),
    );
    let mut com = s2.preparar_virar_chapa(id2, None).expect("prepara");
    let veio = |conv: &Conversao| conv.linhas()[0].chapa.as_ref().expect("chapa").veio;
    assert_eq!(veio(&com), Veio::Largura);
    assert!(com.girar_veio(0));
    assert_eq!(veio(&com), Veio::Comprimento);
    assert!(com.trocar_material(&p, None, 0, Some(&OrigemDaOpcao::Projeto(b))));
    assert_eq!(veio(&com), Veio::Largura, "o sentido volta ao da pintura");
    assert!(com.girar_veio(0), "o giro começa de novo do zero");
    assert_eq!(veio(&com), Veio::Comprimento);
}

#[test]
fn contagens_mudam_com_a_marcacao_das_linhas() {
    let (p, ids) = projeto_com(vec![
        chapa("Veio A", Medida::de_decimos(180), true),
        Material {
            codigo: CODIGO_A_DEFINIR.into(),
            ..chapa("A definir", Medida::de_decimos(180), false)
        },
    ]);
    let (_, fantasma) = projeto_com(vec![chapa("Fantasma", Medida::de_decimos(180), false)]);
    let mut m = ModeloLivre::novo();
    let apagada = caixa_solta_em(&mut m, 0.0);
    let definir = caixa_solta_em(&mut m, 1000.0);
    pinta_faces(&mut m, &apagada, fantasma[0]);
    pinta_faces(&mut m, &definir, ids[1]);
    let (s, id) = sessao_do_objeto(p, &m, Transformacao::identidade());
    let mut conv = s.preparar_virar_chapa(id, None).expect("prepara");
    assert_eq!(
        (
            conv.marcadas(),
            conv.que_ficam(),
            conv.perdem_pintura(),
            conv.provisorias()
        ),
        (2, 0, 1, 2)
    );
    assert!(conv.marcar(0, false));
    assert_eq!(
        (
            conv.marcadas(),
            conv.que_ficam(),
            conv.perdem_pintura(),
            conv.provisorias()
        ),
        (1, 1, 0, 1)
    );
    assert!(conv.marcar(1, false));
    assert_eq!(
        (
            conv.marcadas(),
            conv.que_ficam(),
            conv.perdem_pintura(),
            conv.provisorias()
        ),
        (0, 2, 0, 0)
    );
}

#[test]
fn material_a_definir_pintado_e_provisoria() {
    let (p, ids) = projeto_com(vec![Material {
        codigo: CODIGO_A_DEFINIR.into(),
        ..chapa("A definir", Medida::de_decimos(180), false)
    }]);
    let mut m = caixa(600.0, 400.0, 18.0);
    pinta_tudo(&mut m, ids[0]);
    let (s, id) = sessao_do_objeto(p, &m, Transformacao::identidade());
    let conv = s.preparar_virar_chapa(id, None).expect("prepara");
    let c = chapa_unica(&conv);
    assert_eq!(c.material, MaterialDaLinha::DoProjeto(ids[0]));
    assert!(c.a_definir, "o material é 'a definir'");
    assert_eq!(conv.provisorias(), 1);
}

#[test]
fn caixa_sem_pintura_e_provisoria_e_deixa_de_ser_ao_trocar_por_chapa_do_projeto() {
    let (p, ids) = projeto_com(vec![chapa("Chapa 18", Medida::de_decimos(180), false)]);
    let m = caixa(600.0, 400.0, 18.0);
    let (s, id) = sessao_do_objeto(p.clone(), &m, Transformacao::identidade());
    let mut conv = s.preparar_virar_chapa(id, None).expect("prepara");
    assert_eq!(conv.provisorias(), 1, "sem pintura, a chapa é provisória");
    assert!(
        conv.trocar_material(&p, None, 0, Some(&OrigemDaOpcao::Projeto(ids[0]))),
        "chapa de 18 serve"
    );
    assert_eq!(
        conv.provisorias(),
        0,
        "a chapa do projeto não fica 'a definir'"
    );
    assert!(conv.trocar_material(&p, None, 0, None), "volta à sugestão");
    assert_eq!(
        conv.provisorias(),
        1,
        "de volta à sugestão, provisória de novo"
    );
}

#[test]
fn escolha_por_instancia_sai_travada_e_so_vertice_nao_escolhe_nada() {
    let mut m = ModeloLivre::novo();
    let instancia = modelo_livre::casos::componente_solto(&mut m, DVec3::new(2.0, 0.0, 0.0));
    let (p, _) = projeto_com(vec![]);
    let (s, id) = sessao_do_objeto(p, &m, Transformacao::identidade());
    let conv = s
        .preparar_virar_chapa(id, Some(&[AlvoRef::Instancia(instancia)]))
        .expect("o componente");
    assert_eq!(conv.linhas().len(), 1);
    let linha = &conv.linhas()[0];
    assert_eq!(linha.instancia, Some(instancia));
    assert!(linha.chapa.is_none() && !linha.marcada);
    assert_eq!(
        linha.motivo.as_deref(),
        Some(MotivoDeFicar::Componente.to_string().as_str())
    );

    let caixa_m = caixa(600.0, 400.0, 18.0);
    let vertice = *caixa_m.modelo().vertices.keys().next().expect("um vértice");
    let (p2, _) = projeto_com(vec![]);
    let (s2, id2) = sessao_do_objeto(p2, &caixa_m, Transformacao::identidade());
    assert_eq!(
        s2.preparar_virar_chapa(id2, Some(&[AlvoRef::Vertice(vertice)]))
            .unwrap_err(),
        ErroVirarChapa::NadaEscolhido,
        "vértice não conta"
    );
}

/// Prepara a conversão de `m` (o desenho inteiro, ou a escolha) e confere `sobra_no_desenho`. Se há peça marcada,
/// converte de verdade e confere que `desenho_acabou` é o contrário: é o que a janela promete na nota.
fn sobra_conferida(m: &ModeloLivre, escolha: Option<&[AlvoRef]>) -> bool {
    let (p, _) = projeto_com(vec![]);
    let (mut s, id) = sessao_do_objeto(p, m, Transformacao::identidade());
    let conv = s.preparar_virar_chapa(id, escolha).expect("prepara");
    let sobra = conv.sobra_no_desenho();
    if conv.marcadas() > 0 {
        let feito = s
            .virar_chapa(&conv, DestinoDaConversao::MovelNovo, None)
            .expect("converte");
        assert_eq!(
            feito.desenho_acabou, !sobra,
            "a nota e a gravação dizem a mesma coisa"
        );
    }
    sobra
}

#[test]
fn so_a_caixa_nao_deixa_sobra_no_desenho() {
    let mut m = ModeloLivre::novo();
    caixa_solta_em(&mut m, 0.0);
    assert!(!sobra_conferida(&m, None));
}

#[test]
fn caixa_com_linha_solta_deixa_sobra() {
    let mut m = ModeloLivre::novo();
    caixa_solta_em(&mut m, 0.0);
    desenho::desenhar_linha(
        &mut m,
        None,
        pm(2000.0, 0.0, 0.0),
        pm(2600.0, 0.0, 0.0),
        None,
    )
    .expect("linha solta");
    assert!(sobra_conferida(&m, None));
}

#[test]
fn caixa_com_face_solta_deixa_sobra() {
    let mut m = ModeloLivre::novo();
    caixa_solta_em(&mut m, 0.0);
    desenho::desenhar_retangulo(
        &mut m,
        None,
        [
            pm(2000.0, 0.0, 0.0),
            pm(2600.0, 0.0, 0.0),
            pm(2600.0, 400.0, 0.0),
            pm(2000.0, 400.0, 0.0),
        ],
        None,
    )
    .expect("face solta");
    assert!(sobra_conferida(&m, None));
}

#[test]
fn caixa_com_linha_guia_nao_deixa_sobra() {
    // A linha-guia não é aresta nem face: sai junto com o objeto.
    let mut m = ModeloLivre::novo();
    caixa_solta_em(&mut m, 0.0);
    modelo_livre::guias::criar_linha_guia(&mut m, pm(0.0, 0.0, 0.0), DVec3::X).expect("guia");
    assert!(!sobra_conferida(&m, None));
}

#[test]
fn duas_caixas_com_uma_na_escolha_deixa_sobra() {
    let mut m = ModeloLivre::novo();
    let faces_a = caixa_solta_em(&mut m, 0.0);
    caixa_solta_em(&mut m, 1000.0);
    // A escolha é só a face de cima da primeira; a segunda é de fora da escolha e fica no desenho.
    let escolha = [AlvoRef::Face(faces_a[0])];
    assert!(sobra_conferida(&m, Some(&escolha)));
}

#[test]
fn linha_desmarcada_deixa_sobra_e_a_marcada_de_volta_tira() {
    let mut m = ModeloLivre::novo();
    caixa_solta_em(&mut m, 0.0);
    let (p, _) = projeto_com(vec![]);
    let (s, id) = sessao_do_objeto(p, &m, Transformacao::identidade());
    let mut conv = s.preparar_virar_chapa(id, None).expect("prepara");
    assert!(!conv.sobra_no_desenho());
    assert!(conv.marcar(0, false));
    assert!(conv.sobra_no_desenho(), "linha não marcada fica no desenho");
    assert!(conv.marcar(0, true));
    assert!(!conv.sobra_no_desenho());
}

/// Um catálogo com as `materiais` dados (chapas inventadas).
fn catalogo_de_teste(materiais: Vec<Material>) -> CatalogoDaEmpresa {
    CatalogoDaEmpresa {
        materiais,
        ..CatalogoDaEmpresa::default()
    }
}

fn do_catalogo(codigo: &str) -> OrigemDaOpcao {
    OrigemDaOpcao::Catalogo(codigo.to_string())
}

#[test]
fn lista_traz_o_catalogo_so_o_que_serve_e_o_que_o_projeto_ja_tem_nao_repete() {
    let cat = catalogo_de_teste(vec![
        chapa("Cat18", Medida::de_decimos(180), false),
        chapa("Cat25", Medida::de_decimos(250), false),
        chapa("Branca", Medida::de_decimos(180), false),
    ]);
    let (p, ids) = projeto_com(vec![chapa("Branca", Medida::de_decimos(180), false)]);
    let m = caixa(600.0, 400.0, 18.04);
    let (s, id) = sessao_do_objeto(p.clone(), &m, Transformacao::identidade());
    let conv = s.preparar_virar_chapa(id, None).expect("prepara");
    assert_eq!(
        conv.materiais_que_servem(&p, Some(&cat), 0),
        vec![
            (OrigemDaOpcao::Projeto(ids[0]), "Branca".to_string()),
            (do_catalogo("Cat18"), "Cat18".to_string()),
        ],
        "25 mm não serve; a Branca do catálogo é a cópia que o projeto já tem, e não repete"
    );
    assert_eq!(
        conv.materiais_que_servem(&p, None, 0).len(),
        1,
        "sem catálogo, só o material do projeto"
    );
}

#[test]
fn troca_por_catalogo_recusa_codigo_inexistente_material_que_nao_serve_e_catalogo_ausente() {
    let cat = catalogo_de_teste(vec![
        chapa("Cat18", Medida::de_decimos(180), false),
        chapa("Cat25", Medida::de_decimos(250), false),
    ]);
    let (p, _) = projeto_com(vec![]);
    let m = caixa(600.0, 400.0, 18.0);
    let (s, id) = sessao_do_objeto(p.clone(), &m, Transformacao::identidade());
    let mut conv = s.preparar_virar_chapa(id, None).expect("prepara");
    let antes = conv.linhas()[0].clone();
    assert!(
        !conv.trocar_material(&p, None, 0, Some(&do_catalogo("Cat18"))),
        "sem catálogo"
    );
    assert!(
        !conv.trocar_material(&p, Some(&cat), 0, Some(&do_catalogo("NAO-EXISTE"))),
        "código"
    );
    assert!(
        !conv.trocar_material(&p, Some(&cat), 0, Some(&do_catalogo("Cat25"))),
        "25 não serve à de 18"
    );
    assert_eq!(conv.linhas()[0], antes, "nada muda");

    assert!(conv.trocar_material(&p, Some(&cat), 0, Some(&do_catalogo("Cat18"))));
    let c = conv.linhas()[0].chapa.clone().expect("chapa");
    assert!(matches!(
        &c.material,
        MaterialDaLinha::DoCatalogo { codigo, nome } if codigo == "Cat18" && nome == "Cat18"
    ));
    assert_eq!(c.espessura.um(), 18_000);
}

#[test]
fn virar_com_copia_do_catalogo_grava_a_chapa_num_passo_so_e_desfazer_tira_tudo() {
    let cat = catalogo_de_teste(vec![chapa("Cat18", Medida::de_decimos(180), false)]);
    let (p, _) = projeto_com(vec![]);
    let m = caixa(600.0, 400.0, 18.0);
    let (mut s, id) = sessao_do_objeto(p.clone(), &m, Transformacao::identidade());
    let materiais_antes = s.projeto().materiais().iter().count();
    let mut conv = s.preparar_virar_chapa(id, None).expect("prepara");
    assert!(conv.trocar_material(&p, Some(&cat), 0, Some(&do_catalogo("Cat18"))));

    let r = s
        .virar_chapa(&conv, DestinoDaConversao::MovelNovo, Some(&cat))
        .expect("vira");
    assert!(r.avisos.is_empty(), "cópia sem origem no acervo: sem aviso");
    let gravada = s.projeto().obter(r.chapas[0]).expect("chapa").clone();
    let mat = s
        .projeto()
        .materiais()
        .obter(gravada.material)
        .expect("material");
    assert_eq!((mat.nome.as_str(), mat.codigo.as_str()), ("Cat18", "Cat18"));
    assert!(!mat.a_definir(), "o material é o de verdade, não a definir");
    assert_eq!(gravada.espessura.um(), 18_000);
    assert_eq!(
        s.projeto().materiais().iter().count(),
        materiais_antes + 1,
        "uma cópia nova"
    );

    assert_eq!(s.desfazer().as_deref(), Some("Virar chapa"), "um passo só");
    assert_eq!(
        s.projeto().materiais().iter().count(),
        materiais_antes,
        "desfazer tira a cópia"
    );
    assert!(
        s.projeto().obter(r.chapas[0]).is_none(),
        "desfazer tira a chapa"
    );
    assert!(
        s.projeto().moveis().obter(r.movel).is_none(),
        "desfazer tira o móvel"
    );
    assert!(
        s.projeto().modelos_livres().obter(id).is_some(),
        "desfazer devolve o desenho"
    );
    assert_eq!(s.refazer().as_deref(), Some("Virar chapa"));
    assert!(
        s.projeto().obter(r.chapas[0]).is_some(),
        "refazer traz a chapa de volta"
    );
}

#[test]
fn duas_linhas_com_o_mesmo_codigo_do_catalogo_viram_uma_copia_so() {
    let cat = catalogo_de_teste(vec![chapa("Cat18", Medida::de_decimos(180), false)]);
    let (p, _) = projeto_com(vec![]);
    let mut m = ModeloLivre::novo();
    caixa_solta_em(&mut m, 0.0);
    caixa_solta_em(&mut m, 1000.0);
    let (mut s, id) = sessao_do_objeto(p.clone(), &m, Transformacao::identidade());
    let mut conv = s.preparar_virar_chapa(id, None).expect("prepara");
    assert_eq!(conv.linhas().len(), 2, "duas peças");
    assert!(conv.trocar_material(&p, Some(&cat), 0, Some(&do_catalogo("Cat18"))));
    assert!(conv.trocar_material(&p, Some(&cat), 1, Some(&do_catalogo("Cat18"))));

    let r = s
        .virar_chapa(&conv, DestinoDaConversao::MovelNovo, Some(&cat))
        .expect("vira");
    let materiais: Vec<Id<Material>> = r
        .chapas
        .iter()
        .map(|c| s.projeto().obter(*c).expect("chapa").material)
        .collect();
    assert_eq!(
        materiais[0], materiais[1],
        "as duas chapas usam a mesma cópia"
    );
    assert_eq!(
        s.projeto()
            .materiais()
            .iter()
            .filter(|(_, x)| x.codigo == "Cat18")
            .count(),
        1,
        "uma cópia no projeto"
    );
}

#[test]
fn linha_do_catalogo_desmarcada_nao_traz_a_copia() {
    let cat = catalogo_de_teste(vec![chapa("Cat18", Medida::de_decimos(180), false)]);
    let (p, _) = projeto_com(vec![]);
    let mut m = ModeloLivre::novo();
    caixa_solta_em(&mut m, 0.0);
    caixa_solta_em(&mut m, 1000.0);
    let (mut s, id) = sessao_do_objeto(p.clone(), &m, Transformacao::identidade());
    let mut conv = s.preparar_virar_chapa(id, None).expect("prepara");
    assert!(conv.trocar_material(&p, Some(&cat), 0, Some(&do_catalogo("Cat18"))));
    assert!(conv.marcar(0, false), "a primeira sai da marcação");

    let r = s
        .virar_chapa(&conv, DestinoDaConversao::MovelNovo, Some(&cat))
        .expect("vira a outra");
    assert_eq!(r.chapas.len(), 1);
    assert!(
        !s.projeto()
            .materiais()
            .iter()
            .any(|(_, x)| x.codigo == "Cat18"),
        "a linha desmarcada não traz a cópia"
    );
}

#[test]
fn catalogo_que_mudou_desde_a_conferencia_recusa_sem_gravar_nada() {
    let cat = catalogo_de_teste(vec![chapa("Cat18", Medida::de_decimos(180), false)]);
    let (p, _) = projeto_com(vec![]);
    let m = caixa(600.0, 400.0, 18.0);
    let (mut s, id) = sessao_do_objeto(p.clone(), &m, Transformacao::identidade());
    let mut conv = s.preparar_virar_chapa(id, None).expect("prepara");
    assert!(conv.trocar_material(&p, Some(&cat), 0, Some(&do_catalogo("Cat18"))));
    let materiais_antes = s.projeto().materiais().iter().count();
    let moveis_antes = s.projeto().moveis().iter().count();
    let pode_antes = s.pode_desfazer();

    let sumiu = catalogo_de_teste(vec![]);
    assert_eq!(
        s.virar_chapa(&conv, DestinoDaConversao::MovelNovo, Some(&sumiu)),
        Err(ErroVirarChapa::Mudou),
        "o código sumiu"
    );
    let mais_25 = catalogo_de_teste(vec![chapa("Cat18", Medida::de_decimos(250), false)]);
    assert_eq!(
        s.virar_chapa(&conv, DestinoDaConversao::MovelNovo, Some(&mais_25)),
        Err(ErroVirarChapa::Mudou),
        "a espessura passou de 18 para 25"
    );
    let com_veio = catalogo_de_teste(vec![chapa("Cat18", Medida::de_decimos(180), true)]);
    assert_eq!(
        s.virar_chapa(&conv, DestinoDaConversao::MovelNovo, Some(&com_veio)),
        Err(ErroVirarChapa::Mudou),
        "passou a ter veio"
    );
    assert_eq!(
        s.projeto().materiais().iter().count(),
        materiais_antes,
        "projeto igual"
    );
    assert_eq!(
        s.projeto().moveis().iter().count(),
        moveis_antes,
        "nenhum móvel"
    );
    assert_eq!(s.pode_desfazer(), pode_antes, "nenhum passo");
}

#[test]
fn chapa_do_catalogo_com_veio_corre_no_comprimento_e_sem_veio_fica_indiferente() {
    let cat = catalogo_de_teste(vec![
        chapa("Veio18", Medida::de_decimos(180), true),
        chapa("Liso18", Medida::de_decimos(180), false),
    ]);
    let (p, _) = projeto_com(vec![]);
    let m = caixa(600.0, 400.0, 18.0);
    let (s, id) = sessao_do_objeto(p.clone(), &m, Transformacao::identidade());
    let mut conv = s.preparar_virar_chapa(id, None).expect("prepara");
    assert!(conv.trocar_material(&p, Some(&cat), 0, Some(&do_catalogo("Veio18"))));
    assert_eq!(
        conv.linhas()[0].chapa.as_ref().expect("chapa").veio,
        Veio::Comprimento
    );
    assert!(conv.trocar_material(&p, Some(&cat), 0, Some(&do_catalogo("Liso18"))));
    assert_eq!(
        conv.linhas()[0].chapa.as_ref().expect("chapa").veio,
        Veio::Indiferente
    );
}

/// Pasta temporária apagada ao sair do teste.
struct Pasta(PathBuf);

impl Drop for Pasta {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

/// Acervo mínimo com o item `ambientcg/Carv` (cor, relevo e rugosidade; bytes quaisquer, conferidos pelo sha256).
/// O mesmo molde de `tests/materiais_do_acervo_insercao.rs`.
fn acervo_de_teste(nome: &str) -> (Pasta, Acervos) {
    let raiz = std::env::temp_dir().join(format!("axiordos-virar-{}-{nome}", std::process::id()));
    let _ = fs::remove_dir_all(&raiz);
    fs::create_dir_all(raiz.join("materiais")).unwrap();
    fs::create_dir_all(raiz.join("LICENCAS")).unwrap();
    fs::write(
        raiz.join("LICENCAS/CC0-1.0.txt"),
        include_bytes!("../../../acervo/LICENCAS/CC0-1.0.txt"),
    )
    .unwrap();
    fs::write(
        raiz.join("LICENCAS/Apache-2.0.txt"),
        include_bytes!("../../../acervo/LICENCAS/Apache-2.0.txt"),
    )
    .unwrap();
    let arquivos = [
        ("materiais/Carv_cor.png", "cor", b"cor-carvalho".as_slice()),
        ("materiais/Carv_relevo.png", "relevo", b"relevo-carvalho"),
        (
            "materiais/Carv_rugosidade.png",
            "rugosidade",
            b"rugosidade-carvalho",
        ),
    ];
    let mut registros = Vec::new();
    for (caminho, papel, bytes) in arquivos {
        fs::write(raiz.join(caminho), bytes).unwrap();
        registros.push(serde_json::json!({
            "caminho": caminho,
            "papel": papel,
            "sha256": acervo::sha256_hex(bytes),
            "bytes": bytes.len(),
        }));
    }
    let manifesto = serde_json::json!({
        "formato": 1,
        "versao": "acervo-v1",
        "itens": [{
            "id": "ambientcg/Carv",
            "revisao": 1,
            "nome": "Carvalho de teste",
            "categoria": "madeira",
            "fonte": "ambientCG",
            "url": "https://ambientcg.com/view?id=Carv",
            "autor": "ambientCG",
            "licenca": "CC0-1.0",
            "obtido_em": "2026-12-05",
            "arquivos": registros,
            "tamanho_mm": [2750.0, 1850.0],
            "alterado": "sem alteração"
        }]
    });
    fs::write(
        raiz.join("acervo.json"),
        serde_json::to_vec(&manifesto).unwrap(),
    )
    .unwrap();
    let acervo = Acervos::abrir_um(&raiz).expect("abre o acervo de teste");
    (Pasta(raiz), acervo)
}

/// Chapa de 18 mm, sem veio, com origem no acervo `ambientcg/Carv` (nome e código = `codigo`).
fn chapa_do_acervo(codigo: &str) -> Material {
    Material {
        aparencia: Some(AparenciaMaterial {
            acervo: Some(OrigemAcervo {
                id: "ambientcg/Carv".into(),
                revisao: 1,
                licenca: "CC0-1.0".into(),
            }),
            tamanho_mm: Some([2750.0, 1850.0]),
            ..AparenciaMaterial::default()
        }),
        ..chapa(codigo, Medida::de_decimos(180), false)
    }
}

#[test]
fn virar_com_copia_do_acervo_leva_textura_e_recursos_e_um_desfazer_tira_tudo() {
    let (_pasta, acervo) = acervo_de_teste("virar-com-acervo");
    let cat = catalogo_de_teste(vec![chapa_do_acervo("Cat18")]);
    let (p, _) = projeto_com(vec![]);
    let m = caixa(600.0, 400.0, 18.0);
    let (mut s, id) = sessao_do_objeto(p.clone(), &m, Transformacao::identidade());
    s.definir_acervo(Some(Arc::new(acervo)));
    let materiais_antes = s.projeto().materiais().iter().count();
    let recursos_antes = s.projeto().recursos().len();
    let mut conv = s.preparar_virar_chapa(id, None).expect("prepara");
    assert!(conv.trocar_material(&p, Some(&cat), 0, Some(&do_catalogo("Cat18"))));

    let r = s
        .virar_chapa(&conv, DestinoDaConversao::MovelNovo, Some(&cat))
        .expect("vira");
    assert!(
        r.avisos.is_empty(),
        "com acervo instalado: sem aviso: {:?}",
        r.avisos
    );
    let gravada = s.projeto().obter(r.chapas[0]).expect("chapa").clone();
    let mat = s
        .projeto()
        .materiais()
        .obter(gravada.material)
        .expect("material");
    assert!(mat.textura.is_some(), "a cópia leva a textura do acervo");
    assert_eq!(
        s.projeto().recursos().len(),
        recursos_antes + 3,
        "cor, relevo e rugosidade entram no projeto"
    );
    assert_eq!(
        s.imagens_dos_materiais().len(),
        3,
        "os bytes vão para o arquivo"
    );

    assert_eq!(s.desfazer().as_deref(), Some("Virar chapa"), "um passo só");
    assert_eq!(
        s.projeto().materiais().iter().count(),
        materiais_antes,
        "desfazer tira a cópia"
    );
    assert_eq!(
        s.projeto().recursos().len(),
        recursos_antes,
        "desfazer tira os recursos"
    );
    assert!(
        s.projeto().obter(r.chapas[0]).is_none(),
        "desfazer tira a chapa"
    );
}

#[test]
fn virar_sem_acervo_com_peca_provisoria_junto_mostra_o_aviso_na_mensagem() {
    let cat = catalogo_de_teste(vec![chapa_do_acervo("Cat18")]);
    let (p, _) = projeto_com(vec![]);
    let mut m = ModeloLivre::novo();
    caixa_solta_em(&mut m, 0.0);
    caixa_solta_em(&mut m, 1000.0);
    let (mut s, id) = sessao_do_objeto(p.clone(), &m, Transformacao::identidade());
    let mut conv = s.preparar_virar_chapa(id, None).expect("prepara");
    assert_eq!(conv.linhas().len(), 2, "duas peças no desenho");
    assert!(conv.trocar_material(&p, Some(&cat), 0, Some(&do_catalogo("Cat18"))));
    assert_eq!(conv.provisorias(), 1, "a outra peça segue provisória");

    let r = s
        .virar_chapa(&conv, DestinoDaConversao::MovelNovo, Some(&cat))
        .expect("vira");
    assert_eq!(r.avisos.len(), 1, "{:?}", r.avisos);
    assert_eq!(
        s.mensagem(),
        "2 peças viraram chapa. 1 com material a definir: escolha o material antes do corte. \
         Cat18: o acervo não está instalado; a cópia vai sem imagens."
    );
}

#[test]
fn catalogo_com_nome_trocado_desde_a_conferencia_recusa_sem_gravar_nada() {
    let cat = catalogo_de_teste(vec![chapa("Cat18", Medida::de_decimos(180), false)]);
    let (p, _) = projeto_com(vec![]);
    let m = caixa(600.0, 400.0, 18.0);
    let (mut s, id) = sessao_do_objeto(p.clone(), &m, Transformacao::identidade());
    let mut conv = s.preparar_virar_chapa(id, None).expect("prepara");
    assert!(conv.trocar_material(&p, Some(&cat), 0, Some(&do_catalogo("Cat18"))));
    let materiais_antes = s.projeto().materiais().iter().count();
    let pode_antes = s.pode_desfazer();

    let mut renomeado = chapa("Cat18", Medida::de_decimos(180), false);
    renomeado.nome = "Cat18 nova".into();
    let renomeado = catalogo_de_teste(vec![renomeado]);
    assert_eq!(
        s.virar_chapa(&conv, DestinoDaConversao::MovelNovo, Some(&renomeado)),
        Err(ErroVirarChapa::Mudou),
        "o nome do material mudou"
    );
    assert_eq!(
        s.projeto().materiais().iter().count(),
        materiais_antes,
        "projeto igual"
    );
    assert_eq!(s.pode_desfazer(), pode_antes, "nenhum passo");
}
