//! Chapa livre, sentada A (E1): as regras do painel de uma chapa de móvel sem receita. Medidas
//! inventadas, em milímetros; a tolerância é de 0,001 mm, salvo onde o teste diz outra.

use std::fs;
use std::path::PathBuf;
use std::sync::Arc;

use acervo::Acervos;
use catalogo::CatalogoDaEmpresa;
use editor::Sessao;
use editor::chapa_livre::OrigemDaOpcao;
use editor::movel::ErroEdicao;
use editor::peca::Comum;
use editor::selecao::ModoSelecao;
use editor::{ComoEntra, Importacao, PedidoDeInsercao, PontoDePartida};
use importador::recursos::RecursosEmMemoria;
use modelo::{
    Ambiente, Borda, CODIGO_A_DEFINIR_DESENHO, Chapa, Face, Fitas, GeometriaLivre, Id, Material,
    Medida, Movel, Nivel, ObjetoLivre, Origem, OrigemUsinagem, Papel, Ponto2, Projeto,
    TipoMaterial, Transformacao, Usinagem, Veio,
};
use modelo::{AparenciaMaterial, ItemFerragem, OrigemAcervo, RegraFuracao};
use modelo_livre::pintar::{Quais, Tinta, pintar};
use modelo_livre::{caixa_em_mm, de_geometria, para_geometria};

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
    /// Comprimento e largura em mm (600 × 400 por padrão).
    comprimento: i32,
    largura: i32,
}

fn peca(nome: &'static str, material: usize, espessura: i32, veio: Veio) -> Peca {
    Peca {
        nome,
        material,
        espessura,
        veio,
        posicao: Transformacao::identidade(),
        usinagens: Vec::new(),
        comprimento: 600,
        largura: 400,
    }
}

/// A sessão, o móvel, as chapas e os materiais de um cenário de teste.
type Cenario = (Sessao, Id<Movel>, Vec<Id<Chapa>>, Vec<Id<Material>>);

/// Um móvel **sem receita** com as peças dadas. Devolve a sessão, o móvel, as chapas e os materiais.
fn cenario(materiais: Vec<Material>, pecas: Vec<Peca>) -> Cenario {
    cenario_com_nivel(materiais, pecas, None)
}

/// Como `cenario`, mas o ambiente tem um nível com a elevação dada (mm); sem elevação, nenhum nível.
fn cenario_com_nivel(materiais: Vec<Material>, pecas: Vec<Peca>, elevacao: Option<f64>) -> Cenario {
    cenario_completo(
        materiais,
        pecas,
        elevacao,
        Transformacao::identidade(),
        None,
    )
}

/// Como `cenario_com_nivel`, mas o móvel tem a posição dada. Com `objeto_pintado` (índice do material),
/// um modelo livre de 600 mm com a primeira face pintada com esse material entra no mesmo ambiente.
fn cenario_completo(
    materiais: Vec<Material>,
    pecas: Vec<Peca>,
    elevacao: Option<f64>,
    posicao_movel: Transformacao,
    objeto_pintado: Option<usize>,
) -> Cenario {
    let mut p = Projeto::novo("Teste");
    let (ids_mat, _) = p
        .transacao("materiais", |tx| {
            Ok(materiais
                .into_iter()
                .map(|m| tx.inserir(m))
                .collect::<Vec<_>>())
        })
        .expect("materiais");
    let (nivel, _) = p
        .transacao("nivel", |tx| {
            Ok(elevacao.map(|e| {
                tx.inserir(Nivel {
                    nome: "Piso".into(),
                    elevacao: e,
                    pe_direito: 2700.0,
                    ordem: 0,
                    etiquetas: vec![],
                })
            }))
        })
        .expect("nivel");
    let ((movel, chapas), _) = p
        .transacao("movel", |tx| {
            let ambiente = tx.inserir(Ambiente {
                codigo: 0,
                nome: "Sala".into(),
                pe_direito: 2700.0,
                ordem: 0,
                nivel,
                etiquetas: vec![],
            });
            let movel = tx.inserir(Movel {
                proximo_numero_peca: 1,
                ambiente,
                nome: "Móvel livre".into(),
                posicao: posicao_movel,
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
                    comprimento: mm(peca.comprimento),
                    largura: mm(peca.largura),
                    espessura: mm(peca.espessura),
                    material: ids_mat[peca.material],
                    veio: peca.veio,
                    fitas: Fitas::default(),
                    posicao: peca.posicao,
                    usinagens: peca.usinagens.clone(),
                    etiquetas: vec![],
                }));
            }
            if let Some(i) = objeto_pintado {
                tx.inserir(ObjetoLivre {
                    ambiente,
                    nome: "Caixa".into(),
                    posicao: Transformacao::identidade(),
                    geometria: caixa_pintada_com(ids_mat[i]),
                    etiquetas: Vec::new(),
                });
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
    let painel = s
        .chapa_livre_do_painel(None)
        .expect("painel da chapa livre");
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
            Peca {
                comprimento: 500,
                largura: 300,
                ..peca("B", 0, 18, Veio::Indiferente)
            },
        ],
    );
    let painel = s.chapa_livre_do_painel(None).expect("painel");
    assert_eq!(painel.titulo, "2 chapas");
    // Medidas diferentes (600 × 400 e 500 × 300): o painel não mostra medida.
    assert_eq!(painel.medidas, "");
}

#[test]
fn duas_chapas_com_medidas_iguais_mostram_as_medidas() {
    let (s, _, _, _) = cenario(
        vec![chapa_mat("Branco 18", "BR18", 18, false)],
        vec![
            peca("A", 0, 18, Veio::Indiferente),
            peca("B", 0, 18, Veio::Indiferente),
        ],
    );
    let painel = s.chapa_livre_do_painel(None).expect("painel");
    assert_eq!(painel.titulo, "2 chapas");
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
    let painel = s.chapa_livre_do_painel(None).expect("painel");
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
    assert_eq!(
        s.mensagem(),
        "«A definir» é um material a definir: escolha um material de verdade"
    );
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
    assert!(s.chapa_livre_do_painel(None).expect("painel").pode_girar);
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
    assert!(!s.chapa_livre_do_painel(None).expect("painel").pode_girar);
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

// ---------------------------------------------------------------- fixtures copiadas de importacao.rs e peca.rs
const MTL: &str = "newmtl Madeira\nKd 0.5 0.25 0.125\nmap_Kd madeira.jpg\n";
fn fonte() -> RecursosEmMemoria {
    RecursosEmMemoria::novo().com("m.mtl", MTL)
}

/// Monta um OBJ com várias caixas (cada uma com o seu `o`, ou todas no mesmo objeto), todas
/// com o material `Madeira` e `vt` tais que U cresce ao longo de X nas faces grandes.
struct Obj {
    texto: String,
    vertices: usize,
    uvs: usize,
}

impl Obj {
    fn novo() -> Self {
        Obj {
            texto: "mtllib m.mtl\n".to_owned(),
            vertices: 0,
            uvs: 0,
        }
    }

    fn objeto(mut self, nome: &str) -> Self {
        self.texto += &format!("o {nome}\nusemtl Madeira\n");
        self
    }

    /// Uma caixa `c` × `l` × `e` com o canto em `origem`.
    fn caixa(mut self, origem: [f64; 3], c: f64, l: f64, e: f64) -> Self {
        let v = [
            [0.0, 0.0, 0.0],
            [c, 0.0, 0.0],
            [c, l, 0.0],
            [0.0, l, 0.0],
            [0.0, 0.0, e],
            [c, 0.0, e],
            [c, l, e],
            [0.0, l, e],
        ];
        for p in v {
            self.texto += &format!(
                "v {} {} {}\n",
                origem[0] + p[0],
                origem[1] + p[1],
                origem[2] + p[2]
            );
        }
        self.texto += "vt 0 0\nvt 1 0\nvt 1 1\nvt 0 1\n";
        for f in [
            [0, 3, 2, 1],
            [4, 5, 6, 7],
            [0, 1, 5, 4],
            [3, 7, 6, 2],
            [0, 4, 7, 3],
            [1, 2, 6, 5],
        ] {
            let vs: Vec<String> = f
                .iter()
                .map(|&i| format!("{}/{}", self.vertices + i + 1, self.uvs + i % 4 + 1))
                .collect();
            self.texto += &format!("f {}\n", vs.join(" "));
        }
        self.vertices += 8;
        self.uvs += 4;
        self
    }

    fn bytes(&self) -> &[u8] {
        self.texto.as_bytes()
    }
}

fn preparar(s: &mut Sessao, obj: &Obj) -> Importacao {
    s.preparar_importacao(obj.bytes(), "modelo.obj", &fonte())
        .expect("prepara")
}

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

fn item(codigo: &str, regra: RegraFuracao) -> ItemFerragem {
    ItemFerragem {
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
            item("MINIFIX", RegraFuracao::minifix()),
            item("CAVILHA", RegraFuracao::cavilha()),
            item("SUPORTE", RegraFuracao::suporte_prateleira()),
            item("DOB-35", RegraFuracao::dobradica_caneco()),
            item("PUX-128", RegraFuracao::puxador()),
            item("COR-45", RegraFuracao::corredica_telescopica()),
            item("PIS-80", RegraFuracao::pistao()),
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
        trilho: None,
        ligacao: None,
        ferragem_de_canto: None,
        roldanas: None,
        larguras: [None; 3],
    }
}

/// Uma sessão vazia com um balcão inserido.
fn com_balcao() -> (Sessao, Id<Movel>, CatalogoDaEmpresa) {
    let mut s = Sessao::nova();
    let c = catalogo();
    let m = s
        .inserir_movel_de_partida(&pedido(PontoDePartida::Balcao), &c)
        .unwrap();
    (s, m, c)
}

#[test]
fn peca_de_receita_nao_abre_o_painel_da_chapa_livre() {
    let (mut s, m, _) = com_balcao();
    let id = s
        .projeto()
        .chapas()
        .iter()
        .find(|(_, c)| c.movel == m)
        .map(|(id, _)| id)
        .expect("uma chapa do balcão");
    s.selecionar_chapas(m, &[id], ModoSelecao::Substituir);
    assert!(s.chapa_livre_do_painel(None).is_none());
    assert!(s.pecas_do_painel().is_some());
}

#[test]
fn chapa_importada_como_livre_abre_o_painel_com_titulo_e_medidas() {
    let mut s = Sessao::nova();
    let obj = Obj::novo()
        .objeto("Lateral")
        .caixa([0.0; 3], 600.0, 400.0, 18.0);
    let i = preparar(&mut s, &obj);
    let r = s
        .confirmar_importacao(&i, ComoEntra::ChapasLivres)
        .expect("importa como chapas livres");
    let movel = r.movel.expect("móvel livre");
    s.selecionar_chapas(movel, &r.chapas, ModoSelecao::Substituir);
    let painel = s
        .chapa_livre_do_painel(None)
        .expect("painel da chapa livre");
    assert_eq!(painel.titulo, "Lateral");
    assert_eq!(painel.medidas, "600 × 400 × 18 mm");
}

/// Um material de fita, com o código da chapa com que combina (se houver).
fn fita_com(nome: &str, codigo: &str, combina: Option<&str>) -> Material {
    Material {
        nome: nome.into(),
        codigo: codigo.into(),
        revisao: 1,
        codigos_externos: Default::default(),
        tipo: TipoMaterial::Fita {
            largura: Medida::de_decimos(220),
            espessura: Medida::de_um(450),
            combina_com: combina.map(String::from),
        },
        cor: None,
        textura: None,
        aparencia: None,
    }
}

#[test]
fn opcoes_de_fita_vem_primeiro_as_que_combinam_com_a_chapa_e_depois_por_nome() {
    let (s, _, _, mats) = cenario(
        vec![
            chapa_mat("Branco 18", "BR18", 18, false),
            fita_com("Fita preta", "FP", Some("PT25")),
            fita_com("Fita sem par", "FS", None),
            fita_com("Fita branca", "FB", Some("BR18")),
            fita_com("Fita cinza", "FC", Some("BR18")),
        ],
        vec![peca("Lateral", 0, 18, Veio::Indiferente)],
    );
    let painel = s.chapa_livre_do_painel(None).expect("painel");
    let nomes: Vec<&str> = painel
        .opcoes_de_fita
        .iter()
        .map(|(_, n)| n.as_str())
        .collect();
    assert_eq!(
        nomes,
        vec!["Fita branca", "Fita cinza", "Fita preta", "Fita sem par"]
    );
    assert_eq!(painel.opcoes_de_fita[0].0, OrigemDaOpcao::Projeto(mats[3]));
}

#[test]
fn pone_fita_em_c1_de_uma_chapa_e_o_painel_mostra() {
    let (mut s, _, chapas, mats) = cenario(
        vec![
            chapa_mat("Branco 18", "BR18", 18, false),
            fita_com("Fita branca", "FB", Some("BR18")),
        ],
        vec![peca("Lateral", 0, 18, Veio::Indiferente)],
    );
    let r = s
        .definir_fita_da_chapa_livre(&[Borda::C1], Some(mats[1]))
        .expect("fita");
    assert!(r.mudou);
    let c = s.projeto().obter(chapas[0]).expect("chapa");
    assert_eq!(c.fitas.c1, Some(mats[1]));
    assert_eq!(c.fitas.c2, None);
    assert_eq!(c.fitas.l1, None);
    assert_eq!(c.fitas.l2, None);
    let painel = s.chapa_livre_do_painel(None).expect("painel");
    assert!(matches!(painel.fitas[0], Comum::Igual(Some(f)) if f == mats[1]));
    assert!(matches!(painel.fitas[1], Comum::Igual(None)));
}

#[test]
fn pone_fita_em_c1_de_duas_chapas_num_passo_so() {
    let (mut s, _, chapas, mats) = cenario(
        vec![
            chapa_mat("Branco 18", "BR18", 18, false),
            fita_com("Fita branca", "FB", Some("BR18")),
        ],
        vec![
            peca("A", 0, 18, Veio::Indiferente),
            peca("B", 0, 18, Veio::Indiferente),
        ],
    );
    s.definir_fita_da_chapa_livre(&[Borda::C1], Some(mats[1]))
        .expect("fita");
    for chapa in &chapas {
        assert_eq!(
            s.projeto().obter(*chapa).expect("chapa").fitas.c1,
            Some(mats[1])
        );
    }
    // Um passo só: desfazer tira as duas, e não resta outro passo.
    assert!(s.desfazer().is_some());
    for chapa in &chapas {
        assert_eq!(s.projeto().obter(*chapa).expect("chapa").fitas.c1, None);
    }
    assert!(!s.pode_desfazer());
}

#[test]
fn tirar_fita_grava_none_na_borda() {
    let (mut s, _, chapas, mats) = cenario(
        vec![
            chapa_mat("Branco 18", "BR18", 18, false),
            fita_com("Fita branca", "FB", Some("BR18")),
        ],
        vec![peca("Lateral", 0, 18, Veio::Indiferente)],
    );
    s.definir_fita_da_chapa_livre(&[Borda::C1, Borda::L2], Some(mats[1]))
        .expect("fita");
    s.definir_fita_da_chapa_livre(&[Borda::C1], None)
        .expect("tira");
    let c = s.projeto().obter(chapas[0]).expect("chapa");
    assert_eq!(c.fitas.c1, None);
    assert_eq!(c.fitas.l2, Some(mats[1]));
}

#[test]
fn fita_que_nao_e_fita_recusa_sem_passo() {
    let (mut s, _, _, mats) = cenario(
        vec![chapa_mat("Branco 18", "BR18", 18, false)],
        vec![peca("Lateral", 0, 18, Veio::Indiferente)],
    );
    assert!(
        s.definir_fita_da_chapa_livre(&[Borda::C1], Some(mats[0]))
            .is_err()
    );
    assert_eq!(s.mensagem(), "«Branco 18» não é fita");
    assert!(!s.pode_desfazer());
}

#[test]
fn fita_igual_a_que_ja_esta_nao_cria_passo() {
    let (mut s, _, _, mats) = cenario(
        vec![
            chapa_mat("Branco 18", "BR18", 18, false),
            fita_com("Fita branca", "FB", Some("BR18")),
        ],
        vec![peca("Lateral", 0, 18, Veio::Indiferente)],
    );
    assert!(
        s.definir_fita_da_chapa_livre(&[Borda::C2], Some(mats[1]))
            .expect("fita")
            .mudou
    );
    let r = s
        .definir_fita_da_chapa_livre(&[Borda::C2], Some(mats[1]))
        .expect("igual");
    assert!(!r.mudou);
    assert!(s.desfazer().is_some());
    assert!(!s.pode_desfazer());
}

#[test]
fn fita_diferente_nas_chapas_da_comum_diverge() {
    let (mut s, movel, chapas, mats) = cenario(
        vec![
            chapa_mat("Branco 18", "BR18", 18, false),
            fita_com("Fita branca", "FB", Some("BR18")),
        ],
        vec![
            peca("A", 0, 18, Veio::Indiferente),
            peca("B", 0, 18, Veio::Indiferente),
        ],
    );
    selecionar(&mut s, movel, &chapas[..1]);
    s.definir_fita_da_chapa_livre(&[Borda::C1], Some(mats[1]))
        .expect("fita");
    selecionar(&mut s, movel, &chapas);
    let painel = s.chapa_livre_do_painel(None).expect("painel");
    assert!(matches!(painel.fitas[0], Comum::Diverge));
    assert!(matches!(painel.fitas[1], Comum::Igual(None)));
}

#[test]
fn faxina_do_provisorio_nao_apaga_fita_usada_nem_avulsa() {
    let (mut s, _, _, mats) = cenario(
        vec![
            chapa_mat("Branco 18", "BR18", 18, false),
            chapa_mat("A definir", CODIGO_A_DEFINIR_DESENHO, 18, false),
            fita_com("Fita branca", "FB", Some("BR18")),
            fita_com("Fita avulsa", "FA", None),
        ],
        vec![peca("Lateral", 1, 18, Veio::Indiferente)],
    );
    s.definir_fita_da_chapa_livre(&[Borda::C1], Some(mats[2]))
        .expect("fita");
    s.trocar_material_da_chapa_livre(mats[0]).expect("troca");
    // O provisório que ninguém usa saiu; as fitas ficam.
    assert!(s.projeto().obter(mats[1]).is_none());
    assert!(s.projeto().obter(mats[2]).is_some());
    assert!(s.projeto().obter(mats[3]).is_some());
}

/// Os vértices dos destaques, no sistema local da chapa (mm): a volta pela posição do móvel na obra, com a cota do
/// piso, e pela posição da chapa. Cada destaque tem três vértices.
fn realce_no_local(s: &mut Sessao, movel: Id<Movel>, chapa: Id<Chapa>) -> Vec<[f64; 3]> {
    let no_mundo = {
        let m = s.projeto().obter(movel).expect("móvel");
        let c = s.projeto().obter(chapa).expect("chapa");
        s.projeto()
            .posicao_do_movel_na_obra(m)
            .compor(&c.posicao)
            .inversa()
    };
    s.destaques_livres()
        .iter()
        .flat_map(|d| [d.a, d.b, d.c])
        .map(|p| no_mundo.aplicar(p))
        .collect()
}

#[test]
fn realce_da_borda_cai_na_face_certa_da_obra_com_chapa_girada_e_cota() {
    // Chapa de 600 × 400 × 18 mm girada 30 graus, no móvel, com o piso do ambiente a 800 mm.
    let (mut s, movel, chapas, _) = cenario_com_nivel(
        vec![chapa_mat("Branco 18", "BR18", 18, false)],
        vec![Peca {
            posicao: Transformacao::translacao(1100.0, 700.0, 0.0)
                .compor(&Transformacao::rotacao_z(30.0)),
            ..peca("Lateral", 0, 18, Veio::Indiferente)
        }],
        Some(800.0),
    );
    // Cada borda com o intervalo local, em mm, de x e de y. Folga de 0,6 mm: o realce sai 0,5 mm para fora.
    type Caso = (Borda, (f64, f64), (f64, f64), f64);
    let casos: [Caso; 4] = [
        (Borda::C1, (-0.6, 600.6), (-0.6, 0.6), 600.0),
        (Borda::C2, (-0.6, 600.6), (399.4, 400.6), 600.0),
        (Borda::L1, (-0.6, 0.6), (-0.6, 400.6), 400.0),
        (Borda::L2, (599.4, 600.6), (-0.6, 400.6), 400.0),
    ];
    for (borda, xr, yr, comprido) in casos {
        s.realcar_borda_da_chapa(Some(borda));
        let pontos = realce_no_local(&mut s, movel, chapas[0]);
        assert_eq!(pontos.len(), 6, "{borda:?}: dois triângulos");
        for p in &pontos {
            assert!(
                (xr.0..=xr.1).contains(&p[0])
                    && (yr.0..=yr.1).contains(&p[1])
                    && (-0.6..=18.6).contains(&p[2]),
                "{borda:?}: vértice {p:?} fora da face"
            );
        }
        let extensao = |i: usize| {
            let (lo, hi) = pontos.iter().fold((f64::MAX, f64::MIN), |(lo, hi), p| {
                (lo.min(p[i]), hi.max(p[i]))
            });
            hi - lo
        };
        // A face cobre o lado comprido inteiro e a espessura inteira (18 mm), não um pedaço.
        let lado = if matches!(borda, Borda::C1 | Borda::C2) {
            0
        } else {
            1
        };
        assert!(
            (extensao(lado) - comprido).abs() < 0.01,
            "{borda:?}: {}",
            extensao(lado)
        );
        assert!(
            (extensao(2) - 18.0).abs() < 0.01,
            "{borda:?}: espessura {}",
            extensao(2)
        );
    }
}

#[test]
fn realce_da_borda_some_ao_mudar_a_selecao() {
    let (mut s, movel, chapas, _) = cenario(
        vec![chapa_mat("Branco 18", "BR18", 18, false)],
        vec![
            peca("A", 0, 18, Veio::Indiferente),
            peca("B", 0, 18, Veio::Indiferente),
        ],
    );
    s.realcar_borda_da_chapa(Some(Borda::C1));
    assert_eq!(s.destaques_livres().len(), 4);
    selecionar(&mut s, movel, &chapas[..1]);
    assert!(s.destaques_livres().is_empty());
}

#[test]
fn realce_da_borda_some_ao_mudar_o_projeto_e_volta_com_novo_realce() {
    let (mut s, _, _, mats) = cenario(
        vec![
            chapa_mat("Branco 18", "BR18", 18, false),
            fita_com("Fita branca", "FB", Some("BR18")),
        ],
        vec![peca("Lateral", 0, 18, Veio::Indiferente)],
    );
    s.realcar_borda_da_chapa(Some(Borda::C2));
    assert!(!s.destaques_livres().is_empty());
    s.definir_fita_da_chapa_livre(&[Borda::C2], Some(mats[1]))
        .expect("fita");
    assert!(s.destaques_livres().is_empty());
    s.realcar_borda_da_chapa(Some(Borda::C2));
    assert!(!s.destaques_livres().is_empty());
    s.realcar_borda_da_chapa(None);
    assert!(s.destaques_livres().is_empty());
}

// ---------------------------------------------------------------- catálogo, folga e recorte (E1, rodada 1)

fn codigo_do_material_da_chapa(s: &Sessao, chapa: Id<Chapa>) -> String {
    let material = s.projeto().obter(chapa).expect("chapa").material;
    s.projeto()
        .obter(material)
        .expect("material")
        .codigo
        .clone()
}

#[test]
fn catalogo_sem_copia_entra_na_lista_e_escolher_traz_e_troca_num_passo() {
    let cat = catalogo();
    let origem = OrigemDaOpcao::Catalogo("MDF-B18".into());
    let (mut s, _, chapas, _) = cenario(
        vec![chapa_mat("Branco 18", "BR18", 18, false)],
        vec![peca("Lateral", 0, 18, Veio::Indiferente)],
    );
    let painel = s.chapa_livre_do_painel(Some(&cat)).expect("painel");
    assert!(painel.materiais.iter().any(|m| m.origem == origem));
    let sem_catalogo = s.chapa_livre_do_painel(None).expect("painel");
    assert!(sem_catalogo.materiais.iter().all(|m| m.origem != origem));
    s.escolher_material_da_chapa_livre(&origem, Some(&cat))
        .expect("escolhe o do catálogo");
    assert_eq!(codigo_do_material_da_chapa(&s, chapas[0]), "MDF-B18");
    assert_eq!(s.projeto().materiais().iter().count(), 2);
    let _ = s.desfazer();
    assert_eq!(
        s.projeto().materiais().iter().count(),
        1,
        "desfazer tira a cópia e a troca juntas"
    );
    assert_eq!(codigo_do_material_da_chapa(&s, chapas[0]), "BR18");
}

#[test]
fn copia_que_o_projeto_ja_tem_nao_entra_de_novo_na_lista() {
    let cat = catalogo();
    let (s, _, _, _) = cenario(
        vec![cat.materiais[0].clone()],
        vec![peca("Lateral", 0, 18, Veio::Indiferente)],
    );
    let painel = s.chapa_livre_do_painel(Some(&cat)).expect("painel");
    assert!(
        painel
            .materiais
            .iter()
            .all(|m| m.origem != OrigemDaOpcao::Catalogo("MDF-B18".into()))
    );
}

#[test]
fn escolher_do_catalogo_recusado_por_usinagem_nao_deixa_a_copia() {
    let cat = catalogo();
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
    let (mut s, _, chapas, _) = cenario(
        vec![chapa_mat("Branco 18", "BR18", 18, false)],
        vec![Peca {
            usinagens: vec![furo],
            ..peca("Lateral", 0, 18, Veio::Indiferente)
        }],
    );
    let origem = OrigemDaOpcao::Catalogo("MDF-B06".into());
    assert!(
        s.escolher_material_da_chapa_livre(&origem, Some(&cat))
            .is_err()
    );
    assert_eq!(
        s.projeto().materiais().iter().count(),
        1,
        "a cópia não fica"
    );
    assert_eq!(codigo_do_material_da_chapa(&s, chapas[0]), "BR18");
    assert!(!s.pode_desfazer());
    assert_eq!(
        s.mensagem(),
        "A peça «Lateral» tem usinagem: troque por um material da mesma espessura."
    );
}

#[test]
fn espessura_dentro_da_folga_e_a_mesma_grava_a_do_material_sem_aviso_e_aceita_furo() {
    let mut branco = chapa_mat("Branco 18", "BR18", 18, false);
    if let TipoMaterial::Chapa { espessura, .. } = &mut branco.tipo {
        *espessura = Medida::de_um(18040);
    }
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
        vec![chapa_mat("Cinza 18", "CZ18", 18, false), branco],
        vec![Peca {
            usinagens: vec![furo],
            ..peca("Lateral", 0, 18, Veio::Indiferente)
        }],
    );
    let r = s
        .trocar_material_da_chapa_livre(mats[1])
        .expect("18,04 com 18 é a mesma espessura");
    assert!(r.avisos.is_empty());
    assert_eq!(
        s.projeto().obter(chapas[0]).expect("chapa").espessura,
        Medida::de_um(18040)
    );
}

#[test]
fn recorte_que_atravessa_nao_impede_a_troca_de_espessura() {
    // Retângulo de verdade, 100 × 50 mm, no canto da peça (600 × 400 mm).
    let contorno = vec![
        Ponto2::novo(mm(0), mm(0)),
        Ponto2::novo(mm(100), mm(0)),
        Ponto2::novo(mm(100), mm(50)),
        Ponto2::novo(mm(0), mm(50)),
    ];
    let recorte = Usinagem::Recorte {
        contorno: contorno.clone(),
        origem: OrigemUsinagem::Manual,
        fita: None,
    };
    let (mut s, _, chapas, mats) = cenario(
        vec![
            chapa_mat("Cinza 18", "CZ18", 18, false),
            chapa_mat("Preto 25", "PT25", 25, false),
        ],
        vec![Peca {
            usinagens: vec![recorte],
            ..peca("Lateral", 0, 18, Veio::Indiferente)
        }],
    );
    let r = s
        .trocar_material_da_chapa_livre(mats[1])
        .expect("recorte que atravessa não recusa");
    assert_eq!(r.avisos.len(), 1);
    let chapa = s.projeto().obter(chapas[0]).expect("chapa");
    assert_eq!(chapa.espessura, mm(25));
    assert!(
        matches!(
            chapa.usinagens.as_slice(),
            [Usinagem::Recorte { contorno: depois, .. }] if *depois == contorno
        ),
        "o recorte continua com o mesmo contorno: {:?}",
        chapa.usinagens
    );
}

#[test]
fn fita_do_catalogo_entra_no_mesmo_passo_e_desfazer_tira() {
    let cat = catalogo();
    let (mut s, _, chapas, _) = cenario(
        vec![chapa_mat("Branco 18", "BR18", 18, false)],
        vec![peca("Lateral", 0, 18, Veio::Indiferente)],
    );
    s.escolher_fita_da_chapa_livre(
        &[Borda::C1],
        Some(&OrigemDaOpcao::Catalogo("FITA-B".into())),
        Some(&cat),
    )
    .expect("põe a fita do catálogo");
    let id_fita = s
        .projeto()
        .obter(chapas[0])
        .expect("chapa")
        .fitas
        .obter(Borda::C1)
        .expect("fita em C1");
    assert_eq!(s.projeto().obter(id_fita).expect("fita").codigo, "FITA-B");
    assert_eq!(s.projeto().materiais().iter().count(), 2);
    let _ = s.desfazer();
    assert_eq!(s.projeto().materiais().iter().count(), 1);
}

// ---------------------------------------------------------------- face principal, somente leitura, várias e provisório (E1, rodada 1, sentada 1)

/// Modelo livre de 600 mm (caixa) com a primeira face pintada com o material `mat` do projeto.
fn caixa_pintada_com(mat: Id<Material>) -> GeometriaLivre {
    let mut m = de_geometria(&caixa_em_mm([600.0, 600.0, 600.0]).expect("caixa"))
        .expect("abre a caixa")
        .0;
    let face = *m.modelo().faces.keys().next().expect("uma face");
    let tinta = Tinta::do_projeto(mat, [200, 100, 50]);
    pintar(&mut m, &[face], Some(&tinta), Quais::Todas, None).expect("pinta");
    para_geometria(&m).expect("geometria")
}

/// Giro de `graus` em torno do eixo X (chapa em pé).
fn giro_x(graus: f64) -> Transformacao {
    let (seno, cosseno) = graus.to_radians().sin_cos();
    Transformacao {
        translacao: [0.0; 3],
        rotacao: [
            [1.0, 0.0, 0.0],
            [0.0, cosseno, 0.0 - seno],
            [0.0, seno, cosseno],
        ],
    }
}

/// Giro de `graus` em torno do eixo Y (chapa em pé).
fn giro_y(graus: f64) -> Transformacao {
    let (seno, cosseno) = graus.to_radians().sin_cos();
    Transformacao {
        translacao: [0.0; 3],
        rotacao: [
            [cosseno, 0.0, seno],
            [0.0, 1.0, 0.0],
            [0.0 - seno, 0.0, cosseno],
        ],
    }
}

/// Furo de 8 mm, 10 mm de profundidade, no centro da face principal (medidas inventadas).
fn furo_de_teste() -> Usinagem {
    Usinagem::Furo {
        face: Face::Principal,
        x: mm(50),
        y: mm(50),
        diametro: mm(8),
        profundidade: mm(10),
        passante: false,
        escareado: false,
        origem: OrigemUsinagem::Manual,
    }
}

/// Os quatro cantos da face principal de uma chapa de 600 × 400 mm, em mm locais.
const CANTOS: [[f64; 2]; 4] = [[0.0, 0.0], [600.0, 0.0], [600.0, 400.0], [0.0, 400.0]];

fn distancia(a: [f64; 3], b: [f64; 3]) -> f64 {
    ((a[0] - b[0]).powi(2) + (a[1] - b[1]).powi(2) + (a[2] - b[2]).powi(2)).sqrt()
}

#[test]
fn dentro_da_folga_a_face_principal_fica_parada_com_chapa_inclinada() {
    // Item 2 (complemento): 18 para 18,04 mm, com chapa girada e deslocada: a face de cima não sai do lugar.
    let mut branco = chapa_mat("Branco 18", "BR18", 18, false);
    if let TipoMaterial::Chapa { espessura, .. } = &mut branco.tipo {
        *espessura = Medida::de_um(18040);
    }
    let posicao = Transformacao::translacao(100.0, 50.0, 0.0).compor(&giro_x(30.0));
    let (mut s, _, chapas, mats) = cenario(
        vec![chapa_mat("Cinza 18", "CZ18", 18, false), branco],
        vec![Peca {
            posicao,
            ..peca("Lateral", 0, 18, Veio::Indiferente)
        }],
    );
    let antes = s.projeto().obter(chapas[0]).expect("chapa").posicao;
    s.trocar_material_da_chapa_livre(mats[1])
        .expect("18 para 18,04 é a mesma espessura");
    let depois = s.projeto().obter(chapas[0]).expect("chapa");
    assert_eq!(depois.espessura, Medida::de_um(18040));
    for (x, y) in CANTOS.iter().map(|[x, y]| (*x, *y)) {
        let p_antes = antes.aplicar([x, y, 18.0]);
        let p_depois = depois.posicao.aplicar([x, y, 18.04]);
        assert!(
            distancia(p_antes, p_depois) <= 0.001,
            "canto ({x}, {y}): {p_antes:?} x {p_depois:?}"
        );
    }
}

#[test]
fn troca_de_espessura_com_chapa_em_pe_e_movel_girado_deixa_a_face_principal_na_obra() {
    // Móvel girado 30 graus e deslocado, com o piso do ambiente a 2800 mm. A chapa fica em pé: com giro
    // em X e, noutro caso, em Y. A diferença de espessura vai para o eixo local z, que não é o Z da obra.
    let movel_posicao =
        Transformacao::translacao(2000.0, 1500.0, 0.0).compor(&Transformacao::rotacao_z(30.0));
    for (eixo, giro) in [("X", giro_x(90.0)), ("Y", giro_y(90.0))] {
        let posicao = Transformacao::translacao(400.0, 300.0, 0.0).compor(&giro);
        let (mut s, movel, chapas, mats) = cenario_completo(
            vec![
                chapa_mat("Branco 18", "BR18", 18, false),
                chapa_mat("Preto 25", "PT25", 25, false),
            ],
            vec![Peca {
                posicao,
                ..peca("Lateral", 0, 18, Veio::Indiferente)
            }],
            Some(2800.0),
            movel_posicao,
            None,
        );
        let antes = {
            let m = s.projeto().obter(movel).expect("móvel");
            let c = s.projeto().obter(chapas[0]).expect("chapa");
            s.projeto().posicao_do_movel_na_obra(m).compor(&c.posicao)
        };
        let cantos_antes: Vec<[f64; 3]> = CANTOS
            .iter()
            .map(|[x, y]| antes.aplicar([*x, *y, 18.0]))
            .collect();
        let base_antes = antes.aplicar([0.0, 0.0, 0.0]);
        let r = s
            .trocar_material_da_chapa_livre(mats[1])
            .expect("troca 18 para 25");
        assert!(r.mudou, "eixo {eixo}");
        let depois = {
            let m = s.projeto().obter(movel).expect("móvel");
            let c = s.projeto().obter(chapas[0]).expect("chapa");
            s.projeto().posicao_do_movel_na_obra(m).compor(&c.posicao)
        };
        for (i, [x, y]) in CANTOS.iter().enumerate() {
            let p = depois.aplicar([*x, *y, 25.0]);
            assert!(
                distancia(cantos_antes[i], p) <= 0.001,
                "eixo {eixo}, canto {i}: {:?} x {p:?}",
                cantos_antes[i]
            );
        }
        // A face de baixo (z = 0) andou 7 mm, a diferença de espessura.
        let base_depois = depois.aplicar([0.0, 0.0, 0.0]);
        assert!(
            (distancia(base_antes, base_depois) - 7.0).abs() <= 0.001,
            "eixo {eixo}: a base andou {}",
            distancia(base_antes, base_depois)
        );
    }
}

#[test]
fn somente_leitura_com_material_com_veio_recusa_troca_giro_e_fita_sem_mudar_a_chapa() {
    let (mut s, _, chapas, mats) = cenario(
        vec![
            chapa_mat("Com veio 18", "CV18", 18, true),
            chapa_mat("Preto 25", "PT25", 25, false),
            fita_com("Fita branca", "FB", None),
        ],
        vec![peca("Lateral", 0, 18, Veio::Comprimento)],
    );
    let antes = s.projeto().obter(chapas[0]).expect("chapa").clone();
    s.definir_somente_leitura(true);
    assert!(matches!(
        s.trocar_material_da_chapa_livre(mats[1]),
        Err(ErroEdicao::SomenteLeitura)
    ));
    assert!(matches!(
        s.girar_veio_da_chapa_livre(),
        Err(ErroEdicao::SomenteLeitura)
    ));
    assert!(matches!(
        s.definir_fita_da_chapa_livre(&[Borda::C1], Some(mats[2])),
        Err(ErroEdicao::SomenteLeitura)
    ));
    assert!(s.projeto().obter(chapas[0]).expect("chapa") == &antes);
    assert!(!s.pode_desfazer());
}

#[test]
fn duas_chapas_trocadas_juntas_voltam_as_duas_com_um_desfazer() {
    let (mut s, movel, chapas, mats) = cenario(
        vec![
            chapa_mat("Branco 18", "BR18", 18, false),
            chapa_mat("Preto 25", "PT25", 25, false),
        ],
        vec![
            peca("A", 0, 18, Veio::Indiferente),
            peca("B", 0, 18, Veio::Indiferente),
        ],
    );
    selecionar(&mut s, movel, &chapas);
    s.trocar_material_da_chapa_livre(mats[1])
        .expect("troca as duas");
    for id in &chapas {
        let c = s.projeto().obter(*id).expect("chapa");
        assert_eq!(c.material, mats[1]);
        assert_eq!(c.espessura, mm(25));
    }
    assert!(s.desfazer().is_some());
    for id in &chapas {
        let c = s.projeto().obter(*id).expect("chapa");
        assert_eq!(c.material, mats[0]);
        assert_eq!(c.espessura, mm(18));
    }
    assert!(!s.pode_desfazer());
}

#[test]
fn duas_chapas_uma_com_furo_e_outra_sem_recusam_a_troca_de_espessura_sem_passo() {
    // Nos dois sentidos da ordem: a chapa com furo recusa e nenhuma das duas muda.
    for com_furo_primeiro in [true, false] {
        let com_furo = Peca {
            usinagens: vec![furo_de_teste()],
            ..peca("Com furo", 0, 18, Veio::Indiferente)
        };
        let sem_furo = peca("Sem furo", 0, 18, Veio::Indiferente);
        let pecas = if com_furo_primeiro {
            vec![com_furo, sem_furo]
        } else {
            vec![sem_furo, com_furo]
        };
        let (mut s, movel, chapas, mats) = cenario(
            vec![
                chapa_mat("Branco 18", "BR18", 18, false),
                chapa_mat("Preto 25", "PT25", 25, false),
            ],
            pecas,
        );
        selecionar(&mut s, movel, &chapas);
        let erro = s
            .trocar_material_da_chapa_livre(mats[1])
            .expect_err("recusa a troca");
        assert!(erro.to_string().contains(
            "A peça «Com furo» tem usinagem: troque por um material da mesma espessura."
        ));
        for id in &chapas {
            let c = s.projeto().obter(*id).expect("chapa");
            assert_eq!(c.material, mats[0], "ordem {com_furo_primeiro}");
            assert_eq!(c.espessura, mm(18));
        }
        assert!(!s.pode_desfazer());
    }
}

#[test]
fn chapa_com_furo_aceita_material_da_mesma_espessura() {
    let (mut s, _, chapas, mats) = cenario(
        vec![
            chapa_mat("Branco 18", "BR18", 18, false),
            chapa_mat("Carvalho 18", "CV18", 18, false),
        ],
        vec![Peca {
            usinagens: vec![furo_de_teste()],
            ..peca("Lateral", 0, 18, Veio::Indiferente)
        }],
    );
    let r = s
        .trocar_material_da_chapa_livre(mats[1])
        .expect("mesma espessura aceita o furo");
    assert!(r.mudou);
    let c = s.projeto().obter(chapas[0]).expect("chapa");
    assert_eq!(c.material, mats[1]);
    assert_eq!(c.usinagens.len(), 1);
}

#[test]
fn provisorio_citado_por_face_pintada_de_modelo_livre_fica_depois_da_troca() {
    let (mut s, movel, chapas, mats) = cenario_completo(
        vec![
            chapa_mat("Branco 18", "BR18", 18, false),
            chapa_mat("A definir", CODIGO_A_DEFINIR_DESENHO, 18, false),
        ],
        vec![peca("Lateral", 1, 18, Veio::Indiferente)],
        None,
        Transformacao::identidade(),
        Some(1),
    );
    selecionar(&mut s, movel, &chapas[..1]);
    assert_eq!(s.projeto().materiais().iter().count(), 2);
    s.trocar_material_da_chapa_livre(mats[0]).expect("troca");
    assert_eq!(
        s.projeto().obter(chapas[0]).expect("chapa").material,
        mats[0]
    );
    // Nenhuma chapa usa o provisório, mas a face pintada do modelo livre usa: ele fica.
    assert!(s.projeto().obter(mats[1]).is_some());
    assert_eq!(s.projeto().materiais().iter().count(), 2);
}

/// Pasta temporária apagada ao sair do teste.
struct Pasta(PathBuf);

impl Drop for Pasta {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

/// Acervo mínimo com o item `ambientcg/Carv` (o mesmo molde de `tests/materiais_do_acervo_insercao.rs`).
fn acervo_de_teste(nome: &str) -> (Pasta, Acervos) {
    let raiz = std::env::temp_dir().join(format!(
        "axiordos-chapa-livre-{}-{nome}",
        std::process::id()
    ));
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

/// Chapa de 18 mm com origem no acervo `ambientcg/Carv` (nome e código = `codigo`).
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
        ..chapa(codigo, codigo, 18, false)
    }
}

#[test]
fn escolher_do_catalogo_com_acervo_recusado_por_furo_nao_deixa_recurso_nem_material() {
    let (_pasta, acervo) = acervo_de_teste("recusa-por-furo");
    let mut carvalho = chapa_do_acervo("CARV");
    if let TipoMaterial::Chapa { espessura, .. } = &mut carvalho.tipo {
        *espessura = mm(25);
    }
    let cat = CatalogoDaEmpresa {
        materiais: vec![carvalho],
        ..CatalogoDaEmpresa::default()
    };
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
    let (mut s, _, chapas, _) = cenario(
        vec![chapa_mat("Branco 18", "BR18", 18, false)],
        vec![Peca {
            usinagens: vec![furo],
            ..peca("Lateral", 0, 18, Veio::Indiferente)
        }],
    );
    s.definir_acervo(Some(Arc::new(acervo)));
    let materiais_antes = s.projeto().materiais().iter().count();
    let recursos_antes = s.projeto().recursos().len();
    let origem = OrigemDaOpcao::Catalogo("CARV".into());
    assert!(
        s.escolher_material_da_chapa_livre(&origem, Some(&cat))
            .is_err()
    );
    assert_eq!(
        s.projeto().materiais().iter().count(),
        materiais_antes,
        "a cópia não fica"
    );
    assert_eq!(
        s.projeto().recursos().len(),
        recursos_antes,
        "os recursos do acervo não ficam"
    );
    // As imagens em memória não encolhem (ver `imagens_dos_materiais`): o que conta é o projeto não ganhar
    // recurso nem material.
    assert_eq!(codigo_do_material_da_chapa(&s, chapas[0]), "BR18");
}

#[test]
fn fita_a_definir_nao_entra_nas_opcoes_do_projeto_nem_do_catalogo() {
    let cat = CatalogoDaEmpresa {
        materiais: vec![fita_com(
            "Fita a definir do catálogo",
            CODIGO_A_DEFINIR_DESENHO,
            None,
        )],
        ..CatalogoDaEmpresa::default()
    };
    let (s, _, _, _) = cenario(
        vec![
            chapa_mat("Branco 18", "BR18", 18, false),
            fita_com("Fita branca", "FB", Some("BR18")),
            fita_com("Fita a definir", CODIGO_A_DEFINIR_DESENHO, None),
        ],
        vec![peca("Lateral", 0, 18, Veio::Indiferente)],
    );
    let painel = s.chapa_livre_do_painel(Some(&cat)).expect("painel");
    let nomes: Vec<&str> = painel
        .opcoes_de_fita
        .iter()
        .map(|(_, n)| n.as_str())
        .collect();
    assert_eq!(nomes, vec!["Fita branca"], "só a fita de verdade é opção");
}
