//! O diário de recuperação escrito pela versão anterior do formato (3) é convertido para a 4 e
//! aplicável (achado I1 da revisão do PR 6A). A queda costuma ser o motivo da atualização do
//! programa: o usuário reabre a obra já na versão nova e o trabalho não salvo tem de voltar.
//!
//! Portado das sondas S01 da revisão. O diário v3 é produzido como a versão 3 o escreveria
//! (diário v4 com `versao_formato` 3 no cabeçalho e nos `meta`, e sem as tabelas novas no projeto
//! de partida) sobre o `exemplo-v3.axarq` real; o arquivo `dados/diario-v3.recuperacao`
//! (gravado uma vez, nunca regravado) é o mesmo diário congelado.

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
    let obra = pasta.0.join("obra.axarq");
    fs::copy(EXEMPLO_V3, &obra).unwrap();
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
    let versao = format!("\"versao_formato\":{}", modelo::VERSAO_FORMATO);
    let trocas = reescrever(&rec, &[(&versao, "\"versao_formato\":3")]);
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
