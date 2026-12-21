//! Modelo livre no arquivo (etapa 1B): a geometria em `modelos_livres/<id>.json` (fora do
//! `projeto.json`), a conferência de entradas órfãs, faltando e mal formadas, os limites de JSON, a
//! medida antes de gravar e a recuperação de uma operação de geometria pelo diário.

mod comum;

use std::collections::BTreeMap;

use arquivo::*;
use comum::*;
use modelo::{Ambiente, GeometriaLivre, Id, ObjetoLivre, Projeto, Transformacao, Uuid};
use serde_json::json;

fn geometria(v: serde_json::Value) -> GeometriaLivre {
    serde_json::from_value(v).expect("geometria de teste")
}

/// Uma caixa com vértices, uma face com furo, um grupo e um material.
fn caixa() -> GeometriaLivre {
    geometria(json!({
        "formato": 1,
        "next_id": 9,
        "vertices": {
            "1": {"p": [0.0, 0.0, 0.0]},
            "2": {"p": [1.0, 0.0, 0.0]},
            "3": {"p": [1.0, 1.0, 0.0]},
            "4": {"p": [0.0, 1.0, 0.0]}
        },
        "edges": {"5": {"a": 1, "b": 2}},
        "faces": {"6": {"outer": [1, 2, 3, 4], "holes": [], "material": "madeira"}},
        "groups": {"7": {"name": "tampo"}},
        "materials": {"madeira": {"color": [0.6, 0.4, 0.2], "opacity": 1.0}},
        "active_group": null,
        "units": "m"
    }))
}

/// O projeto da cena (o `projeto_completo`) mais um modelo livre no primeiro ambiente.
fn projeto_com_modelo() -> (Projeto, Id<ObjetoLivre>) {
    let mut p = projeto_completo();
    let ambiente: Id<Ambiente> = p.ambientes().iter().next().map(|(id, _)| id).unwrap();
    let (id, _) = p
        .transacao("modelo livre", |tx| {
            Ok(tx.inserir(ObjetoLivre {
                ambiente,
                nome: "Tampo".into(),
                posicao: Transformacao::identidade(),
                geometria: caixa(),
                etiquetas: Vec::new(),
            }))
        })
        .unwrap();
    (p, id)
}

fn pacote(projeto: Projeto) -> Pacote {
    Pacote {
        manifesto: manifesto_fixo(),
        projeto,
        miniatura: None,
        recursos: BTreeMap::new(),
        recursos_corrompidos: Vec::new(),
        laudos: BTreeMap::new(),
    }
}

fn entrada<'a>(entradas: &'a [Entrada], nome: &str) -> &'a Entrada {
    entradas
        .iter()
        .find(|e| e.nome == nome)
        .unwrap_or_else(|| panic!("falta {nome}"))
}

fn sem_entrada(entradas: &[Entrada], nome: &str) -> Vec<Entrada> {
    entradas
        .iter()
        .filter(|e| e.nome != nome)
        .cloned()
        .collect()
}

fn trocar(entradas: &mut [Entrada], nome: &str, bytes: Vec<u8>) {
    entradas.iter_mut().find(|e| e.nome == nome).unwrap().bytes = bytes;
}

#[test]
fn geometria_vai_em_entrada_propria_e_o_projeto_fica_sem_ela() {
    let (p, id) = projeto_com_modelo();
    let entradas = pacote(p.clone()).para_entradas().unwrap();
    let nome = format!("modelos_livres/{}.json", id.uuid().hyphenated());
    let geo: serde_json::Value = serde_json::from_slice(&entrada(&entradas, &nome).bytes).unwrap();
    assert_eq!(geo["formato"], 1);
    assert_eq!(geo["vertices"]["2"]["p"][0], 1.0);
    let projeto: serde_json::Value =
        serde_json::from_slice(&entrada(&entradas, NOME_PROJETO).bytes).unwrap();
    let objeto = &projeto["modelos_livres"][id.uuid().hyphenated().to_string()];
    assert_eq!(objeto["nome"], "Tampo");
    assert!(
        objeto.get("geometria").is_none(),
        "a geometria não fica no projeto"
    );
    // Ida e volta: o mesmo projeto.
    let lido = Pacote::de_entradas(entradas, &Limites::default()).unwrap();
    assert_eq!(lido.projeto, p);
}

#[test]
fn entrada_de_modelo_orfa_e_recusada() {
    let (p, _) = projeto_com_modelo();
    let mut entradas = pacote(p).para_entradas().unwrap();
    let outro = Uuid::from_u128(0xabc);
    entradas.push(Entrada {
        nome: format!("modelos_livres/{}.json", outro.hyphenated()),
        bytes: b"{\"formato\":1}".to_vec(),
    });
    let erro = Pacote::de_entradas(entradas, &Limites::default()).unwrap_err();
    assert!(
        matches!(erro, ErroPacote::ModeloLivreInvalido { .. }),
        "{erro:?}"
    );
}

#[test]
fn modelo_sem_entrada_e_recusado() {
    let (p, id) = projeto_com_modelo();
    let entradas = pacote(p).para_entradas().unwrap();
    let nome = format!("modelos_livres/{}.json", id.uuid().hyphenated());
    let sem = sem_entrada(&entradas, &nome);
    let erro = Pacote::de_entradas(sem, &Limites::default()).unwrap_err();
    assert!(
        matches!(erro, ErroPacote::EntradaAusente { .. }),
        "{erro:?}"
    );
}

#[test]
fn geometria_dentro_do_projeto_e_recusada() {
    let (p, id) = projeto_com_modelo();
    let mut entradas = pacote(p).para_entradas().unwrap();
    let mut projeto: serde_json::Value =
        serde_json::from_slice(&entrada(&entradas, NOME_PROJETO).bytes).unwrap();
    projeto["modelos_livres"][id.uuid().hyphenated().to_string()]["geometria"] =
        json!({"formato": 1});
    trocar(
        &mut entradas,
        NOME_PROJETO,
        serde_json::to_vec(&projeto).unwrap(),
    );
    let erro = Pacote::de_entradas(entradas, &Limites::default()).unwrap_err();
    assert!(
        matches!(erro, ErroPacote::ModeloLivreInvalido { .. }),
        "{erro:?}"
    );
}

#[test]
fn nome_de_entrada_de_modelo_que_nao_e_json_e_recusado() {
    let (p, id) = projeto_com_modelo();
    let mut entradas = pacote(p).para_entradas().unwrap();
    let nome = format!("modelos_livres/{}.json", id.uuid().hyphenated());
    entradas.iter_mut().find(|e| e.nome == nome).unwrap().nome =
        format!("modelos_livres/{}.txt", id.uuid().hyphenated());
    let erro = Pacote::de_entradas(entradas, &Limites::default()).unwrap_err();
    assert!(
        matches!(erro, ErroPacote::ModeloLivreInvalido { .. }),
        "{erro:?}"
    );
}

#[test]
fn geometria_que_passa_do_limite_de_json_por_entrada_e_recusada() {
    let (p, id) = projeto_com_modelo();
    let entradas = pacote(p).para_entradas().unwrap();
    let nome = format!("modelos_livres/{}.json", id.uuid().hyphenated());
    let tamanho = entrada(&entradas, &nome).bytes.len() as u64;
    let pequeno = Limites {
        max_entrada_json: tamanho - 1,
        ..Limites::default()
    };
    let erro = Pacote::de_entradas(entradas, &pequeno).unwrap_err();
    assert!(matches!(erro, ErroPacote::EntradaGrande { .. }), "{erro:?}");
}

#[test]
fn a_geometria_conta_no_total_de_json() {
    let (p, id) = projeto_com_modelo();
    let entradas = pacote(p).para_entradas().unwrap();
    let nome = format!("modelos_livres/{}.json", id.uuid().hyphenated());
    let tamanho: u64 = entradas
        .iter()
        .filter(|e| e.nome.ends_with(".json") && e.nome != NOME_MANIFESTO)
        .map(|e| e.bytes.len() as u64)
        .sum();
    let apertado = Limites {
        max_total_json: tamanho - 1,
        ..Limites::default()
    };
    assert!(Limites::e_json(&nome));
    let erro = Pacote::de_entradas(entradas, &apertado).unwrap_err();
    assert!(matches!(erro, ErroPacote::JsonGrande { .. }), "{erro:?}");
}

#[test]
fn ocupacao_antes_de_gravar_cobre_o_que_a_gravacao_escreve() {
    let (p, _) = projeto_com_modelo();
    let sem = projeto_completo();
    let entradas = pacote(p.clone()).para_entradas().unwrap();
    let real: u64 = entradas
        .iter()
        .filter(|e| e.nome.ends_with(".json") && e.nome != NOME_MANIFESTO)
        .map(|e| e.bytes.len() as u64)
        .sum();
    let objeto = p.vista().modelos_livres().iter().next().unwrap().1.clone();
    let medida = ocupacao_json_com_modelo_livre(&sem, &objeto).unwrap();
    assert!(medida.desenho > 0);
    assert!(
        medida.total + RESERVA_DO_MANIFESTO >= real,
        "medido {} e real {real}",
        medida.total
    );
}

#[test]
fn diario_recupera_operacoes_de_geometria() {
    let (base, _) = projeto_com_modelo();
    let (pasta, relogio, mut a) = preparar_geometria("geometria-diario", base);
    let mut p = a.projeto.clone();
    let id = p.vista().modelos_livres().iter().next().unwrap().0;
    // Puxar um vértice, apagar uma aresta e mover o objeto por fora.
    let passos = [
        p.transacao("puxar", |tx| {
            tx.alterar(id, |o| {
                if let Some(modelo::Secao::Tabela(t)) = o.geometria.secoes.get_mut("vertices") {
                    std::sync::Arc::make_mut(t).insert(
                        "3".to_owned(),
                        modelo::ValorLivre::novo(json!({"p": [1.0, 2.0, 0.0]})),
                    );
                }
            })
        })
        .unwrap()
        .1,
        p.transacao("apagar aresta", |tx| {
            tx.alterar(id, |o| {
                if let Some(modelo::Secao::Tabela(t)) = o.geometria.secoes.get_mut("edges") {
                    std::sync::Arc::make_mut(t).remove("5");
                }
            })
        })
        .unwrap()
        .1,
        p.transacao("mover", |tx| {
            tx.alterar(id, |o| o.posicao.translacao[0] = 3.0)
        })
        .unwrap()
        .1,
    ];
    for r in &passos {
        a.documento.registrar(r).unwrap();
    }
    queda(a);

    let b = pendente(reabrir_geometria(&pasta, &relogio));
    assert!(matches!(
        b.situacao(),
        SituacaoRecuperacao::Disponivel { passos: 3, .. }
    ));
    let b = b.aplicar().unwrap();
    assert_eq!(b.projeto, p);
}

fn preparar_geometria(nome: &str, projeto: Projeto) -> (PastaTemp, RelogioFalso, Aberto) {
    let pasta = PastaTemp::nova(nome);
    let relogio = RelogioFalso::novo();
    let a = criar_e_abrir(
        &pasta.caminho("obra.axarq"),
        &projeto,
        configuracao(&relogio),
    );
    (pasta, relogio, a)
}

fn reabrir_geometria(pasta: &PastaTemp, relogio: &RelogioFalso) -> Abertura {
    Documento::abrir(&pasta.caminho("obra.axarq"), configuracao(relogio)).unwrap()
}
