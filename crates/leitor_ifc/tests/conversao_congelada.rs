//! A importação de IFC comum não muda com as opções só do Revit (`OpcoesConversao::revit`), que vêm
//! desligadas: a conversão de cada arquivo do repositório (das malhas, só contagens e caixa) é comparada com o retrato dela em
//! `tests/dados/retrato/`.
//!
//! **De onde veio o "antes":** os retratos foram gravados por este mesmo teste no commit `6ddec77`,
//! antes de qualquer mudança em `src/`. O conjunto: o corpus público, o projeto de exemplo exportado
//! pelo Axiordos (perfis completo e leve) e um arquivo sintético com paredes de espessura no X, que é
//! o que as opções do Revit mudam quando ligadas.
//!
//! O que é ao acaso não entra: o tempo da conversão, e os Ids do projeto de exemplo, que são sorteados
//! a cada execução (ver `sem_o_acaso`). Medida em mm, comparada com folga de 1e-4 mm, porque
//! seno e cosseno podem diferir no último dígito entre Windows e Linux.
//!
//! Diferença aqui é defeito, a não ser que a mudança na importação comum tenha sido pedida. Nesse
//! caso, o retrato novo fica na pasta temporária que a falha mostra, para conferir e copiar à mão.

mod comum;

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use comum::eixo::{Folha, ParedeTeste, Uso, VaoTeste, ifc_de_paredes};
use comum::{arquivos_publicos, exportar_exemplo, opcoes};
use leitor_ifc::{Conversao, OpcoesConversao, converter_bytes};
use serde_json::{Value, json};

/// Folga da comparação de números (mm).
const FOLGA: f64 = 1e-4;

fn pasta_dos_retratos() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/dados/retrato")
}

fn converter(ifc: Vec<u8>) -> Conversao {
    let oc = OpcoesConversao {
        leituras_simultaneas_maximas: usize::MAX,
        ..OpcoesConversao::default()
    };
    let c = converter_bytes(ifc, &opcoes(false), &oc).expect("converter");
    // Fora do retrato, que é de antes desta lista: com as opções do Revit desligadas ela vem vazia.
    assert!(c.paredes_simplificadas.is_empty());
    c
}

/// A forma de um .glb: vértices, índices e caixa de cada parte (o bloco `accessors` do JSON dele).
fn forma_do_glb(glb: &[u8]) -> Value {
    let tamanho = u32::from_le_bytes(glb[12..16].try_into().expect("cabeçalho")) as usize;
    let json: Value = serde_json::from_slice(&glb[20..20 + tamanho]).expect("JSON do glb");
    json["accessors"].clone()
}

/// A conversão inteira, uma linha por objeto: `[tipo, id, dados]`.
fn retrato(c: &Conversao) -> Vec<Value> {
    let mut linhas = Vec::new();
    macro_rules! objetos {
        ($($campo:ident),*) => {$(
            for (id, o) in &c.$campo {
                linhas.push(json!([stringify!($campo), id, o]));
            }
        )*};
    }
    objetos!(
        niveis, ambientes, comodos, paredes, aberturas, materiais, pisos, forros, pilares, vigas,
        lajes
    );
    for p in &c.pendentes_de_referencia {
        linhas.push(json!([
            "pendente",
            p.id_express,
            p.global_id,
            p.tipo_ifc,
            p.nome,
            format!("{:?}", p.motivo),
            p.agregador_nativo.is_some()
        ]));
    }
    for r in &c.referencias {
        linhas.push(json!([
            "referencia",
            r.id,
            r.nome,
            r.tipo_ifc,
            r.global_id,
            r.ambiente,
            r.posicao,
            forma_do_glb(&r.glb)
        ]));
    }
    linhas.push(json!(["glbs_distintos", c.glbs_distintos()]));
    for a in &c.avisos {
        linhas.push(json!(["aviso", a.codigo, a.global_id, a.nome, a.texto]));
    }
    let r = &c.relatorio;
    linhas.push(json!([
        "relatorio",
        r.unidade,
        r.mm_por_unidade,
        r.deslocamento_mm,
        r.zero_vertical_mm,
        r.altitude_do_site_mm,
        r.origem_do_deslocamento
    ]));
    for (tipo, k) in &r.contagens {
        linhas.push(json!([
            "contagem",
            tipo,
            k.lidos,
            k.nativos,
            k.para_referencia,
            k.ignorados
        ]));
    }
    linhas
}

/// Se os dois valores são iguais, com a folga nos números.
fn iguais(a: &Value, b: &Value) -> bool {
    match (a, b) {
        (Value::Number(x), Value::Number(y)) => {
            let (x, y) = (x.as_f64().expect("número"), y.as_f64().expect("número"));
            (x - y).abs() <= FOLGA
        }
        (Value::Array(x), Value::Array(y)) => {
            x.len() == y.len() && x.iter().zip(y).all(|(p, q)| iguais(p, q))
        }
        (Value::Object(x), Value::Object(y)) => {
            x.len() == y.len()
                && x.iter()
                    .all(|(k, p)| y.get(k).is_some_and(|q| iguais(p, q)))
        }
        _ => a == b,
    }
}

fn conferir(nome: &str, linhas: &[Value]) {
    let texto: String = linhas.iter().map(|l| format!("{l}\n")).collect();
    let caminho = pasta_dos_retratos().join(format!("{nome}.jsonl"));
    let novo = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("{nome}.jsonl"));
    std::fs::write(&novo, &texto).expect("gravar o retrato novo");
    let antes = std::fs::read_to_string(&caminho)
        .unwrap_or_else(|e| panic!("sem retrato de {nome} ({e}); o novo está em {novo:?}"));
    let antes: Vec<Value> = antes
        .lines()
        .map(|l| serde_json::from_str(l).expect("linha do retrato"))
        .collect();
    for (i, (a, b)) in antes.iter().zip(linhas).enumerate() {
        assert!(
            iguais(a, b),
            "{nome}, linha {}: a conversão mudou\nantes:  {a}\nagora:  {b}\nretrato novo: {novo:?}",
            i + 1
        );
    }
    assert_eq!(
        antes.len(),
        linhas.len(),
        "{nome}: número de objetos mudou; retrato novo em {novo:?}"
    );
}

#[test]
fn corpus_publico_converte_como_antes() {
    let arquivos = arquivos_publicos();
    assert_eq!(arquivos.len(), 14, "o corpus público tem 14 arquivos");
    for caminho in arquivos {
        let nome = caminho.file_stem().expect("nome").to_string_lossy();
        let c = converter(std::fs::read(&caminho).expect("ler"));
        conferir(&nome, &retrato(&c));
    }
}

/// Se o texto é um UUID ou um GlobalId (22 letras do alfabeto do IFC, a primeira de 0 a 3).
fn e_id(s: &str) -> bool {
    (s.len() == 36 && s.bytes().filter(|b| *b == b'-').count() == 4)
        || (s.len() == 22
            && matches!(s.as_bytes()[0], b'0'..=b'3')
            && s.bytes()
                .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'$'))
}

/// O rótulo de um objeto sem os Ids: o nome dele ou, sem nome, os dados, com as medidas no milímetro.
fn rotulo(dados: &Value) -> String {
    match dados {
        Value::Object(x) => match x.get("nome").and_then(Value::as_str) {
            Some(nome) => nome.to_string(),
            None => x
                .iter()
                .map(|(k, v)| format!("{k}={}", rotulo(v)))
                .collect::<Vec<_>>()
                .join(" "),
        },
        Value::Array(x) => x.iter().map(rotulo).collect::<Vec<_>>().join(","),
        // `+ 0.0` tira o sinal do zero negativo.
        Value::Number(n) => format!("{:.0}", n.as_f64().expect("número").round() + 0.0),
        Value::String(s) if e_id(s) => "id".to_string(),
        Value::String(s) => s.clone(),
        outro => outro.to_string(),
    }
}

/// Troca cada texto do valor pelo que `f` devolve.
fn trocar(v: &Value, f: &dyn Fn(&str) -> Option<String>) -> Value {
    match v {
        Value::String(s) => Value::String(f(s).unwrap_or_else(|| s.clone())),
        Value::Array(x) => Value::Array(x.iter().map(|p| trocar(p, f)).collect()),
        Value::Object(x) => {
            Value::Object(x.iter().map(|(k, p)| (k.clone(), trocar(p, f))).collect())
        }
        outro => outro.clone(),
    }
}

/// Os Ids do projeto de exemplo são sorteados, e a ordem dos objetos no IFC segue os Ids. Para
/// comparar, cada linha perde o Id próprio, o Id citado vira o rótulo do objeto, a ordem do ambiente e
/// o número do registro (que seguem o sorteio) viram zero, e as linhas saem em ordem alfabética.
fn sem_o_acaso(linhas: Vec<Value>) -> Vec<Value> {
    let mut rotulos: BTreeMap<String, String> = BTreeMap::new();
    for l in &linhas {
        if let (Some(id), Some(dados)) = (l[1].as_str().filter(|s| e_id(s)), l.get(2)) {
            rotulos
                .entry(id.to_string())
                .or_insert_with(|| format!("{}: {}", rotulo(&l[0]), rotulo(dados)));
        }
    }
    let citado =
        |s: &str| e_id(s).then(|| rotulos.get(s).cloned().unwrap_or_else(|| "id".to_string()));
    let mut saida: Vec<Value> = linhas
        .into_iter()
        .map(|mut l| {
            if l[0] == "pendente" {
                l[1] = json!(0);
            } else if l[0] != "aviso" && l[1].as_str().is_some_and(e_id) {
                l[1] = json!("id");
            }
            if l[0] == "ambientes" {
                l[2]["ordem"] = json!(0);
            }
            trocar(&l, &citado)
        })
        .collect();
    saida.sort_by_key(Value::to_string);
    saida
}

#[test]
fn exemplo_exportado_pelo_axiordos_converte_como_antes() {
    for (perfil, nome) in [(0, "exemplo-completo"), (1, "exemplo-leve")] {
        let (ifc, _, _, _) = exportar_exemplo(perfil);
        conferir(nome, &sem_o_acaso(retrato(&converter(ifc))));
    }
}

/// Paredes com a espessura no X, no Y, com e sem o uso do conjunto de camadas, giradas, com o
/// placement invertido, com vãos, porta e janela. Desligadas as opções do Revit, o X segue sendo o
/// comprimento em todas, como sempre foi.
#[test]
fn paredes_sinteticas_convertem_como_antes() {
    let vao = |centro, medidas, folha| VaoTeste {
        centro,
        medidas,
        z: 0.0,
        altura: 2100.0,
        folha,
    };
    let trocada = || ParedeTeste::caixa(-80.0, 80.0, 0.0, 2370.0);
    let paredes = [
        trocada().com_uso(Uso::NaParede("AXIS1")),
        trocada().com_uso(Uso::NoTipo("AXIS1")).em(5000.0, 0.0, 0.0),
        trocada().em(6000.0, 0.0, 30.0),
        ParedeTeste {
            invertida: true,
            ..trocada()
                .com_uso(Uso::NaParede("AXIS1"))
                .em(9000.0, 0.0, 15.0)
        },
        ParedeTeste::caixa(0.0, 3000.0, 0.0, 150.0)
            .com_uso(Uso::NaParede("AXIS2"))
            .em(0.0, 5000.0, 0.0)
            .com_vao(vao(
                (1000.0, 75.0),
                (800.0, 200.0),
                Folha::Porta("SINGLE_SWING_LEFT", 0.0),
            )),
        // Vão que atravessa o X inteiro da parede trocada: hoje ele é lido como passagem ao longo do Y.
        ParedeTeste::caixa(0.0, 150.0, 0.0, 3000.0)
            .com_uso(Uso::NaParede("AXIS1"))
            .em(0.0, 9000.0, 0.0)
            .com_vao(vao(
                (75.0, 1000.0),
                (200.0, 800.0),
                Folha::Porta("SINGLE_SWING_RIGHT", -90.0),
            )),
        ParedeTeste::caixa(0.0, 200.0, 0.0, 200.0).em(20000.0, 0.0, 0.0),
        ParedeTeste {
            contorno: vec![
                (-100.0, 0.0),
                (100.0, 200.0),
                (100.0, 2800.0),
                (-100.0, 3000.0),
            ],
            ..ParedeTeste::caixa(0.0, 0.0, 0.0, 0.0)
                .com_uso(Uso::NaParede("AXIS1"))
                .em(22000.0, 0.0, 0.0)
        },
        ParedeTeste {
            contorno: vec![
                (0.0, -100.0),
                (3000.0, -100.0),
                (2800.0, 100.0),
                (200.0, 100.0),
            ],
            axis: Some([(0.0, -100.0), (3000.0, -100.0)]),
            ..ParedeTeste::caixa(0.0, 0.0, 0.0, 0.0)
                .com_uso(Uso::NaParede("AXIS2"))
                .em(0.0, 15000.0, 0.0)
        },
    ];
    let c = converter(ifc_de_paredes(&paredes));
    // O defeito que as opções do Revit corrigem: 2.370 mm por 160 mm vira 160 mm de comprimento.
    let p = &c.paredes[0].1;
    assert!((p.espessura - 2370.0).abs() < 1e-6, "{p:?}");
    assert!((p.fim.x - p.inicio.x - 160.0).abs() < 1e-6, "{p:?}");
    conferir("paredes-sinteticas", &retrato(&c));
}
