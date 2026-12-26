//! Mover e girar uma decoração pelos números do painel (`Sessao::posicionar_decoracao`): um passo de
//! desfazer, o centro da caixa do modelo como referência do giro, a leitura de volta, o que já está no
//! lugar (sem passo), NaN e valores absurdos recusados, somente leitura, salvar e reabrir, e o modelo
//! ausente (o painel fica desligado). Usa uma decoração de importação comum (o objeto do acervo tem
//! os testes dele em `acervo_objetos.rs`).

use std::collections::BTreeMap;

use editor::{Alvo, ErroDecoracao, Item, Modificadores, PASSO_DE_GIRO_DECORACAO_GRAUS, Sessao};
use importador::recursos::SemRecursos;
use modelo::{Ambiente, Id, Nivel, ObjetoMalha, Projeto, Quarentena, Recurso, Transformacao};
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

// =========================================================================
// AC5: arrastar decoração com o mouse no plano do piso + giro + passo único
// =========================================================================

/// Projeta um ponto 3D (mm) no pixel físico da vista 3D da sessão.
fn pixel_do_ponto(s: &mut Sessao, ponto: [f64; 3]) -> (f64, f64) {
    let (largura, altura) = s.viewport();
    let (x, y, _) = s
        .camera_vista()
        .projetar(ponto, largura, altura)
        .expect("ponto visível na câmera");
    (x, y)
}

/// Encontra o id de seleção na cena 3D correspondente à decoração `malha`.
fn id_da_decoracao_na_cena(s: &mut Sessao, malha: Id<ObjetoMalha>) -> u32 {
    let cena = s.cena();
    cena.objetos
        .iter()
        .find(|o| o.referencia == ReferenciaObjeto::Decoracao { malha })
        .expect("decoração presente na cena")
        .id
}

#[test]
fn arrastar_no_piso_em_varios_passos_grava_posicao_final_e_desfaz_em_um_passo() {
    let (mut s, id) = sessao_com_mesa([0.0, 2.0, 0.0]);
    s.definir_viewport(1200.0, 800.0);
    s.posicionar_decoracao(id, 1000.0, 1000.0, 0.0, 0.0)
        .unwrap();
    s.enquadrar_tudo();
    s.tomar_registros();

    // A importação já deixa a decoração selecionada; ao limpar a seleção ela deixa de ser arrastável.
    let id_cena = id_da_decoracao_na_cena(&mut s, id);
    assert_eq!(s.alvo_arrastavel_no_id(id_cena), Some(Alvo::Decoracao(id)));
    s.clicar(0, Modificadores::NENHUM);
    assert_eq!(
        s.alvo_arrastavel_no_id(id_cena),
        None,
        "sem seleção não arrasta"
    );
    s.clicar(id_cena, Modificadores::NENHUM);
    assert_eq!(s.alvo_arrastavel_no_id(id_cena), Some(Alvo::Decoracao(id)));

    let antes = s.projeto().clone();
    let passos_antes = s.historico().passos_desfazer();

    // Clica deslocado do centro da mesa (+150 mm em X, -80 mm em Y): a mesa não pode "pular".
    let clique_inicial = [1150.0, 920.0, 0.0];
    let p0 = pixel_do_ponto(&mut s, clique_inicial);
    s.iniciar_arrasto_decoracao(id, p0.0, p0.1)
        .expect("inicia arrasto");
    assert!(s.arrastando_decoracao());

    // Múltiplos passos intermediários no plano do piso.
    let trajeto = [
        [1350.0, 1020.0, 0.0],
        [1650.0, 1120.0, 0.0],
        [1950.0, 1420.0, 0.0],
        [2150.0, 1720.0, 0.0],
    ];
    for ponto in trajeto {
        let px = pixel_do_ponto(&mut s, ponto);
        assert!(s.atualizar_arrasto_decoracao(px.0, px.1));
        // Durante o arrasto, a prévia acompanha o mouse preservando o deslocamento do clique,
        // mas nenhum registro entra no histórico nem na fila do arquivo.
        assert!(perto_da_posicao(
            &s,
            id,
            (ponto[0] - 150.0, ponto[1] + 80.0, 0.0, 0.0)
        ));
        assert!(!s.tem_registros_pendentes());
        assert_eq!(s.historico().passos_desfazer(), passos_antes);
    }

    // Solta o mouse: grava a posição final num único passo de desfazer.
    assert!(s.finalizar_arrasto_decoracao().expect("finaliza"));
    assert!(!s.arrastando_decoracao());

    let esperado = (2000.0, 1800.0, 0.0, 0.0);
    assert!(perto_da_posicao(&s, id, esperado));
    let (min, max) = caixa_na_cena(&mut s, id);
    assert!(perto((min[0] + max[0]) / 2.0, 2000.0));
    assert!(perto((min[1] + max[1]) / 2.0, 1800.0));
    assert!(perto(min[2], 0.0));

    let depois = s.projeto().clone();
    let registros = s.tomar_registros();
    assert_eq!(
        registros.len(),
        1,
        "todo o arrasto deve gerar 1 único registro"
    );
    assert_eq!(registros[0].nome, "Mover mesa");
    assert_eq!(s.historico().passos_desfazer(), passos_antes + 1);

    // 1 único desfazer volta diretamente para a posição inicial.
    assert_eq!(s.desfazer().as_deref(), Some("Mover mesa"));
    assert_eq!(*s.projeto(), antes);
    assert!(perto_da_posicao(&s, id, (1000.0, 1000.0, 0.0, 0.0)));

    // 1 único refazer retorna diretamente para a posição final.
    assert_eq!(s.refazer().as_deref(), Some("Mover mesa"));
    assert_eq!(*s.projeto(), depois);
    assert!(perto_da_posicao(&s, id, esperado));
    s.projeto().validar().unwrap();
}

#[test]
fn cancelar_arrasto_com_esc_restaura_posicao_e_giro_sem_sujar_historico() {
    let (mut s, id) = sessao_com_mesa([0.0, 2.0, 0.0]);
    s.definir_viewport(1200.0, 800.0);
    s.posicionar_decoracao(id, 1000.0, 500.0, 120.0, 30.0)
        .unwrap();
    s.enquadrar_tudo();
    let id_cena = id_da_decoracao_na_cena(&mut s, id);
    s.clicar(id_cena, Modificadores::NENHUM);
    s.tomar_registros();

    let antes = s.projeto().clone();
    let passos_antes = s.historico().passos_desfazer();

    let p0 = pixel_do_ponto(&mut s, [1000.0, 500.0, 120.0]);
    s.iniciar_arrasto_decoracao(id, p0.0, p0.1).unwrap();

    let p1 = pixel_do_ponto(&mut s, [1800.0, 1200.0, 120.0]);
    assert!(s.atualizar_arrasto_decoracao(p1.0, p1.1));
    assert!(s.girar_decoracao_no_arrasto(PASSO_DE_GIRO_DECORACAO_GRAUS));
    assert!(s.girar_decoracao_no_arrasto(PASSO_DE_GIRO_DECORACAO_GRAUS));
    assert!(perto_da_posicao(&s, id, (1800.0, 1200.0, 120.0, 60.0)));

    // Esc cancela o arrasto, restaura posição/giro originais e preserva a seleção.
    s.tecla_esc();
    assert!(!s.arrastando_decoracao());
    assert_eq!(*s.projeto(), antes);
    assert!(perto_da_posicao(&s, id, (1000.0, 500.0, 120.0, 30.0)));
    assert!(!s.tem_registros_pendentes());
    assert_eq!(s.historico().passos_desfazer(), passos_antes);
    assert!(s.selecao().contem(Item::Decoracao(id)));
}

#[test]
fn arrastar_com_giros_intermediarios_grava_angulo_e_preserva_passo_unico() {
    let (mut s, id) = sessao_com_mesa([0.0, 2.0, 0.0]);
    s.definir_viewport(1200.0, 800.0);
    s.posicionar_decoracao(id, 500.0, 500.0, 200.0, 0.0)
        .unwrap();
    s.enquadrar_tudo();
    s.tomar_registros();

    let antes = s.projeto().clone();
    let passos_antes = s.historico().passos_desfazer();

    let p0 = pixel_do_ponto(&mut s, [500.0, 500.0, 200.0]);
    s.iniciar_arrasto_decoracao(id, p0.0, p0.1).unwrap();

    let p1 = pixel_do_ponto(&mut s, [900.0, 700.0, 200.0]);
    assert!(s.atualizar_arrasto_decoracao(p1.0, p1.1));
    assert!(
        s.girar_decoracao_ativa(PASSO_DE_GIRO_DECORACAO_GRAUS)
            .unwrap()
    );
    assert!(
        s.girar_decoracao_ativa(PASSO_DE_GIRO_DECORACAO_GRAUS)
            .unwrap()
    );
    assert!(
        s.girar_decoracao_ativa(-PASSO_DE_GIRO_DECORACAO_GRAUS)
            .unwrap()
    );

    let p2 = pixel_do_ponto(&mut s, [1400.0, 1100.0, 200.0]);
    assert!(s.atualizar_arrasto_decoracao(p2.0, p2.1));
    assert!(s.girar_decoracao_ativa(90.0).unwrap());

    // Nenhum passo entrou no histórico enquanto o arrasto está ativo.
    assert!(!s.tem_registros_pendentes());
    assert_eq!(s.historico().passos_desfazer(), passos_antes);

    assert!(s.finalizar_arrasto_decoracao().unwrap());
    let depois = s.projeto().clone();

    // Altura da base (200 mm) preservada, posição X/Y e ângulo (15 + 15 - 15 + 90 = 105°) gravados.
    assert!(perto_da_posicao(&s, id, (1400.0, 1100.0, 200.0, 105.0)));
    let registros = s.tomar_registros();
    assert_eq!(registros.len(), 1);
    assert_eq!(s.historico().passos_desfazer(), passos_antes + 1);

    // 1 único desfazer volta posição e ângulo originais.
    assert_eq!(s.desfazer().as_deref(), Some("Mover mesa"));
    assert_eq!(*s.projeto(), antes);
    assert!(perto_da_posicao(&s, id, (500.0, 500.0, 200.0, 0.0)));

    assert_eq!(s.refazer().as_deref(), Some("Mover mesa"));
    assert_eq!(*s.projeto(), depois);
    assert!(perto_da_posicao(&s, id, (1400.0, 1100.0, 200.0, 105.0)));
}

#[test]
fn girar_decoracao_selecionada_fora_do_arrasto_usa_um_passo_de_desfazer() {
    let (mut s, id) = sessao_com_mesa([0.0, 2.0, 0.0]);
    s.posicionar_decoracao(id, 1000.0, 1000.0, 0.0, 0.0)
        .unwrap();
    s.tomar_registros();

    // Sem seleção, não gira nem registra passo.
    s.clicar(0, Modificadores::NENHUM);
    assert!(
        !s.girar_decoracao_ativa(PASSO_DE_GIRO_DECORACAO_GRAUS)
            .unwrap()
    );
    assert!(!s.tem_registros_pendentes());

    let id_cena = id_da_decoracao_na_cena(&mut s, id);
    s.clicar(id_cena, Modificadores::NENHUM);

    assert!(
        s.girar_decoracao_ativa(PASSO_DE_GIRO_DECORACAO_GRAUS)
            .unwrap()
    );
    assert!(perto_da_posicao(&s, id, (1000.0, 1000.0, 0.0, 15.0)));
    assert_eq!(s.tomar_registros().len(), 1);

    // Shift+R (sentido contrário) volta para 0°.
    assert!(
        s.girar_decoracao_ativa(-PASSO_DE_GIRO_DECORACAO_GRAUS)
            .unwrap()
    );
    assert!(perto_da_posicao(&s, id, (1000.0, 1000.0, 0.0, 0.0)));
    assert_eq!(s.tomar_registros().len(), 1);

    assert_eq!(s.desfazer().as_deref(), Some("Mover mesa"));
    assert!(perto_da_posicao(&s, id, (1000.0, 1000.0, 0.0, 15.0)));
}

#[test]
fn arrasto_que_termina_no_ponto_inicial_nao_cria_passo_no_historico() {
    let (mut s, id) = sessao_com_mesa([0.0; 3]);
    s.definir_viewport(1200.0, 800.0);
    s.posicionar_decoracao(id, 1000.0, 1000.0, 0.0, 0.0)
        .unwrap();
    s.enquadrar_tudo();
    s.tomar_registros();
    let passos_antes = s.historico().passos_desfazer();

    let p0 = pixel_do_ponto(&mut s, [1000.0, 1000.0, 0.0]);
    let p1 = pixel_do_ponto(&mut s, [1600.0, 1300.0, 0.0]);
    s.iniciar_arrasto_decoracao(id, p0.0, p0.1).unwrap();
    assert!(s.atualizar_arrasto_decoracao(p1.0, p1.1));
    assert!(s.atualizar_arrasto_decoracao(p0.0, p0.1));

    assert!(!s.finalizar_arrasto_decoracao().unwrap());
    assert!(!s.tem_registros_pendentes());
    assert_eq!(s.historico().passos_desfazer(), passos_antes);
}

#[test]
fn arrasto_e_giro_sao_recusados_em_projeto_somente_leitura() {
    let (mut s, id) = sessao_com_mesa([0.0; 3]);
    s.definir_viewport(1200.0, 800.0);
    s.enquadrar_tudo();
    let id_cena = id_da_decoracao_na_cena(&mut s, id);
    s.clicar(id_cena, Modificadores::NENHUM);
    s.definir_somente_leitura(true);

    assert_eq!(s.alvo_arrastavel_no_id(id_cena), None);
    let p0 = pixel_do_ponto(&mut s, [0.0, 0.0, 0.0]);
    assert!(matches!(
        s.iniciar_arrasto_decoracao(id, p0.0, p0.1),
        Err(ErroDecoracao::SomenteLeitura)
    ));
    assert!(matches!(
        s.girar_decoracao_ativa(PASSO_DE_GIRO_DECORACAO_GRAUS),
        Err(ErroDecoracao::SomenteLeitura)
    ));
}

#[test]
fn posicao_e_giro_apos_arrasto_sobrevivem_a_salvar_e_reabrir() {
    let (mut s, id) = sessao_com_mesa([0.0, 2.0, 0.0]);
    s.definir_viewport(1200.0, 800.0);
    s.posicionar_decoracao(id, 800.0, 600.0, 50.0, 0.0).unwrap();
    s.enquadrar_tudo();

    let p0 = pixel_do_ponto(&mut s, [800.0, 600.0, 50.0]);
    let p1 = pixel_do_ponto(&mut s, [1500.0, 1200.0, 50.0]);
    let p2 = pixel_do_ponto(&mut s, [2200.0, 1700.0, 50.0]);
    s.iniciar_arrasto_decoracao(id, p0.0, p0.1).unwrap();
    assert!(s.atualizar_arrasto_decoracao(p1.0, p1.1));
    assert!(s.girar_decoracao_no_arrasto(45.0));
    assert!(s.atualizar_arrasto_decoracao(p2.0, p2.1));
    assert!(s.finalizar_arrasto_decoracao().unwrap());

    let json = serde_json::to_string(s.projeto()).unwrap();
    let projeto: Projeto = serde_json::from_str(&json).unwrap();
    let recursos = recursos_do_arquivo(&s);
    let (s2, avisos) = Sessao::de_arquivo(projeto, &recursos);
    assert!(avisos.is_empty(), "{avisos:?}");
    assert!(perto_da_posicao(&s2, id, (2200.0, 1700.0, 50.0, 45.0)));
    assert_eq!(
        s2.projeto().obter(id).unwrap().posicao,
        s.projeto().obter(id).unwrap().posicao
    );
}

/// Um projeto com um único pavimento, a `elevacao` mm (e o ambiente dele, o que a importação escolhe),
/// e a mesa importada nele. Na obra, a base da mesa está no piso desse pavimento.
fn sessao_com_mesa_no_piso_elevado(elevacao: f64) -> (Sessao, Id<ObjetoMalha>) {
    sessao_com_mesa_no_piso_elevado_com_fundo(elevacao, 0.0)
}

/// Como [`sessao_com_mesa_no_piso_elevado`], com a mesa deslocada `fundo` metros dentro do arquivo (o
/// fundo dela fica fora do zero, em mm não redondos).
fn sessao_com_mesa_no_piso_elevado_com_fundo(
    elevacao: f64,
    fundo: f64,
) -> (Sessao, Id<ObjetoMalha>) {
    let mut projeto = Projeto::novo("Teste");
    projeto
        .transacao("Pavimento", |tx| {
            let nivel = tx.inserir(Nivel {
                nome: "Superior".into(),
                elevacao,
                pe_direito: 2600.0,
                ordem: 0,
                etiquetas: vec![],
            });
            tx.inserir(Ambiente {
                codigo: 0,
                nome: "Sala".into(),
                pe_direito: 2600.0,
                ordem: 0,
                nivel: Some(nivel),
                etiquetas: vec![],
            });
            Ok(())
        })
        .expect("pavimento");
    let glb = glb_caixa(1.0, 0.5, 0.4, [0.0, fundo, 0.0]);
    let mut s = Sessao::com_projeto(projeto);
    let id = s
        .importar_decoracao(&glb, "mesa.glb", &SemRecursos)
        .expect("importa a mesa");
    (s, id)
}

#[test]
fn decoracao_importada_num_pavimento_elevado_assenta_no_piso_dele() {
    let (mut s, id) = sessao_com_mesa_no_piso_elevado(2800.0);
    let (_, _, base, _) = s.posicao_da_decoracao(id).expect("posição da decoração");
    assert!(perto(base, 2800.0), "base na obra: {base}");
    let (minimo, _) = caixa_na_cena(&mut s, id);
    assert!(perto(minimo[2], 2800.0), "base na cena 3D: {}", minimo[2]);
    // Guardada relativa ao piso: a altura da base é zero.
    assert!(perto(
        s.projeto().obter(id).unwrap().posicao.translacao[2],
        0.0
    ));
}

#[test]
fn mover_decoracao_no_piso_elevado_usa_a_altura_da_obra_e_desfaz_num_passo() {
    let (mut s, id) = sessao_com_mesa_no_piso_elevado(2800.0);
    s.posicionar_decoracao(id, 800.0, 600.0, 2900.0, 0.0)
        .expect("mover");
    assert!(perto_da_posicao(&s, id, (800.0, 600.0, 2900.0, 0.0)));
    let (minimo, _) = caixa_na_cena(&mut s, id);
    assert!(perto(minimo[2], 2900.0), "base na cena 3D: {}", minimo[2]);
    // Guardada relativa ao piso: 100 mm acima do piso de 2800.
    assert!(perto(
        s.projeto().obter(id).unwrap().posicao.translacao[2],
        100.0
    ));
    s.desfazer();
    let (_, _, base, _) = s.posicao_da_decoracao(id).expect("posição");
    assert!(perto(base, 2800.0), "depois de desfazer, base: {base}");
}

#[test]
fn arrasto_no_piso_elevado_nao_tira_a_base_do_piso() {
    let (mut s, id) = sessao_com_mesa_no_piso_elevado(2800.0);
    s.definir_viewport(1200.0, 800.0);
    s.posicionar_decoracao(id, 800.0, 600.0, 2800.0, 0.0)
        .expect("assentar");
    s.enquadrar_tudo();
    let p0 = pixel_do_ponto(&mut s, [800.0, 600.0, 2800.0]);
    let p1 = pixel_do_ponto(&mut s, [1500.0, 1200.0, 2800.0]);
    s.iniciar_arrasto_decoracao(id, p0.0, p0.1).unwrap();
    assert!(s.atualizar_arrasto_decoracao(p1.0, p1.1));
    assert!(s.finalizar_arrasto_decoracao().unwrap());
    let (_, _, base, _) = s.posicao_da_decoracao(id).expect("posição");
    assert!(perto(base, 2800.0), "base depois do arrasto: {base}");
    assert!(perto(
        s.projeto().obter(id).unwrap().posicao.translacao[2],
        0.0
    ));
}

#[test]
fn caixa_de_quarentena_da_decoracao_no_piso_elevado_apoia_no_piso() {
    // O bloco isolado na quarentena, sem laudo de tamanho: a caixa laranja é o cubo padrão, com a base
    // no piso do pavimento (2800), não no zero.
    let mut projeto = Projeto::novo("Teste");
    let (ids, _) = projeto
        .transacao("Montar", |tx| {
            let nivel = tx.inserir(Nivel {
                nome: "Superior".into(),
                elevacao: 2800.0,
                pe_direito: 2600.0,
                ordem: 0,
                etiquetas: vec![],
            });
            let ambiente = tx.inserir(Ambiente {
                codigo: 0,
                nome: "Sala".into(),
                pe_direito: 2600.0,
                ordem: 0,
                nivel: Some(nivel),
                etiquetas: vec![],
            });
            let recurso = tx.inserir(Recurso {
                hash: "1111111111111111111111111111111111111111111111111111111111111111".into(),
                extensao: "glb".into(),
                nome_original: "hostil.glb".into(),
            });
            let malha = tx.inserir(ObjetoMalha {
                credito: None,
                parametrico: None,
                ambiente,
                recurso,
                nome: "Sofá isolado".into(),
                posicao: Transformacao::translacao(1000.0, 2000.0, 0.0),
                dicas: None,
                etiquetas: vec![],
                partes_ocultas: vec![],
                mm_por_unidade: None,
                impressoes_das_partes: vec![],
                quarentena: Some(Quarentena {
                    codigos: vec!["B01".into()],
                }),
                partes_em_quarentena: vec![],
                impressoes_das_partes_em_quarentena: vec![],
                liberado_pela_pessoa: false,
                recurso_original: None,
                arquivo_original: None,
                laudo: None,
            });
            Ok(malha)
        })
        .expect("montar");
    let caixas = vista3d::caixas_de_quarentena(&projeto, |_| None);
    let caixa = caixas
        .iter()
        .find(|c| c.referencia == ReferenciaObjeto::Decoracao { malha: ids })
        .expect("caixa de quarentena da decoração");
    assert!(
        perto(caixa.caixa.min[2], 2800.0),
        "base da caixa: {}",
        caixa.caixa.min[2]
    );
}

/// B-1: uma decoração importada com o fundo fora do zero, num piso elevado, que não sai do lugar
/// (soltar sem mover, ou Esc no meio do arrasto) deixa a `posicao` guardada exatamente como estava.
/// Antes, a volta passava por "somar a cota e subtrair a cota", e em ponto flutuante a sobra de
/// ~1e-13 mm recusava o desfazer depois (e o registro não se reaplicava no projeto de antes).
#[test]
fn arrasto_sem_sair_do_lugar_ou_cancelado_nao_mexe_na_posicao_guardada() {
    for elevacao in [0.0, 150.0, 2800.0, 2950.0] {
        for fundo in [0.1234567, 0.0654321] {
            let (mut s, id) = sessao_com_mesa_no_piso_elevado_com_fundo(elevacao, fundo);
            s.definir_viewport(1200.0, 800.0);
            s.enquadrar_tudo();
            let id_cena = id_da_decoracao_na_cena(&mut s, id);
            s.clicar(id_cena, Modificadores::NENHUM);
            s.tomar_registros();
            let antes = s.projeto().clone();
            let guardada_antes = antes.obter(id).unwrap().posicao;
            let (x, y, base, _) = s.posicao_da_decoracao(id).expect("posição");
            let caso = format!("piso {elevacao}, fundo {fundo}");
            let p0 = pixel_do_ponto(&mut s, [x, y, base]);
            let p1 = pixel_do_ponto(&mut s, [x + 500.0, y + 300.0, base]);

            // Solta sem mover: nenhum passo, e a posição guardada é a mesma (igualdade exata).
            s.iniciar_arrasto_decoracao(id, p0.0, p0.1).unwrap();
            assert!(s.atualizar_arrasto_decoracao(p0.0, p0.1), "{caso}");
            assert!(!s.finalizar_arrasto_decoracao().unwrap(), "{caso}");
            assert_eq!(
                s.projeto().obter(id).unwrap().posicao,
                guardada_antes,
                "{caso}"
            );
            assert_eq!(*s.projeto(), antes, "{caso}");
            assert!(s.tomar_registros().is_empty(), "{caso}");

            // Esc no meio do arrasto: o projeto volta exato.
            s.iniciar_arrasto_decoracao(id, p0.0, p0.1).unwrap();
            assert!(s.atualizar_arrasto_decoracao(p1.0, p1.1), "{caso}");
            s.tecla_esc();
            assert_eq!(*s.projeto(), antes, "{caso}");
            assert!(s.tomar_registros().is_empty(), "{caso}");

            // Arrasto de verdade: o registro se reaplica no projeto de antes e o desfazer volta exato.
            s.iniciar_arrasto_decoracao(id, p0.0, p0.1).unwrap();
            assert!(s.atualizar_arrasto_decoracao(p1.0, p1.1), "{caso}");
            assert!(s.finalizar_arrasto_decoracao().unwrap(), "{caso}");
            let registros = s.tomar_registros();
            assert_eq!(registros.len(), 1, "{caso}");
            let mut do_disco = antes.clone();
            do_disco
                .aplicar(&registros[0])
                .unwrap_or_else(|e| panic!("{caso}: o registro não se reaplica: {e:?}"));
            assert_eq!(do_disco, *s.projeto(), "{caso}");
            assert_eq!(s.desfazer().as_deref(), Some("Mover mesa"), "{caso}");
            assert_eq!(*s.projeto(), antes, "{caso}");
        }
    }
}
