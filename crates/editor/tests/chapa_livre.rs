//! Chapa livre, sentada A (E1): as regras do painel de uma chapa de móvel sem receita. Medidas
//! inventadas, em milímetros; a tolerância é de 0,001 mm, salvo onde o teste diz outra.

use editor::Sessao;
use editor::peca::Comum;
use editor::selecao::ModoSelecao;
use modelo::{
    Ambiente, CODIGO_A_DEFINIR_DESENHO, Chapa, Face, Fitas, Id, Material, Medida, Movel, Origem,
    OrigemUsinagem, Papel, Projeto, TipoMaterial, Transformacao, Usinagem, Veio,
};

fn mm(n: i32) -> Medida {
    Medida::de_decimos(n * 10)
}

fn perto(a: f64, b: f64) -> bool {
    (a - b).abs() <= 1e-6
}

/// Um material de chapa (2750 × 1850 mm, inventados), com ou sem veio.
fn chapa_mat(nome: &str, codigo: &str, espessura: i32, tem_veio: bool) -> Material {
    Material {
        nome: nome.into(),
        codigo: codigo.into(),
        revisao: 1,
        codigos_externos: Default::default(),
        tipo: TipoMaterial::Chapa {
            espessura: mm(espessura),
            comprimento: mm(2750),
            largura: mm(1850),
            tem_veio,
            refilo: Medida::ZERO,
        },
        cor: Some([10, 20, 30]),
        textura: None,
        aparencia: None,
    }
}

/// Uma peça do cenário: chapa de 600 × 400 mm no material `material` (índice na lista).
struct Peca {
    nome: &'static str,
    material: usize,
    espessura: i32,
    veio: Veio,
    posicao: Transformacao,
    usinagens: Vec<Usinagem>,
}

fn peca(nome: &'static str, material: usize, espessura: i32, veio: Veio) -> Peca {
    Peca {
        nome,
        material,
        espessura,
        veio,
        posicao: Transformacao::identidade(),
        usinagens: Vec::new(),
    }
}

/// A sessão, o móvel, as chapas e os materiais de um cenário de teste.
type Cenario = (Sessao, Id<Movel>, Vec<Id<Chapa>>, Vec<Id<Material>>);

/// Um móvel **sem receita** com as peças dadas. Devolve a sessão, o móvel, as chapas e os materiais.
fn cenario(materiais: Vec<Material>, pecas: Vec<Peca>) -> Cenario {
    let mut p = Projeto::novo("Teste");
    let (ids_mat, _) = p
        .transacao("materiais", |tx| {
            Ok(materiais
                .into_iter()
                .map(|m| tx.inserir(m))
                .collect::<Vec<_>>())
        })
        .expect("materiais");
    let ((movel, chapas), _) = p
        .transacao("movel", |tx| {
            let ambiente = tx.inserir(Ambiente {
                codigo: 0,
                nome: "Sala".into(),
                pe_direito: 2700.0,
                ordem: 0,
                nivel: None,
                etiquetas: vec![],
            });
            let movel = tx.inserir(Movel {
                proximo_numero_peca: 1,
                ambiente,
                nome: "Móvel livre".into(),
                posicao: Transformacao::identidade(),
                receita: None,
                ajustes: vec![],
                encostado_em: None,
                etiquetas: vec![],
                numero: 0,
                bancada: None,
            });
            let mut chapas = Vec::new();
            for peca in &pecas {
                chapas.push(tx.inserir(Chapa {
                    numero: 0,
                    movel,
                    nome: Some(peca.nome.into()),
                    origem: Origem::Manual,
                    papel: Papel::Outro(peca.nome.into()),
                    comprimento: mm(600),
                    largura: mm(400),
                    espessura: mm(peca.espessura),
                    material: ids_mat[peca.material],
                    veio: peca.veio,
                    fitas: Fitas::default(),
                    posicao: peca.posicao,
                    usinagens: peca.usinagens.clone(),
                    etiquetas: vec![],
                }));
            }
            Ok((movel, chapas))
        })
        .expect("móvel");
    let mut s = Sessao::com_projeto(p);
    s.selecionar_chapas(movel, &chapas, ModoSelecao::Substituir);
    (s, movel, chapas, ids_mat)
}

fn selecionar(s: &mut Sessao, movel: Id<Movel>, chapas: &[Id<Chapa>]) {
    s.selecionar_chapas(movel, chapas, ModoSelecao::Substituir);
}

#[test]
fn painel_de_uma_chapa_sem_receita_mostra_nome_medidas_e_material() {
    let (mut s, movel, chapas, mats) = cenario(
        vec![chapa_mat("Branco 18", "BR18", 18, false)],
        vec![peca("Lateral esquerda", 0, 18, Veio::Indiferente)],
    );
    let painel = s.chapa_livre_do_painel().expect("painel da chapa livre");
    assert_eq!(painel.movel, movel);
    assert_eq!(painel.titulo, "Lateral esquerda");
    assert_eq!(painel.medidas, "600 × 400 × 18 mm");
    assert!(matches!(painel.material, Comum::Igual(m) if m == mats[0]));
    assert!(matches!(painel.espessura, Comum::Igual(e) if e == mm(18)));
    assert_eq!(painel.chapas, chapas);
    // O painel da peça (com receita) fica fechado para um móvel sem receita.
    assert!(s.pecas_do_painel().is_none());
}

#[test]
fn duas_chapas_com_medidas_diferentes_tem_titulo_de_contagem_e_sem_medidas() {
    let (s, _, _, _) = cenario(
        vec![chapa_mat("Branco 18", "BR18", 18, false)],
        vec![
            peca("A", 0, 18, Veio::Indiferente),
            peca("B", 0, 18, Veio::Indiferente),
        ],
    );
    let painel = s.chapa_livre_do_painel().expect("painel");
    assert_eq!(painel.titulo, "2 chapas");
    // Medidas iguais: aparecem.
    assert_eq!(painel.medidas, "600 × 400 × 18 mm");
}

#[test]
fn materiais_da_mesma_espessura_vem_primeiro_e_o_provisorio_nao_entra() {
    let (s, _, _, _) = cenario(
        vec![
            chapa_mat("Preto 25", "PT25", 25, false),
            chapa_mat("Branco 18", "BR18", 18, false),
            chapa_mat("A definir", CODIGO_A_DEFINIR_DESENHO, 18, false),
        ],
        vec![peca("Lateral", 2, 18, Veio::Indiferente)],
    );
    let painel = s.chapa_livre_do_painel().expect("painel");
    let nomes: Vec<(&str, bool)> = painel
        .materiais
        .iter()
        .map(|m| (m.nome.as_str(), m.muda_espessura))
        .collect();
    assert_eq!(nomes, vec![("Branco 18", false), ("Preto 25", true)]);
    assert_eq!(painel.a_definir, 1);
}

#[test]
fn trocar_material_mantem_a_face_principal_com_a_chapa_girada() {
    // Chapa de 18 mm girada 30 graus e deslocada: a face principal (z = espessura) é a referência.
    let girada =
        Transformacao::translacao(1000.0, 500.0, 0.0).compor(&Transformacao::rotacao_z(30.0));
    let (mut s, _, chapas, mats) = cenario(
        vec![
            chapa_mat("Branco 18", "BR18", 18, false),
            chapa_mat("Preto 25", "PT25", 25, false),
        ],
        vec![Peca {
            posicao: girada,
            ..peca("Lateral", 0, 18, Veio::Indiferente)
        }],
    );
    let antes = s.projeto().obter(chapas[0]).expect("chapa").posicao;
    let ponto_antes = antes.aplicar([100.0, 50.0, 18.0]);
    let r = s.trocar_material_da_chapa_livre(mats[1]).expect("troca");
    assert!(r.mudou);
    let depois = s.projeto().obter(chapas[0]).expect("chapa");
    assert_eq!(depois.espessura, mm(25));
    assert_eq!(depois.material, mats[1]);
    // A face de cima (agora em z = 25) está onde estava (em z = 18 antes).
    let ponto_depois = depois.posicao.aplicar([100.0, 50.0, 25.0]);
    for k in 0..3 {
        assert!(perto(ponto_antes[k], ponto_depois[k]), "eixo {k}");
    }
}

#[test]
fn veio_do_material_sem_veio_vira_indiferente_e_indiferente_com_veio_vira_comprimento() {
    // Com veio em Largura, troca para material sem veio: Indiferente.
    let (mut s, _, chapas, mats) = cenario(
        vec![
            chapa_mat("Com veio 18", "CV18", 18, true),
            chapa_mat("Sem veio 18", "SV18", 18, false),
        ],
        vec![
            peca("A", 0, 18, Veio::Largura),
            peca("B", 1, 18, Veio::Indiferente),
        ],
    );
    let movel_a = s.projeto().obter(chapas[0]).expect("A").movel;
    selecionar(&mut s, movel_a, &[chapas[0]]);
    s.trocar_material_da_chapa_livre(mats[1]).expect("troca A");
    assert_eq!(
        s.projeto().obter(chapas[0]).expect("A").veio,
        Veio::Indiferente
    );
    // Indiferente com material com veio: vira Comprimento.
    let movel = s.projeto().obter(chapas[1]).expect("B").movel;
    selecionar(&mut s, movel, &[chapas[1]]);
    s.trocar_material_da_chapa_livre(mats[0]).expect("troca B");
    assert_eq!(
        s.projeto().obter(chapas[1]).expect("B").veio,
        Veio::Comprimento
    );
}

#[test]
fn material_que_nao_e_chapa_ou_e_a_definir_recusa_sem_passo() {
    let outro = Material {
        tipo: TipoMaterial::Outro,
        ..chapa_mat("Puxador", "PX", 18, false)
    };
    let (mut s, _, _, mats) = cenario(
        vec![
            chapa_mat("Branco 18", "BR18", 18, false),
            outro,
            chapa_mat("A definir", CODIGO_A_DEFINIR_DESENHO, 18, false),
        ],
        vec![peca("Lateral", 0, 18, Veio::Indiferente)],
    );
    assert!(s.trocar_material_da_chapa_livre(mats[1]).is_err());
    assert!(s.trocar_material_da_chapa_livre(mats[2]).is_err());
    assert!(s.mensagem().starts_with("Não foi possível mudar a chapa"));
    assert!(!s.pode_desfazer());
}

#[test]
fn mesmo_material_nao_faz_passo() {
    let (mut s, _, _, mats) = cenario(
        vec![chapa_mat("Branco 18", "BR18", 18, false)],
        vec![peca("Lateral", 0, 18, Veio::Indiferente)],
    );
    let r = s
        .trocar_material_da_chapa_livre(mats[0])
        .expect("sem mudança");
    assert!(!r.mudou);
    assert!(!s.pode_desfazer());
}

#[test]
fn troca_que_muda_a_espessura_avisa_as_vizinhas() {
    let (mut s, _, _, mats) = cenario(
        vec![
            chapa_mat("Branco 18", "BR18", 18, false),
            chapa_mat("Preto 25", "PT25", 25, false),
        ],
        vec![peca("Lateral", 0, 18, Veio::Indiferente)],
    );
    let r = s.trocar_material_da_chapa_livre(mats[1]).expect("troca");
    assert_eq!(
        r.avisos,
        vec!["A espessura passou de 18 para 25 mm; as peças vizinhas não acompanham.".to_owned()]
    );
}

#[test]
fn provisorio_do_desenho_sai_so_quando_nenhuma_chapa_usa_e_desfazer_devolve() {
    let (mut s, movel, chapas, mats) = cenario(
        vec![
            chapa_mat("Branco 18", "BR18", 18, false),
            chapa_mat("Preto 25", "PT25", 25, false),
            chapa_mat("A definir", CODIGO_A_DEFINIR_DESENHO, 18, false),
        ],
        vec![
            peca("A", 2, 18, Veio::Indiferente),
            peca("B", 2, 18, Veio::Indiferente),
        ],
    );
    let materiais = |s: &Sessao| s.projeto().materiais().iter().count();
    assert_eq!(materiais(&s), 3);
    // Troca A: B ainda usa o provisório, que fica.
    selecionar(&mut s, movel, &[chapas[0]]);
    s.trocar_material_da_chapa_livre(mats[1]).expect("troca A");
    assert_eq!(materiais(&s), 3);
    // Troca B: ninguém mais usa o provisório, que sai na mesma transação.
    selecionar(&mut s, movel, &[chapas[1]]);
    s.trocar_material_da_chapa_livre(mats[1]).expect("troca B");
    assert_eq!(materiais(&s), 2);
    // Um desfazer devolve a troca de B e o provisório.
    assert!(s.desfazer().is_some());
    assert_eq!(materiais(&s), 3);
    assert_eq!(s.projeto().obter(chapas[1]).expect("B").material, mats[2]);
}

#[test]
fn girar_veio_troca_comprimento_e_largura_e_veios_diferentes_viram_comprimento() {
    let (mut s, movel, chapas, _) = cenario(
        vec![
            chapa_mat("Com veio 18", "CV18", 18, true),
            chapa_mat("Sem veio 18", "SV18", 18, false),
        ],
        vec![
            peca("A", 0, 18, Veio::Comprimento),
            peca("B", 0, 18, Veio::Largura),
            peca("C", 1, 18, Veio::Indiferente),
        ],
    );
    // Uma chapa com veio: Comprimento vira Largura.
    selecionar(&mut s, movel, &[chapas[0]]);
    assert!(s.chapa_livre_do_painel().expect("painel").pode_girar);
    s.girar_veio_da_chapa_livre().expect("gira A");
    assert_eq!(s.projeto().obter(chapas[0]).expect("A").veio, Veio::Largura);
    // Veios diferentes: viram Comprimento.
    selecionar(&mut s, movel, &[chapas[0], chapas[1]]);
    s.girar_veio_da_chapa_livre().expect("gira A e B");
    assert_eq!(
        s.projeto().obter(chapas[0]).expect("A").veio,
        Veio::Comprimento
    );
    assert_eq!(
        s.projeto().obter(chapas[1]).expect("B").veio,
        Veio::Comprimento
    );
    // Sem material com veio: recusa e não há passo a mais.
    selecionar(&mut s, movel, &[chapas[2]]);
    assert!(!s.chapa_livre_do_painel().expect("painel").pode_girar);
    assert!(s.girar_veio_da_chapa_livre().is_err());
}

#[test]
fn somente_leitura_recusa_tudo_sem_mudar_nada() {
    let (mut s, _, _, mats) = cenario(
        vec![
            chapa_mat("Branco 18", "BR18", 18, false),
            chapa_mat("Preto 25", "PT25", 25, false),
        ],
        vec![peca("Lateral", 0, 18, Veio::Indiferente)],
    );
    s.definir_somente_leitura(true);
    assert!(s.trocar_material_da_chapa_livre(mats[1]).is_err());
    assert!(s.girar_veio_da_chapa_livre().is_err());
    assert!(!s.pode_desfazer());
}

#[test]
fn chapa_com_usinagem_e_espessura_diferente_recusa_o_pedido_todo() {
    let furo = Usinagem::Furo {
        face: Face::Principal,
        x: mm(50),
        y: mm(50),
        diametro: mm(8),
        profundidade: mm(10),
        passante: false,
        escareado: false,
        origem: OrigemUsinagem::Manual,
    };
    let (mut s, _, chapas, mats) = cenario(
        vec![
            chapa_mat("Branco 18", "BR18", 18, false),
            chapa_mat("Preto 25", "PT25", 25, false),
        ],
        vec![Peca {
            usinagens: vec![furo],
            ..peca("Lateral", 0, 18, Veio::Indiferente)
        }],
    );
    let erro = s
        .trocar_material_da_chapa_livre(mats[1])
        .expect_err("recusa a troca");
    assert!(
        erro.to_string()
            .contains("A peça «Lateral» tem usinagem: troque por um material da mesma espessura.")
    );
    assert_eq!(
        s.projeto().obter(chapas[0]).expect("chapa").material,
        mats[0]
    );
    assert!(!s.pode_desfazer());
}
