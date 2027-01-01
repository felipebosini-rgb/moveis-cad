//! Marcar e desmarcar blocos do modelo do arquiteto, no pacote `editor`. O arquivo do exemplo é um
//! GLB montado aqui, com dados inventados: uma raiz, um grupo que embrulha tudo, três armários (um
//! com porta e gaveta dentro, um girado 30 graus, um sem nome) e um nó sem geometria.

use editor::sessao::blocos_do_arquiteto::ErroDeMarcar;
use editor::{DadosDaRemessa, Sessao};
use importador::Opcoes;
use std::collections::BTreeSet;

use importador::candidatas::Triangulo;
use importador::cena::{CenaBruta, Eixo, Formato, Malha, NoBruto, montar};
use importador::escrita_glb::escrever_glb;
use importador::recursos::SemRecursos;
use modelo::{
    AlvoDaJustificativa, Ambiente, Id, ItemDaPonte, JustificativaDaPonte, Movel, Nivel, RefBloco,
    Remessa, TipoDeDiferenca, Transformacao,
};

type Mat = [f64; 16];

const IDENTIDADE: Mat = [
    1.0, 0.0, 0.0, 0.0, //
    0.0, 1.0, 0.0, 0.0, //
    0.0, 0.0, 1.0, 0.0, //
    0.0, 0.0, 0.0, 1.0,
];

/// Translação em X (coluna 12 do vetor), sem giro.
fn em_x(x: f64) -> Mat {
    let mut m = IDENTIDADE;
    m[12] = x;
    m
}

/// Giro de 30 graus em Z, com translação em X.
fn girado_30_em_x(x: f64) -> Mat {
    let (c, s) = (30f64.to_radians().cos(), 30f64.to_radians().sin());
    [
        c, s, 0.0, 0.0, //
        -s, c, 0.0, 0.0, //
        0.0, 0.0, 1.0, 0.0, //
        x, 0.0, 0.0, 1.0,
    ]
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

/// O modelo do arquiteto como GLB. Nós: 0 raiz, 1 grupo, 2 Armário A (com 6 Porta e 7 Gaveta),
/// 3 Armário B (girado 30 graus), 4 armário sem nome, 5 Vazio (sem geometria).
fn glb_do_arquiteto() -> Vec<u8> {
    let nos = vec![
        no(Some("Raiz"), vec![1], IDENTIDADE, None),
        no(Some("Grupo"), vec![2, 3, 4, 5], IDENTIDADE, None),
        no(Some("Armário A"), vec![6, 7], em_x(0.0), Some(0)),
        no(Some("Armário B"), vec![], girado_30_em_x(2000.0), Some(1)),
        no(None, vec![], em_x(4000.0), Some(2)),
        no(Some("Vazio"), vec![], em_x(6000.0), None),
        no(Some("Porta"), vec![], em_x(0.0), Some(3)),
        no(Some("Gaveta"), vec![], em_x(0.0), Some(4)),
    ];
    let malhas = vec![
        caixa(600.0, 600.0, 720.0),
        caixa(600.0, 400.0, 720.0),
        caixa(500.0, 500.0, 500.0),
        caixa(580.0, 20.0, 700.0),
        caixa(580.0, 200.0, 150.0),
    ]
    .into_iter()
    .enumerate()
    .map(|(i, triangulos)| Malha {
        nome: Some(format!("Malha {i}")),
        triangulos,
        extras: None,
    })
    .collect();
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
    let cena = montar(bruta, &Opcoes::default()).expect("montar o modelo");
    escrever_glb(&cena).expect("escrever o GLB")
}

fn dados() -> DadosDaRemessa {
    DadosDaRemessa {
        data: "2027-01-01".into(),
        de_quem: "Escritório Exemplo".into(),
        observacao: String::new(),
    }
}

/// Importa o modelo do arquiteto e devolve a remessa.
fn importar(s: &mut Sessao) -> Id<Remessa> {
    let imp = s
        .preparar_importacao(&glb_do_arquiteto(), "modelo.glb", &SemRecursos)
        .expect("preparar");
    s.confirmar_importacao_do_arquiteto(&imp, &dados())
        .expect("importar do arquiteto")
        .remessa
        .expect("remessa criada")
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

fn marcados(s: &Sessao, r: Id<Remessa>) -> Vec<u32> {
    s.projeto()
        .remessas()
        .obter(r)
        .expect("remessa")
        .blocos_da_marcenaria
        .clone()
}

fn itens(s: &Sessao) -> usize {
    s.projeto().itens_da_ponte().iter().count()
}

fn justificativas(s: &Sessao) -> usize {
    s.projeto().justificativas_da_ponte().iter().count()
}

/// Cria um item da ponte que cita estes blocos, num passo.
fn criar_item(s: &mut Sessao, blocos: Vec<RefBloco>) {
    s.aplicar_no_projeto(|p| {
        p.transacao("item", |tx| {
            tx.inserir(ItemDaPonte {
                blocos,
                moveis: vec![],
            });
            Ok(())
        })
    })
    .expect("item");
}

#[test]
fn marcar_repetir_nao_faz_passo_e_desfazer_volta() {
    let mut s = Sessao::nova();
    let r = importar(&mut s);
    let a = bloco_de(&s, r, "Armário A");
    s.marcar_bloco(r, a, true).expect("marcar");
    assert_eq!(marcados(&s, r), vec![a]);
    s.marcar_bloco(r, a, true).expect("repetir");
    // Repetir não fez passo: um desfazer tira a marca toda.
    s.desfazer().expect("desfazer");
    assert!(marcados(&s, r).is_empty());
}

#[test]
fn conflito_com_ancestral_e_com_descendente_diz_qual() {
    let mut s = Sessao::nova();
    let r = importar(&mut s);
    let grupo = bloco_de(&s, r, "Grupo");
    let a = bloco_de(&s, r, "Armário A");
    let porta = bloco_de(&s, r, "Porta");
    // Ancestral marcado: marcar a porta recusa e diz o grupo.
    s.marcar_bloco(r, grupo, true).expect("marcar grupo");
    let e = s.marcar_bloco(r, porta, true).expect_err("ancestral");
    assert_eq!(e, ErroDeMarcar::Conflito("Grupo".into()));
    assert_eq!(e.to_string(), "Já está marcado: Grupo. Desmarque antes.");
    s.marcar_bloco(r, grupo, false).expect("desmarcar grupo");
    // Descendente marcado: marcar o grupo recusa e diz o armário.
    s.marcar_bloco(r, a, true).expect("marcar armário");
    let e = s.marcar_bloco(r, grupo, true).expect_err("descendente");
    assert_eq!(
        e.to_string(),
        "Já está marcado: Armário A. Desmarque antes."
    );
    assert_eq!(marcados(&s, r), vec![a]);
}

#[test]
fn desmarcar_com_item_de_um_e_de_dois_blocos() {
    let mut s = Sessao::nova();
    let r = importar(&mut s);
    let a = bloco_de(&s, r, "Armário A");
    let b = bloco_de(&s, r, "Armário B");
    let sem_nome = bloco_de(&s, r, "");
    s.marcar_bloco(r, a, true).expect("marcar A");
    s.marcar_bloco(r, b, true).expect("marcar B");
    s.marcar_bloco(r, sem_nome, true).expect("marcar sem nome");
    criar_item(
        &mut s,
        vec![RefBloco {
            remessa: r,
            bloco: a,
        }],
    );
    criar_item(
        &mut s,
        vec![
            RefBloco {
                remessa: r,
                bloco: b,
            },
            RefBloco {
                remessa: r,
                bloco: sem_nome,
            },
        ],
    );
    s.marcar_bloco(r, a, false).expect("desmarcar A");
    assert_eq!(itens(&s), 1, "o item de um bloco sai");
    s.marcar_bloco(r, b, false).expect("desmarcar B");
    let (_, item) = s.projeto().itens_da_ponte().iter().next().expect("item");
    assert_eq!(
        item.blocos,
        vec![RefBloco {
            remessa: r,
            bloco: sem_nome
        }],
        "o item de dois fica com o outro"
    );
}

#[test]
fn justificativa_do_bloco_sai_e_a_do_item_fica() {
    let mut s = Sessao::nova();
    let r = importar(&mut s);
    let b = bloco_de(&s, r, "Armário B");
    let sem_nome = bloco_de(&s, r, "");
    s.marcar_bloco(r, b, true).expect("marcar B");
    s.marcar_bloco(r, sem_nome, true).expect("marcar sem nome");
    criar_item(
        &mut s,
        vec![
            RefBloco {
                remessa: r,
                bloco: b,
            },
            RefBloco {
                remessa: r,
                bloco: sem_nome,
            },
        ],
    );
    let just = |alvo| JustificativaDaPonte {
        alvo,
        diferenca: TipoDeDiferenca::FaltaFazer,
        impressao: "600 x 400".into(),
        texto: "Conferido na obra".into(),
        data: "2027-01-01".into(),
        por: "Ana".into(),
    };
    let item_id = s.projeto().itens_da_ponte().ids().next().expect("item");
    s.aplicar_no_projeto(|p| {
        p.transacao("justificativas", |tx| {
            tx.inserir(just(AlvoDaJustificativa::Bloco {
                remessa: r,
                bloco: b,
            }));
            tx.inserir(JustificativaDaPonte {
                diferenca: TipoDeDiferenca::VaoNoConjunto,
                ..just(AlvoDaJustificativa::Item { item: item_id })
            });
            Ok(())
        })
    })
    .expect("justificativas");
    assert_eq!(justificativas(&s), 2);
    s.marcar_bloco(r, b, false).expect("desmarcar B");
    assert_eq!(justificativas(&s), 1, "a do bloco sai, a do item fica");
}

#[test]
fn ctrl_z_volta_ao_projeto_de_antes() {
    let mut s = Sessao::nova();
    let r = importar(&mut s);
    let a = bloco_de(&s, r, "Armário A");
    let antes = (marcados(&s, r), itens(&s), justificativas(&s));
    s.marcar_bloco(r, a, true).expect("marcar");
    s.marcar_bloco(r, a, false).expect("desmarcar");
    s.desfazer().expect("desfazer desmarcar");
    s.desfazer().expect("desfazer marcar");
    assert_eq!((marcados(&s, r), itens(&s), justificativas(&s)), antes);
}

#[test]
fn somente_leitura_recusa_e_nada_muda() {
    let mut s = Sessao::nova();
    let r = importar(&mut s);
    let a = bloco_de(&s, r, "Armário A");
    s.definir_somente_leitura(true);
    let e = s.marcar_bloco(r, a, true).expect_err("somente leitura");
    assert_eq!(e, ErroDeMarcar::SomenteLeitura);
    assert!(marcados(&s, r).is_empty());
}

#[test]
fn blocos_ligados_a_moveis_conta_o_item_com_movel_e_desmarcar_o_tira() {
    let mut s = Sessao::nova();
    let r = importar(&mut s);
    let a = bloco_de(&s, r, "Armário A");
    s.marcar_bloco(r, a, true).expect("marcar A");
    let movel = s
        .aplicar_no_projeto(|p| {
            p.transacao("ambiente e móvel", |tx| {
                let nivel = tx.inserir(Nivel {
                    nome: "Térreo".into(),
                    elevacao: 0.0,
                    pe_direito: 2700.0,
                    ordem: 0,
                    etiquetas: vec![],
                });
                let ambiente = tx.inserir(Ambiente {
                    nome: "Sala".into(),
                    pe_direito: 2700.0,
                    ordem: 0,
                    nivel: Some(nivel),
                    etiquetas: vec![],
                    codigo: 1,
                });
                let movel = tx.inserir_movel(Movel {
                    proximo_numero_peca: 1,
                    ambiente,
                    nome: "Armário A da obra".into(),
                    posicao: Transformacao::identidade(),
                    receita: None,
                    ajustes: vec![],
                    encostado_em: None,
                    etiquetas: vec![],
                    numero: 0,
                    bancada: None,
                });
                Ok(movel)
            })
        })
        .expect("ambiente e móvel");
    criar_item_com_movel(
        &mut s,
        vec![RefBloco {
            remessa: r,
            bloco: a,
        }],
        movel,
    );
    assert_eq!(s.projeto().vista().blocos_ligados_a_moveis(r, a), 1);
    s.marcar_bloco(r, a, false).expect("desmarcar A");
    assert_eq!(itens(&s), 0, "o item com móvel sai junto");
    assert_eq!(s.projeto().vista().blocos_ligados_a_moveis(r, a), 0);
}

/// Cria um item da ponte que cita estes blocos e este móvel, num passo.
fn criar_item_com_movel(s: &mut Sessao, blocos: Vec<RefBloco>, movel: Id<Movel>) {
    s.aplicar_no_projeto(|p| {
        p.transacao("item com móvel", |tx| {
            tx.inserir(ItemDaPonte {
                blocos,
                moveis: vec![movel],
            });
            Ok(())
        })
    })
    .expect("item com móvel");
}

/// Os blocos que a varredura de pixels acerta na vista atual (uma grade de 60 por 45 pixels).
fn blocos_na_varredura(s: &mut Sessao) -> BTreeSet<u32> {
    s.enquadrar_tudo();
    let (w, h) = s.viewport();
    let mut achados = BTreeSet::new();
    for gx in 0..60 {
        for gy in 0..45 {
            let x = (f64::from(gx) + 0.5) * w / 60.0;
            let y = (f64::from(gy) + 0.5) * h / 45.0;
            if let Some((_, bloco)) = s.bloco_sob_o_cursor(x, y) {
                achados.insert(bloco);
            }
        }
    }
    achados
}

/// Os três armários do nível inicial (o grupo e a raiz não têm geometria própria).
fn armarios(s: &Sessao, r: Id<Remessa>) -> [u32; 3] {
    [
        bloco_de(s, r, "Armário A"),
        bloco_de(s, r, "Armário B"),
        bloco_de(s, r, ""),
    ]
}

#[test]
fn clique_pega_cada_armario_do_nivel_inicial_em_duas_vistas() {
    let mut s = Sessao::nova();
    s.definir_viewport(1000.0, 700.0);
    let r = importar(&mut s);
    let [a, b, sem_nome] = armarios(&s, r);
    let frente = blocos_na_varredura(&mut s);
    s.definir_azimute_da_camera(90.0);
    let lado = blocos_na_varredura(&mut s);
    for bloco in [a, b, sem_nome] {
        assert!(
            frente.contains(&bloco) || lado.contains(&bloco),
            "o armário {bloco} não foi pego em nenhuma das duas vistas"
        );
    }
    // Raiz e grupo não têm geometria própria: nunca são a peça que o triângulo leva.
    let raiz = bloco_de(&s, r, "Raiz");
    let grupo = bloco_de(&s, r, "Grupo");
    for achado in frente.iter().chain(lado.iter()) {
        assert!(
            *achado != raiz && *achado != grupo,
            "{achado} não tem triângulo próprio"
        );
    }
}

/// Encaixa a remessa com um giro em Z e uma translação, e confere que a varredura ainda pega os três.
fn pega_os_armarios_girados(graus: f64) {
    let mut s = Sessao::nova();
    s.definir_viewport(1000.0, 700.0);
    let r = importar(&mut s);
    let mut encaixe = Transformacao::rotacao_z(graus);
    encaixe.translacao = [3000.0, 1000.0, 0.0];
    s.aplicar_no_projeto(|p| {
        p.transacao("encaixe de teste", |tx| {
            tx.alterar(r, |rem| {
                rem.encaixe = Some(encaixe);
                rem.travada = true;
            })
        })
    })
    .expect("encaixar");
    let [a, b, sem_nome] = armarios(&s, r);
    let mut achados = BTreeSet::new();
    for azimute in [0.0, 90.0] {
        s.definir_azimute_da_camera(azimute);
        achados.extend(blocos_na_varredura(&mut s));
    }
    for bloco in [a, b, sem_nome] {
        assert!(
            achados.contains(&bloco),
            "girado {graus} graus: bloco {bloco} não foi pego"
        );
    }
}

#[test]
fn clique_pega_os_armarios_girados_90_graus() {
    pega_os_armarios_girados(90.0);
}

#[test]
fn clique_pega_os_armarios_girados_37_graus() {
    pega_os_armarios_girados(37.0);
}

/// Um GLB com um nó raiz e uma caixa por parte, todas sem giro na origem.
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
        malhas.push(Malha {
            nome: Some(format!("Malha {i}")),
            triangulos: caixa(*dx, *dy, *dz),
            extras: None,
        });
    }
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
    let cena = montar(bruta, &Opcoes::default()).expect("montar as caixas");
    escrever_glb(&cena).expect("escrever o GLB")
}

/// Vista de topo, com o modelo enquadrado. O armário da remessa tem 800 mm de altura; uma decoração de
/// outro objeto, por baixo dele, tem o topo a `topo_da_decoracao` mm. Devolve os blocos que o pixel do
/// centro pega e o bloco do armário.
fn varredura_de_cima(topo_da_decoracao: f64) -> (BTreeSet<u32>, u32) {
    let mut s = Sessao::nova();
    s.definir_viewport(1000.0, 700.0);
    // A decoração vai primeiro, na origem. O armário entra depois e é encaixado na origem também, com a
    // mesma base, para ficar por cima da decoração.
    s.importar_decoracao(
        &glb_de_caixas(&[("Outro", [600.0, 600.0, topo_da_decoracao])]),
        "outro.glb",
        &SemRecursos,
    )
    .expect("decoração");
    let imp = s
        .preparar_importacao(
            &glb_de_caixas(&[("Armário", [600.0, 600.0, 800.0])]),
            "armario.glb",
            &SemRecursos,
        )
        .expect("preparar");
    let r = s
        .confirmar_importacao_do_arquiteto(&imp, &dados())
        .expect("importar")
        .remessa
        .expect("remessa");
    let mut na_origem = Transformacao::rotacao_z(0.0);
    na_origem.translacao = [0.0, 0.0, 0.0];
    s.aplicar_no_projeto(|p| {
        p.transacao("encaixe na origem", |tx| {
            tx.alterar(r, |rem| {
                rem.encaixe = Some(na_origem);
                rem.travada = true;
            })
        })
    })
    .expect("encaixar na origem");
    s.definir_elevacao_da_camera(90.0);
    let armario = bloco_de(&s, r, "Armário");
    // No centro da vista a câmera de topo olha na vertical: a distância é a altura, sem erro de perspectiva.
    s.enquadrar_tudo();
    let (w, h) = s.viewport();
    let achados: BTreeSet<u32> = s
        .bloco_sob_o_cursor(w / 2.0, h / 2.0)
        .map(|(_, bloco)| bloco)
        .into_iter()
        .collect();
    (achados, armario)
}

#[test]
fn outro_objeto_a_1_mm_na_frente_nao_deixa_pegar() {
    let (achados, _) = varredura_de_cima(799.0);
    assert!(achados.is_empty(), "{achados:?}");
}

#[test]
fn outro_objeto_a_2_mm_empate_ganha_o_outro() {
    let (achados, _) = varredura_de_cima(798.0);
    assert!(achados.is_empty(), "{achados:?}");
}

#[test]
fn outro_objeto_a_3_mm_nao_atrapalha_o_armario() {
    let (achados, armario) = varredura_de_cima(797.0);
    assert!(achados.contains(&armario), "{achados:?}");
}

/// O centro do topo da própria caixa de cada armário (a peça dele no cena), projetado para a vista:
/// o clique nesse pixel tem de pegar exatamente esse armário, no encaixe com o giro dado.
fn clique_no_topo_de_cada_armario(graus: f64) {
    let mut s = Sessao::nova();
    s.definir_viewport(1000.0, 700.0);
    let r = importar(&mut s);
    let mut encaixe = Transformacao::rotacao_z(graus);
    encaixe.translacao = [3000.0, 1000.0, 0.0];
    s.aplicar_no_projeto(|p| {
        p.transacao("encaixe de teste", |tx| {
            tx.alterar(r, |rem| {
                rem.encaixe = Some(encaixe);
                rem.travada = true;
            })
        })
    })
    .expect("encaixar");
    s.definir_elevacao_da_camera(60.0);
    s.enquadrar_tudo();
    let (w, h) = s.viewport();
    let nos_dos_armarios: Vec<(&str, u32, u32)> = ["Armário A", "Armário B", ""]
        .into_iter()
        .map(|nome| {
            let bloco = bloco_de(&s, r, nome);
            let no = s.indice_da_remessa(r).expect("índice").blocos[bloco as usize].no;
            (nome, bloco, no)
        })
        .collect();
    let cena = s.cena();
    for (nome, bloco, no) in nos_dos_armarios {
        let (o, peca) = cena
            .objetos
            .iter()
            .find_map(|o| o.pecas.iter().find(|p| p.no == no).map(|p| (o, p)))
            .expect("peça do armário");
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
        let (x, y, _) = s
            .camera_vista()
            .projetar(centro, w, h)
            .expect("o topo do armário está na vista");
        assert_eq!(
            s.bloco_sob_o_cursor(x, y),
            Some((r, bloco)),
            "{nome} girado {graus} graus, clicado em ({x:.1}, {y:.1})"
        );
    }
}

#[test]
fn clique_no_topo_de_cada_armario_sem_giro() {
    clique_no_topo_de_cada_armario(0.0);
}

#[test]
fn clique_no_topo_de_cada_armario_girado_37_graus() {
    clique_no_topo_de_cada_armario(37.0);
}

#[test]
fn clique_no_topo_de_cada_armario_girado_90_graus() {
    clique_no_topo_de_cada_armario(90.0);
}
