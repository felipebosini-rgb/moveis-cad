//! Número fixo da peça (por móvel) e código fixo do ambiente: nascem na transação, nunca são
//! reaproveitados, não mudam quando outras chapas entram, saem ou o recálculo troca a chapa, e
//! o arquivo de antes da numeração fixa é numerado do mesmo jeito em qualquer máquina.

mod comum;

use comum::completo::exemplo_completo;
use comum::*;
use modelo::*;

fn movel_novo(nome: &str) -> Movel {
    Movel {
        proximo_numero_peca: 1,
        ambiente: id(COZINHA),
        nome: nome.into(),
        posicao: Transformacao::identidade(),
        receita: None,
        ajustes: vec![],
        encostado_em: None,
        etiquetas: vec![],
        numero: 0,
    }
}

fn chapa_nova(movel: Id<Movel>, nome: &str) -> Chapa {
    Chapa {
        numero: 0,
        movel,
        nome: Some(nome.into()),
        usinagens: vec![],
        ..comum::completo::chapa_livre()
    }
}

fn chapas_com_numero(p: &Projeto, movel: Id<Movel>) -> Vec<(String, u32)> {
    let mut v: Vec<_> = p
        .chapas_do_movel(movel)
        .map(|(_, c)| (c.nome.clone().unwrap_or_default(), c.numero))
        .collect();
    v.sort();
    v
}

fn projeto_com_movel() -> (Projeto, Id<Movel>) {
    let mut p = exemplo();
    let (m, _) = p
        .transacao("móvel", |tx| Ok(tx.inserir_movel(movel_novo("Balcão"))))
        .unwrap();
    (p, m)
}

#[test]
fn chapa_nova_recebe_o_proximo_numero_do_movel_e_o_contador_so_cresce() {
    let (mut p, m) = projeto_com_movel();
    let ((a, b), reg) = p
        .transacao("duas", |tx| {
            Ok((
                tx.inserir(chapa_nova(m, "a")),
                tx.inserir(chapa_nova(m, "b")),
            ))
        })
        .unwrap();
    assert_eq!(p.obter(a).unwrap().numero, 1);
    assert_eq!(p.obter(b).unwrap().numero, 2);
    assert_eq!(p.obter(m).unwrap().proximo_numero_peca, 3);
    // O registro leva o número e o contador (desfazer e refazer os reproduzem).
    assert!(
        reg.alteracoes
            .iter()
            .any(|x| matches!(x, Alteracao::Moveis(_)))
    );

    // Acrescentar não muda as outras; remover a última e acrescentar outra não reaproveita.
    let (c, _) = p
        .transacao("terceira", |tx| Ok(tx.inserir(chapa_nova(m, "c"))))
        .unwrap();
    assert_eq!(p.obter(c).unwrap().numero, 3);
    p.transacao("remove", |tx| tx.remover(c)).unwrap();
    let (d, _) = p
        .transacao("quarta", |tx| Ok(tx.inserir(chapa_nova(m, "d"))))
        .unwrap();
    assert_eq!(p.obter(d).unwrap().numero, 4, "o 3 não volta");
    assert_eq!(
        chapas_com_numero(&p, m),
        [("a".into(), 1), ("b".into(), 2), ("d".into(), 4)]
    );
}

#[test]
fn cada_movel_conta_as_pecas_dele() {
    let (mut p, m1) = projeto_com_movel();
    let (m2, _) = p
        .transacao("outro", |tx| Ok(tx.inserir_movel(movel_novo("Aéreo"))))
        .unwrap();
    p.transacao("chapas", |tx| {
        tx.inserir(chapa_nova(m1, "x"));
        tx.inserir(chapa_nova(m2, "y"));
        tx.inserir(chapa_nova(m1, "z"));
        Ok(())
    })
    .unwrap();
    assert_eq!(
        chapas_com_numero(&p, m1),
        [("x".into(), 1), ("z".into(), 2)]
    );
    assert_eq!(chapas_com_numero(&p, m2), [("y".into(), 1)]);
}

#[test]
fn copia_de_chapa_e_renumerada_e_nao_fica_repetida() {
    let (mut p, m) = projeto_com_movel();
    let (a, _) = p
        .transacao("a", |tx| Ok(tx.inserir(chapa_nova(m, "a"))))
        .unwrap();
    let (copia, _) = p
        .transacao("cópia", |tx| {
            let c = tx.obter(a).unwrap().clone();
            assert_eq!(c.numero, 1);
            Ok(tx.inserir(c))
        })
        .unwrap();
    assert_eq!(p.obter(copia).unwrap().numero, 2);
    assert_eq!(p.obter(a).unwrap().numero, 1);
    // Número que não é menor que o contador também é refeito.
    let (x, _) = p
        .transacao("fora", |tx| {
            Ok(tx.inserir(Chapa {
                numero: 99,
                ..chapa_nova(m, "x")
            }))
        })
        .unwrap();
    assert_eq!(p.obter(x).unwrap().numero, 3);
}

#[test]
fn chapa_trocada_sem_numero_mantem_o_que_tinha() {
    let (mut p, m) = projeto_com_movel();
    let (a, _) = p
        .transacao("a", |tx| Ok(tx.inserir(chapa_nova(m, "a"))))
        .unwrap();
    p.transacao("b", |tx| Ok(tx.inserir(chapa_nova(m, "b"))))
        .unwrap();
    p.transacao("recalcula", |tx| {
        // Quem refaz a chapa (o motor) monta uma nova, sem número.
        tx.substituir(a, chapa_nova(m, "a refeita"))
    })
    .unwrap();
    let a = p.obter(a).unwrap();
    assert_eq!((a.nome.as_deref(), a.numero), (Some("a refeita"), 1));
    assert_eq!(p.obter(m).unwrap().proximo_numero_peca, 3);
}

#[test]
fn desfazer_e_refazer_levam_o_numero_junto() {
    let (mut p, m) = projeto_com_movel();
    let mut h = Historico::default();
    let (a, r) = p
        .transacao("a", |tx| Ok(tx.inserir(chapa_nova(m, "a"))))
        .unwrap();
    h.registrar(r);
    let ((), r) = p
        .transacao("b", |tx| {
            tx.inserir(chapa_nova(m, "b"));
            Ok(())
        })
        .unwrap();
    h.registrar(r);
    assert_eq!(p.obter(m).unwrap().proximo_numero_peca, 3);
    h.desfazer(&mut p).unwrap();
    assert_eq!(p.obter(m).unwrap().proximo_numero_peca, 2);
    assert_eq!(chapas_com_numero(&p, m), [("a".into(), 1)]);
    h.refazer(&mut p).unwrap();
    assert_eq!(chapas_com_numero(&p, m), [("a".into(), 1), ("b".into(), 2)]);
    h.desfazer(&mut p).unwrap();
    h.desfazer(&mut p).unwrap();
    assert!(p.obter(a).is_none());
    assert_eq!(p.obter(m).unwrap().proximo_numero_peca, 1);
}

#[test]
fn ambiente_novo_ganha_codigo_que_nao_muda_com_a_ordem_nem_volta() {
    let mut p = exemplo();
    let cozinha = id::<Ambiente>(COZINHA);
    let primeiro = p.obter(cozinha).unwrap().codigo;
    assert_eq!(primeiro, 1, "o da cozinha");
    let novo = |nome: &str, ordem: u32| Ambiente {
        nome: nome.into(),
        ordem,
        ..ambiente()
    };
    let ((sala, quarto), _) = p
        .transacao("ambientes", |tx| {
            Ok((tx.inserir(novo("Sala", 2)), tx.inserir(novo("Quarto", 3))))
        })
        .unwrap();
    assert_eq!(p.obter(sala).unwrap().codigo, 2);
    assert_eq!(p.obter(quarto).unwrap().codigo, 3);
    // Mudar a ordem de exibição não muda o código.
    p.transacao("ordem", |tx| {
        tx.alterar(sala, |a| a.ordem = 0)?;
        tx.alterar(cozinha, |a| a.ordem = 9)
    })
    .unwrap();
    assert_eq!(p.obter(sala).unwrap().codigo, 2);
    assert_eq!(p.obter(cozinha).unwrap().codigo, 1);
    // Apagar o último e criar outro não reaproveita o código.
    p.transacao("apaga", |tx| tx.remover(quarto)).unwrap();
    let (varanda, _) = p
        .transacao("varanda", |tx| Ok(tx.inserir(novo("Varanda", 4))))
        .unwrap();
    assert_eq!(p.obter(varanda).unwrap().codigo, 4);
    // Cópia de ambiente (código repetido) é renumerada.
    let (copia, _) = p
        .transacao("cópia", |tx| {
            Ok(tx.inserir(tx.obter(sala).unwrap().clone()))
        })
        .unwrap();
    assert_eq!(p.obter(copia).unwrap().codigo, 5);
    // Ambiente trocado sem código mantém o que tinha.
    p.transacao("troca", |tx| tx.substituir(sala, novo("Sala nova", 2)))
        .unwrap();
    assert_eq!(p.obter(sala).unwrap().codigo, 2);
}

// ------------------------------------------------------------------------------ validação

#[test]
fn validacao_recusa_numero_repetido_fora_do_contador_e_contador_zerado() {
    let (mut p, m) = projeto_com_movel();
    let (a, _) = p
        .transacao("a", |tx| Ok(tx.inserir(chapa_nova(m, "a"))))
        .unwrap();
    p.transacao("b", |tx| Ok(tx.inserir(chapa_nova(m, "b"))))
        .unwrap();

    // `alterar` direto não passa pela regra de "objeto novo": a validação pega.
    let erro = p
        .transacao("repete", |tx| tx.alterar(a, |c| c.numero = 2))
        .unwrap_err();
    assert!(
        matches!(erro, Erro::NumeroDePecaRepetido { numero: 2, .. }),
        "{erro:?}"
    );
    let erro = p
        .transacao("fora", |tx| tx.alterar(a, |c| c.numero = 3))
        .unwrap_err();
    assert!(
        matches!(
            erro,
            Erro::NumeroDePecaForaDoContador {
                numero: 3,
                proximo: 3,
                ..
            }
        ),
        "{erro:?}"
    );
    let erro = p
        .transacao("zero", |tx| tx.alterar(m, |m| m.proximo_numero_peca = 0))
        .unwrap_err();
    assert!(
        matches!(erro, Erro::ContadorDePecasZerado { .. }),
        "{erro:?}"
    );

    let cozinha = id::<Ambiente>(COZINHA);
    let erro = p
        .transacao("código fora", |tx| tx.alterar(cozinha, |a| a.codigo = 50))
        .unwrap_err();
    assert!(
        matches!(
            erro,
            Erro::CodigoDeAmbienteForaDoContador { codigo: 50, .. }
        ),
        "{erro:?}"
    );
    let erro = p
        .transacao("contador de ambientes", |tx| {
            tx.alterar_meta(|m| m.proximo_codigo_ambiente = 0);
            Ok(())
        })
        .unwrap_err();
    assert!(matches!(erro, Erro::ContadorDeAmbientesZerado), "{erro:?}");
    // Nada disso mudou o projeto.
    assert_eq!(chapas_com_numero(&p, m), [("a".into(), 1), ("b".into(), 2)]);
}

#[test]
fn validacao_recusa_codigo_de_ambiente_repetido() {
    let mut p = exemplo();
    let novo = Ambiente {
        nome: "Sala".into(),
        ordem: 2,
        ..ambiente()
    };
    let (sala, _) = p.transacao("sala", |tx| Ok(tx.inserir(novo))).unwrap();
    let erro = p
        .transacao("repete", |tx| tx.alterar(sala, |a| a.codigo = 1))
        .unwrap_err();
    assert!(
        matches!(erro, Erro::CodigoDeAmbienteRepetido { codigo: 1, .. }),
        "{erro:?}"
    );
}

// ------------------------------------------------------------------------------ arquivo antigo

/// Caminhos em que dois JSON diferem (para a falha dizer onde, sem despejar o projeto).
fn diferenca_de_json(
    caminho: &str,
    a: &serde_json::Value,
    b: &serde_json::Value,
    saida: &mut Vec<String>,
) {
    use serde_json::Value::Object;
    match (a, b) {
        (Object(x), Object(y)) => {
            for chave in x
                .keys()
                .chain(y.keys())
                .collect::<std::collections::BTreeSet<_>>()
            {
                let aqui = format!("{caminho}/{chave}");
                match (x.get(chave), y.get(chave)) {
                    (Some(i), Some(j)) => diferenca_de_json(&aqui, i, j, saida),
                    (i, j) => saida.push(format!("{aqui}: {i:?} x {j:?}")),
                }
            }
        }
        _ if a != b => saida.push(format!("{caminho}: {a} x {b}")),
        _ => {}
    }
}

fn ler(nome: &str) -> String {
    let caminho = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests/dados")
        .join(nome);
    std::fs::read_to_string(caminho).expect("arquivo de exemplo")
}

#[test]
fn arquivo_de_antes_da_numeracao_fixa_abre_e_e_numerado_como_o_exemplo_de_hoje() {
    let mut antigo = projeto_de_v3(&ler("projeto-v3-antes-da-numeracao-fixa.json"));
    assert!(antigo.ambientes().iter().all(|(_, a)| a.codigo == 0));
    assert!(antigo.chapas().iter().all(|(_, c)| c.numero == 0));
    assert!(
        antigo
            .moveis()
            .iter()
            .all(|(_, m)| m.proximo_numero_peca == 1)
    );
    assert_eq!(antigo.meta().proximo_codigo_ambiente, 1);

    let (quantos, _) = antigo
        .transacao("numerar", |tx| Ok(tx.numerar_pendentes()))
        .expect("numera");
    assert!(quantos > 0);
    // O exemplo de hoje deixa o balcão sem número de propósito; a migração dá o 4.
    let mut esperado = serde_json::to_value(exemplo_completo()).unwrap();
    esperado["meta"]["proximo_numero_movel"] = 5.into();
    esperado["moveis"][id::<Movel>(40).to_string()]["numero"] = 4.into();
    // O arquivo antigo (v3) não tem o balcão de pia sem fundo, acrescentado ao exemplo na v4.
    esperado["moveis"]
        .as_object_mut()
        .unwrap()
        .remove(&id::<Movel>(comum::completo::PIA).to_string());
    // Nem o pistão do aéreo basculante (item, frente e nota de ferragem): acrescentado ao
    // exemplo antes da v4 sair, sem mudar o número da versão (campo aditivo).
    esperado["itens_ferragem"]
        .as_object_mut()
        .unwrap()
        .remove(&id::<ItemFerragem>(comum::PISTAO).to_string());
    for movel in esperado["moveis"].as_object_mut().unwrap().values_mut() {
        let frentes = movel.pointer_mut("/receita/frentes");
        for frente in frentes.and_then(|f| f.as_array_mut()).into_iter().flatten() {
            frente.as_object_mut().unwrap().remove("pistao");
        }
        if let Some(ajustes) = movel.get_mut("ajustes").and_then(|a| a.as_array_mut()) {
            ajustes.retain(|a| a["alvo"]["valor"]["tipo"] != "pistao");
        }
        // A folga de encaixe (F9) também é aditiva: o arquivo antigo abre com os 5 mm iniciais,
        // e o exemplo de hoje tem 8 mm no aéreo.
        if let Some(folga) = movel.pointer_mut("/receita/padrao/folga_de_encaixe") {
            *folga = 5.0.into();
        }
    }
    let migrado = serde_json::to_value(&antigo).unwrap();
    let mut diferencas = Vec::new();
    diferenca_de_json("", &migrado, &esperado, &mut diferencas);
    assert!(
        diferencas.is_empty(),
        "a numeração do arquivo antigo difere da de hoje: {diferencas:#?}"
    );
    // Numerar de novo não faz nada.
    let (de_novo, registro) = antigo
        .transacao("de novo", |tx| Ok(tx.numerar_pendentes()))
        .unwrap();
    assert_eq!(de_novo, 0);
    assert!(registro.e_vazio());
}

#[test]
fn chapa_de_arquivo_antigo_tocada_ganha_numero_depois_das_numeradas() {
    let (mut p, m) = projeto_com_movel();
    // Chapa vinda de arquivo antigo: sem número, e o contador do móvel em 1.
    let json = serde_json::to_value(&p).unwrap();
    let mut json = json;
    let id_chapa = id::<Chapa>(7000);
    json["chapas"][id_chapa.to_string()] = serde_json::to_value(chapa_nova(m, "velha")).unwrap();
    p = serde_json::from_value(json).expect("antigo abre");
    assert_eq!(p.obter(id_chapa).unwrap().numero, 0);
    p.transacao("nova", |tx| Ok(tx.inserir(chapa_nova(m, "nova"))))
        .unwrap();
    // A velha só é numerada quando alguém a toca ou na migração; a nova não pula ninguém.
    p.transacao("toca", |tx| tx.alterar(id_chapa, |c| c.largura = mm(300.0)))
        .unwrap();
    assert_eq!(
        chapas_com_numero(&p, m),
        [("nova".into(), 1), ("velha".into(), 2)]
    );
}

#[test]
fn valores_de_partida_da_numeracao_fixa_nao_sao_gravados() {
    let p = Projeto::novo("vazio");
    let v = serde_json::to_value(&p).unwrap();
    assert!(v["meta"].get("proximo_codigo_ambiente").is_none());
    let (p, m) = projeto_com_movel();
    let v = serde_json::to_value(&p).unwrap();
    assert!(
        v["moveis"][m.to_string()]
            .get("proximo_numero_peca")
            .is_none()
    );
}
