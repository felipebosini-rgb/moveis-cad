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

/// Tamanho máximo, em caracteres, da parte legível do nome de arquivo (sem o sufixo).
const LIMITE_HASTE_ARQUIVO: usize = 80;

/// Nomes de dispositivo reservados pelo Windows (valem também com extensão).
const NOMES_RESERVADOS_WINDOWS: [&str; 22] = [
    "con", "prn", "aux", "nul", "com1", "com2", "com3", "com4", "com5", "com6", "com7", "com8",
    "com9", "lpt1", "lpt2", "lpt3", "lpt4", "lpt5", "lpt6", "lpt7", "lpt8", "lpt9",
];

/// FNV-1a de 64 bits: estável entre execuções e versões do Rust (ao contrário de `DefaultHasher`).
fn hash_estavel(texto: &str) -> u64 {
    texto.bytes().fold(0xcbf2_9ce4_8422_2325, |h, b| {
        (h ^ u64::from(b)).wrapping_mul(0x0100_0000_01b3)
    })
}

/// Nome de arquivo do perfil: `<nome>.json`, sem acento, em caixa baixa, com espaço virando `_`
/// (M11: "Escritório Central" -> `escritorio_central.json`). `Padrão` vira `padrao.json`.
///
/// Quando a conversão não basta para um nome de arquivo seguro e único (caractere descartado como
/// `-`, `/` ou `!`, letras fora do ASCII, nome reservado do Windows, nome longo), o nome ganha o
/// sufixo `-<hash do nome original>`. Assim "Escritório A" e "Escritorio-A" não dividem arquivo, e
/// o nome sem letras ASCII nunca vira `padrao.json`.
pub fn nome_arquivo_perfil(nome: &str) -> String {
    // M11: o espaço vira `_` (o separador fica no nome: "Escritório A" -> escritorio_a), e o hífen,
    // que não pode virar `_` sem colidir com o espaço, sai e leva o sufixo de hash.
    let mut haste = String::new();
    let mut descartou = false;
    for ch in reconhecimento::normalizacao::sem_acento_maiusculo(nome.trim()).chars() {
        if ch.is_ascii_alphanumeric() {
            haste.push(ch.to_ascii_lowercase());
        } else if ch == ' ' || ch == '_' {
            haste.push('_');
        } else {
            descartou = true;
        }
    }
    let reservado = NOMES_RESERVADOS_WINDOWS.contains(&haste.as_str());
    let longo = haste.chars().count() > LIMITE_HASTE_ARQUIVO;
    if haste.is_empty() || haste.chars().all(|c| c == '_') || descartou || reservado || longo {
        let base: String = haste
            .trim_matches('_')
            .chars()
            .take(LIMITE_HASTE_ARQUIVO)
            .collect();
        let sufixo = format!(
            "{:016x}",
            hash_estavel(&reconhecimento::normalizacao::sem_acento_maiusculo(nome))
        );
        return if base.is_empty() {
            format!("perfil-{sufixo}.json")
        } else {
            format!("{base}-{sufixo}.json")
        };
    }
    format!("{haste}.json")
}

/// Grava `perfil` de forma atômica dentro de `pasta`: o mesmo `gravar_atomico` do `ativo.txt`
/// (temporário ao lado, sincronizado no disco e renomeado por cima do destino; MEN-6).
pub fn gravar_perfil_em(pasta: &Path, perfil: &PerfilDeReconhecimento) -> Result<PathBuf, String> {
    perfil.validar()?;
    fs::create_dir_all(pasta)
        .map_err(|e| format!("não foi possível criar pasta de perfis: {e}"))?;

    let destino = pasta.join(nome_arquivo_perfil(&perfil.nome));

    let json = serde_json::to_string_pretty(perfil)
        .map_err(|e| format!("falha ao serializar perfil: {e}"))?;

    crate::tabelas_disco::gravar_atomico(&destino, json.as_bytes())
        .map_err(|e| format!("falha ao gravar o perfil: {e}"))?;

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

/// Arquivo, dentro da pasta de perfis, que guarda o nome do arquivo do perfil ativo (M11).
const ARQUIVO_PERFIL_ATIVO: &str = "ativo.txt";

/// Lembra em `pasta` qual arquivo de perfil está ativo, para a próxima importação carregá-lo.
/// Gravado de forma atômica (M8): uma queda no meio não deixa o `ativo.txt` vazio.
pub fn gravar_perfil_ativo_em(pasta: &Path, arquivo: &str) -> Result<(), String> {
    let simples = Path::new(arquivo).file_name().and_then(|n| n.to_str()) == Some(arquivo);
    if !simples {
        return Err("nome de arquivo de perfil inválido".to_string());
    }
    fs::create_dir_all(pasta).map_err(|e| e.to_string())?;
    crate::tabelas_disco::gravar_atomico(&pasta.join(ARQUIVO_PERFIL_ATIVO), arquivo.as_bytes())
        .map_err(|e| e.to_string())
}

/// Carrega o perfil que `ativo.txt` aponta em `pasta`, se houver e for válido.
pub fn carregar_perfil_ativo_em(pasta: &Path) -> Option<PerfilDeReconhecimento> {
    let arquivo = fs::read_to_string(pasta.join(ARQUIVO_PERFIL_ATIVO)).ok()?;
    let arquivo = arquivo.trim();
    if Path::new(arquivo).file_name().and_then(|n| n.to_str()) != Some(arquivo) {
        return None;
    }
    carregar_perfil_de(&pasta.join(arquivo)).ok()
}

/// Carrega o perfil ativo do usuário: o que foi salvo por último (M11, com o nome dele), ou o
/// `padrao.json`, ou o padrão do programa.
pub fn carregar_perfil_padrao_usuario() -> PerfilDeReconhecimento {
    let Some(pasta) = pasta_de_perfis() else {
        return PerfilDeReconhecimento::padrao();
    };
    if let Some(perfil) = carregar_perfil_ativo_em(&pasta) {
        return perfil;
    }
    let caminho = pasta.join("padrao.json");
    carregar_perfil_de(&caminho).unwrap_or_else(|_| PerfilDeReconhecimento::padrao())
}

/// Salva `perfil` na pasta padrão de configuração do usuário e o torna o perfil ativo.
pub fn salvar_perfil_usuario(perfil: &PerfilDeReconhecimento) -> Result<PathBuf, String> {
    let pasta = pasta_de_perfis().ok_or_else(|| {
        io::Error::new(
            io::ErrorKind::NotFound,
            "pasta de configuração do usuário não encontrada",
        )
        .to_string()
    })?;
    let salvo = gravar_perfil_em(&pasta, perfil)?;
    if let Some(nome) = salvo.file_name().and_then(|n| n.to_str()) {
        gravar_perfil_ativo_em(&pasta, nome)?;
    }
    Ok(salvo)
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
        assert_eq!(
            salvo.file_name().and_then(|n| n.to_str()),
            Some("escritorio_central.json")
        );

        let lido = carregar_perfil_de(&salvo).expect("carregar perfil");
        assert_eq!(lido, perfil);

        let lista = listar_perfis_em(&dir);
        assert_eq!(lista.len(), 1);
        assert_eq!(lista[0].nome, "Escritório Central");

        let _ = fs::remove_dir_all(&dir);
    }

    /// MEN-6: regravar um perfil por cima (mesmo nome) deixa só o último, lido por inteiro, e não
    /// sobra temporário na pasta.
    #[test]
    fn perfil_regravado_por_cima_fica_so_com_o_ultimo() {
        let dir =
            std::env::temp_dir().join(format!("axiordos_perfil_regravado_{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);

        let mut primeiro = PerfilDeReconhecimento::padrao();
        primeiro.nome = "Escritório Central".to_string();
        primeiro.camadas_parede.push("PRIMEIRA".to_string());
        gravar_perfil_em(&dir, &primeiro).expect("primeira gravação");

        let mut segundo = primeiro.clone();
        segundo.camadas_parede = vec!["SEGUNDA".to_string()];
        let salvo = gravar_perfil_em(&dir, &segundo).expect("regravação por cima");

        assert_eq!(
            carregar_perfil_de(&salvo).expect("carregar perfil"),
            segundo
        );
        let arquivos: Vec<String> = fs::read_dir(&dir)
            .expect("ler pasta")
            .filter_map(|e| e.ok().map(|e| e.file_name().to_string_lossy().into_owned()))
            .collect();
        assert_eq!(arquivos, vec!["escritorio_central.json".to_string()]);

        let _ = fs::remove_dir_all(&dir);
    }

    /// M8: o `ativo.txt` é trocado por renomeação de um temporário ao lado, não escrito por cima.
    /// Com a escrita direta o número do inode fica igual e uma queda no meio deixa o arquivo vazio.
    #[cfg(unix)]
    #[test]
    fn perfil_ativo_e_trocado_por_renomeacao_sem_sobra() {
        use std::os::unix::fs::MetadataExt;
        let dir =
            std::env::temp_dir().join(format!("axiordos_ativo_atomico_{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).expect("pasta");
        let caminho = dir.join(ARQUIVO_PERFIL_ATIVO);

        gravar_perfil_ativo_em(&dir, "primeiro.json").expect("primeira gravação");
        let antes = fs::metadata(&caminho).expect("ativo").ino();
        gravar_perfil_ativo_em(&dir, "segundo.json").expect("segunda gravação");
        let depois = fs::metadata(&caminho).expect("ativo").ino();

        assert_ne!(
            antes, depois,
            "o ativo.txt foi escrito por cima, não renomeado"
        );
        assert_eq!(fs::read_to_string(&caminho).expect("ler"), "segundo.json");
        let sobras: Vec<String> = fs::read_dir(&dir)
            .expect("listar")
            .filter_map(Result::ok)
            .map(|e| e.file_name().to_string_lossy().into_owned())
            .filter(|n| n != ARQUIVO_PERFIL_ATIVO)
            .collect();
        assert!(sobras.is_empty(), "sobrou temporário: {sobras:?}");
        let _ = fs::remove_dir_all(&dir);
    }

    /// M8: `ativo.txt` vazio (de uma queda antiga) não aponta para perfil nenhum: o carregamento
    /// cai no padrão.
    #[test]
    fn ativo_txt_vazio_nao_aponta_para_perfil() {
        let dir = std::env::temp_dir().join(format!("axiordos_ativo_vazio_{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).expect("pasta");
        fs::write(dir.join(ARQUIVO_PERFIL_ATIVO), "").expect("escrever vazio");
        assert!(carregar_perfil_ativo_em(&dir).is_none());
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn nomes_que_so_diferem_por_caractere_descartado_nao_colidem() {
        assert_ne!(nome_arquivo_perfil("A/B"), nome_arquivo_perfil("AB"));
        assert_ne!(nome_arquivo_perfil("Casa!"), nome_arquivo_perfil("Casa"));
    }

    /// M11: "Escritório A" e "Escritorio-A" não podem dividir o mesmo arquivo.
    #[test]
    fn nomes_com_acento_e_separador_diferentes_nao_colidem() {
        assert_ne!(
            nome_arquivo_perfil("Escritório A"),
            nome_arquivo_perfil("Escritorio-A")
        );
    }

    /// M11: o perfil salvo com outro nome é o que a próxima importação carrega (não o `padrao.json`).
    #[test]
    fn perfil_ativo_salvo_com_outro_nome_e_relido() {
        let dir = std::env::temp_dir().join(format!("axiordos_ativo_teste_{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        let mut perfil = PerfilDeReconhecimento::padrao();
        perfil.nome = "Escritório A".to_string();
        let salvo = gravar_perfil_em(&dir, &perfil).expect("gravar");
        let arquivo = salvo.file_name().and_then(|n| n.to_str()).expect("nome");
        gravar_perfil_ativo_em(&dir, arquivo).expect("lembrar");
        let ativo = carregar_perfil_ativo_em(&dir).expect("perfil ativo");
        assert_eq!(ativo.nome, "Escritório A");
        // Um apontamento para fora da pasta é recusado.
        assert!(gravar_perfil_ativo_em(&dir, "../fora.json").is_err());
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn nome_sem_letras_ascii_nao_vira_o_padrao() {
        let f = nome_arquivo_perfil("中文");
        assert_ne!(f, "padrao.json");
        assert!(f.ends_with(".json") && f.len() > ".json".len(), "{f}");
    }

    #[test]
    fn nome_reservado_do_windows_ganha_sufixo() {
        for nome in ["CON", "nul", "COM1", "lpt9"] {
            let f = nome_arquivo_perfil(nome);
            let haste = f.trim_end_matches(".json").to_ascii_lowercase();
            assert!(
                !matches!(haste.as_str(), "con" | "nul" | "com1" | "lpt9"),
                "{f}"
            );
        }
    }

    #[test]
    fn nome_longo_e_limitado_e_padrao_com_acento_continua_padrao() {
        let f = nome_arquivo_perfil(&"a".repeat(300));
        assert!(f.len() <= 120, "{f}");
        assert_eq!(nome_arquivo_perfil("Padrão"), "padrao.json");
    }
}
