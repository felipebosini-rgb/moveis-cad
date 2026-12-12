//! Persistência atômica de [`PerfilDeReconhecimento`] em
//! `<config>/AxiordosArq/reconhecimento/<nome>.json` (etapa D3).

use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use reconhecimento::PerfilDeReconhecimento;

use crate::configuracao_disco;

/// Subpasta dentro da pasta de configuração do programa.
pub const SUBPASTA_PERFIS: &str = "reconhecimento";

/// Pasta padrão de perfis de reconhecimento do usuário.
pub fn pasta_de_perfis() -> Option<PathBuf> {
    configuracao_disco::pasta_de_configuracao().map(|p| p.join(SUBPASTA_PERFIS))
}

/// Sanitiza o nome do perfil para formar um nome de arquivo ASCII seguro (`<nome>.json`),
/// removendo acentos para que `"Padrão"` corresponda sempre a `padrao.json`.
pub fn nome_arquivo_perfil(nome: &str) -> String {
    let normalizado = reconhecimento::normalizacao::normalizar_identificador(nome);
    let mut limpo = String::new();
    for ch in normalizado.chars() {
        if ch.is_ascii_alphanumeric() || ch == '-' || ch == '_' {
            limpo.push(ch.to_ascii_lowercase());
        } else if ch.is_whitespace() && !limpo.ends_with('_') {
            limpo.push('_');
        }
    }
    let limpo = limpo.trim_matches('_');
    if limpo.is_empty() {
        "padrao.json".to_string()
    } else {
        format!("{limpo}.json")
    }
}

/// Grava `perfil` de forma atômica (escreve em `.tmp` na mesma pasta e renomeia) dentro de `pasta`.
pub fn gravar_perfil_em(pasta: &Path, perfil: &PerfilDeReconhecimento) -> Result<PathBuf, String> {
    perfil.validar()?;
    fs::create_dir_all(pasta)
        .map_err(|e| format!("não foi possível criar pasta de perfis: {e}"))?;

    let nome_arq = nome_arquivo_perfil(&perfil.nome);
    let destino = pasta.join(&nome_arq);
    let temporario = pasta.join(format!(".{nome_arq}.tmp"));

    let json = serde_json::to_string_pretty(perfil)
        .map_err(|e| format!("falha ao serializar perfil: {e}"))?;

    fs::write(&temporario, json.as_bytes())
        .map_err(|e| format!("falha ao gravar arquivo temporário do perfil: {e}"))?;

    // No Windows, `rename` pode falhar se o destino já existe; remove antes em caso de erro.
    if let Err(err) = fs::rename(&temporario, &destino) {
        if destino.exists() {
            let _ = fs::remove_file(&destino);
            fs::rename(&temporario, &destino).map_err(|e2| {
                let _ = fs::remove_file(&temporario);
                format!("falha ao finalizar gravação do perfil: {e2}")
            })?;
        } else {
            let _ = fs::remove_file(&temporario);
            return Err(format!("falha ao finalizar gravação do perfil: {err}"));
        }
    }

    Ok(destino)
}

/// Carrega um perfil JSON a partir de `caminho`, validando seus campos.
pub fn carregar_perfil_de(caminho: &Path) -> Result<PerfilDeReconhecimento, String> {
    let texto =
        fs::read_to_string(caminho).map_err(|e| format!("não foi possível ler o perfil: {e}"))?;
    let perfil: PerfilDeReconhecimento =
        serde_json::from_str(&texto).map_err(|e| format!("perfil JSON inválido: {e}"))?;
    perfil.validar()?;
    Ok(perfil)
}

/// Lista todos os perfis válidos salvos em `pasta`, ordenados pelo nome.
#[allow(dead_code)]
pub fn listar_perfis_em(pasta: &Path) -> Vec<PerfilDeReconhecimento> {
    let Ok(entradas) = fs::read_dir(pasta) else {
        return Vec::new();
    };
    let mut caminhos: Vec<PathBuf> = entradas
        .filter_map(Result::ok)
        .map(|e| e.path())
        .filter(|p| {
            p.is_file()
                && p.extension()
                    .and_then(|e| e.to_str())
                    .is_some_and(|e| e.eq_ignore_ascii_case("json"))
        })
        .collect();
    caminhos.sort();

    let mut perfis = Vec::new();
    for c in caminhos {
        if let Ok(p) = carregar_perfil_de(&c) {
            perfis.push(p);
        }
    }
    perfis
}

/// Carrega o perfil padrão do usuário (ou devolve [`PerfilDeReconhecimento::padrao`] se não existir).
pub fn carregar_perfil_padrao_usuario() -> PerfilDeReconhecimento {
    let Some(pasta) = pasta_de_perfis() else {
        return PerfilDeReconhecimento::padrao();
    };
    let caminho = pasta.join("padrao.json");
    carregar_perfil_de(&caminho).unwrap_or_else(|_| PerfilDeReconhecimento::padrao())
}

/// Salva `perfil` na pasta padrão de configuração do usuário.
pub fn salvar_perfil_usuario(perfil: &PerfilDeReconhecimento) -> Result<PathBuf, String> {
    let pasta = pasta_de_perfis().ok_or_else(|| {
        io::Error::new(
            io::ErrorKind::NotFound,
            "pasta de configuração do usuário não encontrada",
        )
        .to_string()
    })?;
    gravar_perfil_em(&pasta, perfil)
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn gravacao_atomica_e_leitura_de_perfil() {
        let dir =
            std::env::temp_dir().join(format!("axiordos_perfis_teste_{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);

        let mut perfil = PerfilDeReconhecimento::padrao();
        perfil.nome = "Escritório Central".to_string();
        perfil.camadas_parede.push("MINHA_PAREDE".to_string());

        let salvo = gravar_perfil_em(&dir, &perfil).expect("gravar perfil");
        assert!(
            salvo.ends_with("escritório_central.json")
                || salvo.extension() == Some("json".as_ref())
        );

        let lido = carregar_perfil_de(&salvo).expect("carregar perfil");
        assert_eq!(lido, perfil);

        let lista = listar_perfis_em(&dir);
        assert_eq!(lista.len(), 1);
        assert_eq!(lista[0].nome, "Escritório Central");

        let _ = fs::remove_dir_all(&dir);
    }
}
