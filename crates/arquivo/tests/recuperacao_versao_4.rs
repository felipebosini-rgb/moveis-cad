//! O diário de recuperação escrito pela versão 4 do formato é convertido (4 → 5 → 6) para a versão atual e aplicável: a
//! queda costuma ser o motivo da atualização do programa, e o trabalho não salvo tem de voltar.
//! Aqui a receita do móvel, que mudou de forma na versão 6 (`trechos`), aparece nas alterações do
//! diário na forma antiga e vira a nova ao abrir.
//!
//! O diário v4 é produzido como a versão 4 o escreveria: o diário da versão atual, de uma edição
//! de móvel sobre o `exemplo-v4.axarq` real, com `versao_formato` 4 no cabeçalho e nos `meta`, e a
//! receita sem `trechos` (`caixa`, `interior` e `frentes` soltos).

use std::fs;
use std::path::{Path, PathBuf};
use std::time::Duration;

use arquivo::{Abertura, Configuracao, Documento, SituacaoRecuperacao, crc32};
use modelo::{Id, Movel, Uuid};
use serde_json::{Value, json};

const EXEMPLO_V4: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/dados/exemplo-v4.axarq");

struct Pasta(PathBuf);

impl Pasta {
    fn nova(nome: &str) -> Self {
        let p = std::env::temp_dir().join(format!(
            "arquivo-diario-v4-{nome}-{}-{}",
            std::process::id(),
            Uuid::new_v4().simple()
        ));
        fs::create_dir_all(&p).unwrap();
        Pasta(p)
    }
}

impl Drop for Pasta {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn cfg() -> Configuracao {
    let mut c = Configuracao::padrao();
    c.tempo_de_novas_tentativas = Duration::ZERO;
    c
}

fn movel() -> Id<Movel> {
    Id::de_uuid(Uuid::from_u128(0x78))
}

/// Da forma da versão 6 para a da 4 (o contrário da conversão 5 → 6 das receitas): o único trecho volta a ser
/// `caixa`, `interior` e `frentes` soltos na receita.
fn receita_para_v4(receita: &mut Value) {
    if receita.is_null() {
        return;
    }
    let objeto = receita.as_object_mut().unwrap();
    let mut trechos = objeto.remove("trechos").expect("a receita v6 tem trechos");
    assert_eq!(trechos.as_array().unwrap().len(), 1);
    let trecho = trechos[0].as_object_mut().unwrap();
    for campo in ["caixa", "interior", "frentes"] {
        objeto.insert(campo.into(), trecho.remove(campo).unwrap());
    }
}

/// Reescreve cada linha do diário como a versão 4 a escreveria e refaz a soma de verificação.
fn reescrever_como_v4(caminho: &Path) {
    let texto = fs::read_to_string(caminho).unwrap();
    let mut saida = String::new();
    for linha in texto.lines() {
        let mut v: Value = serde_json::from_str(linha).unwrap();
        v.as_object_mut().unwrap().remove("crc");
        if v.get("versao_formato").is_some() {
            v["versao_formato"] = json!(4);
        }
        if let Some(base) = v.get_mut("projeto_base").filter(|b| !b.is_null()) {
            base["meta"]["versao_formato"] = json!(4);
            for m in base["moveis"].as_object_mut().unwrap().values_mut() {
                receita_para_v4(&mut m["receita"]);
            }
        }
        if let Some(alteracoes) = v
            .get_mut("registro")
            .and_then(|r| r.get_mut("alteracoes"))
            .and_then(Value::as_array_mut)
        {
            for a in alteracoes {
                for lado in ["antes", "depois"] {
                    match a["tabela"].as_str().unwrap() {
                        "meta" => a[lado]["versao_formato"] = json!(4),
                        "moveis" => receita_para_v4(&mut a[lado]["receita"]),
                        _ => {}
                    }
                }
            }
        }
        let mut sem = serde_json::to_string(&v).unwrap();
        sem.pop(); // o `}` final: a soma cobre o texto todo sem o campo `crc`
        let soma = crc32(format!("{sem}}}").as_bytes());
        saida.push_str(&format!("{sem},\"crc\":\"{soma:08x}\"}}\n"));
    }
    fs::write(caminho, saida).unwrap();
}

/// As cópias do diário guardadas ao lado (`<diário>.outra-versao-<data>`).
fn copias_de(diario: &Path) -> Vec<PathBuf> {
    let nome = diario.file_name().unwrap().to_string_lossy().into_owned();
    let mut v: Vec<PathBuf> = fs::read_dir(diario.parent().unwrap())
        .unwrap()
        .map(|e| e.unwrap().path())
        .filter(|p| {
            p.file_name()
                .unwrap()
                .to_string_lossy()
                .starts_with(&format!("{nome}.outra-versao-"))
        })
        .collect();
    v.sort();
    v
}

/// Simula o programa v4: abre o `.axarq` v4, renomeia a obra e mexe na receita do móvel (dois
/// registros), cai sem salvar, e o diário fica escrito como a versão 4 o escreveria. Devolve
/// (obra, diário, nome original, `proximo_no` original da receita).
fn diario_v4_de_queda(pasta: &Pasta) -> (PathBuf, PathBuf, String, u32) {
    let obra = pasta.0.join("obra.axarq");
    fs::copy(EXEMPLO_V4, &obra).unwrap();
    let Abertura::Aberto(mut a) = Documento::abrir(&obra, cfg()).unwrap() else {
        panic!("o exemplo v4 abre sem recuperação")
    };
    let original = a.projeto.meta().nome.clone();
    let proximo = a
        .projeto
        .obter(movel())
        .unwrap()
        .receita
        .as_ref()
        .unwrap()
        .proximo_no;
    let mut p = a.projeto.clone();
    let r = p
        .transacao("renomear", |tx| {
            tx.alterar_meta(|m| m.nome = "Cozinha da Dona Maria".into());
            Ok(())
        })
        .unwrap()
        .1;
    a.documento.registrar(&r).unwrap();
    let r = p
        .transacao("receita", |tx| {
            tx.alterar(movel(), |m| m.receita.as_mut().unwrap().proximo_no += 10)
        })
        .unwrap()
        .1;
    a.documento.registrar(&r).unwrap();
    drop(a); // queda: nada salvo
    let rec = pasta.0.join("obra.axarq.recuperacao");
    assert!(rec.exists());
    reescrever_como_v4(&rec);
    let texto = fs::read_to_string(&rec).unwrap();
    assert!(texto.contains("\"versao_formato\":4"));
    assert!(
        !texto.contains("\"trechos\""),
        "o diário v4 não tem trechos"
    );
    assert!(texto.contains("\"interior\""));
    (obra, rec, original, proximo)
}

#[test]
fn diario_v4_com_receita_e_convertido_e_aplicado() {
    let pasta = Pasta::nova("converte");
    let (obra, rec, original, proximo) = diario_v4_de_queda(&pasta);
    let bytes_v4 = fs::read(&rec).unwrap();

    let Abertura::Recuperacao(pendente) = Documento::abrir(&obra, cfg()).unwrap() else {
        panic!("esperava a recuperação oferecida")
    };
    assert_eq!(
        pendente.situacao(),
        SituacaoRecuperacao::Disponivel {
            passos: 2,
            problema: None
        }
    );
    assert_eq!(pendente.projeto().meta().nome, original);
    // O original (v4) ficou intacto ao lado, antes de qualquer regravação.
    let copias = copias_de(&rec);
    assert_eq!(copias.len(), 1, "{copias:?}");
    assert_eq!(fs::read(&copias[0]).unwrap(), bytes_v4);

    let b = pendente.aplicar().unwrap();
    assert_eq!(b.projeto.meta().nome, "Cozinha da Dona Maria");
    assert_eq!(b.projeto.meta().versao_formato, modelo::VERSAO_FORMATO);
    let receita = b.projeto.obter(movel()).unwrap().receita.as_ref().unwrap();
    assert_eq!(receita.trechos.len(), 1);
    assert_eq!(receita.proximo_no, proximo + 10);
    // A cópia v4 segue igual, e o diário agora é da versão atual.
    assert_eq!(fs::read(&copias[0]).unwrap(), bytes_v4);
    let atual = fs::read_to_string(&rec).unwrap();
    assert!(
        atual
            .lines()
            .next()
            .unwrap()
            .contains(&format!("\"versao_formato\":{}", modelo::VERSAO_FORMATO))
    );
    drop(b);

    // Cair de novo e reabrir: o diário já convertido volta como qualquer outro.
    let Abertura::Recuperacao(de_novo) = Documento::abrir(&obra, cfg()).unwrap() else {
        panic!("o diário convertido é oferecido de novo")
    };
    assert_eq!(de_novo.passos(), 2);
}

#[test]
fn diario_v4_com_receita_malformada_e_guardado_intacto_e_nao_aplicado() {
    let pasta = Pasta::nova("malformada");
    let (obra, rec, original, _) = diario_v4_de_queda(&pasta);
    // Tira o `interior` de toda receita do diário: não tem a forma da versão 4.
    let texto = fs::read_to_string(&rec).unwrap();
    let mut saida = String::new();
    for linha in texto.lines() {
        let mut v: Value = serde_json::from_str(linha).unwrap();
        v.as_object_mut().unwrap().remove("crc");
        if let Some(alteracoes) = v
            .get_mut("registro")
            .and_then(|r| r.get_mut("alteracoes"))
            .and_then(Value::as_array_mut)
        {
            for a in alteracoes.iter_mut().filter(|a| a["tabela"] == "moveis") {
                a["antes"]["receita"]
                    .as_object_mut()
                    .unwrap()
                    .remove("interior");
            }
        }
        let mut sem = serde_json::to_string(&v).unwrap();
        sem.pop();
        let soma = crc32(format!("{sem}}}").as_bytes());
        saida.push_str(&format!("{sem},\"crc\":\"{soma:08x}\"}}\n"));
    }
    fs::write(&rec, saida).unwrap();
    let bytes = fs::read(&rec).unwrap();
    let Abertura::Aberto(b) = Documento::abrir(&obra, cfg()).unwrap() else {
        panic!("esperava abrir direto, sem a recuperação")
    };
    match &b.recuperacao {
        SituacaoRecuperacao::DeOutraVersaoDoFormato {
            versao_formato,
            movido_para,
        } => {
            assert_eq!(*versao_formato, 4);
            assert_eq!(fs::read(movido_para).unwrap(), bytes, "guardado intacto");
        }
        outra => panic!("{outra:?}"),
    }
    assert_eq!(b.projeto.meta().nome, original);
}
