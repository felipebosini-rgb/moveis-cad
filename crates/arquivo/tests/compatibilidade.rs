//! O `.axarq` é um ZIP comum: abre com as ferramentas do sistema (`unzip`) e com o Python,
//! sem biblioteca especial (o Marcenaria App, em Node, depende disso). Os testes pulam, com
//! mensagem, quando a ferramenta não existe na máquina.

mod comum;

use std::path::Path;
use std::process::{Command, Output};

use arquivo::*;
use comum::*;

/// Roda o programa; `None` (e mensagem) se ele não existir ou não puder ser iniciado (no
/// Windows o atalho `python3` da Microsoft Store falha ao iniciar com um erro que não é
/// "não encontrado").
fn rodar(programa: &str, args: &[&str]) -> Option<Output> {
    match Command::new(programa).args(args).output() {
        Ok(saida) => Some(saida),
        Err(e) => {
            eprintln!("PULADO: {programa} não existe ou não inicia nesta máquina ({e})");
            None
        }
    }
}

/// Se há um Python 3 que funciona (no Windows `python3` pode ser só um atalho da Microsoft
/// Store que não roda nada); senão, mensagem e `false`.
fn python_funciona() -> bool {
    match rodar("python3", &["-I", "-c", "import zipfile"]) {
        Some(s) if s.status.success() => true,
        Some(_) => {
            eprintln!("PULADO: python3 existe mas não roda (atalho sem instalação?)");
            false
        }
        None => false,
    }
}

fn texto(v: &[u8]) -> String {
    String::from_utf8_lossy(v).into_owned()
}

/// Um `.axarq` gravado pelo programa (projeto completo, miniatura e recursos).
fn gravar(pasta: &PastaTemp) -> std::path::PathBuf {
    let relogio = RelogioFalso::novo();
    let rec = PastaTemp::nova("rec-compat");
    let mut cfg = configuracao_com_pasta(&relogio, &rec);
    cfg.conteiner = std::sync::Arc::new(ConteinerZip);
    let p = projeto_completo();
    let mut doc = Documento::novo(&p, cfg).unwrap();
    doc.definir_miniatura(Some(vec![0x89, b'P', b'N', b'G', 1, 2, 3]));
    for (bytes, ext, nome) in [
        (&b"test"[..], "png", "carvalho.png"),
        (b"test2", "glb", "geladeira.skp"),
    ] {
        doc.adicionar_recurso(bytes.to_vec(), ext, nome).unwrap();
    }
    let caminho = pasta.caminho("obra.axarq");
    doc.salvar_como(&caminho, &p).unwrap();
    doc.fechar().unwrap();
    caminho
}

fn conferir_com_unzip(caminho: &Path, versao: u32) {
    let arq = caminho.to_str().unwrap();
    let Some(t) = rodar("unzip", &["-t", arq]) else {
        return;
    };
    assert!(t.status.success(), "unzip -t: {}", texto(&t.stdout));
    assert!(
        texto(&t.stdout).contains("No errors detected"),
        "{}",
        texto(&t.stdout)
    );
    // Ler o manifesto como um programa de fora faria.
    let m = rodar("unzip", &["-p", arq, "manifesto.json"]).unwrap();
    assert!(m.status.success());
    let json: serde_json::Value = serde_json::from_slice(&m.stdout).unwrap();
    assert_eq!(json["formato"], NOME_FORMATO);
    assert_eq!(json["versao_formato"], versao);
}

#[test]
fn unzip_do_sistema_abre_o_arquivo_gravado() {
    let pasta = PastaTemp::nova("unzip");
    conferir_com_unzip(&gravar(&pasta), modelo::VERSAO_FORMATO);
}

#[test]
fn unzip_do_sistema_abre_o_exemplo_da_versao_1() {
    conferir_com_unzip(&dados("exemplo-v1.axarq"), 1);
}

#[test]
fn unzip_do_sistema_abre_o_exemplo_da_versao_2() {
    conferir_com_unzip(&dados("exemplo-v2.axarq"), 2);
}

#[test]
fn unzip_do_sistema_abre_o_exemplo_da_versao_3() {
    conferir_com_unzip(&dados("exemplo-v3.axarq"), 3);
}

#[test]
fn unzip_do_sistema_abre_o_exemplo_da_versao_4() {
    conferir_com_unzip(&dados("exemplo-v4.axarq"), 4);
}

#[test]
fn unzip_do_sistema_abre_o_exemplo_da_versao_5() {
    conferir_com_unzip(&dados("exemplo-v5.axarq"), 5);
}

#[test]
fn python_abre_o_arquivo_gravado() {
    if !python_funciona() {
        return;
    }
    let pasta = PastaTemp::nova("python");
    let caminho = gravar(&pasta);
    let arq = caminho.to_str().unwrap();
    // `-I`: Python isolado, sem pegar módulo da pasta atual.
    let l = rodar("python3", &["-I", "-m", "zipfile", "-l", arq]).unwrap();
    assert!(l.status.success(), "{}", texto(&l.stderr));
    let lista = texto(&l.stdout);
    for nome in [
        "manifesto.json",
        "projeto.json",
        "miniatura.png",
        "recursos/",
    ] {
        assert!(lista.contains(nome), "{nome} não está em:\n{lista}");
    }
    let t = rodar("python3", &["-I", "-m", "zipfile", "-t", arq]).unwrap();
    assert!(t.status.success(), "{}", texto(&t.stderr));
}

#[test]
fn salvar_sem_material_de_parede_ou_bancada_nao_grava_campos_opcionais() {
    let pasta = PastaTemp::nova("retro-parede-bancada");
    let caminho = gravar(&pasta);
    let Some(saida) = rodar("unzip", &["-p", caminho.to_str().unwrap(), "projeto.json"]) else {
        return;
    };
    assert!(saida.status.success());
    let conteudo = texto(&saida.stdout);
    assert!(
        !conteudo.contains("material_face_esquerda"),
        "não deve gravar material_face_esquerda quando ausente"
    );
    assert!(
        !conteudo.contains("material_face_direita"),
        "não deve gravar material_face_direita quando ausente"
    );
    assert!(
        !conteudo.contains("\"bancada\""),
        "não deve gravar bancada quando ausente"
    );
}

#[test]
fn salvar_e_reabrir_com_material_de_parede_e_bancada_preserva_tudo() {
    let pasta = PastaTemp::nova("salva-parede-bancada");
    let relogio = RelogioFalso::novo();
    let rec = PastaTemp::nova("rec-parede-bancada");
    let mut cfg = configuracao_com_pasta(&relogio, &rec);
    cfg.conteiner = std::sync::Arc::new(ConteinerZip);

    let mut p = projeto_completo();
    let parede_id = p.paredes().iter().next().map(|(id, _)| id).unwrap();
    let movel_id = p.moveis().iter().next().map(|(id, _)| id).unwrap();
    let mat_id = p.materiais().iter().next().map(|(id, _)| id).unwrap();
    p.transacao("aplica material em parede e bancada", |tx| {
        tx.alterar(parede_id, |pa| {
            pa.material_face_esquerda = Some(mat_id);
            pa.material_face_direita = Some(mat_id);
        })?;
        tx.alterar(movel_id, |m| {
            m.bancada = Some(modelo::BancadaVisual {
                material: mat_id,
                espessura_mm: 38.0,
                avanco_frontal_mm: 25.0,
            });
        })?;
        Ok::<(), modelo::Erro>(())
    })
    .unwrap();

    let mut doc = Documento::novo(&p, cfg.clone()).unwrap();
    let caminho = pasta.caminho("com-parede-e-bancada.axarq");
    doc.salvar_como(&caminho, &p).unwrap();
    doc.fechar().unwrap();

    conferir_com_unzip(&caminho, modelo::VERSAO_FORMATO);
    let a = aberto(Documento::abrir(&caminho, cfg).unwrap());
    let pa = a.projeto.obter(parede_id).unwrap();
    assert_eq!(pa.material_face_esquerda, Some(mat_id));
    assert_eq!(pa.material_face_direita, Some(mat_id));
    let bc = a.projeto.obter(movel_id).unwrap().bancada.as_ref().unwrap();
    assert_eq!(bc.material, mat_id);
    assert_eq!(bc.espessura_mm, 38.0);
    assert_eq!(bc.avanco_frontal_mm, 25.0);
    a.documento.fechar().unwrap();
}
