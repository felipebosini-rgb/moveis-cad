//! `resumo.txt`: o registro do que foi exportado.
//!
//! Texto UTF-8 sem BOM, fim de linha LF (os CSV é que usam CRLF). Nada vem do relógio nem do
//! ambiente, e a data nem entra (ela só aparece no nome da pasta): mesmo projeto + mesmo
//! perfil = mesmos bytes.
//!
//! Conteúdo, nesta ordem: obra, perfil (nome, versão do formato e SHA-256 do JSON do perfil
//! usado, ver [`sha256_do_perfil`]), versão do formato do projeto, contagens (níveis, cômodos,
//! paredes, aberturas, pisos, forros), avisos (código e texto, em ordem) e o SHA-256 de cada
//! arquivo gerado, em ordem de nome. O próprio `resumo.txt` não entra na lista (um arquivo não
//! consegue conter o próprio hash).

use std::collections::BTreeMap;
use std::fmt::Write as _;

use modelo::Projeto;
use sha2::{Digest, Sha256};

use crate::calculo::AvisoQuantitativo;
use crate::perfil::PerfilQuantitativos;

/// SHA-256 em hexadecimal minúsculo.
pub fn sha256_hex(bytes: &[u8]) -> String {
    let mut s = String::with_capacity(64);
    for b in Sha256::digest(bytes).iter() {
        let _ = write!(s, "{b:02x}");
    }
    s
}

/// SHA-256 (hexadecimal minúsculo) do JSON do perfil
/// ([`PerfilQuantitativos::para_json`]): com ele se reproduz a exportação com o mesmo perfil,
/// mesmo que o nome tenha sido reaproveitado.
pub fn sha256_do_perfil(perfil: &PerfilQuantitativos) -> String {
    sha256_hex(perfil.para_json().as_bytes())
}

/// Escreve o `resumo.txt` (ver o módulo). `arquivos` são os arquivos gerados, sem o resumo.
pub fn escrever_resumo(
    projeto: &Projeto,
    perfil: &PerfilQuantitativos,
    avisos: &[AvisoQuantitativo],
    arquivos: &BTreeMap<String, Vec<u8>>,
) -> Vec<u8> {
    let mut t = String::new();
    let _ = writeln!(t, "Resumo dos quantitativos");
    let _ = writeln!(t, "Obra: {}", projeto.meta().nome);
    let _ = writeln!(
        t,
        "Perfil: {} (formato versão {})",
        perfil.identificacao.nome, perfil.versao_formato
    );
    let _ = writeln!(t, "SHA-256 do perfil: {}", sha256_do_perfil(perfil));
    let _ = writeln!(
        t,
        "Formato do projeto: versão {}",
        projeto.meta().versao_formato
    );
    let _ = writeln!(t);
    let _ = writeln!(t, "Contagens");
    let _ = writeln!(t, "Níveis: {}", projeto.niveis().len());
    let _ = writeln!(t, "Cômodos: {}", projeto.comodos().len());
    let _ = writeln!(t, "Paredes: {}", projeto.paredes().len());
    let _ = writeln!(t, "Aberturas: {}", projeto.aberturas().len());
    let _ = writeln!(t, "Pisos: {}", projeto.pisos().len());
    let _ = writeln!(t, "Forros: {}", projeto.forros().len());
    let _ = writeln!(t);
    let _ = writeln!(t, "Avisos: {}", avisos.len());
    for a in avisos {
        let _ = writeln!(t, "- {} {}", a.codigo, a.texto);
    }
    let _ = writeln!(t);
    let _ = writeln!(t, "SHA-256 dos arquivos");
    for (nome, bytes) in arquivos {
        let _ = writeln!(t, "{}  {}", sha256_hex(bytes), nome);
    }
    t.into_bytes()
}

#[cfg(test)]
mod testes {
    use super::*;
    use crate::testes_comuns::perfil_exato;

    #[test]
    fn sha256_de_valores_conhecidos() {
        assert_eq!(
            sha256_hex(b""),
            "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
        );
        assert_eq!(
            sha256_hex(b"abc"),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
    }

    #[test]
    fn mudar_o_perfil_muda_o_hash() {
        let mut p = perfil_exato();
        let antes = sha256_do_perfil(&p);
        assert_eq!(antes.len(), 64);
        p.numeros.casas_area = 3;
        assert_ne!(sha256_do_perfil(&p), antes);
    }

    #[test]
    fn resumo_lista_contagens_avisos_e_hashes_em_ordem() {
        let projeto = Projeto::novo("Casa Silva");
        let perfil = perfil_exato();
        let avisos = vec![AvisoQuantitativo {
            codigo: "QT001",
            texto: "Cômodo Sala sem piso no estado final.".to_owned(),
        }];
        let mut arquivos = BTreeMap::new();
        arquivos.insert("b.csv".to_owned(), b"b".to_vec());
        arquivos.insert("a.csv".to_owned(), b"a".to_vec());
        let texto =
            String::from_utf8(escrever_resumo(&projeto, &perfil, &avisos, &arquivos)).unwrap();
        assert!(texto.starts_with("Resumo dos quantitativos\nObra: Casa Silva\n"));
        assert!(texto.contains(&format!(
            "SHA-256 do perfil: {}\n",
            sha256_do_perfil(&perfil)
        )));
        assert!(texto.contains("Níveis: 0\n") && texto.contains("Forros: 0\n"));
        assert!(texto.contains("Avisos: 1\n- QT001 Cômodo Sala sem piso no estado final.\n"));
        let a = texto.find("  a.csv").unwrap();
        let b = texto.find("  b.csv").unwrap();
        assert!(a < b);
        assert!(!texto.contains('\r'));
        assert!(texto.ends_with('\n'));
    }
}
