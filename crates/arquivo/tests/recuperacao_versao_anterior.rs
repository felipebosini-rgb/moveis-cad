//! O diário de recuperação escrito por uma versão anterior do formato (3 ou 4) é convertido para
//! a atual (5) e aplicável (achado I1 da revisão do PR 6A, estendido à cadeia: a conversão de
//! diário é em cadeia, como a do arquivo, e o diário v3 passa pela 3 → 4 e pela 4 → 5). A queda
//! costuma ser o motivo da atualização do programa: o usuário reabre a obra já na versão nova e
//! o trabalho não salvo tem de voltar.
//!
//! Portado das sondas S01 da revisão. O diário v3 é produzido como a versão 3 o escreveria
//! (diário da versão atual com `versao_formato` 3 no cabeçalho e nos `meta`, e sem as tabelas
//! novas no projeto de partida) sobre o `exemplo-v3.axarq` real; o arquivo
//! `dados/diario-v3.recuperacao` (gravado uma vez, nunca regravado) é o mesmo diário congelado.
//! O diário v4 é produzido do mesmo jeito (só a versão muda) sobre o `exemplo-v4.axarq`, e o
//! `dados/diario-v4.recuperacao` é o dele congelado.
//! Há também um diário v4 com a edição de um **móvel** (receita sem `folga_de_encaixe` e frente
//! sem `pistao`, os campos novos da v5), produzido na hora, que a cadeia leva até a v5.

use std::fs;
use std::path::{Path, PathBuf};
use std::time::Duration;

use arquivo::{
    Abertura, Configuracao, Documento, SituacaoRecuperacao, crc32, listar_recuperacoes_sem_arquivo,
};
use modelo::Projeto;

const EXEMPLO_V3: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/dados/exemplo-v3.axarq");
const DIARIO_V3: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/tests/dados/diario-v3.recuperacao"
);
const EXEMPLO_V4: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/dados/exemplo-v4.axarq");
const EXEMPLO_V5: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/dados/exemplo-v5.axarq");
const EXEMPLO_V6: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/dados/exemplo-v6.axarq");
const DIARIO_V4: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/tests/dados/diario-v4.recuperacao"
);

struct Pasta(PathBuf);

impl Pasta {
    fn nova(nome: &str) -> Self {
        let p = std::env::temp_dir().join(format!(
            "arquivo-diario-v3-{nome}-{}-{}",
            std::process::id(),
            modelo::Uuid::new_v4().simple()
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

/// Reescreve cada linha do diário trocando `de` por `para` (no texto antes do `crc`) e refaz a
/// soma de verificação. Devolve quantas trocas houve.
fn reescrever(caminho: &Path, trocas: &[(&str, &str)]) -> usize {
    let texto = fs::read_to_string(caminho).unwrap();
    let mut saida = String::new();
    let mut n = 0;
    for linha in texto.lines() {
        let (sem, _) = linha.rsplit_once(",\"crc\":").expect("linha com crc");
        let mut novo = sem.to_owned();
        for (de, para) in trocas {
            n += novo.matches(de).count();
            novo = novo.replace(de, para);
        }
        let soma = crc32(format!("{novo}}}").as_bytes());
        saida.push_str(&format!("{novo},\"crc\":\"{soma:08x}\"}}\n"));
    }
    fs::write(caminho, saida).unwrap();
    n
}

/// Reescreve o diário como o programa da versão 5 (ou da 4) o escreveria no que toca a receita:
/// em cada receita com `trechos` de um trecho só, `caixa`, `interior` e `frentes` voltam para a
/// receita e `trechos` some, e a soma de verificação é refeita. Devolve quantas receitas mudaram.
fn receitas_sem_trechos(caminho: &Path) -> usize {
    fn achatar(v: &mut serde_json::Value) -> usize {
        match v {
            serde_json::Value::Object(mapa) => {
                let mut n = 0;
                let um_trecho = matches!(mapa.get("trechos"), Some(serde_json::Value::Array(t)) if t.len() == 1);
                if um_trecho {
                    let Some(serde_json::Value::Array(mut t)) = mapa.remove("trechos") else {
                        unreachable!()
                    };
                    let serde_json::Value::Object(trecho) = t.remove(0) else {
                        panic!("trecho que não é objeto")
                    };
                    mapa.extend(trecho);
                    n += 1;
                }
                n + mapa.values_mut().map(achatar).sum::<usize>()
            }
            serde_json::Value::Array(itens) => itens.iter_mut().map(achatar).sum(),
            _ => 0,
        }
    }
    let texto = fs::read_to_string(caminho).unwrap();
    let mut saida = String::new();
    let mut n = 0;
    for linha in texto.lines() {
        let (sem, _) = linha.rsplit_once(",\"crc\":").expect("linha com crc");
        let mut v: serde_json::Value = serde_json::from_str(&format!("{sem}}}")).unwrap();
        n += achatar(&mut v);
        let compacto = serde_json::to_string(&v).unwrap();
        let novo = compacto.strip_suffix('}').unwrap();
        let soma = crc32(format!("{novo}}}").as_bytes());
        saida.push_str(&format!("{novo},\"crc\":\"{soma:08x}\"}}\n"));
    }
    fs::write(caminho, saida).unwrap();
    n
}

fn renomear(p: &mut Projeto, nome: &str) -> modelo::Registro {
    p.transacao("renomear", |tx| {
        tx.alterar_meta(|m| m.nome = nome.into());
        Ok(())
    })
    .unwrap()
    .1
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

/// Simula o programa v3: abre o `.axarq` v3, edita duas vezes, cai sem salvar, e o diário fica
/// escrito como a versão 3 escreveria. Devolve (obra, diário, nome original).
fn diario_v3_de_queda(pasta: &Pasta) -> (PathBuf, PathBuf, String) {
    diario_de_queda(pasta, EXEMPLO_V3, 3)
}

/// O mesmo, como o programa v4 escreveria (sobre o `exemplo-v4.axarq`).
fn diario_v4_de_queda(pasta: &Pasta) -> (PathBuf, PathBuf, String) {
    diario_de_queda(pasta, EXEMPLO_V4, 4)
}

/// Abre o `.axarq` de exemplo (de uma versão antiga), edita duas vezes, cai sem salvar, e o diário
/// fica escrito como a versão `versao` escreveria: o número da versão do formato no cabeçalho e
/// nos registros de `meta` é trocado e a soma de verificação refeita.
fn diario_de_queda(pasta: &Pasta, exemplo: &str, versao: u32) -> (PathBuf, PathBuf, String) {
    let obra = pasta.0.join("obra.axarq");
    fs::copy(exemplo, &obra).unwrap();
    let Abertura::Aberto(mut a) = Documento::abrir(&obra, cfg()).unwrap() else {
        panic!("o exemplo v3 abre sem recuperação")
    };
    let original = a.projeto.meta().nome.clone();
    let mut p = a.projeto.clone();
    for nome in ["Cozinha da Dona Maria", "Cozinha da Dona Maria (rev. 2)"] {
        let r = renomear(&mut p, nome);
        a.documento.registrar(&r).unwrap();
    }
    drop(a); // queda: nada salvo
    let rec = pasta.0.join("obra.axarq.recuperacao");
    assert!(rec.exists());
    let atual = format!("\"versao_formato\":{}", modelo::VERSAO_FORMATO);
    let da_epoca = format!("\"versao_formato\":{versao}");
    let trocas = reescrever(&rec, &[(&atual, &da_epoca)]);
    // 1 no cabeçalho + 2 (antes e depois) em cada um dos 2 registros de `meta`.
    assert_eq!(trocas, 5);
    (obra, rec, original)
}

#[test]
fn diario_v3_de_projeto_com_arquivo_e_convertido_e_aplicado() {
    let pasta = Pasta::nova("com-arquivo");
    let (obra, rec, original) = diario_v3_de_queda(&pasta);
    let bytes_v3 = fs::read(&rec).unwrap();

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
    assert_ne!(
        pendente.projeto().meta().nome,
        "Cozinha da Dona Maria (rev. 2)"
    );
    assert_eq!(pendente.projeto().meta().nome, original);
    // O original (v3) ficou intacto ao lado, antes de qualquer regravação.
    let copias = copias_de(&rec);
    assert_eq!(copias.len(), 1, "{copias:?}");
    assert_eq!(fs::read(&copias[0]).unwrap(), bytes_v3);

    let b = pendente.aplicar().unwrap();
    assert_eq!(b.projeto.meta().nome, "Cozinha da Dona Maria (rev. 2)");
    assert_eq!(b.projeto.meta().versao_formato, modelo::VERSAO_FORMATO);
    // O diário agora é da versão atual (continua protegendo o que não foi salvo) e a cópia v3
    // segue igual.
    let atual = fs::read_to_string(&rec).unwrap();
    assert!(
        atual
            .lines()
            .next()
            .unwrap()
            .contains(&format!("\"versao_formato\":{}", modelo::VERSAO_FORMATO))
    );
    assert_eq!(fs::read(&copias[0]).unwrap(), bytes_v3);
    drop(b);

    // Cair de novo e reabrir: o diário já convertido volta como qualquer outro.
    let Abertura::Recuperacao(de_novo) = Documento::abrir(&obra, cfg()).unwrap() else {
        panic!("o diário convertido é oferecido de novo")
    };
    assert_eq!(de_novo.passos(), 2);
}

#[test]
fn diario_v3_descartado_continua_guardado_ao_lado() {
    let pasta = Pasta::nova("descartar");
    let (obra, rec, original) = diario_v3_de_queda(&pasta);
    let bytes_v3 = fs::read(&rec).unwrap();
    let Abertura::Recuperacao(pendente) = Documento::abrir(&obra, cfg()).unwrap() else {
        panic!("esperava a recuperação oferecida")
    };
    let b = pendente.descartar().unwrap();
    assert_eq!(b.projeto.meta().nome, original);
    let copias = copias_de(&rec);
    assert_eq!(copias.len(), 1);
    assert_eq!(fs::read(&copias[0]).unwrap(), bytes_v3);
}

#[test]
fn diario_v3_de_ouro_congelado_e_aplicavel() {
    // O diário v3 gravado uma vez (`dados/diario-v3.recuperacao`) sobre o `exemplo-v3.axarq`.
    let pasta = Pasta::nova("ouro");
    let obra = pasta.0.join("obra.axarq");
    fs::copy(EXEMPLO_V3, &obra).unwrap();
    let rec = pasta.0.join("obra.axarq.recuperacao");
    fs::copy(DIARIO_V3, &rec).unwrap();
    let Abertura::Recuperacao(pendente) = Documento::abrir(&obra, cfg()).unwrap() else {
        panic!("esperava a recuperação oferecida")
    };
    assert_eq!(pendente.passos(), 2);
    let b = pendente.aplicar().unwrap();
    assert_eq!(b.projeto.meta().nome, "Cozinha da Dona Maria (rev. 2)");
    assert_eq!(
        fs::read(&copias_de(&rec)[0]).unwrap(),
        fs::read(DIARIO_V3).unwrap()
    );
}

#[test]
fn diario_v3_com_linha_estragada_aplica_o_que_veio_antes() {
    let pasta = Pasta::nova("estragada");
    let (obra, rec, _) = diario_v3_de_queda(&pasta);
    // Estraga a soma do segundo registro.
    let mut texto = fs::read_to_string(&rec).unwrap();
    let fim = texto.rfind("\"crc\":\"").unwrap() + 7;
    texto.replace_range(fim..fim + 8, "00000000");
    fs::write(&rec, texto).unwrap();
    let Abertura::Recuperacao(pendente) = Documento::abrir(&obra, cfg()).unwrap() else {
        panic!("esperava a recuperação oferecida")
    };
    assert_eq!(pendente.passos(), 1);
    assert!(pendente.problema().is_some());
}

#[test]
fn diario_v3_que_nao_converte_e_guardado_intacto_e_nao_aplicado() {
    let pasta = Pasta::nova("nao-converte");
    let (obra, rec, original) = diario_v3_de_queda(&pasta);
    // Um registro de `meta` que diz outra versão dentro: não é de um programa v3.
    let n = reescrever(
        &rec,
        &[(
            "\"versao_formato\":3,\"proximo",
            "\"versao_formato\":7,\"proximo",
        )],
    );
    assert!(n >= 1, "{n}");
    let bytes = fs::read(&rec).unwrap();
    let Abertura::Aberto(b) = Documento::abrir(&obra, cfg()).unwrap() else {
        panic!("esperava abrir direto")
    };
    match &b.recuperacao {
        SituacaoRecuperacao::DeOutraVersaoDoFormato {
            versao_formato,
            movido_para,
        } => {
            assert_eq!(*versao_formato, 3);
            assert_eq!(fs::read(movido_para).unwrap(), bytes, "guardado intacto");
        }
        outra => panic!("{outra:?}"),
    }
    assert_eq!(b.projeto.meta().nome, original);
}

/// O diário de um projeto ainda sem arquivo, como a versão 3 o escreveria.
fn diario_v3_sem_arquivo(pasta: &Pasta) -> (Configuracao, PathBuf) {
    let mut c = cfg();
    c.pasta_recuperacao = Some(pasta.0.clone());
    let mut p = Projeto::novo("Obra nunca salva");
    let mut doc = Documento::novo(&p, c.clone()).unwrap();
    for nome in ["Obra nunca salva 1", "Obra nunca salva 2"] {
        let r = renomear(&mut p, nome);
        doc.registrar(&r).unwrap();
    }
    drop(doc);
    let lista = listar_recuperacoes_sem_arquivo(&pasta.0).unwrap();
    assert_eq!(lista.disponiveis.len(), 1);
    let rec = lista.disponiveis[0].clone();
    let versao = format!("\"versao_formato\":{}", modelo::VERSAO_FORMATO);
    let n = reescrever(
        &rec,
        &[
            (&versao, "\"versao_formato\":3"),
            (",\"vistas\":{},\"pranchas\":{}", ""),
            (",\"lajes\":{}", ""),
            (",\"coberturas\":{}", ""),
            (",\"escadas\":{}", ""),
            (",\"pontos\":{}", ""),
        ],
    );
    assert!(n >= 6, "{n}");
    (c, rec)
}

#[test]
fn diario_v3_de_projeto_sem_arquivo_e_convertido_e_aplicado() {
    let pasta = Pasta::nova("sem-arquivo");
    let (c, rec) = diario_v3_sem_arquivo(&pasta);
    let bytes_v3 = fs::read(&rec).unwrap();

    let pendente = Documento::abrir_recuperacao_sem_arquivo(&rec, c.clone()).unwrap();
    assert_eq!(pendente.passos(), 2);
    assert_eq!(
        pendente.projeto().meta().versao_formato,
        modelo::VERSAO_FORMATO
    );
    assert_eq!(pendente.projeto().vista().vistas().iter().count(), 0);
    let copias = copias_de(&rec);
    assert_eq!(copias.len(), 1, "{copias:?}");
    assert_eq!(fs::read(&copias[0]).unwrap(), bytes_v3);
    // A cópia não é tomada por um diário a oferecer (o diário aberto está em uso por esta janela).
    let lista = listar_recuperacoes_sem_arquivo(&pasta.0).unwrap();
    assert_eq!(lista.disponiveis.len() + lista.em_uso.len(), 1);

    let b = pendente.aplicar().unwrap();
    assert_eq!(b.projeto.meta().nome, "Obra nunca salva 2");
    assert_eq!(fs::read(&copias[0]).unwrap(), bytes_v3);
}

#[test]
fn diario_sem_arquivo_de_versao_sem_conversao_diz_a_versao_na_mensagem() {
    let pasta = Pasta::nova("sem-arquivo-v2");
    let (c, rec) = diario_v3_sem_arquivo(&pasta);
    // Escrito na versão 2 (sem conversão de diário): a mensagem diz a versão, não "ilegível".
    reescrever(&rec, &[("\"versao_formato\":3", "\"versao_formato\":2")]);
    let bytes = fs::read(&rec).unwrap();
    let texto = Documento::abrir_recuperacao_sem_arquivo(&rec, c.clone())
        .unwrap_err()
        .to_string();
    assert!(texto.contains("versão 2"), "{texto}");
    assert!(!texto.contains("ilegível"), "{texto}");
    assert_eq!(fs::read(&rec).unwrap(), bytes, "o arquivo não mudou");
    assert!(copias_de(&rec).is_empty());
}

#[test]
fn diario_sem_arquivo_que_nao_converte_diz_que_a_conversao_falhou() {
    let pasta = Pasta::nova("sem-arquivo-falha");
    let (c, rec) = diario_v3_sem_arquivo(&pasta);
    // O projeto de partida já tem as tabelas da versão 4: não é de um programa v3.
    let n = reescrever(&rec, &[("\"meta\":{", "\"vistas\":{},\"meta\":{")]);
    assert!(n >= 1);
    let bytes = fs::read(&rec).unwrap();
    let texto = Documento::abrir_recuperacao_sem_arquivo(&rec, c.clone())
        .unwrap_err()
        .to_string();
    assert!(
        texto.contains("versão 3") && texto.contains("conversão"),
        "{texto}"
    );
    assert_eq!(fs::read(&rec).unwrap(), bytes, "o arquivo não mudou");
    assert!(copias_de(&rec).is_empty());
}

// ---- O diário da versão 4, convertido pela 4 → 5 ------------------------------------------

#[test]
fn diario_v4_de_projeto_com_arquivo_e_convertido_e_aplicado() {
    let pasta = Pasta::nova("v4-com-arquivo");
    let (obra, rec, original) = diario_v4_de_queda(&pasta);
    let bytes_v4 = fs::read(&rec).unwrap();
    assert!(
        fs::read_to_string(&rec)
            .unwrap()
            .lines()
            .next()
            .unwrap()
            .contains("\"versao_formato\":4")
    );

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
    assert_eq!(b.projeto.meta().nome, "Cozinha da Dona Maria (rev. 2)");
    assert_eq!(b.projeto.meta().versao_formato, modelo::VERSAO_FORMATO);
    // O que o diário v4 não tinha de errado fica: as vistas e pranchas do exemplo v4 continuam.
    assert_eq!(b.projeto.vistas().len(), 2);
    assert_eq!(b.projeto.pranchas().len(), 2);
    let atual = fs::read_to_string(&rec).unwrap();
    assert!(
        atual
            .lines()
            .next()
            .unwrap()
            .contains(&format!("\"versao_formato\":{}", modelo::VERSAO_FORMATO))
    );
    assert_eq!(fs::read(&copias[0]).unwrap(), bytes_v4);
    drop(b);

    // Cair de novo e reabrir: o diário já convertido volta como qualquer outro.
    let Abertura::Recuperacao(de_novo) = Documento::abrir(&obra, cfg()).unwrap() else {
        panic!("o diário convertido é oferecido de novo")
    };
    assert_eq!(de_novo.passos(), 2);
}

#[test]
fn diario_v4_descartado_continua_guardado_ao_lado() {
    let pasta = Pasta::nova("v4-descartar");
    let (obra, rec, original) = diario_v4_de_queda(&pasta);
    let bytes_v4 = fs::read(&rec).unwrap();
    let Abertura::Recuperacao(pendente) = Documento::abrir(&obra, cfg()).unwrap() else {
        panic!("esperava a recuperação oferecida")
    };
    let b = pendente.descartar().unwrap();
    assert_eq!(b.projeto.meta().nome, original);
    let copias = copias_de(&rec);
    assert_eq!(copias.len(), 1);
    assert_eq!(fs::read(&copias[0]).unwrap(), bytes_v4);
}

#[test]
fn diario_v4_de_ouro_congelado_e_aplicavel() {
    // O diário v4 gravado uma vez (`dados/diario-v4.recuperacao`) sobre o `exemplo-v4.axarq`.
    let pasta = Pasta::nova("v4-ouro");
    let obra = pasta.0.join("obra.axarq");
    fs::copy(EXEMPLO_V4, &obra).unwrap();
    let rec = pasta.0.join("obra.axarq.recuperacao");
    fs::copy(DIARIO_V4, &rec).unwrap();
    let Abertura::Recuperacao(pendente) = Documento::abrir(&obra, cfg()).unwrap() else {
        panic!("esperava a recuperação oferecida")
    };
    assert_eq!(pendente.passos(), 2);
    let b = pendente.aplicar().unwrap();
    assert_eq!(b.projeto.meta().nome, "Cozinha da Dona Maria (rev. 2)");
    assert_eq!(b.projeto.meta().versao_formato, modelo::VERSAO_FORMATO);
    assert_eq!(
        fs::read(&copias_de(&rec)[0]).unwrap(),
        fs::read(DIARIO_V4).unwrap()
    );
}

#[test]
fn diario_v4_que_nao_converte_e_guardado_intacto_e_nao_aplicado() {
    let pasta = Pasta::nova("v4-nao-converte");
    let (obra, rec, original) = diario_v4_de_queda(&pasta);
    // Um registro de `meta` que diz outra versão dentro: não é de um programa v4.
    let n = reescrever(
        &rec,
        &[(
            "\"versao_formato\":4,\"proximo",
            "\"versao_formato\":7,\"proximo",
        )],
    );
    assert!(n >= 1, "{n}");
    let bytes = fs::read(&rec).unwrap();
    let Abertura::Aberto(b) = Documento::abrir(&obra, cfg()).unwrap() else {
        panic!("esperava abrir direto")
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

/// O diário de um projeto ainda sem arquivo, como a versão 4 o escreveria (o projeto de partida
/// já tem as tabelas de vistas e de pranchas; só a versão muda).
fn diario_v4_sem_arquivo(pasta: &Pasta) -> (Configuracao, PathBuf) {
    let mut c = cfg();
    c.pasta_recuperacao = Some(pasta.0.clone());
    let mut p = Projeto::novo("Obra nunca salva");
    let mut doc = Documento::novo(&p, c.clone()).unwrap();
    for nome in ["Obra nunca salva 1", "Obra nunca salva 2"] {
        let r = renomear(&mut p, nome);
        doc.registrar(&r).unwrap();
    }
    drop(doc);
    let lista = listar_recuperacoes_sem_arquivo(&pasta.0).unwrap();
    assert_eq!(lista.disponiveis.len(), 1);
    let rec = lista.disponiveis[0].clone();
    let atual = format!("\"versao_formato\":{}", modelo::VERSAO_FORMATO);
    let n = reescrever(
        &rec,
        &[
            (&atual, "\"versao_formato\":4"),
            (",\"lajes\":{}", ""),
            (",\"coberturas\":{}", ""),
            (",\"escadas\":{}", ""),
            (",\"pontos\":{}", ""),
        ],
    );
    assert!(n >= 5, "{n}");
    (c, rec)
}

#[test]
fn diario_v4_de_projeto_sem_arquivo_e_convertido_e_aplicado() {
    let pasta = Pasta::nova("v4-sem-arquivo");
    let (c, rec) = diario_v4_sem_arquivo(&pasta);
    let bytes_v4 = fs::read(&rec).unwrap();

    let pendente = Documento::abrir_recuperacao_sem_arquivo(&rec, c.clone()).unwrap();
    assert_eq!(pendente.passos(), 2);
    assert_eq!(
        pendente.projeto().meta().versao_formato,
        modelo::VERSAO_FORMATO
    );
    let copias = copias_de(&rec);
    assert_eq!(copias.len(), 1, "{copias:?}");
    assert_eq!(fs::read(&copias[0]).unwrap(), bytes_v4);

    let b = pendente.aplicar().unwrap();
    assert_eq!(b.projeto.meta().nome, "Obra nunca salva 2");
    assert_eq!(fs::read(&copias[0]).unwrap(), bytes_v4);
}

#[test]
fn diario_sem_arquivo_v4_que_nao_converte_diz_que_a_conversao_falhou() {
    let pasta = Pasta::nova("v4-sem-arquivo-falha");
    let (c, rec) = diario_v4_sem_arquivo(&pasta);
    // O projeto de partida diz outra versão dentro: não é de um programa v4.
    let n = reescrever(&rec, &[("\"versao_formato\":4}", "\"versao_formato\":9}")]);
    assert!(n >= 1);
    let bytes = fs::read(&rec).unwrap();
    let texto = Documento::abrir_recuperacao_sem_arquivo(&rec, c.clone())
        .unwrap_err()
        .to_string();
    assert!(
        texto.contains("versão 4") && texto.contains("conversão"),
        "{texto}"
    );
    assert_eq!(fs::read(&rec).unwrap(), bytes, "o arquivo não mudou");
    assert!(copias_de(&rec).is_empty());
}

/// O móvel com receita do exemplo v4 que a edição de móvel do diário toca (o "Aéreo").
fn aereo_v4() -> modelo::Id<modelo::Movel> {
    modelo::Id::de_uuid(modelo::Uuid::from_u128(0x6e))
}

/// Simula o programa v4 editando um **móvel**: abre o `exemplo-v4.axarq`, muda a largura da
/// caixa e o nome do aéreo, cai sem salvar, e o diário fica escrito como a versão 4 o
/// escreveria: sem a `folga_de_encaixe` do padrão da receita (campo novo da v5) e sem o
/// `pistao` das frentes (que já sai ausente quando vazio), com a versão 4 no cabeçalho.
fn diario_v4_de_edicao_de_movel(pasta: &Pasta) -> (PathBuf, PathBuf) {
    let obra = pasta.0.join("obra.axarq");
    fs::copy(EXEMPLO_V4, &obra).unwrap();
    let Abertura::Aberto(mut a) = Documento::abrir(&obra, cfg()).unwrap() else {
        panic!("o exemplo v4 abre sem recuperação")
    };
    let movel = aereo_v4();
    let mut p = a.projeto.clone();
    let (_, registro) = p
        .transacao("editar o aéreo", |tx| {
            tx.alterar(movel, |m| {
                m.nome = "Aéreo da copa".into();
                m.receita.as_mut().expect("receita").trechos[0]
                    .caixa
                    .largura = modelo::Medida::de_decimos(9000);
            })
            .map(drop)
        })
        .unwrap();
    a.documento.registrar(&registro).unwrap();
    drop(a); // queda: nada salvo
    let rec = pasta.0.join("obra.axarq.recuperacao");
    assert!(rec.exists());
    // A receita do v4 não tinha trechos: o programa de hoje a grava com um, que volta para a receita.
    assert_eq!(
        receitas_sem_trechos(&rec),
        2,
        "a receita do móvel, antes e depois"
    );
    let atual = format!("\"versao_formato\":{}", modelo::VERSAO_FORMATO);
    // Cabeçalho (1); o registro do móvel não leva a versão (só o `meta` leva).
    assert_eq!(reescrever(&rec, &[(&atual, "\"versao_formato\":4")]), 1);
    // O padrão da receita do v4 não tinha a folga de encaixe: sai de antes e de depois.
    let folgas = reescrever(&rec, &[(",\"folga_de_encaixe\":5.0", "")]);
    assert_eq!(folgas, 2, "a folga de encaixe do padrão, antes e depois");
    (obra, rec)
}

/// Diário v4 com uma edição de móvel (receita sem `folga_de_encaixe` e frente sem `pistao`)
/// passa pela cadeia até a v5, é aplicado, e a receita ganha o valor inicial da folga e fica
/// sem pistão.
#[test]
fn diario_v4_com_edicao_de_movel_e_convertido_e_aplicado() {
    let pasta = Pasta::nova("v4-movel");
    let (obra, rec) = diario_v4_de_edicao_de_movel(&pasta);
    let texto_v4 = fs::read_to_string(&rec).unwrap();
    assert!(!texto_v4.contains("folga_de_encaixe"));
    assert!(!texto_v4.contains("\"pistao\""));
    assert!(texto_v4.contains("Aéreo da copa"));

    let movel = aereo_v4();
    let Abertura::Recuperacao(pendente) = Documento::abrir(&obra, cfg()).unwrap() else {
        panic!("esperava a recuperação oferecida")
    };
    assert_eq!(
        pendente.situacao(),
        SituacaoRecuperacao::Disponivel {
            passos: 1,
            problema: None
        }
    );
    let antes = pendente.projeto().obter(movel).unwrap();
    assert_ne!(antes.nome, "Aéreo da copa");
    let b = pendente.aplicar().unwrap();
    assert_eq!(b.projeto.meta().versao_formato, modelo::VERSAO_FORMATO);
    let m = b.projeto.obter(movel).unwrap();
    assert_eq!(m.nome, "Aéreo da copa");
    let r = m.receita.as_ref().expect("receita");
    assert_eq!(r.trechos[0].caixa.largura, modelo::Medida::de_decimos(9000));
    // Os campos que a v4 não tinha vêm com o valor inicial: folga de 5 mm e frentes sem pistão.
    assert_eq!(
        r.padrao.folga_de_encaixe,
        modelo::PadraoConstrutivo::default().folga_de_encaixe
    );
    assert!(!r.trechos[0].frentes.is_empty());
    assert!(r.trechos[0].frentes.iter().all(|f| f.pistao.is_none()));
    b.projeto.validar().unwrap();
    // O diário convertido ficou na versão atual e, ao cair de novo, volta como qualquer outro.
    let atual = fs::read_to_string(&rec).unwrap();
    assert!(
        atual
            .lines()
            .next()
            .unwrap()
            .contains(&format!("\"versao_formato\":{}", modelo::VERSAO_FORMATO))
    );
    drop(b);
    let Abertura::Recuperacao(de_novo) = Documento::abrir(&obra, cfg()).unwrap() else {
        panic!("o diário convertido é oferecido de novo")
    };
    assert_eq!(de_novo.passos(), 1);
}

/// A cadeia de diário vai da 3 até a atual sem buraco, e o diário de 1 ou de 2 (ou de uma versão
/// mais nova que a do programa) não tem conversão.
#[test]
fn cadeia_de_diario_vai_da_3_ate_a_atual() {
    use arquivo::conversao::{CONVERSOES_DE_DIARIO, cadeia_de_diario};
    assert_eq!(
        CONVERSOES_DE_DIARIO.len(),
        (modelo::VERSAO_FORMATO - 3) as usize
    );
    for de in 3..modelo::VERSAO_FORMATO {
        let cadeia = cadeia_de_diario(de, modelo::VERSAO_FORMATO).expect("há cadeia");
        assert_eq!(cadeia.len() as u32, modelo::VERSAO_FORMATO - de);
    }
    assert!(cadeia_de_diario(2, modelo::VERSAO_FORMATO).is_none());
    assert!(cadeia_de_diario(1, modelo::VERSAO_FORMATO).is_none());
    assert!(cadeia_de_diario(modelo::VERSAO_FORMATO, modelo::VERSAO_FORMATO).is_none());
    assert!(cadeia_de_diario(modelo::VERSAO_FORMATO + 1, modelo::VERSAO_FORMATO).is_none());
}

/// Grava o diário v4 de ouro (nunca regrava um que existe), como a versão 4 o escreveria.
#[test]
#[ignore = "grava o diário v4 de ouro se ele ainda não existe"]
fn gravar_diario_v4() {
    if std::env::var("GRAVAR_EXEMPLO").as_deref() != Ok("1") {
        return;
    }
    assert!(
        !Path::new(DIARIO_V4).exists(),
        "o diário v4 de ouro nunca é regravado"
    );
    let pasta = Pasta::nova("gravar-v4");
    let (_, rec, _) = diario_v4_de_queda(&pasta);
    fs::copy(&rec, DIARIO_V4).unwrap();
}

// ---- O diário da versão 5, convertido pela 5 → 6 (receita com trechos) --------------------

/// Simula o programa v5 editando um **móvel**: abre o `exemplo-v5.axarq`, muda a largura da
/// caixa e o nome do aéreo (que tem frente basculante com pistão), cai sem salvar, e o diário
/// fica escrito como a versão 5 o escreveria: a receita sem `trechos` (com `caixa`, `interior` e
/// `frentes` direto nela) e a versão 5 no cabeçalho.
#[test]
fn diario_v5_com_edicao_de_movel_e_convertido_e_aplicado() {
    let pasta = Pasta::nova("v5-movel");
    let obra = pasta.0.join("obra.axarq");
    fs::copy(EXEMPLO_V5, &obra).unwrap();
    let Abertura::Aberto(mut a) = Documento::abrir(&obra, cfg()).unwrap() else {
        panic!("o exemplo v5 abre sem recuperação")
    };
    let movel = aereo_v4();
    let mut p = a.projeto.clone();
    let pistao_antes = p.obter(movel).unwrap().receita.as_ref().unwrap().trechos[0]
        .frentes
        .iter()
        .map(|f| f.pistao)
        .collect::<Vec<_>>();
    assert!(
        pistao_antes.iter().any(Option::is_some),
        "o aéreo v5 tem pistão"
    );
    let (_, registro) = p
        .transacao("editar o aéreo", |tx| {
            tx.alterar(movel, |m| {
                m.nome = "Aéreo da copa".into();
                m.receita.as_mut().expect("receita").trechos[0]
                    .caixa
                    .largura = modelo::Medida::de_decimos(9000);
            })
            .map(drop)
        })
        .unwrap();
    a.documento.registrar(&registro).unwrap();
    drop(a); // queda: nada salvo
    let rec = pasta.0.join("obra.axarq.recuperacao");
    assert!(rec.exists());
    assert_eq!(
        receitas_sem_trechos(&rec),
        2,
        "a receita do móvel, antes e depois"
    );
    let atual = format!("\"versao_formato\":{}", modelo::VERSAO_FORMATO);
    assert_eq!(reescrever(&rec, &[(&atual, "\"versao_formato\":5")]), 1);
    let texto_v5 = fs::read_to_string(&rec).unwrap();
    assert!(!texto_v5.contains("\"trechos\""));
    assert!(texto_v5.contains("folga_de_encaixe") && texto_v5.contains("\"pistao\""));
    let bytes_v5 = fs::read(&rec).unwrap();

    let Abertura::Recuperacao(pendente) = Documento::abrir(&obra, cfg()).unwrap() else {
        panic!("esperava a recuperação oferecida")
    };
    assert_eq!(
        pendente.situacao(),
        SituacaoRecuperacao::Disponivel {
            passos: 1,
            problema: None
        }
    );
    // O original (v5) ficou intacto ao lado, antes de qualquer regravação.
    let copias = copias_de(&rec);
    assert_eq!(copias.len(), 1, "{copias:?}");
    assert_eq!(fs::read(&copias[0]).unwrap(), bytes_v5);

    let b = pendente.aplicar().unwrap();
    assert_eq!(b.projeto.meta().versao_formato, modelo::VERSAO_FORMATO);
    let m = b.projeto.obter(movel).unwrap();
    assert_eq!(m.nome, "Aéreo da copa");
    let r = m.receita.as_ref().expect("receita");
    assert_eq!(r.trechos.len(), 1, "a receita v5 vira um trecho só");
    assert_eq!(r.trechos[0].caixa.largura, modelo::Medida::de_decimos(9000));
    let pistao_depois = r.trechos[0]
        .frentes
        .iter()
        .map(|f| f.pistao)
        .collect::<Vec<_>>();
    assert_eq!(pistao_depois, pistao_antes, "o pistão da v5 continua");
    assert_eq!(
        r.padrao.folga_de_encaixe.mm(),
        8.0,
        "a folga do aéreo do exemplo v5 continua"
    );
    b.projeto.validar().unwrap();
    let atual_texto = fs::read_to_string(&rec).unwrap();
    assert!(atual_texto.lines().next().unwrap().contains(&atual));
    assert!(atual_texto.contains("\"trechos\""));
    assert_eq!(fs::read(&copias[0]).unwrap(), bytes_v5);
}

// ---- O diário da versão 6, convertido pela 6 → 7 (medidas do gaveteiro) -------------------

/// Simula o programa v6 editando um **móvel**: abre o `exemplo-v6.axarq`, muda a largura da caixa
/// e o nome do aéreo, cai sem salvar, e o diário fica escrito como a versão 6 o escreveria (a
/// versão 6 no cabeçalho, no projeto de partida e nos `meta`). A 6 → 7 só sobe a versão: o diário
/// é oferecido, o original (v6) fica intacto ao lado, e o projeto aplicado é o da versão atual.
#[test]
fn diario_v6_com_edicao_de_movel_e_convertido_e_aplicado() {
    let pasta = Pasta::nova("v6-movel");
    let obra = pasta.0.join("obra.axarq");
    fs::copy(EXEMPLO_V6, &obra).unwrap();
    let Abertura::Aberto(mut a) = Documento::abrir(&obra, cfg()).unwrap() else {
        panic!("o exemplo v6 abre sem recuperação")
    };
    let movel = aereo_v4();
    let mut p = a.projeto.clone();
    let (_, registro) = p
        .transacao("editar o aéreo", |tx| {
            tx.alterar(movel, |m| {
                m.nome = "Aéreo da copa".into();
                m.receita.as_mut().expect("receita").trechos[0]
                    .caixa
                    .largura = modelo::Medida::de_decimos(9000);
            })
            .map(drop)
        })
        .unwrap();
    a.documento.registrar(&registro).unwrap();
    drop(a); // queda: nada salvo
    let rec = pasta.0.join("obra.axarq.recuperacao");
    assert!(rec.exists());
    let atual = format!("\"versao_formato\":{}", modelo::VERSAO_FORMATO);
    // O cabeçalho leva a versão: volta para a 6, como o programa v6 escreveria.
    assert_eq!(reescrever(&rec, &[(&atual, "\"versao_formato\":6")]), 1);
    let texto_v6 = fs::read_to_string(&rec).unwrap();
    assert!(!texto_v6.contains(&atual));
    let bytes_v6 = fs::read(&rec).unwrap();

    let Abertura::Recuperacao(pendente) = Documento::abrir(&obra, cfg()).unwrap() else {
        panic!("esperava a recuperação oferecida")
    };
    assert_eq!(
        pendente.situacao(),
        SituacaoRecuperacao::Disponivel {
            passos: 1,
            problema: None
        }
    );
    // O original (v6) ficou intacto ao lado, antes de qualquer regravação.
    let copias = copias_de(&rec);
    assert_eq!(copias.len(), 1, "{copias:?}");
    assert_eq!(fs::read(&copias[0]).unwrap(), bytes_v6);

    let b = pendente.aplicar().unwrap();
    assert_eq!(b.projeto.meta().versao_formato, modelo::VERSAO_FORMATO);
    let m = b.projeto.obter(movel).unwrap();
    assert_eq!(m.nome, "Aéreo da copa");
    let r = m.receita.as_ref().expect("receita");
    assert_eq!(r.trechos[0].caixa.largura, modelo::Medida::de_decimos(9000));
    b.projeto.validar().unwrap();
    // O diário convertido ficou na versão atual.
    let atual_texto = fs::read_to_string(&rec).unwrap();
    assert!(atual_texto.lines().next().unwrap().contains(&atual));
    assert_eq!(fs::read(&copias[0]).unwrap(), bytes_v6);
}
