//! Botão "Corrigir" do painel (N3): o B07 (recentrar) compensa a posição do bloco no objeto, para
//! que ele não saia do lugar no mundo, e a unidade do recurso novo fica certa.

use std::collections::BTreeMap;

use editor::Sessao;
use modelo::{Ambiente, Etiqueta, Id, ObjetoMalha, Projeto, Recurso, Transformacao};
use sha2::{Digest, Sha256};

fn sha(b: &[u8]) -> String {
    Sha256::digest(b)
        .iter()
        .map(|x| format!("{x:02x}"))
        .collect()
}

fn sessao_com_obj(obj: &str) -> (Sessao, Id<ObjetoMalha>) {
    sessao_com_obj_em(obj, None)
}

fn sessao_com_obj_em(obj: &str, mm_por_unidade: Option<f64>) -> (Sessao, Id<ObjetoMalha>) {
    let bytes = obj.as_bytes().to_vec();
    let hash = sha(&bytes);
    let mut projeto = Projeto::novo("Corrigir");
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
            tx.inserir(Etiqueta {
                nome: "D".into(),
                visivel: true,
                cor: [1, 1, 1],
            });
            let rec = tx.inserir(Recurso {
                hash: hash.clone(),
                extensao: "obj".into(),
                nome_original: "b.obj".into(),
            });
            id = tx.inserir(ObjetoMalha {
                // Com crédito do acervo: corrigir a malha tem de dizer isso no `alterado`.
                credito: Some(modelo::CreditoDoObjeto {
                    titulo: "Bloco original".into(),
                    autor: "Maria de Teste".into(),
                    url: "https://exemplo.org/bloco".into(),
                    licenca: "CC-BY-4.0".into(),
                    alterado: "malha sem mudança; cor ajustada".into(),
                    fonte: "Exemplo".into(),
                    aviso: None,
                }),
                parametrico: None,
                ambiente: amb,
                recurso: rec,
                nome: "Bloco".into(),
                posicao: Transformacao::translacao(500.0, 200.0, 0.0),
                dicas: None,
                etiquetas: vec![],
                partes_ocultas: vec![],
                mm_por_unidade,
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
    let mut recursos = BTreeMap::new();
    recursos.insert(format!("{hash}.obj"), bytes);
    let (s, _) = Sessao::de_arquivo(projeto, &recursos);
    (s, id)
}

/// Cubo de 100 mm a 20 km da origem (em X): o B07 recentra a malha.
fn cubo_longe_da_origem() -> String {
    let mut obj = String::from("o C\n");
    let x0 = 20_000_000.0;
    for v in [
        [0., 0., 0.],
        [100., 0., 0.],
        [100., 100., 0.],
        [0., 100., 0.],
        [0., 0., 100.],
        [100., 0., 100.],
        [100., 100., 100.],
        [0., 100., 100.],
    ] {
        obj.push_str(&format!("v {} {} {}\n", v[0] + x0, v[1], v[2]));
    }
    for f in [
        "1 3 2", "1 4 3", "5 6 7", "5 7 8", "1 2 6", "1 6 5", "2 3 7", "2 7 6", "3 4 8", "3 8 7",
        "4 1 5", "4 5 8",
    ] {
        obj.push_str(&format!("f {f}\n"));
    }
    obj
}

/// Mínimo da caixa do bloco no mundo (depois da posição do objeto).
fn minimo_no_mundo(s: &mut Sessao, id: Id<ObjetoMalha>) -> [f64; 3] {
    let c = s.cena_da_obra();
    let o = c
        .objetos
        .iter()
        .find(|o| o.referencia == vista3d::ReferenciaObjeto::Decoracao { malha: id })
        .expect("bloco na cena");
    let mut mn = [f64::INFINITY; 3];
    for p in &o.malha.posicoes {
        for k in 0..3 {
            mn[k] = mn[k].min(p[k]);
        }
    }
    mn
}

#[test]
fn corrigir_bloco_b07_nao_tira_o_bloco_do_lugar() {
    let (mut s, id) = sessao_com_obj(&cubo_longe_da_origem());
    let antes = minimo_no_mundo(&mut s, id);
    s.corrigir_bloco(id).expect("corrigir");
    let depois = minimo_no_mundo(&mut s, id);
    for k in 0..3 {
        assert!(
            (antes[k] - depois[k]).abs() < 0.01,
            "o bloco saiu do lugar ao Corrigir (B07 sem compensar a posição): antes={antes:?} depois={depois:?}"
        );
    }
}

#[test]
fn corrigir_bloco_acerta_a_unidade_do_recurso_novo() {
    // OBJ em centímetros (10 mm por unidade): a versão limpa é em metros.
    let (mut s, id) = sessao_com_obj_em(&cubo_longe_da_origem(), Some(10.0));
    s.corrigir_bloco(id).expect("corrigir");
    let obj = s.projeto().obter(id).expect("bloco").clone();
    let rec = s.projeto().obter(obj.recurso).expect("recurso");
    assert_eq!(rec.extensao, "glb", "a versão limpa é GLB");
    assert_eq!(
        obj.mm_por_unidade, None,
        "a versão limpa é GLB em metros: a unidade antiga do OBJ não pode ficar no bloco"
    );
}

/// O cálculo do Corrigir sai da sessão: a entrada e a saída podem ir para uma thread de trabalho.
#[test]
fn calculo_do_corrigir_pode_ir_para_outra_thread() {
    fn enviavel<T: Send>(_: &T) {}
    let (s, id) = sessao_com_obj(&cubo_longe_da_origem());
    let entrada = s.preparar_correcao_bloco(id).expect("preparar");
    enviavel(&entrada);
    let saida = std::thread::spawn(move || entrada.calcular())
        .join()
        .expect("a thread do cálculo não entrou em pânico")
        .expect("calcular");
    assert!(matches!(saida, editor::CalculoCorrecaoBloco::Pronto(_)));
}

/// Se o bloco mudou enquanto a correção era calculada, a aplicação recusa e não grava nada: a
/// edição da pessoa fica, e o bloco não sai da quarentena por cima dela.
#[test]
fn aplicar_correcao_recusa_bloco_que_mudou_durante_o_calculo() {
    let (mut s, id) = sessao_com_obj(&cubo_longe_da_origem());
    let entrada = s.preparar_correcao_bloco(id).expect("preparar");
    let saida = match entrada.calcular().expect("calcular") {
        editor::CalculoCorrecaoBloco::Pronto(saida) => *saida,
        editor::CalculoCorrecaoBloco::Resultado(r) => panic!("havia correção a fazer: {r:?}"),
    };
    // A pessoa põe o bloco em quarentena enquanto o cálculo estaria rodando.
    s.por_em_quarentena(id, vec!["B19".into()])
        .expect("edição do usuário");
    let recurso_antes = s.projeto().obter(id).expect("bloco").recurso;

    let r = s.aplicar_correcao_bloco(saida);
    assert!(
        r.is_err(),
        "a correção calculada sobre outra versão foi aplicada"
    );
    let obj = s.projeto().obter(id).expect("bloco");
    assert_eq!(
        obj.quarentena.as_ref().map(|q| q.codigos.clone()),
        Some(vec!["B19".to_string()]),
        "a edição feita durante o cálculo foi sobrescrita"
    );
    assert_eq!(
        obj.recurso, recurso_antes,
        "o recurso mudou apesar da recusa"
    );
}

/// O Corrigir troca o arquivo do bloco, então a receita de um eletrodoméstico gerado por medida
/// sai junto (a malha não é mais a da receita). O desfazer devolve a receita e o bloco de antes.
#[test]
fn corrigir_zera_a_receita_do_eletrodomestico_e_o_desfazer_devolve() {
    let mut s = editor::Sessao::nova();
    let receita = objetos::padrao(&modelo::TipoParametrico::Geladeira {
        portas: modelo::PortasDaGeladeira::Duplex,
    });
    let id = s
        .inserir_objeto_parametrico(receita, None)
        .expect("inserir a geladeira");
    s.por_em_quarentena(id, vec!["B19".into()])
        .expect("pôr em quarentena");
    assert_eq!(s.objeto_parametrico(id), Some(receita));

    let r = s.corrigir_bloco(id).expect("corrigir");
    assert!(
        matches!(r, editor::ResultadoCorrecaoBloco::Corrigido { .. }),
        "a geladeira gerada deveria ser corrigida: {r:?}"
    );
    assert_eq!(
        s.objeto_parametrico(id),
        None,
        "o Corrigir trocou o arquivo: a receita não vale mais"
    );

    assert!(s.desfazer().is_some(), "há o passo do Corrigir");
    assert_eq!(
        s.objeto_parametrico(id),
        Some(receita),
        "o desfazer devolve a receita"
    );
}

#[test]
fn corrigir_soma_malha_corrigida_no_credito_uma_vez_e_desfazer_devolve() {
    let (mut s, id) = sessao_com_obj(&cubo_longe_da_origem());
    let alterado = |s: &Sessao| {
        s.projeto()
            .obter(id)
            .and_then(|o| o.credito.as_ref().map(|c| c.alterado.clone()))
    };
    s.corrigir_bloco(id).expect("corrigir");
    assert_eq!(
        alterado(&s).as_deref(),
        Some("cor ajustada; malha corrigida no Axiordos Arq"),
        "a malha mudou: a frase sem mudança sai e o trecho entra uma vez"
    );
    s.desfazer().expect("desfaz a correção");
    assert_eq!(
        alterado(&s).as_deref(),
        Some("malha sem mudança; cor ajustada"),
        "desfazer devolve o texto do licenciador"
    );
}

/// Põe `malha` como a referência do arquiteto: uma remessa sem encaixe e sem travar, com um índice de
/// blocos inventado. O objeto da malha não muda; só passa a ser do arquiteto.
fn virar_referencia(s: &mut Sessao, malha: Id<ObjetoMalha>) {
    s.aplicar_no_projeto(|p| {
        p.transacao("Remessa de teste", move |tx| {
            let indice = tx.inserir(Recurso {
                nome_original: "indice.json".into(),
                extensao: "json".into(),
                hash: "a".repeat(64),
            });
            tx.inserir(modelo::Remessa {
                arquivo: modelo::ArquivoRecebido::novo("arquiteto.obj", 2048, "b".repeat(64)),
                data: "2026-12-31".into(),
                de_quem: "Escritório Exemplo".into(),
                observacao: String::new(),
                substitui: None,
                malha: Some(malha),
                deslocamento: modelo::Vetor3D::novo(0.0, 0.0, 0.0),
                encaixe: None,
                travada: false,
                indice,
                quantidade_de_blocos: 1,
                blocos_da_marcenaria: Vec::new(),
            });
            Ok(())
        })
    })
    .expect("remessa do arquiteto");
}

/// Se o bloco vira a referência do arquiteto depois do cálculo da correção, a aplicação recusa e não grava
/// nada: nem o recurso nem o histórico mudam.
#[test]
fn aplicar_correcao_com_pedido_feito_antes_da_referencia_recusa_e_nada_muda() {
    let (mut s, id) = sessao_com_obj(&cubo_longe_da_origem());
    let entrada = s.preparar_correcao_bloco(id).expect("preparar");
    let saida = match entrada.calcular().expect("calcular") {
        editor::CalculoCorrecaoBloco::Pronto(saida) => *saida,
        editor::CalculoCorrecaoBloco::Resultado(r) => panic!("havia correção a fazer: {r:?}"),
    };
    virar_referencia(&mut s, id);
    let antes = serde_json::to_string(s.projeto()).expect("projeto em JSON");
    let passos_antes = s.historico().passos_desfazer();

    let erro = match s.aplicar_correcao_bloco(saida) {
        Err(e) => e,
        Ok(_) => panic!("a correção calculada antes da referência foi aplicada"),
    };
    assert!(erro.to_string().contains("modelo do arquiteto"), "{erro}");
    assert_eq!(
        serde_json::to_string(s.projeto()).expect("projeto em JSON"),
        antes,
        "o projeto fica idêntico"
    );
    assert_eq!(
        s.historico().passos_desfazer(),
        passos_antes,
        "nenhum passo novo"
    );
}
