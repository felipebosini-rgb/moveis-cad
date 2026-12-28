//! Modelo livre no arquivo (etapa 1B): a geometria em `modelos_livres/<id>.json` (fora do
//! `projeto.json`), a conferência de entradas órfãs, faltando e mal formadas, os limites de JSON, a
//! medida antes de gravar e a recuperação de uma operação de geometria pelo diário.

mod comum;

use std::collections::{BTreeMap, BTreeSet};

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

/// A pintura pelo diário: a primeira face vai ao material `nome` e a célula dele entra em `materials`, na mesma
/// passada; a célula de `sai`, se houver, sai. Assim a troca de A por B é um passo só.
fn pintar_a_primeira_face(
    o: &mut ObjetoLivre,
    nome: &str,
    sai: Option<&str>,
    cela: &serde_json::Value,
) {
    let Some(modelo::Secao::Tabela(faces)) = o.geometria.secoes.get_mut("faces") else {
        panic!("o exemplo tem a tabela de faces");
    };
    let faces = std::sync::Arc::make_mut(faces);
    let primeira = faces.keys().next().cloned().expect("uma face");
    let mut valor = faces[&primeira].valor().expect("JSON da face");
    valor["material"] = json!(nome);
    faces.insert(primeira, modelo::ValorLivre::novo(valor));
    let Some(modelo::Secao::Tabela(materiais)) = o.geometria.secoes.get_mut("materials") else {
        panic!("o exemplo tem a tabela de materiais");
    };
    let materiais = std::sync::Arc::make_mut(materiais);
    if let Some(antigo) = sai {
        materiais.remove(antigo);
    }
    materiais.insert(nome.to_owned(), modelo::ValorLivre::novo(cela.clone()));
}

/// Pintar de A e depois de B, com queda no meio: a recuperação do diário leva o objeto ao estado de B, sem a
/// entrada de A.
#[test]
fn diario_recupera_a_pintura() {
    let (base, id) = projeto_com_modelo();
    let (pasta, relogio, mut a) = preparar_geometria("geometria-pintura", base);
    let mut p = a.projeto.clone();
    let ma: Id<modelo::Material> = Id::novo();
    let mb: Id<modelo::Material> = Id::novo();
    let nome_a = modelo::nome_do_material_do_projeto(ma);
    let nome_b = modelo::nome_do_material_do_projeto(mb);
    let cela =
        json!({"color": [0.2, 0.4, 0.6], "texture": null, "opacity": 1.0, "roughness": null});
    let passos = [
        p.transacao("pintar de A", |tx| {
            tx.alterar(id, |o| {
                pintar_a_primeira_face(o, nome_a.as_str(), None, &cela)
            })
        })
        .unwrap()
        .1,
        p.transacao("pintar de B", |tx| {
            tx.alterar(id, |o| {
                pintar_a_primeira_face(o, nome_b.as_str(), Some(nome_a.as_str()), &cela)
            })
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
        SituacaoRecuperacao::Disponivel { passos: 2, .. }
    ));
    let b = b.aplicar().unwrap();
    assert_eq!(b.projeto, p);
    let materiais: BTreeSet<Id<modelo::Material>> = b
        .projeto
        .vista()
        .modelos_livres()
        .iter()
        .find(|(objeto, _)| *objeto == id)
        .map(|(_, o)| o.geometria.materiais_do_projeto())
        .expect("o objeto");
    assert_eq!(materiais, BTreeSet::from([mb]));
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

/// Os limites do iPad (`web::LIMITES_IPAD`, copiados aqui porque `arquivo` não depende de `web`).
const LIMITES_IPAD: Limites = Limites {
    max_entrada: 64 << 20,
    max_entrada_json: 32 << 20,
    max_total_json: 64 << 20,
    max_total: 256 << 20,
    max_entradas: 10_000,
};

/// Um objeto com uma célula de texto de `mib` MiB (o peso de JSON é o do texto).
fn objeto_de_mib(ambiente: Id<Ambiente>, nome: &str, mib: usize) -> ObjetoLivre {
    let mut g = caixa();
    g.secoes.insert(
        "texto".to_owned(),
        modelo::Secao::Tabela(std::sync::Arc::new(std::collections::BTreeMap::from([(
            "1".to_owned(),
            modelo::ValorLivre::novo(json!("x".repeat(mib << 20))),
        )]))),
    );
    ObjetoLivre {
        ambiente,
        nome: nome.to_owned(),
        posicao: Transformacao::identidade(),
        geometria: g,
        etiquetas: Vec::new(),
    }
}

/// Uma geometria de exatamente `n` bytes de JSON (uma célula de texto com o que falta).
fn geometria_de_bytes(n: usize) -> GeometriaLivre {
    let com = |m: usize| {
        let mut g = GeometriaLivre::vazia();
        g.secoes.insert(
            "tab".to_owned(),
            modelo::Secao::Tabela(std::sync::Arc::new(std::collections::BTreeMap::from([(
                "ch".to_owned(),
                modelo::ValorLivre::novo(json!("x".repeat(m))),
            )]))),
        );
        g
    };
    let base = com(0).bytes_json();
    let g = com(n - base);
    assert_eq!(g.bytes_json(), n);
    g
}

/// Tudo o que os tetos aceitam salva e reabre, com os limites do iPad e com o padrão: um objeto
/// de 16 MiB (abaixo do teto de 24 MiB por objeto) e dois de 7 MiB (30 MiB no total, abaixo de
/// 32 MiB menos 4 KiB). O arquivo grava a geometria compacta (sem indentação).
#[test]
fn o_que_os_tetos_aceitam_salva_e_reabre() {
    let mut p = projeto_completo();
    let ambiente: Id<Ambiente> = p.ambientes().iter().next().map(|(id, _)| id).unwrap();
    p.transacao("objeto grande", |tx| {
        Ok(tx.inserir(objeto_de_mib(ambiente, "Grande", 16)))
    })
    .unwrap();
    for n in 0..2 {
        p.transacao("objeto médio", |tx| {
            Ok(tx.inserir(objeto_de_mib(ambiente, &format!("Médio {n}"), 7)))
        })
        .unwrap();
    }
    let entradas = pacote(p.clone()).para_entradas().unwrap();
    let geometrias: Vec<&Entrada> = entradas
        .iter()
        .filter(|e| e.nome.starts_with("modelos_livres/"))
        .collect();
    assert_eq!(geometrias.len(), 3);
    for e in &geometrias {
        assert!(!e.bytes.contains(&b'\n'), "{} não é compacta", e.nome);
        assert!(e.bytes.len() <= 32 << 20, "{} passa do iPad", e.nome);
    }
    for limites in [LIMITES_IPAD, Limites::default()] {
        let lido = Pacote::de_entradas(entradas.clone(), &limites).expect("abre");
        assert_eq!(lido.projeto, p);
    }
}

/// O caso limite do iPad: um `projeto.json` quase no teto de 32 MiB da entrada (`max_entrada_json`)
/// e os modelos livres no teto da soma. O total de JSON (manifesto, `projeto.json` e modelos) fica
/// dentro de 64 MiB (`max_total_json`), e o arquivo salva e reabre com `LIMITES_IPAD`, pelo
/// contêiner ZIP de verdade. Com o teto da soma em 48 MiB, um `projeto.json` de 17 MiB mais 48 MiB de
/// modelos falhava ao salvar (o total passava de 64 MiB); o teto de 32 MiB menos 4 KiB fecha a conta.
#[test]
fn projeto_json_no_limite_e_modelos_no_teto_salvam_e_reabrem_no_ipad() {
    const TETO_JSON: usize = 32 << 20;
    // Sem desenhos 2D: eles são JSON do mesmo total (ver a ressalva do relatório), e aqui o teste
    // mede só o projeto, o manifesto e os modelos.
    let mut p = Projeto::novo("teto do iPad");
    let (ambiente, _) = p
        .transacao("ambiente", |tx| {
            Ok(tx.inserir(Ambiente {
                codigo: 0,
                nome: "Sala".into(),
                pe_direito: 2600.0,
                ordem: 1,
                nivel: None,
                etiquetas: Vec::new(),
            }))
        })
        .unwrap();
    let tamanho_do_projeto_json = |p: &Projeto| -> usize {
        let entradas = pacote(p.clone()).para_entradas().unwrap();
        entrada(&entradas, "projeto.json").bytes.len()
    };
    // Ambientes de nome de 200 caracteres, em lotes, até faltar menos de um lote para o teto.
    let nome = "a".repeat(200);
    let ambiente_de_nome = || Ambiente {
        codigo: 0,
        nome: nome.clone(),
        pe_direito: 2600.0,
        ordem: 1,
        nivel: None,
        etiquetas: Vec::new(),
    };
    let mut tamanho = tamanho_do_projeto_json(&p);
    let mut peso = 400;
    loop {
        let k = (TETO_JSON - tamanho).saturating_sub(1024) / (peso + 16);
        if k == 0 {
            break;
        }
        p.transacao("encher o projeto.json", |tx| {
            for _ in 0..k {
                tx.inserir(ambiente_de_nome());
            }
            Ok(())
        })
        .unwrap();
        let novo = tamanho_do_projeto_json(&p);
        peso = (novo - tamanho) / k;
        tamanho = novo;
        assert!(tamanho <= TETO_JSON, "o lote passou do teto");
    }
    assert!(
        TETO_JSON - tamanho <= 4096,
        "projeto.json a {} bytes do teto",
        TETO_JSON - tamanho
    );
    // Modelos livres: um no teto de um objeto e o resto até o teto da soma (exatos).
    let teto_soma = modelo::MAX_BYTES_DOS_MODELOS_LIVRES;
    let um_objeto = modelo::MAX_BYTES_DO_MODELO_LIVRE;
    for (nome, bytes) in [("Grande", um_objeto), ("Resto", teto_soma - um_objeto)] {
        p.transacao("modelo no teto", |tx| {
            Ok(tx.inserir(ObjetoLivre {
                ambiente,
                nome: nome.into(),
                posicao: Transformacao::identidade(),
                geometria: geometria_de_bytes(bytes),
                etiquetas: Vec::new(),
            }))
        })
        .expect("até o teto da soma, entra");
    }
    let entradas = pacote(p.clone()).para_entradas().unwrap();
    let modelos: usize = entradas
        .iter()
        .filter(|e| e.nome.starts_with("modelos_livres/"))
        .map(|e| e.bytes.len())
        .sum();
    assert_eq!(modelos, teto_soma);
    let total_json: usize = entradas
        .iter()
        .filter(|e| Limites::e_json(&e.nome))
        .map(|e| e.bytes.len())
        .sum();
    assert!(
        total_json <= LIMITES_IPAD.max_total_json as usize,
        "{total_json}"
    );
    // Salva e reabre com os limites do iPad, no contêiner ZIP (que conta o total ao ler).
    let pasta = PastaTemp::nova("ipad-no-limite");
    let relogio = RelogioFalso::novo();
    let mut cfg = Configuracao::nova(std::sync::Arc::new(ConteinerZip));
    cfg.relogio = std::sync::Arc::new(relogio.clone());
    cfg.identidade = identidade("ana", "oficina");
    cfg.versao_programa = "0.1.0-teste".into();
    cfg.limites = LIMITES_IPAD;
    let a = criar_e_abrir(&pasta.caminho("obra.axarq"), &p, cfg);
    assert!(a.projeto == p, "reabre igual");
}

/// O passo que põe `active_group` (nulo antes) e os seguintes, gravados no diário do disco, voltam
/// depois de fechar e reabrir: a recuperação aplica todos (o `null` não vira "não existe").
#[test]
fn diario_recupera_passo_que_entra_no_grupo() {
    let (base, id) = projeto_com_modelo();
    let (pasta, relogio, mut a) = preparar_geometria("geometria-grupo", base);
    let mut p = a.projeto.clone();
    let mut passos = Vec::new();
    passos.push(
        p.transacao("entrar no grupo", |tx| {
            tx.alterar(id, |o| {
                o.geometria.secoes.insert(
                    "active_group".to_owned(),
                    modelo::Secao::Valor(modelo::ValorLivre::novo(json!(7))),
                );
            })
        })
        .unwrap()
        .1,
    );
    for n in 0..3 {
        passos.push(
            p.transacao("puxar", |tx| {
                tx.alterar(id, |o| {
                    if let Some(modelo::Secao::Tabela(t)) = o.geometria.secoes.get_mut("vertices") {
                        std::sync::Arc::make_mut(t).insert(
                            "3".to_owned(),
                            modelo::ValorLivre::novo(json!({"p": [1.0 + n as f64, 2.0, 0.0]})),
                        );
                    }
                })
            })
            .unwrap()
            .1,
        );
    }
    for r in &passos {
        a.documento.registrar(r).unwrap();
    }
    queda(a);

    let b = pendente(reabrir_geometria(&pasta, &relogio));
    assert!(matches!(
        b.situacao(),
        SituacaoRecuperacao::Disponivel { passos: 4, .. }
    ));
    let b = b.aplicar().unwrap();
    assert_eq!(b.projeto, p);
}

#[test]
fn identificador_de_modelo_fora_da_forma_canonica_e_recusado() {
    let (p, id) = projeto_com_modelo();
    let mut entradas = pacote(p).para_entradas().unwrap();
    let minusculo = id.uuid().hyphenated().to_string();
    let maiusculo = minusculo.to_uppercase();
    for e in &mut entradas {
        if e.nome == format!("modelos_livres/{minusculo}.json") {
            e.nome = format!("modelos_livres/{maiusculo}.json");
        }
    }
    let projeto_entrada = entradas
        .iter_mut()
        .find(|e| e.nome == NOME_PROJETO)
        .expect("o projeto");
    let mut projeto: serde_json::Value = serde_json::from_slice(&projeto_entrada.bytes).unwrap();
    let tabela = projeto["modelos_livres"].as_object_mut().unwrap();
    let objeto = tabela.remove(&minusculo).unwrap();
    tabela.insert(maiusculo, objeto);
    projeto_entrada.bytes = serde_json::to_vec(&projeto).unwrap();
    let erro = Pacote::de_entradas(entradas, &Limites::default()).unwrap_err();
    assert!(
        matches!(erro, ErroPacote::ModeloLivreInvalido { .. }),
        "{erro:?}"
    );
}
