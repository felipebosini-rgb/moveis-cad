//! Virar chapa, primeira sentada (V1b, testes 1 a 5): a sugestão de linhas a partir de um modelo livre do projeto.
//! Medidas inventadas, em milímetros; a tolerância é de 0,001 mm, salvo onde o teste diz outra. Imita os ajudantes de
//! `tests/pintar_livre.rs`.

use editor::Sessao;
use editor::virar_chapa::{ChapaSugerida, Conversao, MaterialDaLinha, texto_da_medida};
use modelo::{
    Ambiente, Id, Material, Medida, ObjetoLivre, Projeto, TipoMaterial, Transformacao, Veio,
};
use modelo_livre::pintar::{Quais, Tinta, pintar};
use modelo_livre::{DVec3, ModeloLivre, desenho, para_geometria, puxar};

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
                    nome: format!("Desenho · Chapa branca · {texto} mm"),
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
                nome: format!("Desenho · Chapa branca · {texto} mm"),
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
            nome: "Desenho · Sem material · 18 mm".into(),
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
            nome: "Desenho · Carvalho · 18 mm".into(),
            origem: Some(ids[0]),
        }
    );
    assert_eq!(com_outro.veio, Veio::Indiferente);

    // Pintada com material que não está no projeto (apagado): "Sem material", sem origem.
    let (_, fantasma) = projeto_com(vec![chapa("Fantasma", Medida::de_decimos(180), false)]);
    let (p_sem, _) = projeto_com(vec![chapa("Outro", Medida::de_decimos(180), false)]);
    let mut apagada = caixa(600.0, 400.0, 18.0);
    pinta_tudo(&mut apagada, fantasma[0]);
    let c = chapa_da_caixa(p_sem, &apagada);
    assert_eq!(
        c.material,
        MaterialDaLinha::Provisorio {
            nome: "Desenho · Sem material · 18 mm".into(),
            origem: None,
        }
    );
}
