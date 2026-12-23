//! A aparência do acervo nas peças e nos revestimentos (PR 3): um passo de desfazer por pedido, o
//! material com o mesmo id, código e revisão, recursos que não sobram depois do desfazer, a cópia do
//! catálogo reaproveitada e o piso e o forro de um cômodo. Acervo de teste montado numa pasta
//! temporária, com PNGs pequenos gerados aqui e os textos de licença do próprio `acervo/LICENCAS`.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};

use acervo::{Acervos, sha256_hex};
use catalogo::CatalogoDaEmpresa;
use editor::movel::ErroEdicao;
use editor::{ModoSelecao, PedidoDeInsercao, PontoDePartida, Sessao};
use modelo::{
    AparenciaMaterial, Chapa, Comodo, Fase, Forro, Id, ItemFerragem, Material, Medida, Movel,
    Nivel, OrigemAcervo, PadraoMaterial, Piso, PontoPlanta, Projeto, Recurso, RegraFuracao,
    TipoMaterial,
};
use serde_json::json;

/// Pasta temporária apagada ao sair do teste.
struct Pasta(PathBuf);

impl Pasta {
    fn nova(nome: &str) -> Pasta {
        let caminho =
            std::env::temp_dir().join(format!("axiordos-aparencia-{}-{nome}", std::process::id()));
        let _ = fs::remove_dir_all(&caminho);
        fs::create_dir_all(&caminho).expect("cria a pasta temporária");
        Pasta(caminho)
    }
}

impl Drop for Pasta {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

/// PNG de 1 x 1 pixel com a cor `valor` em cinza (válido para qualquer leitor, e distinto por `valor`).
fn png(valor: u8) -> Vec<u8> {
    fn crc32(bytes: &[u8]) -> u32 {
        let mut crc = 0xffff_ffffu32;
        for &b in bytes {
            crc ^= u32::from(b);
            for _ in 0..8 {
                let mascara = (crc & 1).wrapping_neg();
                crc = (crc >> 1) ^ (0xedb8_8320 & mascara);
            }
        }
        !crc
    }
    fn adler32(bytes: &[u8]) -> u32 {
        let (mut a, mut b) = (1u32, 0u32);
        for &x in bytes {
            a = (a + u32::from(x)) % 65521;
            b = (b + a) % 65521;
        }
        (b << 16) | a
    }
    fn bloco(saida: &mut Vec<u8>, tipo: &[u8; 4], dados: &[u8]) {
        saida.extend_from_slice(&(dados.len() as u32).to_be_bytes());
        let mut com_tipo = tipo.to_vec();
        com_tipo.extend_from_slice(dados);
        saida.extend_from_slice(&com_tipo);
        saida.extend_from_slice(&crc32(&com_tipo).to_be_bytes());
    }
    let bruto = [0u8, valor, valor, valor];
    let tamanho = bruto.len() as u16;
    let mut zlib = vec![0x78, 0x01, 0x01];
    zlib.extend_from_slice(&tamanho.to_le_bytes());
    zlib.extend_from_slice(&(!tamanho).to_le_bytes());
    zlib.extend_from_slice(&bruto);
    zlib.extend_from_slice(&adler32(&bruto).to_be_bytes());
    let mut saida = vec![0x89, b'P', b'N', b'G', 0x0d, 0x0a, 0x1a, 0x0a];
    bloco(
        &mut saida,
        b"IHDR",
        &[0, 0, 0, 1, 0, 0, 0, 1, 8, 2, 0, 0, 0],
    );
    bloco(&mut saida, b"IDAT", &zlib);
    bloco(&mut saida, b"IEND", &[]);
    saida
}

/// Monta o acervo de teste: `Wood049` (material, revisão 2), `Stone001` (material) e `quarry_01`
/// (céu, que não é material e não pode virar aparência). O manifesto passa na validação do pacote.
fn montar_acervo(pasta: &Path) -> Acervos {
    fs::create_dir_all(pasta.join("materiais")).unwrap();
    fs::create_dir_all(pasta.join("ceus")).unwrap();
    fs::create_dir_all(pasta.join("LICENCAS")).unwrap();
    fs::write(
        pasta.join("LICENCAS/CC0-1.0.txt"),
        include_bytes!("../../../acervo/LICENCAS/CC0-1.0.txt"),
    )
    .unwrap();
    fs::write(
        pasta.join("LICENCAS/Apache-2.0.txt"),
        include_bytes!("../../../acervo/LICENCAS/Apache-2.0.txt"),
    )
    .unwrap();
    let cor_wood = png(40);
    let ceu = b"HDR de teste".to_vec();
    let arquivos = [
        ("materiais/Wood049_cor.png", "cor", cor_wood.clone()),
        ("materiais/Wood049_relevo.png", "relevo", png(120)),
        ("materiais/Wood049_rugosidade.png", "rugosidade", png(200)),
        ("materiais/Stone001_cor.png", "cor", png(90)),
        ("materiais/Stone001_relevo.png", "relevo", png(60)),
        ("materiais/Stone001_rugosidade.png", "rugosidade", png(30)),
        ("ceus/quarry_01.hdr", "ceu", ceu),
    ];
    let mut registros = Vec::new();
    for (caminho, papel, bytes) in &arquivos {
        fs::write(pasta.join(caminho), bytes).unwrap();
        registros.push(json!({
            "caminho": caminho,
            "papel": papel,
            "sha256": sha256_hex(bytes),
            "bytes": bytes.len(),
        }));
    }
    let manifesto = json!({
        "formato": 1,
        "versao": "acervo-v1",
        "itens": [
            {
                "id": "ambientcg/Wood049",
                "revisao": 2,
                "nome": "Carvalho de teste",
                "categoria": "madeira",
                "fonte": "ambientCG",
                "url": "https://ambientcg.com/view?id=Wood049",
                "autor": "ambientCG",
                "licenca": "CC0-1.0",
                "obtido_em": "2026-12-05",
                "arquivos": &registros[0..3],
                "tamanho_mm": [2750.0, 1850.0],
                "valores": { "rugosidade": 0.4, "metal": 0.0 },
                "alterado": "sem alteração"
            },
            {
                "id": "ambientcg/Stone001",
                "revisao": 1,
                "nome": "Pedra de teste",
                "categoria": "pedra",
                "fonte": "ambientCG",
                "url": "https://ambientcg.com/view?id=Stone001",
                "autor": "ambientCG",
                "licenca": "CC0-1.0",
                "obtido_em": "2026-12-05",
                "arquivos": &registros[3..6],
                "tamanho_mm": [600.0, 600.0],
                "alterado": "sem alteração"
            },
            {
                "id": "polyhaven/quarry_01",
                "revisao": 1,
                "nome": "Pedreira de teste",
                "categoria": "ceu",
                "fonte": "Poly Haven",
                "url": "https://polyhaven.com/a/quarry_01",
                "autor": "Poly Haven",
                "licenca": "CC0-1.0",
                "obtido_em": "2026-12-05",
                "arquivos": &registros[6..7],
                "alterado": "sem alteração"
            }
        ]
    });
    fs::write(
        pasta.join("acervo.json"),
        serde_json::to_vec_pretty(&manifesto).unwrap(),
    )
    .unwrap();
    Acervos::abrir_um(pasta).expect("o acervo de teste abre")
}

// ---------------------------------------------------------------- catálogo e móvel de teste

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
        nome: codigo.into(),
        codigo: codigo.into(),
        revisao: 1,
        tipo: "ferragem".into(),
        unidade: "un".into(),
        pecas_por_unidade: 1,
        codigos_externos: Default::default(),
        regra,
        conferido_em: None,
        forma: Default::default(),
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
            item("TRILHO-2", RegraFuracao::trilho()),
            item("ROLDANA", RegraFuracao::sem_usinagem()),
            item("LIGACAO", RegraFuracao::dobradica_de_ligacao()),
            item("CARROSSEL", RegraFuracao::carrossel()),
            item("CANTO-MAGICO", RegraFuracao::canto_magico()),
        ],
        ..CatalogoDaEmpresa::default()
    }
}

fn pedido() -> PedidoDeInsercao {
    let partida = PontoDePartida::Balcao;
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
        ferragem_de_canto: None,
        roldanas: Some("ROLDANA".into()),
        larguras: [None; 3],
    }
}

/// Uma sessão com um balcão inserido do catálogo.
fn com_balcao() -> (Sessao, Id<Movel>, CatalogoDaEmpresa) {
    let mut s = Sessao::nova();
    let c = catalogo();
    let m = s
        .inserir_movel_de_partida(&pedido(), &c)
        .expect("o balcão entra");
    (s, m, c)
}

/// As chapas do móvel cujo material tem este código, em ordem de id.
fn chapas_do_material(s: &Sessao, m: Id<Movel>, codigo: &str) -> Vec<Id<Chapa>> {
    let mut ids: Vec<Id<Chapa>> = s
        .projeto()
        .chapas()
        .iter()
        .filter(|(_, c)| c.movel == m)
        .filter(|(_, c)| {
            s.projeto()
                .obter(c.material)
                .is_some_and(|mat| mat.codigo == codigo)
        })
        .map(|(id, _)| id)
        .collect();
    ids.sort();
    ids
}

/// O material de uma chapa.
fn material_da_chapa(s: &Sessao, chapa: Id<Chapa>) -> Id<Material> {
    s.projeto().obter(chapa).expect("a chapa").material
}

/// Medidas das chapas (sem o material): o acervo não pode mudar nenhuma.
fn medidas(s: &Sessao) -> Vec<(Id<Chapa>, Medida, Medida, Medida)> {
    s.projeto()
        .chapas()
        .iter()
        .map(|(id, c)| (id, c.comprimento, c.largura, c.espessura))
        .collect()
}

/// Os hashes dos recursos do projeto, em ordem.
fn hashes(s: &Sessao) -> Vec<String> {
    let mut v: Vec<String> = s
        .projeto()
        .recursos()
        .iter()
        .map(|(_, r): (_, &Recurso)| r.hash.clone())
        .collect();
    v.sort();
    v
}

// ---------------------------------------------------------------- peças selecionadas

#[test]
fn aplicar_troca_a_aparencia_do_material_das_pecas_selecionadas_num_passo() {
    let pasta = Pasta::nova("um-passo");
    let acervo = montar_acervo(&pasta.0.join("acervo"));
    let (mut s, m, _c) = com_balcao();
    let frentes = chapas_do_material(&s, m, "MDF-M18");
    assert!(!frentes.is_empty(), "o balcão tem frente de MDF-M18");
    let material = material_da_chapa(&s, frentes[0]);
    let material_antes = s.projeto().obter(material).unwrap().clone();
    let recursos_antes = hashes(&s);
    let materiais_antes = s.projeto().materiais().len();
    let medidas_antes = medidas(&s);

    s.selecionar_chapas(m, &frentes, ModoSelecao::Substituir);
    let resumo = s.materiais_das_pecas_selecionadas();
    assert_eq!(resumo.len(), 1);
    assert_eq!(resumo[0].pecas, frentes.len());

    let feito = s
        .aplicar_acervo_nas_selecionadas(&acervo, "ambientcg/Wood049")
        .expect("aplica");
    assert_eq!(feito.materiais, 1);
    assert_eq!(feito.pecas, frentes.len());

    // O mesmo material, com a aparência do acervo.
    let depois = s.projeto().obter(material).unwrap().clone();
    assert_eq!(depois.codigo, material_antes.codigo);
    assert_eq!(depois.revisao, material_antes.revisao);
    assert_eq!(depois.nome, material_antes.nome);
    assert_eq!(depois.tipo, material_antes.tipo);
    let a = depois.aparencia.as_ref().expect("aparência do acervo");
    assert_eq!(a.acervo.as_ref().unwrap().id, "ambientcg/Wood049");
    assert_eq!(a.acervo.as_ref().unwrap().revisao, 2);
    assert_eq!(a.tamanho_mm, Some([2750.0, 1850.0]));
    assert_eq!(a.rugosidade, Some(0.4));
    assert!(depois.textura.is_some(), "a cor vira textura");
    let mapas = a.mapas.as_ref().expect("mapas");
    assert!(mapas.relevo.is_some() && mapas.rugosidade.is_some());
    // Três imagens novas, e nenhuma a mais; os materiais e as medidas não mudam.
    assert_eq!(hashes(&s).len(), recursos_antes.len() + 3);
    assert_eq!(s.projeto().materiais().len(), materiais_antes);
    assert_eq!(medidas(&s), medidas_antes);
    assert_eq!(s.imagens_dos_materiais().len(), 3);
    s.projeto().validar().expect("o projeto confere");

    // Um passo de desfazer: volta tudo, sem recurso sobrando.
    let nome = s.desfazer().expect("há um passo para desfazer");
    assert!(nome.contains("Aplicar aparência"), "{nome}");
    assert_eq!(s.projeto().obter(material).unwrap(), &material_antes);
    assert_eq!(hashes(&s), recursos_antes);
    assert_eq!(s.projeto().materiais().len(), materiais_antes);
    s.projeto()
        .validar()
        .expect("o projeto confere depois de desfazer");

    // Refazer reaplica a mesma aparência.
    assert!(s.refazer().is_some());
    assert_eq!(s.projeto().obter(material).unwrap(), &depois);
    assert_eq!(hashes(&s).len(), recursos_antes.len() + 3);
}

#[test]
fn varias_pecas_com_materiais_diferentes_mudam_cada_material_num_passo_so() {
    let pasta = Pasta::nova("varios");
    let acervo = montar_acervo(&pasta.0.join("acervo"));
    let (mut s, m, _c) = com_balcao();
    let frentes = chapas_do_material(&s, m, "MDF-M18");
    let caixas = chapas_do_material(&s, m, "MDF-B18");
    assert!(!frentes.is_empty() && !caixas.is_empty());
    let material_frente = material_da_chapa(&s, frentes[0]);
    let material_caixa = material_da_chapa(&s, caixas[0]);
    let recursos_antes = hashes(&s);

    let mut selecao = frentes.clone();
    selecao.push(caixas[0]);
    s.selecionar_chapas(m, &selecao, ModoSelecao::Substituir);
    let feito = s
        .aplicar_acervo_nas_selecionadas(&acervo, "ambientcg/Wood049")
        .expect("aplica");
    assert_eq!(feito.materiais, 2);
    assert_eq!(feito.pecas, frentes.len() + caixas.len());
    assert!(
        s.projeto()
            .obter(material_frente)
            .unwrap()
            .textura
            .is_some()
    );
    assert!(s.projeto().obter(material_caixa).unwrap().textura.is_some());

    // Os dois voltam com um desfazer só.
    s.desfazer().expect("um passo");
    assert_eq!(hashes(&s), recursos_antes);
    assert!(
        s.projeto()
            .obter(material_frente)
            .unwrap()
            .textura
            .is_none()
    );
    assert!(s.projeto().obter(material_caixa).unwrap().textura.is_none());
    assert!(
        s.desfazer().is_some(),
        "o passo de inserir o balcão continua no histórico"
    );
}

#[test]
fn reinserir_o_movel_depois_de_aplicar_reaproveita_a_mesma_copia() {
    let pasta = Pasta::nova("reinserir");
    let acervo = montar_acervo(&pasta.0.join("acervo"));
    let (mut s, m, c) = com_balcao();
    let frentes = chapas_do_material(&s, m, "MDF-M18");
    let material = material_da_chapa(&s, frentes[0]);
    s.selecionar_chapas(m, &frentes, ModoSelecao::Substituir);
    s.aplicar_acervo_nas_selecionadas(&acervo, "ambientcg/Wood049")
        .expect("aplica");
    let materiais_antes = s.projeto().materiais().len();

    let segundo = s
        .inserir_movel_de_partida(&pedido(), &c)
        .expect("o segundo balcão entra");
    assert_eq!(
        s.projeto().materiais().len(),
        materiais_antes,
        "nenhum material novo"
    );
    let frentes_2 = chapas_do_material(&s, segundo, "MDF-M18");
    assert!(!frentes_2.is_empty());
    assert!(
        frentes_2
            .iter()
            .all(|ch| material_da_chapa(&s, *ch) == material),
        "a frente do segundo móvel usa a mesma cópia (com a aparência do acervo)"
    );
}

#[test]
fn sem_pecas_selecionadas_recusa_sem_mudar_nada() {
    let pasta = Pasta::nova("sem-pecas");
    let acervo = montar_acervo(&pasta.0.join("acervo"));
    let (mut s, m, _c) = com_balcao();
    let material = material_da_chapa(&s, chapas_do_material(&s, m, "MDF-M18")[0]);
    let antes = s.projeto().obter(material).unwrap().clone();
    let recursos_antes = hashes(&s);
    s.selecionar_chapas(m, &[], ModoSelecao::Substituir);

    let erro = s
        .aplicar_acervo_nas_selecionadas(&acervo, "ambientcg/Wood049")
        .unwrap_err();
    assert!(matches!(erro, ErroEdicao::DaPeca(_)), "{erro:?}");
    assert_eq!(s.projeto().obter(material).unwrap(), &antes);
    assert_eq!(hashes(&s), recursos_antes);
}

#[test]
fn item_que_nao_e_material_e_recusado() {
    let pasta = Pasta::nova("ceu");
    let acervo = montar_acervo(&pasta.0.join("acervo"));
    let (mut s, m, _c) = com_balcao();
    let frentes = chapas_do_material(&s, m, "MDF-M18");
    let material = material_da_chapa(&s, frentes[0]);
    let antes = s.projeto().obter(material).unwrap().clone();
    s.selecionar_chapas(m, &frentes, ModoSelecao::Substituir);

    let erro = s
        .aplicar_acervo_nas_selecionadas(&acervo, "polyhaven/quarry_01")
        .unwrap_err();
    assert!(matches!(erro, ErroEdicao::Acervo(_)), "{erro:?}");
    let erro = s
        .aplicar_acervo_nas_selecionadas(&acervo, "ambientcg/NaoExiste")
        .unwrap_err();
    assert!(matches!(erro, ErroEdicao::Acervo(_)), "{erro:?}");
    assert_eq!(s.projeto().obter(material).unwrap(), &antes);
}

// ---------------------------------------------------------------- piso e forro

/// Um projeto com um cômodo, que tem piso e forro (o forro com outro material de partida).
fn projeto_com_comodo() -> (Projeto, Id<Comodo>) {
    let mut projeto = Projeto::novo("Cômodo de teste");
    let (comodo, _) = projeto
        .transacao("cômodo de teste", |tx| {
            let nivel = tx.inserir(Nivel {
                nome: "Térreo".into(),
                elevacao: 0.0,
                pe_direito: 2700.0,
                ordem: 0,
                etiquetas: vec![],
            });
            let comodo = tx.inserir(Comodo {
                nome: "Cozinha".into(),
                nivel,
                ambiente: None,
                contorno: vec![
                    PontoPlanta { x: 0.0, y: 0.0 },
                    PontoPlanta { x: 3000.0, y: 0.0 },
                    PontoPlanta {
                        x: 3000.0,
                        y: 2500.0,
                    },
                    PontoPlanta { x: 0.0, y: 2500.0 },
                ],
                pe_direito: None,
                etiquetas: vec![],
                medidas_travadas: Vec::new(),
            });
            tx.inserir(Piso {
                comodo,
                acabamento: "Porcelanato".into(),
                material: None,
                espessura: 10.0,
                contorno: None,
                fase: Fase::Existente,
                etiquetas: vec![],
            });
            tx.inserir(Forro {
                comodo,
                acabamento: "Gesso liso".into(),
                material: None,
                altura: 2400.0,
                espessura: 10.0,
                contorno: None,
                fase: Fase::Existente,
                etiquetas: vec![],
            });
            Ok(comodo)
        })
        .expect("o cômodo de teste é aceito");
    (projeto, comodo)
}

#[test]
fn piso_recebe_o_material_do_acervo_num_passo_e_desfazer_volta() {
    let pasta = Pasta::nova("piso");
    let acervo = montar_acervo(&pasta.0.join("acervo"));
    let (projeto, comodo) = projeto_com_comodo();
    let mut s = Sessao::com_projeto(projeto);
    let piso = s.projeto().pisos().iter().next().map(|(id, _)| id).unwrap();
    assert_eq!(s.projeto().obter(piso).unwrap().material, None);
    let recursos_antes = hashes(&s);

    let trocados = s
        .aplicar_acervo_no_piso(&acervo, comodo, "ambientcg/Stone001")
        .expect("aplica ao piso");
    assert_eq!(trocados, 1);
    let material = s
        .projeto()
        .obter(piso)
        .unwrap()
        .material
        .expect("o piso tem material");
    let m = s.projeto().obter(material).unwrap();
    assert_eq!(m.codigo, "acervo:ambientcg/Stone001");
    assert_eq!(m.tipo, TipoMaterial::Outro);
    assert!(m.textura.is_some());
    assert_eq!(hashes(&s).len(), recursos_antes.len() + 3);
    s.projeto().validar().expect("o projeto confere");

    let nome = s.desfazer().expect("um passo");
    assert!(nome.contains("revestimento"), "{nome}");
    assert_eq!(s.projeto().obter(piso).unwrap().material, None);
    assert_eq!(hashes(&s), recursos_antes, "sem recursos órfãos");
    s.projeto()
        .validar()
        .expect("o projeto confere depois de desfazer");
}

#[test]
fn forro_recebe_o_material_e_reaproveita_a_copia_do_piso() {
    let pasta = Pasta::nova("forro");
    let acervo = montar_acervo(&pasta.0.join("acervo"));
    let (projeto, comodo) = projeto_com_comodo();
    let mut s = Sessao::com_projeto(projeto);
    let piso = s.projeto().pisos().iter().next().map(|(id, _)| id).unwrap();
    let forro = s
        .projeto()
        .forros()
        .iter()
        .next()
        .map(|(id, _)| id)
        .unwrap();

    s.aplicar_acervo_no_piso(&acervo, comodo, "ambientcg/Wood049")
        .expect("piso");
    let recursos_com_piso = hashes(&s).len();
    let materiais_com_piso = s.projeto().materiais().len();
    let trocados = s
        .aplicar_acervo_no_forro(&acervo, comodo, "ambientcg/Wood049")
        .expect("forro");
    assert_eq!(trocados, 1);
    assert_eq!(
        s.projeto().materiais().len(),
        materiais_com_piso,
        "a mesma cópia"
    );
    assert_eq!(
        hashes(&s).len(),
        recursos_com_piso,
        "as imagens já estavam no projeto"
    );
    assert_eq!(
        s.projeto().obter(forro).unwrap().material,
        s.projeto().obter(piso).unwrap().material
    );
    s.projeto().validar().expect("o projeto confere");
}

#[test]
fn revestimento_recusa_comodo_inexistente_ou_sem_aquele_revestimento() {
    let pasta = Pasta::nova("sem-revestimento");
    let acervo = montar_acervo(&pasta.0.join("acervo"));
    let (projeto, comodo) = projeto_com_comodo();
    // Um cômodo sem piso: só o forro dele.
    let mut projeto = projeto;
    let (so_forro, _) = projeto
        .transacao("cômodo só com forro", |tx| {
            let nivel = tx.inserir(Nivel {
                nome: "Segundo".into(),
                elevacao: 2700.0,
                pe_direito: 2700.0,
                ordem: 1,
                etiquetas: vec![],
            });
            let outro = tx.inserir(Comodo {
                nome: "Varanda".into(),
                nivel,
                ambiente: None,
                contorno: vec![
                    PontoPlanta { x: 0.0, y: 0.0 },
                    PontoPlanta { x: 1000.0, y: 0.0 },
                    PontoPlanta {
                        x: 1000.0,
                        y: 1000.0,
                    },
                ],
                pe_direito: None,
                etiquetas: vec![],
                medidas_travadas: Vec::new(),
            });
            tx.inserir(Forro {
                comodo: outro,
                acabamento: "Gesso".into(),
                material: None,
                altura: 2400.0,
                espessura: 10.0,
                contorno: None,
                fase: Fase::Existente,
                etiquetas: vec![],
            });
            Ok(outro)
        })
        .expect("aceito");
    let mut s = Sessao::com_projeto(projeto);
    let erro = s
        .aplicar_acervo_no_piso(&acervo, so_forro, "ambientcg/Wood049")
        .unwrap_err();
    assert!(matches!(erro, ErroEdicao::DaPeca(_)), "{erro:?}");
    let erro = s
        .aplicar_acervo_no_piso(&acervo, comodo, "polyhaven/quarry_01")
        .unwrap_err();
    assert!(matches!(erro, ErroEdicao::Acervo(_)), "{erro:?}");
    assert!(
        s.projeto()
            .pisos()
            .iter()
            .all(|(_, p)| p.material.is_none())
    );
    assert!(
        s.projeto()
            .forros()
            .iter()
            .all(|(_, f)| f.material.is_none())
    );
    assert!(s.projeto().materiais().is_empty());
    assert!(s.projeto().recursos().is_empty());
}

// ---------------------------------------------------------------- histórico: trazer, trocar e recursos

/// Os recursos que alguma coisa do projeto cita: a cor e os mapas dos materiais e a malha dos objetos.
fn recursos_citados(s: &Sessao) -> BTreeSet<Id<Recurso>> {
    let mut citados = BTreeSet::new();
    for (_, m) in s.projeto().materiais().iter() {
        citados.extend(m.textura);
        if let Some(mapas) = m.aparencia.as_ref().and_then(|a| a.mapas.as_ref()) {
            citados.extend(mapas.relevo);
            citados.extend(mapas.rugosidade);
        }
    }
    for (_, malha) in s.projeto().malhas().iter() {
        citados.insert(malha.recurso);
    }
    citados
}

/// Os ids dos recursos do projeto (para ver se desfazer devolve os mesmos).
fn ids_dos_recursos(s: &Sessao) -> BTreeSet<Id<Recurso>> {
    s.projeto().recursos().iter().map(|(id, _)| id).collect()
}

/// Regressão (revisão do PR 3, achado 2, sonda S1): aplicar a aparência e depois trazer do acervo uma
/// cópia que usa as mesmas imagens não trava o desfazer, e o refazer traz os dois passos de volta.
#[test]
fn desfazer_depois_de_trazer_do_acervo_nao_trava() {
    let pasta = Pasta::nova("trava-s1");
    let acervo = montar_acervo(&pasta.0.join("acervo"));
    let (mut s, m, _c) = com_balcao();
    let frentes = chapas_do_material(&s, m, "MDF-M18");
    let recursos_antes = hashes(&s);
    s.selecionar_chapas(m, &frentes, ModoSelecao::Substituir);
    s.aplicar_acervo_nas_selecionadas(&acervo, "ambientcg/Wood049")
        .unwrap();
    let copia = s.material_do_acervo(&acervo, "ambientcg/Wood049").unwrap();

    assert_eq!(
        s.desfazer().as_deref(),
        Some("Trazer Carvalho de teste do acervo")
    );
    assert!(
        s.projeto().obter(copia).is_none(),
        "a cópia sai com o desfazer"
    );
    s.projeto().validar().expect("o projeto confere");

    assert_eq!(
        s.desfazer().as_deref(),
        Some("Aplicar aparência de Carvalho de teste às peças")
    );
    assert_eq!(
        hashes(&s),
        recursos_antes,
        "as três imagens saem com a aparência"
    );
    s.projeto().validar().expect("o projeto confere");

    assert!(s.refazer().is_some());
    assert!(s.refazer().is_some());
    assert!(s.projeto().obter(copia).is_some(), "o refazer traz a cópia");
    assert_eq!(hashes(&s).len(), recursos_antes.len() + 3);
    s.projeto().validar().expect("o projeto confere");
}

/// Regressão (achado 2, sonda S1b): o mesmo com um material do catálogo que tem aparência do acervo.
#[test]
fn desfazer_depois_de_trazer_do_catalogo_com_aparencia_do_acervo_nao_trava() {
    let pasta = Pasta::nova("trava-s1b");
    let acervo = montar_acervo(&pasta.0.join("acervo"));
    let (mut s, m, mut c) = com_balcao();
    let mut carv = chapa("CARV-AC", "Carvalho do acervo", 18, true);
    carv.aparencia = Some(AparenciaMaterial {
        acervo: Some(OrigemAcervo {
            id: "ambientcg/Wood049".into(),
            revisao: 2,
            licenca: "CC0-1.0".into(),
        }),
        ..Default::default()
    });
    c.materiais.push(carv);
    let frentes = chapas_do_material(&s, m, "MDF-M18");
    s.selecionar_chapas(m, &frentes, ModoSelecao::Substituir);
    s.aplicar_acervo_nas_selecionadas(&acervo, "ambientcg/Wood049")
        .unwrap();
    let (id, avisos) = s
        .trazer_material_do_catalogo(&c, "CARV-AC", Some(&acervo))
        .unwrap();
    assert!(avisos.is_empty(), "{avisos:?}");

    assert_eq!(
        s.desfazer().as_deref(),
        Some("Trazer Carvalho do acervo do catálogo")
    );
    assert!(s.projeto().obter(id).is_none());
    s.projeto().validar().expect("o projeto confere");
    assert!(s.desfazer().is_some(), "o aplicar ainda se desfaz");
    s.projeto().validar().expect("o projeto confere");
}

/// Regressão (achado 2, sonda S6): aplicar, desfazer, trazer de novo (o recurso volta com o mesmo
/// hash) e tentar refazer. O trazer novo limpa a pilha de refazer e nada trava.
#[test]
fn refazer_depois_de_trazer_de_novo_nao_trava() {
    let pasta = Pasta::nova("trava-s6");
    let acervo = montar_acervo(&pasta.0.join("acervo"));
    let (mut s, m, _c) = com_balcao();
    let frentes = chapas_do_material(&s, m, "MDF-M18");
    s.selecionar_chapas(m, &frentes, ModoSelecao::Substituir);
    s.aplicar_acervo_nas_selecionadas(&acervo, "ambientcg/Wood049")
        .unwrap();
    assert!(s.desfazer().is_some());
    let copia = s.material_do_acervo(&acervo, "ambientcg/Wood049").unwrap();

    assert!(s.refazer().is_none(), "o trazer limpou o refazer");
    assert!(s.projeto().obter(copia).is_some());
    s.projeto().validar().expect("o projeto confere");
    assert_eq!(
        s.desfazer().as_deref(),
        Some("Trazer Carvalho de teste do acervo")
    );
    assert!(s.desfazer().is_some());
    s.projeto().validar().expect("o projeto confere");
}

/// Regressão (achado 2, sonda S7): trocar a aparência duas vezes não deixa as imagens da primeira sem
/// citação, e desfazer a segunda devolve as da primeira com os mesmos ids.
#[test]
fn trocar_duas_vezes_nao_deixa_imagens_sem_uso() {
    let pasta = Pasta::nova("sem-uso");
    let acervo = montar_acervo(&pasta.0.join("acervo"));
    let (mut s, m, _c) = com_balcao();
    let frentes = chapas_do_material(&s, m, "MDF-M18");
    s.selecionar_chapas(m, &frentes, ModoSelecao::Substituir);
    s.aplicar_acervo_nas_selecionadas(&acervo, "ambientcg/Wood049")
        .unwrap();
    let ids_da_madeira = ids_dos_recursos(&s);
    assert_eq!(ids_da_madeira.len(), 3);

    s.aplicar_acervo_nas_selecionadas(&acervo, "ambientcg/Stone001")
        .unwrap();
    assert_eq!(
        s.projeto().recursos().len(),
        3,
        "as imagens da madeira saem"
    );
    assert_eq!(ids_dos_recursos(&s), recursos_citados(&s));
    s.projeto().validar().expect("o projeto confere");

    assert!(s.desfazer().is_some());
    assert_eq!(ids_dos_recursos(&s), ids_da_madeira, "mesmos ids de volta");
    assert_eq!(ids_dos_recursos(&s), recursos_citados(&s));
    s.projeto().validar().expect("o projeto confere");
}

/// Achado 6: a aparência do acervo substitui a atual, então o padrão gerado e o reflexo do material
/// saem; desfazer os devolve.
#[test]
fn trocar_aparencia_tira_padrao_e_reflexo_e_desfazer_devolve() {
    let pasta = Pasta::nova("padrao");
    let acervo = montar_acervo(&pasta.0.join("acervo"));
    let mut c = catalogo();
    let m18 = c
        .materiais
        .iter_mut()
        .find(|x| x.codigo == "MDF-M18")
        .unwrap();
    m18.aparencia = Some(AparenciaMaterial {
        padrao: Some(PadraoMaterial::Madeira {
            cor_clara: [230, 200, 150],
            cor_escura: [120, 80, 40],
            espacamento_mm: 40.0,
            semente: 7,
        }),
        reflexo: Some(0.6),
        ..Default::default()
    });
    let mut s = Sessao::nova();
    let m = s
        .inserir_movel_de_partida(&pedido(), &c)
        .expect("o balcão entra");
    let frentes = chapas_do_material(&s, m, "MDF-M18");
    let material = material_da_chapa(&s, frentes[0]);
    let antes = s.projeto().obter(material).unwrap().aparencia.clone();
    assert!(
        antes
            .as_ref()
            .is_some_and(|a| a.padrao.is_some() && a.reflexo.is_some())
    );

    s.selecionar_chapas(m, &frentes, ModoSelecao::Substituir);
    s.aplicar_acervo_nas_selecionadas(&acervo, "ambientcg/Wood049")
        .unwrap();
    let depois = s
        .projeto()
        .obter(material)
        .unwrap()
        .aparencia
        .clone()
        .unwrap();
    assert!(depois.padrao.is_none(), "o padrão gerado sai");
    assert!(depois.reflexo.is_none(), "o reflexo sai");

    assert!(s.desfazer().is_some());
    assert_eq!(s.projeto().obter(material).unwrap().aparencia, antes);
}

/// Achado 2, defesa na abertura: uma imagem png que nenhum material cita não vira aviso de decoração
/// ilegível e fica na tabela (não é apagada ao abrir).
#[test]
fn imagem_sem_citacao_nao_vira_aviso_ao_abrir() {
    let mut projeto = Projeto::novo("sobra");
    projeto
        .transacao("Sobra de imagem", |tx| {
            tx.inserir(Recurso {
                hash: "aa".into(),
                extensao: "png".into(),
                nome_original: "ambientcg/Wood049/cor.png".into(),
            });
            Ok::<(), modelo::Erro>(())
        })
        .expect("a sobra entra no projeto");
    let mut recursos = BTreeMap::new();
    recursos.insert("aa.png".to_string(), png(7));

    let (s, avisos) = Sessao::de_arquivo(projeto, &recursos);
    assert!(avisos.is_empty(), "{avisos:?}");
    assert_eq!(s.projeto().recursos().len(), 1, "a imagem fica na tabela");
}

// ---------------------------------------------------------------- AC4: piso e forro do acervo

/// Monta um acervo de teste com categorias variadas para validar a elegibilidade de piso e forro:
/// `piso`, `pedra`, `madeira`, `parede` e `metal`.
fn montar_acervo_revestimentos(pasta: &Path) -> Acervos {
    fs::create_dir_all(pasta.join("materiais")).unwrap();
    fs::create_dir_all(pasta.join("LICENCAS")).unwrap();
    fs::write(
        pasta.join("LICENCAS/CC0-1.0.txt"),
        include_bytes!("../../../acervo/LICENCAS/CC0-1.0.txt"),
    )
    .unwrap();
    fs::write(
        pasta.join("LICENCAS/Apache-2.0.txt"),
        include_bytes!("../../../acervo/LICENCAS/Apache-2.0.txt"),
    )
    .unwrap();

    let especificacoes = [
        (
            "ambientcg/Tiles001",
            "Porcelanato de teste",
            "piso",
            11u8,
            12u8,
            13u8,
        ),
        (
            "ambientcg/Stone002",
            "Mármore de teste",
            "pedra",
            21u8,
            22u8,
            23u8,
        ),
        (
            "ambientcg/Wood050",
            "Carvalho de piso",
            "madeira",
            31u8,
            32u8,
            33u8,
        ),
        (
            "ambientcg/Plaster001",
            "Gesso de parede",
            "parede",
            41u8,
            42u8,
            43u8,
        ),
        (
            "ambientcg/Metal001",
            "Aço escovado",
            "metal",
            51u8,
            52u8,
            53u8,
        ),
    ];
    let mut itens = Vec::new();
    for (id, nome, categoria, c, r, g) in especificacoes {
        let slug = id.split('/').nth(1).unwrap();
        let mut arquivos = Vec::new();
        for (papel, valor) in [("cor", c), ("relevo", r), ("rugosidade", g)] {
            let caminho = format!("materiais/{slug}_{papel}.png");
            let bytes = png(valor);
            fs::write(pasta.join(&caminho), &bytes).unwrap();
            arquivos.push(json!({
                "caminho": caminho,
                "papel": papel,
                "sha256": sha256_hex(&bytes),
                "bytes": bytes.len(),
            }));
        }
        itens.push(json!({
            "id": id,
            "revisao": 1,
            "nome": nome,
            "categoria": categoria,
            "fonte": "ambientCG",
            "url": format!("https://ambientcg.com/view?id={slug}"),
            "autor": "ambientCG",
            "licenca": "CC0-1.0",
            "obtido_em": "2026-12-12",
            "arquivos": arquivos,
            "tamanho_mm": [600.0, 600.0],
            "alterado": "sem alteração"
        }));
    }
    let manifesto = json!({
        "formato": 1,
        "versao": "acervo-v1",
        "itens": itens,
    });
    fs::write(
        pasta.join("acervo.json"),
        serde_json::to_vec_pretty(&manifesto).unwrap(),
    )
    .unwrap();
    Acervos::abrir_um(pasta).expect("acervo de revestimentos abre")
}

/// Recursos da sessão no formato entregue ao pacote `arquivo` (`<hash>.<ext>` -> bytes),
/// combinando malhas/decorações e imagens dos materiais do acervo.
fn recursos_para_arquivo(s: &Sessao) -> BTreeMap<String, Vec<u8>> {
    let mut mapa: BTreeMap<String, Vec<u8>> = s
        .arquivos_dos_recursos()
        .iter()
        .map(|(hash, a)| {
            (
                format!("{hash}.{}", a.extensao_no_arquivo()),
                a.conteudo_no_arquivo().into_owned(),
            )
        })
        .collect();
    for (id, bytes) in s.imagens_dos_materiais() {
        if let Some(recurso) = s.projeto().obter(*id) {
            mapa.insert(
                format!("{}.{}", recurso.hash, recurso.extensao),
                bytes.to_vec(),
            );
        }
    }
    mapa
}

#[test]
fn elegibilidade_revestimento_filtra_categorias_de_piso_e_forro() {
    use acervo::Categoria;
    use editor::ElegibilidadeRevestimento;

    let piso = ElegibilidadeRevestimento::da_categoria(Categoria::Piso);
    assert!(piso.piso && !piso.forro && piso.algum());

    let pedra = ElegibilidadeRevestimento::da_categoria(Categoria::Pedra);
    assert!(pedra.piso && pedra.forro && pedra.algum());

    let madeira = ElegibilidadeRevestimento::da_categoria(Categoria::Madeira);
    assert!(madeira.piso && !madeira.forro && madeira.algum());

    let parede = ElegibilidadeRevestimento::da_categoria(Categoria::Parede);
    assert!(!parede.piso && parede.forro && parede.algum());

    for incompativel in [
        Categoria::Metal,
        Categoria::Vidro,
        Categoria::Tecido,
        Categoria::Plastico,
        Categoria::Ceu,
        Categoria::Objeto,
        Categoria::Valores,
    ] {
        let e = ElegibilidadeRevestimento::da_categoria(incompativel);
        assert!(!e.piso && !e.forro && !e.algum(), "{incompativel:?}");
    }
}

#[test]
fn aplicar_no_piso_e_forro_selecionados_respeita_categorias_e_gera_um_passo_cada() {
    let pasta = Pasta::nova("ac4-selecionado");
    let acervo = montar_acervo_revestimentos(&pasta.0.join("acervo"));
    let (projeto, comodo) = projeto_com_comodo();
    let mut s = Sessao::com_projeto(projeto);

    let comodos = s.comodos_para_revestimento();
    assert_eq!(comodos.len(), 1);
    assert_eq!(comodos[0].comodo, comodo);
    assert_eq!(comodos[0].nome, "Cozinha");
    assert_eq!((comodos[0].pisos, comodos[0].forros), (1, 1));

    // Sem cômodo selecionado, ambos recusam sem alterar nada.
    assert!(s.comodo_selecionado().is_none());
    assert!(matches!(
        s.aplicar_acervo_no_piso_selecionado(&acervo, "ambientcg/Tiles001"),
        Err(ErroEdicao::DaPeca(_))
    ));
    assert!(matches!(
        s.aplicar_acervo_no_forro_selecionado(&acervo, "ambientcg/Plaster001"),
        Err(ErroEdicao::DaPeca(_))
    ));

    // Seleciona o cômodo e testa categorias incompatíveis.
    s.selecionar_comodo(Some(comodo));
    assert_eq!(s.comodo_selecionado(), Some(comodo));
    for incompativel_piso in ["ambientcg/Plaster001", "ambientcg/Metal001"] {
        assert!(matches!(
            s.aplicar_acervo_no_piso_selecionado(&acervo, incompativel_piso),
            Err(ErroEdicao::Acervo(_))
        ));
    }
    for incompativel_forro in [
        "ambientcg/Tiles001",
        "ambientcg/Wood050",
        "ambientcg/Metal001",
    ] {
        assert!(matches!(
            s.aplicar_acervo_no_forro_selecionado(&acervo, incompativel_forro),
            Err(ErroEdicao::Acervo(_))
        ));
    }
    assert!(
        s.desfazer().is_none(),
        "recusas não criam passo de desfazer"
    );

    let piso_id = s.projeto().pisos().iter().next().map(|(id, _)| id).unwrap();
    let forro_id = s
        .projeto()
        .forros()
        .iter()
        .next()
        .map(|(id, _)| id)
        .unwrap();

    // Passo 1: aplicar piso (categoria `piso`).
    assert_eq!(
        s.aplicar_acervo_no_piso_selecionado(&acervo, "ambientcg/Tiles001")
            .expect("piso aceito"),
        1
    );
    let mat_piso = s.projeto().obter(piso_id).unwrap().material.unwrap();
    assert_eq!(
        s.projeto().obter(mat_piso).unwrap().codigo,
        "acervo:ambientcg/Tiles001"
    );

    // Passo 2: aplicar forro (categoria `parede`).
    assert_eq!(
        s.aplicar_acervo_no_forro_selecionado(&acervo, "ambientcg/Plaster001")
            .expect("forro aceito"),
        1
    );
    let mat_forro = s.projeto().obter(forro_id).unwrap().material.unwrap();
    assert_eq!(
        s.projeto().obter(mat_forro).unwrap().codigo,
        "acervo:ambientcg/Plaster001"
    );

    // Desfazer 1: restaura só o forro (piso permanece).
    assert!(s.desfazer().is_some());
    assert_eq!(s.projeto().obter(forro_id).unwrap().material, None);
    assert_eq!(s.projeto().obter(piso_id).unwrap().material, Some(mat_piso));

    // Desfazer 2: restaura o piso e remove os recursos.
    assert!(s.desfazer().is_some());
    assert_eq!(s.projeto().obter(piso_id).unwrap().material, None);
    assert!(s.projeto().recursos().is_empty());
    assert!(s.desfazer().is_none(), "exatamente 1 passo por aplicação");
    s.projeto().validar().expect("o projeto confere");
}

#[test]
fn reabrir_projeto_com_piso_e_forro_sem_pasta_do_acervo_mantem_materiais_e_mapas() {
    let pasta = Pasta::nova("ac4-autossuficiente");
    let raiz_acervo = pasta.0.join("acervo");
    let acervo = montar_acervo_revestimentos(&raiz_acervo);
    let (projeto, comodo) = projeto_com_comodo();
    let mut s = Sessao::com_projeto(projeto);
    s.selecionar_comodo(Some(comodo));

    s.aplicar_acervo_no_piso_selecionado(&acervo, "ambientcg/Wood050")
        .expect("madeira no piso");
    s.aplicar_acervo_no_forro_selecionado(&acervo, "ambientcg/Stone002")
        .expect("pedra no forro");

    let piso_id = s.projeto().pisos().iter().next().map(|(id, _)| id).unwrap();
    let forro_id = s
        .projeto()
        .forros()
        .iter()
        .next()
        .map(|(id, _)| id)
        .unwrap();
    let mat_piso_antes = s.projeto().obter(piso_id).unwrap().material.unwrap();
    let mat_forro_antes = s.projeto().obter(forro_id).unwrap().material.unwrap();

    // Captura o projeto e os bytes de recursos (o que vai para o `.axarq`) e apaga o acervo.
    let projeto_salvo = s.projeto().clone();
    let recursos_salvos = recursos_para_arquivo(&s);
    assert_eq!(
        recursos_salvos.len(),
        6,
        "cor + relevo + rugosidade de cada um dos 2 materiais"
    );
    drop(acervo);
    fs::remove_dir_all(&raiz_acervo).expect("remove a pasta do acervo");
    assert!(!raiz_acervo.exists());

    // Reabre sem a pasta do acervo: tudo intacto e sem avisos.
    let (s2, avisos) = Sessao::de_arquivo(projeto_salvo, &recursos_salvos);
    assert!(avisos.is_empty(), "{avisos:?}");
    s2.projeto().validar().expect("projeto reaberto confere");

    let mat_piso_depois = s2.projeto().obter(piso_id).unwrap().material.unwrap();
    let mat_forro_depois = s2.projeto().obter(forro_id).unwrap().material.unwrap();
    assert_eq!(mat_piso_depois, mat_piso_antes);
    assert_eq!(mat_forro_depois, mat_forro_antes);

    for mat_id in [mat_piso_depois, mat_forro_depois] {
        let mat = s2.projeto().obter(mat_id).unwrap();
        assert!(mat.textura.is_some(), "textura preservada");
        let mapas = mat
            .aparencia
            .as_ref()
            .and_then(|a| a.mapas.as_ref())
            .expect("mapas preservados");
        assert!(mapas.relevo.is_some());
        assert!(mapas.rugosidade.is_some());
    }
    assert_eq!(recursos_para_arquivo(&s2), recursos_salvos);
}

// ---------------------------------------------------------------- AC6: parede (por face) e bancada

/// Monta um projeto mínimo com um ambiente e uma parede (sem material nas faces).
fn projeto_com_parede() -> (Projeto, Id<modelo::Parede>) {
    let mut p = Projeto::novo("parede");
    let (parede, _) = p
        .transacao("parede de teste", |tx| {
            let ambiente = tx.inserir(modelo::Ambiente {
                codigo: 1,
                nome: "Cozinha".into(),
                pe_direito: 2700.0,
                ordem: 1,
                nivel: None,
                etiquetas: vec![],
            });
            let parede = tx.inserir(modelo::Parede {
                ambiente,
                nivel: None,
                inicio: PontoPlanta { x: 0.0, y: 0.0 },
                fim: PontoPlanta { x: 3000.0, y: 0.0 },
                espessura: 150.0,
                altura: 2700.0,
                lado_referencia: modelo::LadoReferencia::Esquerdo,
                fase: Fase::Existente,
                etiquetas: vec![],
                material_face_esquerda: None,
                material_face_direita: None,
            });
            Ok(parede)
        })
        .expect("aceito");
    (p, parede)
}

/// Coleta os arquivos de recursos de imagem da sessão como seriam gravados dentro do `.axarq`.
fn recursos_gravados_da_sessao(s: &Sessao) -> BTreeMap<String, Vec<u8>> {
    let mut saida = BTreeMap::new();
    for (id, rec) in s.projeto().recursos().iter() {
        if let Some(bytes) = s.imagens_dos_materiais().get(&id) {
            saida.insert(format!("{}.{}", rec.hash, rec.extensao), bytes.to_vec());
        }
    }
    saida
}

#[test]
fn parede_recebe_material_por_face_desfaz_em_um_passo_e_reabre_sem_acervo() {
    let pasta = Pasta::nova("parede-faces");
    let acervo = montar_acervo(&pasta.0.join("acervo"));
    let (projeto, parede) = projeto_com_parede();
    let mut s = Sessao::com_projeto(projeto);
    let recursos_antes = hashes(&s);

    // Aplica madeira na face esquerda e pedra na face direita — cada uma em 1 passo de desfazer.
    s.aplicar_acervo_na_parede(
        &acervo,
        parede,
        modelo::FaceParede::Esquerda,
        "ambientcg/Wood049",
    )
    .expect("face esquerda");
    let mat_esq = s
        .projeto()
        .obter(parede)
        .unwrap()
        .material_face_esquerda
        .expect("material na face esquerda");
    assert_eq!(
        s.projeto().obter(mat_esq).unwrap().codigo,
        "acervo:ambientcg/Wood049"
    );
    assert_eq!(
        s.projeto().obter(parede).unwrap().material_face_direita,
        None
    );
    assert_eq!(hashes(&s).len(), recursos_antes.len() + 3);

    s.aplicar_acervo_na_parede(
        &acervo,
        parede,
        modelo::FaceParede::Direita,
        "ambientcg/Stone001",
    )
    .expect("face direita");
    let mat_dir = s
        .projeto()
        .obter(parede)
        .unwrap()
        .material_face_direita
        .expect("material na face direita");
    assert_ne!(mat_esq, mat_dir);
    assert_eq!(
        s.projeto().obter(mat_dir).unwrap().codigo,
        "acervo:ambientcg/Stone001"
    );
    assert_eq!(
        s.projeto().obter(parede).unwrap().material_face_esquerda,
        Some(mat_esq)
    );
    assert_eq!(hashes(&s).len(), recursos_antes.len() + 6);
    s.projeto().validar().expect("o projeto confere");

    // Desfazer 1 passo limpa só a face direita e seus 3 recursos; a face esquerda continua.
    let passo_dir = s.desfazer().expect("desfaz face direita");
    assert!(passo_dir.contains("parede"), "{passo_dir}");
    assert_eq!(
        s.projeto().obter(parede).unwrap().material_face_direita,
        None
    );
    assert_eq!(
        s.projeto().obter(parede).unwrap().material_face_esquerda,
        Some(mat_esq)
    );
    assert_eq!(hashes(&s).len(), recursos_antes.len() + 3);

    // Desfazer outro passo volta ao estado inicial sem recursos órfãos.
    let passo_esq = s.desfazer().expect("desfaz face esquerda");
    assert!(passo_esq.contains("parede"), "{passo_esq}");
    assert_eq!(
        s.projeto().obter(parede).unwrap().material_face_esquerda,
        None
    );
    assert_eq!(hashes(&s), recursos_antes, "sem recursos órfãos");

    // Reaplica ambas as faces, salva e reabre SEM o acervo instalado.
    s.aplicar_acervo_na_parede(
        &acervo,
        parede,
        modelo::FaceParede::Esquerda,
        "ambientcg/Wood049",
    )
    .unwrap();
    s.aplicar_acervo_na_parede(
        &acervo,
        parede,
        modelo::FaceParede::Direita,
        "ambientcg/Stone001",
    )
    .unwrap();
    let mat_esq2 = s
        .projeto()
        .obter(parede)
        .unwrap()
        .material_face_esquerda
        .unwrap();
    let mat_dir2 = s
        .projeto()
        .obter(parede)
        .unwrap()
        .material_face_direita
        .unwrap();
    let json_salvo = serde_json::to_string(s.projeto()).unwrap();
    let recursos_salvos = recursos_gravados_da_sessao(&s);
    assert_eq!(recursos_salvos.len(), 6);
    drop(acervo);
    drop(pasta);

    let projeto_reaberto: Projeto = serde_json::from_str(&json_salvo).unwrap();
    let (mut reaberta, avisos) = Sessao::de_arquivo(projeto_reaberto, &recursos_salvos);
    assert!(avisos.is_empty(), "{avisos:?}");
    let pa = reaberta.projeto().obter(parede).unwrap();
    assert_eq!(pa.material_face_esquerda, Some(mat_esq2));
    assert_eq!(pa.material_face_direita, Some(mat_dir2));
    assert_eq!(reaberta.imagens_dos_materiais().len(), 6);
    reaberta.projeto().validar().expect("reaberto sem acervo");

    // Limpar material de uma face também funciona em 1 passo de desfazer.
    reaberta
        .limpar_material_da_parede(parede, modelo::FaceParede::Direita)
        .unwrap();
    assert_eq!(
        reaberta
            .projeto()
            .obter(parede)
            .unwrap()
            .material_face_direita,
        None
    );
    assert_eq!(
        reaberta
            .projeto()
            .obter(parede)
            .unwrap()
            .material_face_esquerda,
        Some(mat_esq2)
    );
    assert!(reaberta.desfazer().is_some());
    assert_eq!(
        reaberta
            .projeto()
            .obter(parede)
            .unwrap()
            .material_face_direita,
        Some(mat_dir2)
    );
}

#[test]
fn bancada_recebe_material_do_acervo_desfaz_em_um_passo_e_reabre_sem_acervo() {
    let pasta = Pasta::nova("bancada");
    let acervo = montar_acervo(&pasta.0.join("acervo"));
    let mut s = Sessao::nova();
    let movel = s
        .inserir_movel_de_partida(&pedido(), &catalogo())
        .expect("o balcão entra");
    let recursos_antes = hashes(&s);

    s.aplicar_acervo_na_bancada(&acervo, movel, "ambientcg/Stone001")
        .expect("aplica pedra na bancada");
    let bc = s
        .projeto()
        .obter(movel)
        .unwrap()
        .bancada
        .as_ref()
        .expect("bancada criada");
    let mat_pedra = bc.material;
    assert_eq!(
        s.projeto().obter(mat_pedra).unwrap().codigo,
        "acervo:ambientcg/Stone001"
    );
    assert_eq!(bc.espessura_mm, modelo::ESPESSURA_BANCADA_PADRAO_MM);
    assert_eq!(hashes(&s).len(), recursos_antes.len() + 3);
    s.projeto().validar().expect("o projeto confere");

    // 1 único passo de desfazer remove a bancada e os 3 recursos copiados.
    let passo = s.desfazer().expect("desfaz bancada");
    assert!(passo.contains("bancada"), "{passo}");
    assert!(s.projeto().obter(movel).unwrap().bancada.is_none());
    assert_eq!(hashes(&s), recursos_antes, "sem recursos órfãos");

    // Reaplica, salva e reabre SEM o acervo instalado.
    s.aplicar_acervo_na_bancada(&acervo, movel, "ambientcg/Stone001")
        .unwrap();
    let mat_pedra2 = s
        .projeto()
        .obter(movel)
        .unwrap()
        .bancada
        .as_ref()
        .unwrap()
        .material;
    let json_salvo = serde_json::to_string(s.projeto()).unwrap();
    let recursos_salvos = recursos_gravados_da_sessao(&s);
    assert_eq!(recursos_salvos.len(), 3);
    drop(acervo);
    drop(pasta);

    let projeto_reaberto: Projeto = serde_json::from_str(&json_salvo).unwrap();
    let (mut reaberta, avisos) = Sessao::de_arquivo(projeto_reaberto, &recursos_salvos);
    assert!(avisos.is_empty(), "{avisos:?}");
    let bc2 = reaberta
        .projeto()
        .obter(movel)
        .unwrap()
        .bancada
        .as_ref()
        .expect("bancada preservada");
    assert_eq!(bc2.material, mat_pedra2);
    assert_eq!(reaberta.imagens_dos_materiais().len(), 3);
    reaberta.projeto().validar().expect("reaberto sem acervo");

    // Limpar bancada funciona em 1 passo de desfazer.
    reaberta.limpar_material_da_bancada(movel).unwrap();
    assert!(reaberta.projeto().obter(movel).unwrap().bancada.is_none());
    assert!(reaberta.desfazer().is_some());
    assert_eq!(
        reaberta
            .projeto()
            .obter(movel)
            .unwrap()
            .bancada
            .as_ref()
            .map(|b| b.material),
        Some(mat_pedra2)
    );
}

#[test]
fn parede_nova_sem_material_e_selecionavel_no_3d_e_recebe_primeiro_material() {
    let pasta = Pasta::nova("parede-selecao-3d");
    let acervo = montar_acervo(&pasta.0.join("acervo"));
    let (projeto, parede) = projeto_com_parede();
    assert_eq!(projeto.obter(parede).unwrap().material_face_esquerda, None);
    assert_eq!(projeto.obter(parede).unwrap().material_face_direita, None);

    let mut s = Sessao::com_projeto(projeto);
    assert_eq!(s.parede_selecionada(), None);

    // Parede recém-criada (ambas as faces None) aparece na cena 3D e pode ser clicada.
    let id_3d = s
        .cena()
        .objetos
        .iter()
        .find(|o| o.referencia == vista3d::ReferenciaObjeto::Parede { parede })
        .expect("parede sem material deve estar selecionável na cena 3D")
        .id;

    s.clicar(id_3d, editor::Modificadores::default());
    assert!(s.selecao().contem(editor::Item::Parede(parede)));
    assert_eq!(s.parede_selecionada(), Some(parede));

    // Com a parede selecionada, aplica o primeiro revestimento pelo fluxo normal do Acervo.
    let selecionada = s.parede_selecionada().expect("parede selecionada");
    s.aplicar_acervo_na_parede(
        &acervo,
        selecionada,
        modelo::FaceParede::Esquerda,
        "ambientcg/Wood049",
    )
    .expect("primeiro material aplicado na parede nova");

    let pa = s.projeto().obter(parede).unwrap();
    let mat = pa
        .material_face_esquerda
        .expect("material na face esquerda");
    assert_eq!(
        s.projeto().obter(mat).unwrap().codigo,
        "acervo:ambientcg/Wood049"
    );
    assert_eq!(pa.material_face_direita, None);
    assert!(s.ids_destacados().contains(&id_3d));
}
