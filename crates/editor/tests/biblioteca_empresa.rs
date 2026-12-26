//! A biblioteca da empresa do lado do editor (PR 9): o que sai do projeto (exame, quarentena, medida da
//! malha) e o que volta (inserção que roda o exame de novo e vira um passo de desfazer).

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use acervo::{Apoio, Subcategoria};
use editor::Sessao;
use editor::biblioteca_empresa::{DadosDoObjetoGuardado, ErroDeGuardar, medida_do_glb};
use importador::recursos::SemRecursos;
use modelo::{
    Ambiente, Etiqueta, Id, ObjetoMalha, ParteDaMalha, Projeto, Quarentena, Recurso, Transformacao,
};
use serde_json::json;
use vista3d::ReferenciaObjeto;

static CONTADOR: AtomicU64 = AtomicU64::new(0);

struct Pasta(PathBuf);

impl Pasta {
    fn nova(nome: &str) -> Pasta {
        let n = CONTADOR.fetch_add(1, Ordering::SeqCst);
        let caminho = std::env::temp_dir().join(format!(
            "editor-biblioteca-{nome}-{}-{n}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&caminho);
        // A pasta da biblioteca existe antes de guardar (o app cria a padrão; a escolhida tem de existir).
        fs::create_dir_all(&caminho).expect("criar a pasta de teste");
        Pasta(caminho)
    }

    fn caminho(&self) -> &Path {
        &self.0
    }
}

impl Drop for Pasta {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

/// Um `.glb` mínimo e válido: uma caixa de `c` × `l` × `e` **metros**, com canto na origem.
fn glb_caixa(c: f64, l: f64, e: f64) -> Vec<u8> {
    let posicoes = [
        [0.0, 0.0, 0.0],
        [c, 0.0, 0.0],
        [c, l, 0.0],
        [0.0, l, 0.0],
        [0.0, 0.0, e],
        [c, 0.0, e],
        [c, l, e],
        [0.0, l, e],
    ];
    let indices: [u16; 36] = [
        0, 2, 1, 0, 3, 2, 4, 5, 6, 4, 6, 7, 0, 1, 5, 0, 5, 4, 3, 7, 6, 3, 6, 2, 0, 4, 7, 0, 7, 3,
        1, 2, 6, 1, 6, 5,
    ];
    let mut bin = Vec::new();
    for p in posicoes {
        for v in p {
            bin.extend((v as f32).to_le_bytes());
        }
    }
    for i in indices {
        bin.extend(i.to_le_bytes());
    }
    let raiz = json!({
        "asset": {"version": "2.0"},
        "scene": 0,
        "scenes": [{"nodes": [0]}],
        "nodes": [{"mesh": 0}],
        "meshes": [{"primitives": [{"attributes": {"POSITION": 0}, "indices": 1}]}],
        "accessors": [
            {"bufferView": 0, "componentType": 5126, "count": 8, "type": "VEC3",
             "min": [0.0, 0.0, 0.0], "max": [c, l, e]},
            {"bufferView": 1, "componentType": 5123, "count": 36, "type": "SCALAR"}
        ],
        "bufferViews": [
            {"buffer": 0, "byteOffset": 0, "byteLength": 96},
            {"buffer": 0, "byteOffset": 96, "byteLength": 72}
        ],
        "buffers": [{"byteLength": 168}]
    });
    let mut texto = serde_json::to_vec(&raiz).unwrap();
    while !texto.len().is_multiple_of(4) {
        texto.push(b' ');
    }
    let mut blocos = Vec::new();
    blocos.extend((texto.len() as u32).to_le_bytes());
    blocos.extend(0x4E4F_534Au32.to_le_bytes());
    blocos.extend(&texto);
    blocos.extend((bin.len() as u32).to_le_bytes());
    blocos.extend(0x004E_4942u32.to_le_bytes());
    blocos.extend(&bin);
    let mut arquivo = Vec::new();
    arquivo.extend(b"glTF");
    arquivo.extend(2u32.to_le_bytes());
    arquivo.extend(((12 + blocos.len()) as u32).to_le_bytes());
    arquivo.extend(blocos);
    arquivo
}

fn dados(nome: &str) -> DadosDoObjetoGuardado {
    DadosDoObjetoGuardado {
        nome: nome.to_owned(),
        subcategoria: Subcategoria::Cadeira,
        apoio: Apoio::Chao,
        fonte: Some("Modelo próprio".to_owned()),
        licenca: None,
    }
}

/// A caixa (mm) da decoração inserida com esse id na cena.
fn medida_na_cena(s: &mut Sessao, malha: Id<ObjetoMalha>) -> [f64; 3] {
    let cena = s.cena();
    let o = cena
        .objetos
        .iter()
        .find(|o| o.referencia == ReferenciaObjeto::Decoracao { malha })
        .expect("decoração na cena");
    [
        o.caixa.max[0] - o.caixa.min[0],
        o.caixa.max[1] - o.caixa.min[1],
        o.caixa.max[2] - o.caixa.min[2],
    ]
}

fn perto(a: [f64; 3], b: [f64; 3]) -> bool {
    a.iter().zip(b).all(|(x, y)| (x - y).abs() < 1.0)
}

/// Projeto com um objeto **em quarentena** (o bloco inteiro, ou só uma parte).
fn sessao_com_objeto_em_quarentena(bloco_inteiro: bool) -> (Sessao, Id<ObjetoMalha>) {
    let mut projeto = Projeto::novo("Quarentena");
    let mut id = Id::novo();
    projeto
        .transacao("m", |tx| {
            let amb = tx.inserir(Ambiente {
                nome: "A".into(),
                pe_direito: 2600.0,
                ordem: 1,
                etiquetas: vec![],
                nivel: None,
                codigo: 0,
            });
            let _e = tx.inserir(Etiqueta {
                nome: "D".into(),
                visivel: true,
                cor: [1, 1, 1],
            });
            let rec = tx.inserir(Recurso {
                hash: "a".repeat(64),
                extensao: "glb".into(),
                nome_original: "b.glb".into(),
            });
            id = tx.inserir(ObjetoMalha {
                parametrico: None,
                credito: None,
                ambiente: amb,
                recurso: rec,
                nome: "Bloco".into(),
                posicao: Transformacao::translacao(500.0, 200.0, 0.0),
                dicas: None,
                etiquetas: vec![],
                partes_ocultas: vec![],
                mm_por_unidade: None,
                impressoes_das_partes: vec![],
                quarentena: bloco_inteiro.then(|| Quarentena {
                    codigos: vec!["B01".into()],
                }),
                partes_em_quarentena: if bloco_inteiro {
                    vec![]
                } else {
                    vec![ParteDaMalha { no: 0, corpo: None }]
                },
                impressoes_das_partes_em_quarentena: vec![],
                liberado_pela_pessoa: false,
                recurso_original: None,
                arquivo_original: None,
                laudo: None,
            });
            Ok(())
        })
        .unwrap();
    (Sessao::com_projeto(projeto), id)
}

// ------------------------------------------------------------------ medida

#[test]
fn a_medida_sai_da_malha_em_milimetros() {
    // glTF é Y para cima: a caixa de 1,0 (X) × 0,5 (Y) × 0,4 (Z) vira 1000 × 400 (profundidade, Z) × 500
    // (altura, Y) no programa, que é Z para cima.
    let m = medida_do_glb(&glb_caixa(1.0, 0.5, 0.4)).unwrap();
    assert!(perto(
        [m.largura, m.profundidade, m.altura],
        [1000.0, 400.0, 500.0]
    ));
}

#[test]
fn glb_ilegivel_nao_tem_medida() {
    assert!(medida_do_glb(b"isto nao e um glb").is_err());
}

// ------------------------------------------------------------------ guardar

#[test]
fn objeto_importado_vai_para_a_biblioteca_com_a_medida_da_malha() {
    let pasta = Pasta::nova("guardar");
    let mut s = Sessao::nova();
    let id = s
        .importar_decoracao(&glb_caixa(1.2, 0.6, 0.8), "cadeira.glb", &SemRecursos)
        .unwrap();

    let item = s
        .guardar_objeto_na_biblioteca(id, pasta.caminho(), &dados("Cadeira de jantar"))
        .unwrap();
    assert_eq!(item.nome, "Cadeira de jantar");
    assert!(perto(
        [
            item.medida_mm.largura,
            item.medida_mm.profundidade,
            item.medida_mm.altura
        ],
        [1200.0, 800.0, 600.0]
    ));
    let lido = biblioteca::ler(pasta.caminho()).unwrap();
    assert_eq!(lido.itens.len(), 1);
    assert!(lido.problemas.is_empty());
}

#[test]
fn objeto_em_quarentena_nao_vai_para_a_biblioteca() {
    let pasta = Pasta::nova("quarentena");
    let (s, id) = sessao_com_objeto_em_quarentena(true);
    let erro = s
        .guardar_objeto_na_biblioteca(id, pasta.caminho(), &dados("Bloco"))
        .unwrap_err();
    assert!(matches!(erro, ErroDeGuardar::Quarentena(_)), "{erro:?}");
    assert!(erro.to_string().contains("quarentena"));
    assert!(
        !pasta.caminho().exists() || biblioteca::ler(pasta.caminho()).unwrap().itens.is_empty()
    );
}

#[test]
fn parte_em_quarentena_tambem_nao_vai_para_a_biblioteca() {
    let pasta = Pasta::nova("parte");
    let (s, id) = sessao_com_objeto_em_quarentena(false);
    let erro = s
        .guardar_objeto_na_biblioteca(id, pasta.caminho(), &dados("Bloco"))
        .unwrap_err();
    assert!(matches!(erro, ErroDeGuardar::Quarentena(_)), "{erro:?}");
    assert!(erro.to_string().contains("parte"));
}

#[test]
fn objeto_que_nao_esta_no_projeto_e_recusado() {
    let pasta = Pasta::nova("ausente");
    let s = Sessao::nova();
    let fantasma: Id<ObjetoMalha> = Id::novo();
    assert_eq!(
        s.guardar_objeto_na_biblioteca(fantasma, pasta.caminho(), &dados("X"))
            .unwrap_err(),
        ErroDeGuardar::ObjetoAusente
    );
}

// ------------------------------------------------------------------ inserir

#[test]
fn guardar_e_inserir_em_outro_projeto_mantem_o_tamanho() {
    let pasta = Pasta::nova("ida-e-volta");
    let mut origem = Sessao::nova();
    let id = origem
        .importar_decoracao(&glb_caixa(1.0, 0.5, 0.4), "cadeira.glb", &SemRecursos)
        .unwrap();
    let item = origem
        .guardar_objeto_na_biblioteca(id, pasta.caminho(), &dados("Cadeira"))
        .unwrap();
    let glb = biblioteca::ler_glb(pasta.caminho(), &item.id).unwrap();

    let mut outro = Sessao::com_projeto(editor::exemplo::projeto_de_exemplo());
    let inserido = outro
        .inserir_objeto_da_biblioteca(&glb, &item.nome, None)
        .unwrap();
    assert!(perto(
        medida_na_cena(&mut outro, inserido),
        [1000.0, 400.0, 500.0]
    ));
    assert!(outro.projeto().obter(inserido).is_some());
}

#[test]
fn inserir_da_biblioteca_vira_um_passo_de_desfazer() {
    let glb = glb_caixa(1.0, 0.5, 0.4);
    let mut s = Sessao::nova();
    let id = s
        .inserir_objeto_da_biblioteca(&glb, "Cadeira", None)
        .unwrap();
    assert!(s.projeto().obter(id).is_some());
    s.desfazer().expect("há um passo para desfazer");
    assert!(s.projeto().obter(id).is_none());
}

#[test]
fn glb_que_nao_passa_no_exame_nao_entra_e_o_projeto_nao_muda() {
    let mut s = Sessao::nova();
    assert!(
        s.inserir_objeto_da_biblioteca(b"nao e glb", "Lixo", None)
            .is_err()
    );
    assert!(
        s.mensagem().contains("Não foi possível inserir"),
        "{}",
        s.mensagem()
    );
}

// ------------------------------------------------------------------ preparar e executar (PR 9, tela)

#[test]
fn pedido_de_guardar_e_mandavel_para_outra_thread() {
    fn enviavel<T: Send>() {}
    enviavel::<editor::biblioteca_empresa::PedidoDeGuardar>();
}

#[test]
fn miniatura_vai_junto_quando_o_executar_recebe_uma() {
    let pasta = Pasta::nova("miniatura");
    let mut s = Sessao::nova();
    let id = s
        .importar_decoracao(&glb_caixa(1.0, 0.5, 0.4), "caixa.glb", &SemRecursos)
        .unwrap();
    let com = s
        .preparar_guardar_objeto(id, &dados("Com miniatura"))
        .unwrap()
        .executar(pasta.caminho(), |glb| {
            assert!(!glb.is_empty(), "a miniatura recebe o GLB");
            Some(b"\xFF\xD8\xFF miniatura".to_vec())
        })
        .unwrap();
    let sem = s
        .preparar_guardar_objeto(id, &dados("Sem miniatura"))
        .unwrap()
        .executar(pasta.caminho(), |_| None)
        .unwrap();
    let lido = biblioteca::ler(pasta.caminho()).unwrap();
    let tem = |id: &str| {
        lido.itens
            .iter()
            .find(|i| i.item.id == id)
            .expect("item lido")
            .tem_miniatura
    };
    assert!(tem(&com.id));
    assert!(!tem(&sem.id));
}

#[test]
fn pedido_preparado_nao_depende_do_projeto_depois() {
    // Preparado o pedido, o objeto sai do projeto (desfazer a inserção): a gravação segue com o que o pedido
    // levou, porque ele não guarda referência ao projeto.
    let pasta = Pasta::nova("pedido-solto");
    let mut s = Sessao::nova();
    let id = s
        .importar_decoracao(&glb_caixa(1.0, 0.5, 0.4), "caixa.glb", &SemRecursos)
        .unwrap();
    let pedido = s.preparar_guardar_objeto(id, &dados("Solta")).unwrap();
    s.desfazer().expect("há um passo para desfazer");
    assert!(s.projeto().obter(id).is_none());
    let item = pedido.executar(pasta.caminho(), |_| None).unwrap();
    assert_eq!(item.nome, "Solta");
    assert_eq!(biblioteca::ler(pasta.caminho()).unwrap().itens.len(), 1);
}

#[test]
fn pode_guardar_recusa_quarentena_sem_copiar_nada() {
    let (s, id) = sessao_com_objeto_em_quarentena(true);
    assert!(matches!(
        s.pode_guardar_objeto(id),
        Err(ErroDeGuardar::Quarentena(_))
    ));
    let s2 = Sessao::nova();
    assert!(matches!(
        s2.pode_guardar_objeto(Id::novo()),
        Err(ErroDeGuardar::ObjetoAusente)
    ));
}

#[test]
fn eletro_com_receita_volta_editavel_da_biblioteca() {
    let pasta = Pasta::nova("receita");
    let mut origem = Sessao::nova();
    let fogao = objetos::padrao(&modelo::TipoParametrico::Fogao { bocas: 4 });
    let id = origem.inserir_objeto_parametrico(fogao, None).unwrap();
    let item = origem
        .guardar_objeto_na_biblioteca(id, pasta.caminho(), &dados("Fogão da empresa"))
        .unwrap();
    assert!(item.receita.is_some(), "a receita vai junto");
    let glb = biblioteca::ler_glb(pasta.caminho(), &item.id).unwrap();

    let mut outro = Sessao::com_projeto(editor::exemplo::projeto_de_exemplo());
    let novo = outro.inserir_item_da_biblioteca(&item, &glb, None).unwrap();
    assert_eq!(outro.objeto_parametrico(novo), Some(fogao));

    // Editável: o caminho de alterar o eletrodoméstico aceita uma receita nova (cinco bocas).
    let cinco = objetos::padrao(&modelo::TipoParametrico::Fogao { bocas: 5 });
    outro.alterar_objeto_parametrico(novo, cinco).unwrap();
    assert_eq!(outro.objeto_parametrico(novo), Some(cinco));
}

#[test]
fn item_sem_receita_valida_entra_como_decoracao_com_o_glb() {
    let pasta = Pasta::nova("receita-ruim");
    let mut origem = Sessao::nova();
    let id = origem
        .importar_decoracao(&glb_caixa(1.0, 0.5, 0.4), "caixa.glb", &SemRecursos)
        .unwrap();
    let item = origem
        .guardar_objeto_na_biblioteca(id, pasta.caminho(), &dados("Caixa"))
        .unwrap();
    let glb = biblioteca::ler_glb(pasta.caminho(), &item.id).unwrap();
    let mut outro = Sessao::com_projeto(editor::exemplo::projeto_de_exemplo());
    let novo = outro.inserir_item_da_biblioteca(&item, &glb, None).unwrap();
    assert_eq!(outro.objeto_parametrico(novo), None);
    assert!(perto(
        medida_na_cena(&mut outro, novo),
        [1000.0, 400.0, 500.0]
    ));
}

// ------------------------------------------------------------------ excluir

#[test]
fn projeto_fica_igual_depois_de_excluir_o_item_da_biblioteca() {
    let pasta = Pasta::nova("excluir-nao-mexe");
    let mut origem = Sessao::nova();
    let id = origem
        .importar_decoracao(&glb_caixa(1.0, 0.5, 0.4), "cadeira.glb", &SemRecursos)
        .unwrap();
    let item = origem
        .guardar_objeto_na_biblioteca(id, pasta.caminho(), &dados("Cadeira"))
        .unwrap();
    let glb = biblioteca::ler_glb(pasta.caminho(), &item.id).unwrap();

    let mut outro = Sessao::com_projeto(editor::exemplo::projeto_de_exemplo());
    outro
        .inserir_objeto_da_biblioteca(&glb, &item.nome, None)
        .unwrap();
    let projeto_antes = outro.projeto().clone();
    let json_antes = serde_json::to_string(outro.projeto()).unwrap();

    biblioteca::excluir(pasta.caminho(), &item.id).unwrap();
    assert!(
        biblioteca::ler_glb(pasta.caminho(), &item.id).is_err(),
        "o item saiu da biblioteca"
    );
    assert!(outro.projeto() == &projeto_antes);
    assert_eq!(serde_json::to_string(outro.projeto()).unwrap(), json_antes);
}

// ------------------------------------------------------------------ PR 9, correções da revisão

/// Um `.glb` com `triangulos` triângulos (uma malha em grade quadrada), de `lado` metros de lado.
fn glb_com_triangulos(triangulos: usize, lado: f64) -> Vec<u8> {
    let quadros = triangulos.div_ceil(2);
    let k = (quadros as f64).sqrt().ceil() as usize;
    let mut bin = Vec::new();
    let vertices = (k + 1) * (k + 1);
    for j in 0..=k {
        for i in 0..=k {
            let x = lado * i as f64 / k as f64;
            let y = lado * j as f64 / k as f64;
            for v in [x as f32, y as f32, 0.0f32] {
                bin.extend(v.to_le_bytes());
            }
        }
    }
    let mut indices: Vec<u32> = Vec::with_capacity(triangulos * 3);
    let mut emitidos = 0usize;
    'grade: for j in 0..k {
        for i in 0..k {
            if emitidos >= triangulos {
                break 'grade;
            }
            let a = (j * (k + 1) + i) as u32;
            let b = a + 1;
            let c = a + (k + 1) as u32;
            let d = c + 1;
            for t in [a, b, d, a, d, c] {
                indices.push(t);
            }
            emitidos += 2;
        }
    }
    let total_indices = indices.len();
    for i in &indices {
        bin.extend(i.to_le_bytes());
    }
    let raiz = json!({
        "asset": {"version": "2.0"},
        "scene": 0,
        "scenes": [{"nodes": [0]}],
        "nodes": [{"mesh": 0}],
        "meshes": [{"primitives": [{"attributes": {"POSITION": 0}, "indices": 1}]}],
        "accessors": [
            {"bufferView": 0, "componentType": 5126, "count": vertices, "type": "VEC3",
             "min": [0.0, 0.0, 0.0], "max": [lado, lado, 0.0]},
            {"bufferView": 1, "componentType": 5125, "count": total_indices, "type": "SCALAR"}
        ],
        "bufferViews": [
            {"buffer": 0, "byteOffset": 0, "byteLength": vertices * 12},
            {"buffer": 0, "byteOffset": vertices * 12, "byteLength": total_indices * 4}
        ],
        "buffers": [{"byteLength": bin.len()}]
    });
    let mut texto = serde_json::to_vec(&raiz).unwrap();
    while !texto.len().is_multiple_of(4) {
        texto.push(b' ');
    }
    while !bin.len().is_multiple_of(4) {
        bin.push(0);
    }
    let mut blocos = Vec::new();
    blocos.extend((texto.len() as u32).to_le_bytes());
    blocos.extend(0x4E4F_534Au32.to_le_bytes());
    blocos.extend(&texto);
    blocos.extend((bin.len() as u32).to_le_bytes());
    blocos.extend(0x004E_4942u32.to_le_bytes());
    blocos.extend(&bin);
    let mut arquivo = Vec::new();
    arquivo.extend(b"glTF");
    arquivo.extend(2u32.to_le_bytes());
    arquivo.extend(((12 + blocos.len()) as u32).to_le_bytes());
    arquivo.extend(blocos);
    arquivo
}

/// Importa como decoração respondendo "Manter" às decisões pendentes (é o que a pessoa faz ao importar um
/// modelo pesado ou muito pequeno), e devolve o objeto.
fn importar_manter(s: &mut Sessao, glb: &[u8]) -> Id<ObjetoMalha> {
    let mut imp = s
        .preparar_importacao(glb, "modelo.glb", &SemRecursos)
        .unwrap();
    for i in 0..imp.decisoes().len() {
        imp.responder_decisao(i, false).unwrap();
    }
    assert_eq!(imp.decisoes_pendentes(), 0);
    s.confirmar_importacao(&imp, editor::importacao::ComoEntra::Decoracao)
        .unwrap()
        .decoracao
        .expect("decoração criada")
}

#[test]
fn objeto_pesado_ou_muito_pequeno_guardado_volta_a_inserir() {
    // B2: 160 mil triângulos (B12), 4 mm (B06, lado menor que 5 mm) e 90 m (B06, lado maior que 50 m). Antes,
    // a biblioteca guardava e recusava a inserção com "Responda à decisão pendente".
    for (rotulo, glb) in [
        ("pesado", glb_com_triangulos(160_000, 1.0)),
        ("pequeno", glb_caixa(0.004, 0.003, 0.002)),
        ("grande", glb_caixa(90.0, 20.0, 3.0)),
    ] {
        let pasta = Pasta::nova(rotulo);
        let mut origem = Sessao::nova();
        let id = importar_manter(&mut origem, &glb);
        let item = origem
            .guardar_objeto_na_biblioteca(id, pasta.caminho(), &dados(rotulo))
            .unwrap_or_else(|e| panic!("{rotulo}: guardar: {e}"));
        let bytes = biblioteca::ler_glb(pasta.caminho(), &item.id).unwrap();

        let mut outro = Sessao::com_projeto(editor::exemplo::projeto_de_exemplo());
        let inserido = outro
            .inserir_item_da_biblioteca(&item, &bytes, None)
            .unwrap_or_else(|e| panic!("{rotulo}: inserir: {e}"));
        assert!(outro.projeto().obter(inserido).is_some(), "{rotulo}");
        assert!(
            !outro.mensagem().contains("pendente"),
            "{}",
            outro.mensagem()
        );
    }
}

#[test]
fn receita_que_nao_bate_entra_o_glb_guardado_como_decoracao_com_aviso() {
    // N9 (e menor 4): a receita trocada (coifa no lugar de fogão) não gera um objeto errado. O GLB guardado entra
    // como decoração, com o nome do item e a medida dele, e a mensagem diz por que a receita não entrou.
    let pasta = Pasta::nova("receita-trocada");
    let mut origem = Sessao::nova();
    let fogao = objetos::padrao(&modelo::TipoParametrico::Fogao { bocas: 4 });
    let id = origem.inserir_objeto_parametrico(fogao, None).unwrap();
    let mut item = origem
        .guardar_objeto_na_biblioteca(id, pasta.caminho(), &dados("Fogão"))
        .unwrap();
    let glb = biblioteca::ler_glb(pasta.caminho(), &item.id).unwrap();
    let coifa = objetos::padrao(&modelo::TipoParametrico::Coifa { ilha: false });
    item.receita = Some(serde_json::to_value(coifa).unwrap());
    let mut outro = Sessao::com_projeto(editor::exemplo::projeto_de_exemplo());
    let novo = outro.inserir_item_da_biblioteca(&item, &glb, None).unwrap();
    assert_eq!(
        outro.objeto_parametrico(novo),
        None,
        "não é o eletro da receita trocada"
    );
    assert_eq!(
        outro.projeto().malhas().obter(novo).map(|m| m.nome.clone()),
        Some("Fogão".to_owned())
    );
    assert!(
        perto(
            medida_na_cena(&mut outro, novo),
            [
                item.medida_mm.largura,
                item.medida_mm.profundidade,
                item.medida_mm.altura
            ]
        ),
        "a decoração ocupa a medida guardada"
    );
    let msg = outro.mensagem();
    assert!(msg.contains("como decoração"), "{msg}");
    // T4: o aviso começa com maiúscula, depois de um ponto, e a frase inteira fica na mensagem (Q2: frase curta).
    assert!(
        msg.contains(". Receita não confere: entrou como decoração."),
        "{msg}"
    );
}

#[test]
fn eletro_da_biblioteca_leva_o_nome_do_item_no_objeto_e_no_desfazer() {
    // I8: "Coifa do cliente Silva" entra com esse nome (não "Coifa de parede"), e o passo de desfazer também.
    let pasta = Pasta::nova("nome-do-item");
    let mut origem = Sessao::nova();
    let coifa = objetos::padrao(&modelo::TipoParametrico::Coifa { ilha: false });
    let id = origem.inserir_objeto_parametrico(coifa, None).unwrap();
    let item = origem
        .guardar_objeto_na_biblioteca(id, pasta.caminho(), &dados("Coifa do cliente Silva"))
        .unwrap();
    let glb = biblioteca::ler_glb(pasta.caminho(), &item.id).unwrap();
    let mut outro = Sessao::com_projeto(editor::exemplo::projeto_de_exemplo());
    let novo = outro.inserir_item_da_biblioteca(&item, &glb, None).unwrap();
    assert_eq!(
        outro.projeto().malhas().obter(novo).map(|m| m.nome.clone()),
        Some("Coifa do cliente Silva".to_owned())
    );
    let passo = outro.desfazer().expect("há um passo para desfazer");
    assert!(passo.contains("Coifa do cliente Silva"), "{passo}");
}

#[test]
fn eletro_da_biblioteca_nao_diz_base_no_piso_quando_esta_na_parede() {
    // Coifa de parede tem a base a 1550 mm: a mensagem não pode dizer "base no piso".
    let pasta = Pasta::nova("mensagem-da-base");
    let mut origem = Sessao::nova();
    let coifa = objetos::padrao(&modelo::TipoParametrico::Coifa { ilha: false });
    let id = origem.inserir_objeto_parametrico(coifa, None).unwrap();
    let item = origem
        .guardar_objeto_na_biblioteca(id, pasta.caminho(), &dados("Coifa do cliente Silva"))
        .unwrap();
    let glb = biblioteca::ler_glb(pasta.caminho(), &item.id).unwrap();
    let mut outro = Sessao::com_projeto(editor::exemplo::projeto_de_exemplo());
    outro.inserir_item_da_biblioteca(&item, &glb, None).unwrap();
    let msg = outro.mensagem();
    assert!(msg.contains("Coifa do cliente Silva"), "{msg}");
    assert!(!msg.contains("base no piso"), "{msg}");
    assert!(msg.contains("base a 1550 mm do piso"), "{msg}");
}

#[test]
fn aviso_da_receita_que_nao_confere_e_curto_e_cabe_na_barra() {
    // Q2: a receita que não confere entra como decoração com um aviso curto. Com o nome do item, a mensagem da
    // inserção (com o aviso) cabe numa linha da barra (820 px, uns 120 caracteres).
    use editor::biblioteca_empresa::{AVISO_RECEITA_NAO_CONFERE, Entrada, entrada_da_biblioteca};
    let pasta = Pasta::nova("aviso-curto");
    let mut origem = Sessao::nova();
    let coifa = objetos::padrao(&modelo::TipoParametrico::Coifa { ilha: false });
    let id = origem.inserir_objeto_parametrico(coifa, None).unwrap();
    let mut item = origem
        .guardar_objeto_na_biblioteca(id, pasta.caminho(), &dados("Coifa do cliente Silva"))
        .unwrap();
    // A medida guardada não é a da receita: ela não confere.
    item.medida_mm.altura += 100.0;
    assert_eq!(
        entrada_da_biblioteca(&item),
        Entrada::Decoracao {
            aviso: Some(AVISO_RECEITA_NAO_CONFERE.to_owned())
        }
    );
    assert!(
        AVISO_RECEITA_NAO_CONFERE.chars().count() <= 50,
        "{AVISO_RECEITA_NAO_CONFERE}"
    );
    let glb = biblioteca::ler_glb(pasta.caminho(), &item.id).unwrap();
    let mut outro = Sessao::com_projeto(editor::exemplo::projeto_de_exemplo());
    outro.inserir_item_da_biblioteca(&item, &glb, None).unwrap();
    let msg = outro.mensagem();
    assert!(msg.ends_with(AVISO_RECEITA_NAO_CONFERE), "{msg}");
    assert!(
        msg.chars().count() <= 120,
        "{msg} ({} letras)",
        msg.chars().count()
    );
}

#[test]
fn apoio_inicial_sai_da_receita_e_fica_vazio_quando_nao_da_para_saber() {
    use acervo::Apoio;
    use editor::biblioteca_empresa::apoio_inicial;
    let coifa_parede = objetos::padrao(&modelo::TipoParametrico::Coifa { ilha: false });
    let coifa_ilha = objetos::padrao(&modelo::TipoParametrico::Coifa { ilha: true });
    assert_eq!(apoio_inicial(Some(&coifa_parede)), Some(Apoio::Parede));
    assert_eq!(apoio_inicial(Some(&coifa_ilha)), Some(Apoio::Teto));
    let fogao = objetos::padrao(&modelo::TipoParametrico::Fogao { bocas: 4 });
    assert_eq!(apoio_inicial(Some(&fogao)), Some(Apoio::Chao));
    // Decoração sem receita: o objeto não diz onde ele se apoia, então não há palpite.
    assert_eq!(apoio_inicial(None), None);
}

// ------------------------------------------------------------------ PR 9, segunda rodada (N4, N6, N9, N10, N11)

/// Um GLB de malha com essas posições (metros) e esses triângulos (índices), montado pelo `inspecao`.
fn glb_de_triangulos(posicoes: &[[f32; 3]], triangulos: &[[u32; 3]]) -> Vec<u8> {
    let mut bin = Vec::new();
    for p in posicoes {
        for c in p {
            bin.extend(c.to_le_bytes());
        }
    }
    let pos_len = bin.len();
    let indices: Vec<u32> = triangulos.iter().flatten().copied().collect();
    for i in &indices {
        bin.extend(i.to_le_bytes());
    }
    let idx_len = bin.len() - pos_len;
    let mut min = [f32::MAX; 3];
    let mut max = [f32::MIN; 3];
    for p in posicoes {
        for k in 0..3 {
            min[k] = min[k].min(p[k]);
            max[k] = max[k].max(p[k]);
        }
    }
    let json = json!({
        "asset": {"version": "2.0"},
        "scene": 0,
        "scenes": [{"nodes": [0]}],
        "nodes": [{"mesh": 0}],
        "meshes": [{"primitives": [{"attributes": {"POSITION": 0}, "indices": 1}]}],
        "buffers": [{"byteLength": bin.len()}],
        "bufferViews": [
            {"buffer": 0, "byteOffset": 0, "byteLength": pos_len},
            {"buffer": 0, "byteOffset": pos_len, "byteLength": idx_len}
        ],
        "accessors": [
            {"bufferView": 0, "componentType": 5126, "count": posicoes.len(), "type": "VEC3",
             "min": min, "max": max},
            {"bufferView": 1, "componentType": 5125, "count": indices.len(), "type": "SCALAR"}
        ]
    });
    inspecao::sinteticos::montar_glb(&json.to_string(), &bin)
}

/// Uma grade de 0,6 m com 961 vértices e um triângulo solto a 40 m (um ponto perdido longe do bloco: B17). Com
/// poucos vértices o P99 pegaria o ponto longe, e o B17 não apareceria.
fn glb_cubo_com_ponto_longe() -> Vec<u8> {
    let k = 30usize;
    let mut pos: Vec<[f32; 3]> = Vec::new();
    for j in 0..=k {
        for i in 0..=k {
            pos.push([0.6 * i as f32 / k as f32, 0.6 * j as f32 / k as f32, 0.0]);
        }
    }
    let mut tris: Vec<[u32; 3]> = Vec::new();
    for j in 0..k {
        for i in 0..k {
            let a = (j * (k + 1) + i) as u32;
            let (b, c, d) = (a + 1, a + (k + 1) as u32, a + (k + 1) as u32 + 1);
            tris.push([a, b, d]);
            tris.push([a, d, c]);
        }
    }
    let base = pos.len() as u32;
    pos.extend([[40.0, 0.0, 0.0], [40.1, 0.0, 0.0], [40.0, 0.1, 0.0]]);
    tris.push([base, base + 1, base + 2]);
    glb_de_triangulos(&pos, &tris)
}

/// Os códigos das decisões que a importação deste GLB pede (antes de responder).
fn codigos_de_decisao(s: &mut Sessao, glb: &[u8]) -> Vec<inspecao::Codigo> {
    let imp = s
        .preparar_importacao(glb, "modelo.glb", &SemRecursos)
        .unwrap();
    imp.decisoes().iter().map(|d| d.codigo).collect()
}

#[test]
fn todo_codigo_que_pede_decisao_guarda_e_volta_a_inserir() {
    // N4: cada código que gera decisão (B12 pesado, B06 pequeno e grande, B17 ponto longe) é provado de ponta a
    // ponta: a decisão aparece no exame, "Manter" responde, o item guarda e a inserção de volta não pede nada.
    let casos = [
        (
            "B12 pesado",
            glb_com_triangulos(160_000, 1.0),
            inspecao::Codigo::B12,
        ),
        (
            "B06 pequeno",
            glb_caixa(0.004, 0.003, 0.002),
            inspecao::Codigo::B06,
        ),
        (
            "B06 grande",
            glb_caixa(90.0, 20.0, 3.0),
            inspecao::Codigo::B06,
        ),
        (
            "B17 ponto longe",
            glb_cubo_com_ponto_longe(),
            inspecao::Codigo::B17,
        ),
    ];
    for (rotulo, glb, codigo) in casos {
        let pasta = Pasta::nova(rotulo);
        let mut origem = Sessao::nova();
        let codigos = codigos_de_decisao(&mut origem, &glb);
        assert!(
            codigos.contains(&codigo),
            "{rotulo}: a decisão {codigo:?} não apareceu: {codigos:?}"
        );
        let id = importar_manter(&mut origem, &glb);
        let item = origem
            .guardar_objeto_na_biblioteca(id, pasta.caminho(), &dados(rotulo))
            .unwrap_or_else(|e| panic!("{rotulo}: guardar: {e}"));
        let bytes = biblioteca::ler_glb(pasta.caminho(), &item.id).unwrap();
        let mut outro = Sessao::com_projeto(editor::exemplo::projeto_de_exemplo());
        let inserido = outro
            .inserir_item_da_biblioteca(&item, &bytes, None)
            .unwrap_or_else(|e| panic!("{rotulo}: inserir: {e}"));
        assert!(outro.projeto().obter(inserido).is_some(), "{rotulo}");
        assert!(
            !outro.mensagem().contains("pendente"),
            "{rotulo}: {}",
            outro.mensagem()
        );
    }
}

#[test]
fn item_inserido_leva_o_codigo_do_item_no_arquivo_e_o_codigo_volta() {
    // N11: o GLB que entra pela biblioteca leva o código do item no nome do arquivo, para que guardado de novo ele
    // ache de onde veio (crédito e apoio). O GLB sem item não leva código.
    use editor::biblioteca_empresa::{ARQUIVO_SEM_ITEM, arquivo_do_item, id_do_item_pelo_arquivo};
    let pasta = Pasta::nova("codigo-no-arquivo");
    let mut origem = Sessao::nova();
    let id = origem
        .importar_decoracao(&glb_caixa(1.0, 0.5, 0.4), "cadeira.glb", &SemRecursos)
        .unwrap();
    let item = origem
        .guardar_objeto_na_biblioteca(id, pasta.caminho(), &dados("Cadeira"))
        .unwrap();
    let glb = biblioteca::ler_glb(pasta.caminho(), &item.id).unwrap();
    let mut outro = Sessao::com_projeto(editor::exemplo::projeto_de_exemplo());
    let novo = outro.inserir_item_da_biblioteca(&item, &glb, None).unwrap();
    let malha = outro.projeto().malhas().obter(novo).unwrap();
    let recurso = outro.projeto().recursos().obter(malha.recurso).unwrap();
    assert_eq!(recurso.nome_original, arquivo_do_item(&item.id));
    assert_eq!(
        id_do_item_pelo_arquivo(&recurso.nome_original),
        Some(item.id.as_str())
    );
    assert_eq!(id_do_item_pelo_arquivo(ARQUIVO_SEM_ITEM), None);
    assert_eq!(id_do_item_pelo_arquivo("biblioteca-da-empresa-.glb"), None);
}

#[test]
fn receita_inserida_da_biblioteca_leva_o_codigo_do_item_no_arquivo() {
    // N11: o eletrodoméstico que entra pela receita leva o código do item no nome do arquivo, como a decoração.
    // Guardado de novo, ele acha de onde veio (crédito e apoio), e a segunda volta não perde a origem.
    use editor::biblioteca_empresa::{arquivo_do_item, id_do_item_pelo_arquivo};
    let pasta = Pasta::nova("receita-codigo-no-arquivo");
    let mut origem = Sessao::nova();
    let fogao = objetos::padrao(&modelo::TipoParametrico::Fogao { bocas: 4 });
    let id = origem.inserir_objeto_parametrico(fogao, None).unwrap();
    let item = origem
        .guardar_objeto_na_biblioteca(id, pasta.caminho(), &dados("Fogão da empresa"))
        .unwrap();
    let glb = biblioteca::ler_glb(pasta.caminho(), &item.id).unwrap();
    let mut outro = Sessao::com_projeto(editor::exemplo::projeto_de_exemplo());
    let novo = outro.inserir_item_da_biblioteca(&item, &glb, None).unwrap();
    assert_eq!(
        outro.objeto_parametrico(novo),
        Some(fogao),
        "entrou pela receita"
    );
    let malha = outro.projeto().malhas().obter(novo).unwrap();
    let recurso = outro.projeto().recursos().obter(malha.recurso).unwrap();
    assert_eq!(recurso.nome_original, arquivo_do_item(&item.id));
    assert_eq!(
        id_do_item_pelo_arquivo(&recurso.nome_original),
        Some(item.id.as_str())
    );
}

#[test]
fn pode_guardar_recusa_objeto_com_partes_ocultas_pela_sessao() {
    // I1 (N6): o objeto com parte escondida (um lado que virou chapa) não passa pela sessão: a recusa é a da
    // `fonte_para_guardar`, antes de procurar o arquivo, e o diálogo a mostra no botão Guardar.
    let (s, id) = sessao_com_objeto_com_partes_ocultas();
    assert_eq!(s.pode_guardar_objeto(id), Err(ErroDeGuardar::PartesOcultas));
    assert!(matches!(
        s.preparar_guardar_objeto(id, &dados("Oculta")),
        Err(ErroDeGuardar::PartesOcultas)
    ));
}

/// Projeto com um objeto que tem partes ocultas (e nada em quarentena).
fn sessao_com_objeto_com_partes_ocultas() -> (Sessao, Id<ObjetoMalha>) {
    let mut projeto = Projeto::novo("Oculta");
    let mut id = Id::novo();
    projeto
        .transacao("m", |tx| {
            let amb = tx.inserir(Ambiente {
                nome: "A".into(),
                pe_direito: 2600.0,
                ordem: 1,
                etiquetas: vec![],
                nivel: None,
                codigo: 0,
            });
            let rec = tx.inserir(Recurso {
                hash: "b".repeat(64),
                extensao: "glb".into(),
                nome_original: "c.glb".into(),
            });
            id = tx.inserir(ObjetoMalha {
                parametrico: None,
                credito: None,
                ambiente: amb,
                recurso: rec,
                nome: "Oculta".into(),
                posicao: Transformacao::translacao(0.0, 0.0, 0.0),
                dicas: None,
                etiquetas: vec![],
                partes_ocultas: vec![ParteDaMalha { no: 0, corpo: None }],
                mm_por_unidade: None,
                impressoes_das_partes: vec![],
                quarentena: None,
                partes_em_quarentena: vec![],
                impressoes_das_partes_em_quarentena: vec![],
                liberado_pela_pessoa: false,
                recurso_original: None,
                arquivo_original: None,
                laudo: None,
            });
            Ok(())
        })
        .unwrap();
    (Sessao::com_projeto(projeto), id)
}

#[test]
fn insercao_da_biblioteca_diz_a_origem_na_mensagem() {
    // N6 (menor 1): a mensagem diz de onde veio ("da biblioteca"), não "do acervo".
    let glb = glb_caixa(1.0, 0.5, 0.4);
    let preparado = editor::Sessao::nova()
        .pedido_de_importacao()
        .unwrap()
        .preparar_objeto_da_biblioteca(
            &glb,
            "Caixa da empresa",
            &editor::biblioteca_empresa::arquivo_do_item("abc"),
            None,
            &importador::Acompanhamento::default(),
        )
        .unwrap();
    let mut s = Sessao::nova();
    s.aplicar_objeto_do_acervo_preparado(&preparado, None)
        .unwrap();
    let msg = s.mensagem();
    assert!(msg.contains("da biblioteca"), "{msg}");
    assert!(!msg.contains("do acervo"), "{msg}");
}

#[test]
fn aviso_de_quem_entrou_sem_receita_vai_para_a_mensagem_da_insercao() {
    // N9 pela ligação de aplicar: o aviso do pedido aparece depois da mensagem da origem.
    let glb = glb_caixa(1.0, 0.5, 0.4);
    let preparado = editor::Sessao::nova()
        .pedido_de_importacao()
        .unwrap()
        .preparar_objeto_da_biblioteca(
            &glb,
            "Caixa",
            &editor::biblioteca_empresa::arquivo_do_item("abc"),
            None,
            &importador::Acompanhamento::default(),
        )
        .unwrap()
        .com_aviso(Some("aviso de teste.".into()));
    let mut s = Sessao::nova();
    s.aplicar_objeto_do_acervo_preparado(&preparado, None)
        .unwrap();
    assert!(
        s.mensagem().ends_with("aviso de teste."),
        "{}",
        s.mensagem()
    );
}

#[test]
fn entrada_da_biblioteca_decide_receita_ou_decoracao_com_motivo() {
    use editor::biblioteca_empresa::{Entrada, entrada_da_biblioteca};
    let pasta = Pasta::nova("entrada");
    let mut origem = Sessao::nova();
    let fogao = objetos::padrao(&modelo::TipoParametrico::Fogao { bocas: 4 });
    let id = origem.inserir_objeto_parametrico(fogao, None).unwrap();
    let item = origem
        .guardar_objeto_na_biblioteca(id, pasta.caminho(), &dados("Fogão"))
        .unwrap();
    assert_eq!(entrada_da_biblioteca(&item), Entrada::Receita(fogao));
    let mut sem = item.clone();
    sem.receita = None;
    assert_eq!(
        entrada_da_biblioteca(&sem),
        Entrada::Decoracao { aviso: None }
    );
    let mut trocada = item.clone();
    trocada.receita = Some(
        serde_json::to_value(objetos::padrao(&modelo::TipoParametrico::Coifa {
            ilha: false,
        }))
        .unwrap(),
    );
    match entrada_da_biblioteca(&trocada) {
        Entrada::Decoracao { aviso: Some(aviso) } => {
            assert!(aviso.contains("não confere"), "{aviso}");
            assert!(aviso.ends_with("como decoração."), "{aviso}");
        }
        outro => panic!("receita que não bate devia ser decoração com aviso: {outro:?}"),
    }
}

#[test]
fn apoio_de_forno_e_televisor_com_pe_nao_tem_palpite() {
    // N10: forno (base a 800 mm) e televisor com pé (500 mm) não saem como Chão: sem palpite, a tela avisa.
    use editor::biblioteca_empresa::apoio_inicial;
    let forno = objetos::padrao(&modelo::TipoParametrico::Forno);
    let tv_pe = objetos::padrao(&modelo::TipoParametrico::Televisor { com_pe: true });
    let tv_parede = objetos::padrao(&modelo::TipoParametrico::Televisor { com_pe: false });
    assert_eq!(apoio_inicial(Some(&forno)), None);
    assert_eq!(apoio_inicial(Some(&tv_pe)), None);
    assert_eq!(apoio_inicial(Some(&tv_parede)), Some(Apoio::Parede));
}

/// Cada variante por código (com as suas subvariantes), com o apoio que a receita deve dar. `None` é sem palpite
/// (forno, televisor com pé): a tela mostra o campo editável e avisa.
fn tabela_de_apoio() -> Vec<(modelo::TipoParametrico, Option<acervo::Apoio>)> {
    use acervo::Apoio::{Bancada, Chao, Parede, Teto};
    use modelo::TipoParametrico as T;
    use modelo::{AberturaDaLavadora, FormaDaCuba, MontagemDaTorneira, PortasDaGeladeira};
    vec![
        (
            T::Geladeira {
                portas: PortasDaGeladeira::Uma,
            },
            Some(Chao),
        ),
        (
            T::Geladeira {
                portas: PortasDaGeladeira::Duplex,
            },
            Some(Chao),
        ),
        (
            T::Geladeira {
                portas: PortasDaGeladeira::Inversa,
            },
            Some(Chao),
        ),
        (
            T::Geladeira {
                portas: PortasDaGeladeira::LadoALado,
            },
            Some(Chao),
        ),
        (T::Fogao { bocas: 4 }, Some(Chao)),
        (
            T::Cooktop {
                bocas: 4,
                inducao: true,
            },
            Some(Bancada),
        ),
        (
            T::Cooktop {
                bocas: 4,
                inducao: false,
            },
            Some(Bancada),
        ),
        (T::Forno, None),
        (T::MicroOndas, Some(Bancada)),
        (T::Coifa { ilha: true }, Some(Teto)),
        (T::Coifa { ilha: false }, Some(Parede)),
        (T::LavaLoucas, Some(Chao)),
        (
            T::Lavadora {
                abertura: AberturaDaLavadora::Frontal,
            },
            Some(Chao),
        ),
        (
            T::Lavadora {
                abertura: AberturaDaLavadora::Superior,
            },
            Some(Chao),
        ),
        (T::Secadora, Some(Chao)),
        (T::Tanque { com_coluna: false }, Some(Parede)),
        (T::Tanque { com_coluna: true }, Some(Chao)),
        (T::Televisor { com_pe: false }, Some(Parede)),
        (T::Televisor { com_pe: true }, None),
        (T::ArCondicionado, Some(Parede)),
        (T::Bacia { com_caixa: true }, Some(Chao)),
        (T::Bacia { com_caixa: false }, Some(Chao)),
        (
            T::CubaDeBanheiro {
                forma: FormaDaCuba::ApoioRedonda,
            },
            Some(Bancada),
        ),
        (
            T::CubaDeBanheiro {
                forma: FormaDaCuba::ApoioRetangular,
            },
            Some(Bancada),
        ),
        (
            T::CubaDeBanheiro {
                forma: FormaDaCuba::Embutir,
            },
            Some(Bancada),
        ),
        (T::Lavatorio { com_coluna: false }, Some(Parede)),
        (T::Lavatorio { com_coluna: true }, Some(Chao)),
        (T::PiaDeCozinha { duas_cubas: false }, Some(Bancada)),
        (T::PiaDeCozinha { duas_cubas: true }, Some(Bancada)),
        (
            T::Torneira {
                montagem: MontagemDaTorneira::BancadaBaixa,
            },
            Some(Bancada),
        ),
        (
            T::Torneira {
                montagem: MontagemDaTorneira::BancadaAlta,
            },
            Some(Bancada),
        ),
        (
            T::Torneira {
                montagem: MontagemDaTorneira::Parede,
            },
            Some(Parede),
        ),
        (T::Chuveiro { de_parede: true }, Some(Parede)),
        (T::Chuveiro { de_parede: false }, Some(Teto)),
        (T::BoxDeVidro { de_canto: true }, Some(Chao)),
        (T::BoxDeVidro { de_canto: false }, Some(Chao)),
        (T::Banheira { de_embutir: true }, Some(Chao)),
        (T::Banheira { de_embutir: false }, Some(Chao)),
    ]
}

/// O nome de cada família de variante. Sem `_`: variante nova não compila até entrar aqui, e a tabela tem de cobrir
/// todas as famílias (o teste abaixo confere).
fn familia(tipo: &modelo::TipoParametrico) -> &'static str {
    use modelo::TipoParametrico as T;
    match tipo {
        T::Geladeira { .. } => "geladeira",
        T::Fogao { .. } => "fogão",
        T::Cooktop { .. } => "cooktop",
        T::Forno => "forno",
        T::MicroOndas => "micro-ondas",
        T::Coifa { .. } => "coifa",
        T::LavaLoucas => "lava-louças",
        T::Lavadora { .. } => "lavadora",
        T::Secadora => "secadora",
        T::Tanque { .. } => "tanque",
        T::Televisor { .. } => "televisor",
        T::ArCondicionado => "ar-condicionado",
        T::Bacia { .. } => "bacia",
        T::CubaDeBanheiro { .. } => "cuba",
        T::Lavatorio { .. } => "lavatório",
        T::PiaDeCozinha { .. } => "pia",
        T::Torneira { .. } => "torneira",
        T::Chuveiro { .. } => "chuveiro",
        T::BoxDeVidro { .. } => "box de vidro",
        T::Banheira { .. } => "banheira",
    }
}

#[test]
fn apoio_de_cada_variante_por_codigo_esta_na_tabela() {
    // N4/N10: toda variante tem o apoio escrito na receita (ou None, sem palpite). A tabela cobre todas as famílias e
    // cada uma das suas variantes, e a função de apoio dá exatamente o que a tabela diz.
    use editor::biblioteca_empresa::apoio_inicial;
    use std::collections::BTreeSet;
    let tabela = tabela_de_apoio();
    let familias: BTreeSet<&str> = tabela.iter().map(|(t, _)| familia(t)).collect();
    assert_eq!(
        familias.len(),
        20,
        "faltam famílias na tabela: {familias:?}"
    );
    for (tipo, esperado) in &tabela {
        let receita = objetos::padrao(tipo);
        assert_eq!(
            apoio_inicial(Some(&receita)),
            *esperado,
            "apoio de {} ({tipo:?})",
            familia(tipo)
        );
    }
}

#[test]
fn variante_sem_palpite_sai_sem_apoio_e_com_aviso() {
    // Sem palpite: `apoio_inicial` devolve None, e a tela (`apoio_de_partida`) abre em Chão marcado como não sabido.
    use editor::biblioteca_empresa::apoio_inicial;
    for tipo in [
        modelo::TipoParametrico::Forno,
        modelo::TipoParametrico::Televisor { com_pe: true },
    ] {
        let receita = objetos::padrao(&tipo);
        assert_eq!(apoio_inicial(Some(&receita)), None, "{tipo:?}");
    }
}

/// Um `.glb` de malha que o exame recusa (sem triângulo visível): entra isolado na quarentena.
#[test]
fn insercao_de_objeto_em_quarentena_da_biblioteca_diz_quarentena() {
    let glb = glb_de_triangulos(&[[0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0]], &[]);
    let preparado = editor::Sessao::nova()
        .pedido_de_importacao()
        .unwrap()
        .preparar_objeto_da_biblioteca(
            &glb,
            "Sem triângulos",
            &editor::biblioteca_empresa::arquivo_do_item("abc"),
            None,
            &importador::Acompanhamento::default(),
        );
    match preparado {
        Ok(p) => {
            assert!(
                p.entra_isolado(),
                "o objeto sem triângulo devia entrar isolado"
            );
            let mut s = Sessao::nova();
            s.aplicar_objeto_do_acervo_preparado(&p, None).unwrap();
            assert!(s.mensagem().contains("quarentena"), "{}", s.mensagem());
        }
        Err(erro) => panic!("o objeto sem triângulo devia abrir isolado, não falhar: {erro}"),
    }
}

#[test]
fn aviso_de_modelo_ilegivel_mostra_o_nome_do_objeto_e_nao_o_codigo() {
    // T5: a tela (o aviso de modelo ilegível, e a barra de leitura que usa o mesmo nome) diz o nome do objeto da
    // biblioteca. O código do item fica no nome do arquivo e não aparece para a pessoa.
    let pasta = Pasta::nova("nome-na-tela");
    let mut origem = Sessao::nova();
    let id = origem
        .importar_decoracao(&glb_caixa(1.0, 0.5, 0.4), "caixa.glb", &SemRecursos)
        .unwrap();
    let item = origem
        .guardar_objeto_na_biblioteca(id, pasta.caminho(), &dados("Caixa da sala"))
        .unwrap();
    let glb = biblioteca::ler_glb(pasta.caminho(), &item.id).unwrap();
    let mut s = Sessao::com_projeto(editor::exemplo::projeto_de_exemplo());
    s.inserir_item_da_biblioteca(&item, &glb, None).unwrap();
    let projeto = s.projeto().clone();
    let (hash, extensao) = projeto
        .recursos()
        .iter()
        .find(|(_, r)| r.nome_original.starts_with("biblioteca-da-empresa-"))
        .map(|(_, r)| (r.hash.clone(), r.extensao.clone()))
        .expect("o item entrou com o arquivo do código");
    // Um GLB que não se lê: o modelo vira aviso de ilegível (o projeto abre, sem apagar nada).
    let mut recursos = std::collections::BTreeMap::new();
    recursos.insert(format!("{hash}.{extensao}"), b"isto nao e um glb".to_vec());
    let (_, avisos) = editor::Sessao::de_arquivo(projeto, &recursos);
    let textos: Vec<String> = avisos.iter().map(|a| a.to_string()).collect();
    assert!(
        textos.iter().any(|t| t.contains("Caixa da sala")),
        "o aviso diz o nome do objeto: {textos:?}"
    );
    assert!(
        textos.iter().all(|t| !t.contains("biblioteca-da-empresa-")),
        "o código do arquivo não aparece: {textos:?}"
    );
}

// ------------------------------------------------------------------ crédito do objeto (CC-BY) na biblioteca

fn credito_cc(titulo: &str) -> modelo::CreditoDoObjeto {
    modelo::CreditoDoObjeto {
        titulo: titulo.into(),
        autor: "Maria de Teste".into(),
        url: "https://exemplo.org/cadeira".into(),
        licenca: "CC-BY-4.0".into(),
        alterado: "malha simplificada no Axiordos Arq".into(),
        fonte: "Exemplo".into(),
        aviso: Some("Copyright Maria de Teste".into()),
    }
}

/// O crédito do objeto `id` no projeto da sessão.
fn credito_no_projeto(s: &Sessao, id: Id<ObjetoMalha>) -> Option<modelo::CreditoDoObjeto> {
    s.projeto().obter(id).and_then(|m| m.credito.clone())
}

/// O primeiro item que a biblioteca lê na pasta.
fn primeiro_item(pasta: &Path) -> biblioteca::ItemDaBiblioteca {
    biblioteca::ler(pasta).unwrap().itens[0].item.clone()
}

#[test]
fn credito_do_objeto_vai_para_o_item_e_volta_inteiro_em_outro_projeto() {
    let pasta = Pasta::nova("credito-ida-volta");
    let glb = glb_caixa(1.0, 0.5, 0.4);
    let credito = credito_cc("Cadeira (original)");
    let mut origem = Sessao::nova();
    let id = origem
        .inserir_objeto_da_biblioteca_do_arquivo(
            &glb,
            "Cadeira CC",
            "cadeira-cc.glb",
            Some(credito.clone()),
            None,
        )
        .unwrap();
    assert_eq!(credito_no_projeto(&origem, id), Some(credito.clone()));

    let item = origem
        .guardar_objeto_na_biblioteca(id, pasta.caminho(), &dados("Cadeira CC"))
        .unwrap();
    assert_eq!(item.credito, Some(serde_json::to_value(&credito).unwrap()));
    let guardado = primeiro_item(pasta.caminho());
    assert_eq!(guardado.credito, item.credito);

    let mut outro = Sessao::com_projeto(editor::exemplo::projeto_de_exemplo());
    let inserido = outro
        .inserir_item_da_biblioteca(&guardado, &glb, None)
        .unwrap();
    assert_eq!(credito_no_projeto(&outro, inserido), Some(credito.clone()));

    // Duas voltas: guardar de novo o objeto inserido e inseri-lo outra vez não mudam o crédito.
    let segunda = outro
        .guardar_objeto_na_biblioteca(inserido, pasta.caminho(), &dados("Cadeira CC"))
        .unwrap();
    assert_eq!(segunda.credito, item.credito);
    let mut terceiro = Sessao::com_projeto(editor::exemplo::projeto_de_exemplo());
    let de_novo = terceiro
        .inserir_item_da_biblioteca(&segunda, &glb, None)
        .unwrap();
    assert_eq!(credito_no_projeto(&terceiro, de_novo), Some(credito));
}

#[test]
fn credito_incompleto_vai_e_volta_como_veio() {
    let pasta = Pasta::nova("credito-incompleto");
    let glb = glb_caixa(1.0, 0.5, 0.4);
    let mut incompleto = credito_cc("Cadeira (original)");
    incompleto.licenca = String::new();
    incompleto.aviso = None;
    let mut origem = Sessao::nova();
    let id = origem
        .inserir_objeto_da_biblioteca_do_arquivo(
            &glb,
            "Cadeira",
            "cadeira.glb",
            Some(incompleto.clone()),
            None,
        )
        .unwrap();
    origem
        .guardar_objeto_na_biblioteca(id, pasta.caminho(), &dados("Cadeira"))
        .unwrap();
    let item = primeiro_item(pasta.caminho());
    let mut outro = Sessao::com_projeto(editor::exemplo::projeto_de_exemplo());
    let inserido = outro.inserir_item_da_biblioteca(&item, &glb, None).unwrap();
    // Sem licença e sem aviso: nada é inventado nem preenchido.
    assert_eq!(credito_no_projeto(&outro, inserido), Some(incompleto));
}

#[test]
fn item_antigo_sem_credito_entra_sem_credito() {
    let pasta = Pasta::nova("credito-item-antigo");
    let glb = glb_caixa(1.0, 0.5, 0.4);
    let mut origem = Sessao::nova();
    let id = origem
        .importar_decoracao(&glb, "cadeira.glb", &SemRecursos)
        .unwrap();
    origem
        .guardar_objeto_na_biblioteca(id, pasta.caminho(), &dados("Cadeira"))
        .unwrap();
    let item = primeiro_item(pasta.caminho());
    assert_eq!(item.credito, None);
    let mut outro = Sessao::com_projeto(editor::exemplo::projeto_de_exemplo());
    let inserido = outro.inserir_item_da_biblioteca(&item, &glb, None).unwrap();
    assert_eq!(credito_no_projeto(&outro, inserido), None);
}

#[test]
fn credito_hostil_no_item_json_passa_pelos_filtros_ao_inserir() {
    let pasta = Pasta::nova("credito-hostil-item");
    let glb = glb_caixa(1.0, 0.5, 0.4);
    let mut origem = Sessao::nova();
    let id = origem
        .inserir_objeto_da_biblioteca_do_arquivo(
            &glb,
            "Cadeira",
            "cadeira.glb",
            Some(credito_cc("Cadeira")),
            None,
        )
        .unwrap();
    let item = origem
        .guardar_objeto_na_biblioteca(id, pasta.caminho(), &dados("Cadeira"))
        .unwrap();
    // Edita o item.json à mão, como um arquivo de fora faria: controle, bidi e url acima do teto.
    let caminho = pasta.caminho().join(&item.id).join("item.json");
    let mut json: serde_json::Value =
        serde_json::from_str(&fs::read_to_string(&caminho).unwrap()).unwrap();
    json["credito"]["titulo"] = json!("Cadeira\u{0007}\u{202E}invertida");
    json["credito"]["url"] = json!(format!("https://exemplo.org/{}", "a".repeat(3000)));
    fs::write(&caminho, serde_json::to_string_pretty(&json).unwrap()).unwrap();

    let lido = primeiro_item(pasta.caminho());
    let mut outro = Sessao::com_projeto(editor::exemplo::projeto_de_exemplo());
    let inserido = outro.inserir_item_da_biblioteca(&lido, &glb, None).unwrap();
    let credito = credito_no_projeto(&outro, inserido).expect("o crédito entra");
    // Os caracteres proibidos saem sem deixar espaço, como no filtro do projeto.
    assert_eq!(credito.titulo, "Cadeirainvertida");
    assert_eq!(credito.url, "");
    assert_eq!(credito.autor, "Maria de Teste");
}

#[test]
fn credito_do_objeto_manda_na_fonte_e_na_licenca_do_item() {
    // M2: com crédito, o item leva a fonte e a licença do crédito, mesmo que o diálogo mande outras. Sem crédito, vale
    // o que a pessoa digitou.
    let pasta = Pasta::nova("credito-manda");
    let glb = glb_caixa(1.0, 0.5, 0.4);
    let mut origem = Sessao::nova();
    let id = origem
        .inserir_objeto_da_biblioteca_do_arquivo(
            &glb,
            "Cadeira",
            "cadeira.glb",
            Some(credito_cc("Cadeira (original)")),
            None,
        )
        .unwrap();
    let mut digitado = dados("Cadeira CC");
    digitado.fonte = Some("Outra fonte".to_owned());
    digitado.licenca = Some("CC0".to_owned());
    let item = origem
        .guardar_objeto_na_biblioteca(id, pasta.caminho(), &digitado)
        .unwrap();
    assert_eq!(item.licenca.as_deref(), Some("CC-BY-4.0"));
    assert_eq!(item.fonte.as_deref(), Some("Exemplo"));

    // Outro GLB: o mesmo arquivo herdaria o crédito que o projeto já tem para ele.
    let outro_glb = glb_caixa(2.0, 0.5, 0.4);
    let sem = origem
        .inserir_objeto_da_biblioteca_do_arquivo(&outro_glb, "Sem crédito", "sem.glb", None, None)
        .unwrap();
    let livre = origem
        .guardar_objeto_na_biblioteca(sem, pasta.caminho(), &digitado)
        .unwrap();
    assert_eq!(livre.licenca.as_deref(), Some("CC0"));
    assert_eq!(livre.fonte.as_deref(), Some("Outra fonte"));
}

#[test]
fn credito_manda_quando_o_pedido_recebe_os_dados_depois_de_preparado() {
    // D1: é o caminho do programa. O diálogo prepara o pedido com dados vazios, e ao guardar chama `com_dados`
    // com o que a pessoa digitou (e o crédito ainda tem de mandar, mesmo com "CC0" digitado).
    let pasta = Pasta::nova("credito-depois-dos-dados");
    let glb = glb_caixa(1.0, 0.5, 0.4);
    let mut origem = Sessao::nova();
    let id = origem
        .inserir_objeto_da_biblioteca_do_arquivo(
            &glb,
            "Cadeira",
            "cadeira.glb",
            Some(credito_cc("Cadeira (original)")),
            None,
        )
        .unwrap();
    let vazio = DadosDoObjetoGuardado {
        nome: String::new(),
        subcategoria: Subcategoria::Cadeira,
        apoio: Apoio::Chao,
        fonte: None,
        licenca: None,
    };
    let mut digitado = dados("Cadeira CC");
    digitado.fonte = Some("Outra fonte".to_owned());
    digitado.licenca = Some("CC0".to_owned());
    let item = origem
        .preparar_guardar_objeto(id, &vazio)
        .unwrap()
        .com_dados(digitado)
        .executar(pasta.caminho(), |_| None)
        .unwrap();
    assert_eq!(item.licenca.as_deref(), Some("CC-BY-4.0"));
    assert_eq!(item.fonte.as_deref(), Some("Exemplo"));
}

#[test]
fn credito_sem_fonte_ou_licenca_nao_trava_o_que_esta_digitado() {
    // D3: crédito que não traz fonte ou licença não apaga o que a pessoa (ou a lista, pela tela) pôs no campo.
    let pasta = Pasta::nova("credito-sem-licenca");
    let glb = glb_caixa(1.0, 0.5, 0.4);
    let mut origem = Sessao::nova();
    let mut sem_nada = credito_cc("Cadeira sem fonte nem licença");
    sem_nada.fonte = String::new();
    sem_nada.licenca = String::new();
    let id = origem
        .inserir_objeto_da_biblioteca_do_arquivo(
            &glb,
            "Cadeira",
            "cadeira.glb",
            Some(sem_nada),
            None,
        )
        .unwrap();
    let mut digitado = dados("Cadeira sem licença");
    digitado.fonte = Some("Fonte digitada".to_owned());
    digitado.licenca = Some("Licença digitada".to_owned());
    let item = origem
        .guardar_objeto_na_biblioteca(id, pasta.caminho(), &digitado)
        .unwrap();
    assert_eq!(item.fonte.as_deref(), Some("Fonte digitada"));
    assert_eq!(item.licenca.as_deref(), Some("Licença digitada"));

    // Só a licença vazia no crédito: a fonte do crédito vale, e a licença digitada fica.
    let mut so_fonte = credito_cc("Cadeira sem licença");
    so_fonte.licenca = String::new();
    let outro = origem
        .inserir_objeto_da_biblioteca_do_arquivo(
            &glb_caixa(2.0, 0.5, 0.4),
            "Cadeira",
            "cadeira2.glb",
            Some(so_fonte),
            None,
        )
        .unwrap();
    let segundo = origem
        .guardar_objeto_na_biblioteca(outro, pasta.caminho(), &digitado)
        .unwrap();
    assert_eq!(segundo.fonte.as_deref(), Some("Exemplo"));
    assert_eq!(segundo.licenca.as_deref(), Some("Licença digitada"));
}

#[test]
fn credito_gravado_no_item_vale_mais_que_o_achado_pelo_hash() {
    // O projeto já tem o mesmo arquivo (mesmo hash) com outro crédito. O item guardado leva o seu, e é ele que vale.
    let pasta = Pasta::nova("credito-precedencia");
    let glb = glb_caixa(1.0, 0.5, 0.4);
    let mut origem = Sessao::nova();
    let id = origem
        .inserir_objeto_da_biblioteca_do_arquivo(
            &glb,
            "Cadeira",
            "cadeira.glb",
            Some(credito_cc("Do item")),
            None,
        )
        .unwrap();
    origem
        .guardar_objeto_na_biblioteca(id, pasta.caminho(), &dados("Cadeira"))
        .unwrap();
    let item = primeiro_item(pasta.caminho());

    let mut outro = Sessao::com_projeto(editor::exemplo::projeto_de_exemplo());
    outro
        .inserir_objeto_da_biblioteca_do_arquivo(
            &glb,
            "Outra",
            "outra.glb",
            Some(credito_cc("Do projeto")),
            None,
        )
        .unwrap();
    let inserido = outro.inserir_item_da_biblioteca(&item, &glb, None).unwrap();
    assert_eq!(
        credito_no_projeto(&outro, inserido).map(|c| c.titulo),
        Some("Do item".to_owned())
    );
}
