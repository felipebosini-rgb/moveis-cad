//! Mover e girar uma decoração pelos números do painel (`Sessao::posicionar_decoracao`): um passo de
//! desfazer, o centro da caixa do modelo como referência do giro, a leitura de volta, o que já está no
//! lugar (sem passo), NaN e valores absurdos recusados, somente leitura, salvar e reabrir, e o modelo
//! ausente (o painel fica desligado). Usa uma decoração de importação comum (o objeto do acervo tem
//! os testes dele em `acervo_objetos.rs`).

use std::collections::BTreeMap;

use editor::{ErroDecoracao, Sessao};
use importador::recursos::SemRecursos;
use modelo::{Id, ObjetoMalha, Projeto};
use serde_json::json;
use vista3d::ReferenciaObjeto;

/// Um `.glb` mínimo: uma caixa de `c` × `l` × `e` **metros** (canto na origem do modelo), num nó com a
/// translação dada (em metros, como o glTF). O GLB é Y para cima: `l` é a altura do projeto.
fn glb_caixa(c: f64, l: f64, e: f64, translacao: [f64; 3]) -> Vec<u8> {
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
        "nodes": [{"mesh": 0, "translation": translacao}],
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

/// Uma mesa de 1000 × 400 × 500 mm (X × Y na planta × altura), importada como decoração (o arquivo
/// `mesa.glb`, então o nome é "mesa"). `translacao` desloca a geometria dentro do arquivo: a origem do
/// arquivo não é o centro da mesa.
fn sessao_com_mesa(translacao: [f64; 3]) -> (Sessao, Id<ObjetoMalha>) {
    let glb = glb_caixa(1.0, 0.5, 0.4, translacao);
    let mut s = Sessao::nova();
    let id = s
        .importar_decoracao(&glb, "mesa.glb", &SemRecursos)
        .expect("importa a mesa");
    (s, id)
}

/// A caixa (mínimo e máximo, em mm) da decoração `malha` na cena da sessão.
fn caixa_na_cena(s: &mut Sessao, malha: Id<ObjetoMalha>) -> ([f64; 3], [f64; 3]) {
    let cena = s.cena();
    let o = cena
        .objetos
        .iter()
        .find(|o| o.referencia == ReferenciaObjeto::Decoracao { malha })
        .expect("decoração na cena");
    (o.caixa.min, o.caixa.max)
}

/// Os recursos de um projeto como o arquivo os guarda (`<hash>.<extensão>` → bytes).
fn recursos_do_arquivo(s: &Sessao) -> BTreeMap<String, Vec<u8>> {
    s.arquivos_dos_recursos()
        .iter()
        .map(|(hash, a)| {
            (
                format!("{hash}.{}", a.extensao_no_arquivo()),
                a.conteudo_no_arquivo().into_owned(),
            )
        })
        .collect()
}

fn perto(a: f64, b: f64) -> bool {
    (a - b).abs() < 1e-3
}

fn perto_da_posicao(s: &Sessao, id: Id<ObjetoMalha>, esperado: (f64, f64, f64, f64)) -> bool {
    let Some(atual) = s.posicao_da_decoracao(id) else {
        return false;
    };
    perto(atual.0, esperado.0)
        && perto(atual.1, esperado.1)
        && perto(atual.2, esperado.2)
        && perto(atual.3, esperado.3)
}

#[test]
fn mover_poe_o_centro_da_caixa_no_ponto_e_a_base_na_altura_pedida() {
    let (mut s, id) = sessao_com_mesa([0.0, 2.0, 0.0]);
    s.posicionar_decoracao(id, 3000.0, 1500.0, 250.0, 0.0)
        .expect("move");
    let (min, max) = caixa_na_cena(&mut s, id);
    assert!(perto((min[0] + max[0]) / 2.0, 3000.0), "x {min:?} {max:?}");
    assert!(perto((min[1] + max[1]) / 2.0, 1500.0), "y {min:?} {max:?}");
    assert!(perto(min[2], 250.0), "a base {}", min[2]);
    assert!(perto_da_posicao(&s, id, (3000.0, 1500.0, 250.0, 0.0)));
}

#[test]
fn mover_e_um_passo_de_desfazer_com_o_nome_do_objeto_e_o_refazer_volta() {
    let (mut s, id) = sessao_com_mesa([0.0; 3]);
    s.tomar_registros();
    let antes = s.projeto().clone();
    s.posicionar_decoracao(id, 3000.0, 1500.0, 0.0, 0.0)
        .unwrap();
    let depois = s.projeto().clone();
    assert_ne!(antes, depois);
    let registros = s.tomar_registros();
    assert_eq!(registros.len(), 1, "um passo só");
    assert_eq!(registros[0].nome, "Mover mesa");

    assert_eq!(s.desfazer().as_deref(), Some("Mover mesa"));
    assert_eq!(*s.projeto(), antes);
    assert_eq!(s.refazer().as_deref(), Some("Mover mesa"));
    assert_eq!(*s.projeto(), depois);
    s.projeto().validar().unwrap();
}

#[test]
fn girar_90_graus_mantem_o_centro_da_caixa_no_lugar() {
    let (mut s, id) = sessao_com_mesa([0.0, 2.0, 0.0]);
    s.posicionar_decoracao(id, 3000.0, 1500.0, 0.0, 0.0)
        .unwrap();
    let (min0, max0) = caixa_na_cena(&mut s, id);
    s.posicionar_decoracao(id, 3000.0, 1500.0, 0.0, 90.0)
        .unwrap();
    let (min1, max1) = caixa_na_cena(&mut s, id);
    for k in 0..2 {
        assert!(
            perto((min0[k] + max0[k]) / 2.0, (min1[k] + max1[k]) / 2.0),
            "centro do eixo {k} saiu do lugar"
        );
    }
    // A mesa de 1000 × 400 vira 400 × 1000 na planta, e a base continua no ponto pedido.
    assert!(perto(max1[0] - min1[0], 400.0), "{min1:?} {max1:?}");
    assert!(perto(max1[1] - min1[1], 1000.0), "{min1:?} {max1:?}");
    assert!(perto(min1[2], 0.0));
    assert!(perto_da_posicao(&s, id, (3000.0, 1500.0, 0.0, 90.0)));
}

#[test]
fn girar_em_outro_angulo_tambem_mantem_o_centro_de_um_modelo_retangular() {
    // Uma caixa gira em torno do centro dela: o retângulo envolvente continua centrado no ponto.
    let (mut s, id) = sessao_com_mesa([0.0, 2.0, 0.0]);
    s.posicionar_decoracao(id, 3000.0, 1500.0, 0.0, 0.0)
        .unwrap();
    s.posicionar_decoracao(id, 3000.0, 1500.0, 0.0, 30.0)
        .unwrap();
    let (min, max) = caixa_na_cena(&mut s, id);
    assert!(perto((min[0] + max[0]) / 2.0, 3000.0), "{min:?} {max:?}");
    assert!(perto((min[1] + max[1]) / 2.0, 1500.0), "{min:?} {max:?}");
    assert!(perto(min[2], 0.0));
    assert!(perto_da_posicao(&s, id, (3000.0, 1500.0, 0.0, 30.0)));
}

#[test]
fn quatro_giros_de_90_graus_voltam_a_matriz_original() {
    let (mut s, id) = sessao_com_mesa([0.0, 2.0, 0.0]);
    s.posicionar_decoracao(id, 3000.0, 1500.0, 100.0, 0.0)
        .unwrap();
    let original = s.projeto().obter(id).unwrap().posicao;
    for _ in 0..4 {
        let (x, y, base, giro) = s.posicao_da_decoracao(id).unwrap();
        s.posicionar_decoracao(id, x, y, base, giro + 90.0).unwrap();
    }
    let volta = s.projeto().obter(id).unwrap().posicao;
    for (a, b) in volta.translacao.iter().zip(original.translacao) {
        assert!((a - b).abs() < 1e-6, "translação {a} vs {b}");
    }
    for (a, b) in volta
        .rotacao
        .iter()
        .flatten()
        .zip(original.rotacao.iter().flatten())
    {
        assert!((a - b).abs() < 1e-9, "rotação {a} vs {b}");
    }
}

#[test]
fn giro_negativo_e_maior_que_uma_volta_sao_normalizados_para_0_a_360() {
    let (mut s, id) = sessao_com_mesa([0.0; 3]);
    s.posicionar_decoracao(id, 3000.0, 1500.0, 0.0, -90.0)
        .unwrap();
    assert!(perto(s.posicao_da_decoracao(id).unwrap().3, 270.0));
    s.posicionar_decoracao(id, 3000.0, 1500.0, 0.0, 450.0)
        .unwrap();
    assert!(perto(s.posicao_da_decoracao(id).unwrap().3, 90.0));
}

#[test]
fn o_que_ja_esta_no_lugar_nao_entra_no_historico() {
    let (mut s, id) = sessao_com_mesa([0.0; 3]);
    s.posicionar_decoracao(id, 3000.0, 1500.0, 0.0, 0.0)
        .unwrap();
    s.tomar_registros();
    let (x, y, base, giro) = s.posicao_da_decoracao(id).unwrap();
    s.posicionar_decoracao(id, x, y, base, giro).unwrap();
    assert!(!s.tem_registros_pendentes());
}

#[test]
fn nan_infinito_e_valor_absurdo_sao_recusados_sem_mudar_o_projeto() {
    let (mut s, id) = sessao_com_mesa([0.0; 3]);
    s.posicionar_decoracao(id, 3000.0, 1500.0, 0.0, 0.0)
        .unwrap();
    s.tomar_registros();
    let antes = s.projeto().clone();
    let pedidos = [
        (f64::NAN, 0.0, 0.0, 0.0),
        (0.0, f64::INFINITY, 0.0, 0.0),
        (0.0, 0.0, 2.0e7, 0.0),
        (-1.0e7 - 1.0, 0.0, 0.0, 0.0),
        (0.0, 0.0, 0.0, f64::NAN),
    ];
    for (x, y, base, giro) in pedidos {
        let erro = s
            .posicionar_decoracao(id, x, y, base, giro)
            .expect_err("valor recusado");
        assert!(matches!(erro, ErroDecoracao::Invalido(_)), "{erro}");
        assert_eq!(*s.projeto(), antes);
    }
    assert!(!s.tem_registros_pendentes());
    // No limite (1e7 mm) ainda vale.
    s.posicionar_decoracao(id, 1.0e7, 0.0, 0.0, 0.0)
        .expect("no limite");
}

#[test]
fn projeto_so_para_leitura_recusa_o_movimento() {
    let (mut s, id) = sessao_com_mesa([0.0; 3]);
    s.definir_somente_leitura(true);
    let antes = s.projeto().clone();
    let erro = s
        .posicionar_decoracao(id, 1.0, 1.0, 0.0, 0.0)
        .expect_err("só para leitura");
    assert!(matches!(erro, ErroDecoracao::SomenteLeitura));
    assert_eq!(*s.projeto(), antes);
}

#[test]
fn posicao_e_giro_sobrevivem_a_salvar_e_reabrir() {
    let (mut s, id) = sessao_com_mesa([0.0, 2.0, 0.0]);
    s.posicionar_decoracao(id, 3000.0, 1500.0, 250.0, 270.0)
        .unwrap();
    // Salvar: o projeto vai a JSON e volta, e os recursos vão como estão.
    let json = serde_json::to_string(s.projeto()).unwrap();
    let projeto: Projeto = serde_json::from_str(&json).unwrap();
    let recursos = recursos_do_arquivo(&s);
    let (s2, avisos) = Sessao::de_arquivo(projeto, &recursos);
    assert!(avisos.is_empty(), "{avisos:?}");
    assert!(perto_da_posicao(&s2, id, (3000.0, 1500.0, 250.0, 270.0)));
    assert_eq!(
        s2.projeto().obter(id).unwrap().posicao,
        s.projeto().obter(id).unwrap().posicao
    );
}

#[test]
fn modelo_ausente_ao_reabrir_deixa_o_painel_desligado_e_nao_move() {
    let (s, id) = sessao_com_mesa([0.0; 3]);
    let json = serde_json::to_string(s.projeto()).unwrap();
    let projeto: Projeto = serde_json::from_str(&json).unwrap();
    // Sem os arquivos do recurso: a decoração não tem cena.
    let (mut s2, _avisos) = Sessao::de_arquivo(projeto, &BTreeMap::new());
    assert_eq!(s2.posicao_da_decoracao(id), None);
    let antes = s2.projeto().clone();
    let erro = s2
        .posicionar_decoracao(id, 1.0, 1.0, 0.0, 0.0)
        .expect_err("sem modelo");
    assert!(matches!(erro, ErroDecoracao::SemModelo), "{erro}");
    assert_eq!(*s2.projeto(), antes);
}

#[test]
fn objeto_que_nao_esta_no_projeto_e_recusado() {
    let (mut s, id) = sessao_com_mesa([0.0; 3]);
    s.desfazer().expect("desfaz a importação");
    let erro = s
        .posicionar_decoracao(id, 1.0, 1.0, 0.0, 0.0)
        .expect_err("não existe mais");
    assert!(matches!(erro, ErroDecoracao::Inexistente), "{erro}");
}
