//! As regras da pasta de instalação e os caminhos que dependem do usuário e do computador
//! (pasta padrão, atalhos, configuração). Tudo recebe um [`Ambiente`] injetado, para ser testado
//! no Linux com as variáveis que o Windows teria, como `configuracao_disco.rs` no programa.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::erro::{Codigo, Erro, Resultado};

/// Nome da pasta de configuração do programa (o mesmo de `crates/app/src/configuracao_disco.rs`).
pub const PASTA_DO_PROGRAMA: &str = "AxiordosArq";
/// Nome da pasta da marca, em que fica a pasta do programa (`...\Axiordos\Arq`). A desinstalação
/// tira essa pasta só se ela ficar vazia.
pub const PASTA_DA_MARCA: &str = "Axiordos";
/// Nome do atalho no Menu Iniciar e na área de trabalho.
pub const NOME_ATALHO: &str = "Axiordos Arq.lnk";
/// Folga de espaço livre exigida além do tamanho dos arquivos (64 MiB).
pub const MARGEM_DE_ESPACO: u64 = 64 << 20;

/// Para quem é a instalação: só o usuário que instala, ou todos os usuários do computador.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Escopo {
    SoParaMim,
    TodosUsuarios,
}

/// As variáveis de ambiente de que o instalador precisa. Nomes sem diferenciar maiúsculas,
/// como no Windows; variável vazia vale como ausente.
#[derive(Clone, Debug, Default)]
pub struct Ambiente {
    vars: HashMap<String, String>,
}

impl Ambiente {
    /// O ambiente deste processo.
    pub fn do_sistema() -> Self {
        let vars = std::env::vars_os()
            .map(|(k, v)| {
                (
                    k.to_string_lossy().to_uppercase(),
                    v.to_string_lossy().into_owned(),
                )
            })
            .collect();
        Ambiente { vars }
    }

    /// Um ambiente com as variáveis dadas (para os testes).
    pub fn de(pares: &[(&str, &str)]) -> Self {
        let vars = pares
            .iter()
            .map(|(k, v)| (k.to_uppercase(), v.to_string()))
            .collect();
        Ambiente { vars }
    }

    /// O valor de uma variável, se estiver preenchida.
    pub fn valor(&self, nome: &str) -> Option<&str> {
        self.vars
            .get(&nome.to_uppercase())
            .map(String::as_str)
            .filter(|v| !v.trim().is_empty())
    }

    /// O valor de uma variável como caminho.
    pub fn caminho(&self, nome: &str) -> Option<PathBuf> {
        self.valor(nome).map(PathBuf::from)
    }
}

/// A pasta padrão da instalação para o escopo: `%LOCALAPPDATA%\Programs\Axiordos\Arq` (só para
/// mim) ou `%ProgramFiles%\Axiordos\Arq` (todos os usuários).
pub fn pasta_padrao(escopo: Escopo, ambiente: &Ambiente) -> Option<PathBuf> {
    match escopo {
        Escopo::SoParaMim => ambiente
            .caminho("LOCALAPPDATA")
            .map(|p| p.join("Programs").join(PASTA_DA_MARCA).join("Arq")),
        Escopo::TodosUsuarios => ambiente
            .caminho("ProgramFiles")
            .map(|p| p.join(PASTA_DA_MARCA).join("Arq")),
    }
}

/// Normaliza um caminho para comparar: barras invertidas, sem barra no fim, minúsculas.
fn chave(texto: &str) -> String {
    texto
        .replace('/', "\\")
        .trim_end_matches('\\')
        .to_lowercase()
}

/// Confere a pasta escolhida para a instalação. Recusa: relativa, raiz de unidade, rede (UNC),
/// caminho com `..` ou com `:` (fluxo alternativo), segmento com ponto ou espaço no fim, nome
/// reservado pelo Windows, e a própria pasta do Windows, de Arquivos de Programas, dos usuários,
/// do usuário, da área de trabalho, dos documentos, de dados do aplicativo ou de dados comuns
/// (sem subpasta). Os nomes são comparados como texto (ver também a pendência sobre nomes 8.3).
pub fn validar_pasta(pasta: &Path, ambiente: &Ambiente) -> Resultado<()> {
    let texto = pasta.to_str().ok_or_else(|| {
        Erro::new(
            Codigo::PastaNaoPermitida,
            "Escolha uma pasta com nome em texto simples.",
        )
    })?;
    let recusa = |motivo: &str| {
        Erro::new(
            Codigo::PastaNaoPermitida,
            format!("Pasta recusada: {motivo}."),
        )
        .em(pasta)
    };
    let s = texto.replace('/', "\\");
    if s.starts_with("\\\\") {
        return Err(recusa(
            "pasta de rede (UNC) não é suportada; escolha uma pasta deste computador",
        ));
    }
    let b = s.as_bytes();
    let com_unidade = b.len() >= 3 && b[0].is_ascii_alphabetic() && b[1] == b':' && b[2] == b'\\';
    // Fora do Windows (só nos testes, que rodam em /tmp), a barra inicial é a raiz do sistema.
    let raiz_do_sistema = !cfg!(windows) && s.starts_with('\\');
    if !com_unidade && !raiz_do_sistema {
        return Err(recusa("o caminho precisa ser completo, com a unidade"));
    }
    let resto = if com_unidade { &s[3..] } else { &s[1..] };
    // Segmento vazio (barra repetida) é ignorado: instalações feitas pela linha de comando podem
    // ter caminho assim gravado, e precisam continuar desinstalando.
    let segmentos: Vec<&str> = resto.split('\\').filter(|x| !x.is_empty()).collect();
    if segmentos.is_empty() {
        return Err(recusa("é a raiz de uma unidade"));
    }
    if segmentos.iter().any(|x| *x == "." || *x == "..") {
        return Err(recusa("o caminho não pode ter \".\" ou \"..\""));
    }
    if segmentos
        .iter()
        .any(|x| x.ends_with('.') || x.ends_with(' '))
    {
        return Err(recusa(
            "um nome de pasta não pode terminar com ponto ou espaço",
        ));
    }
    if segmentos
        .iter()
        .any(|x| crate::pacote::nome_reservado_windows(x))
    {
        return Err(recusa(
            "um nome de pasta é reservado pelo Windows (CON, NUL, COM1, LPT1 e parecidos)",
        ));
    }
    if resto.contains(':') {
        return Err(recusa("o caminho não pode ter \":\""));
    }
    if resto
        .chars()
        .any(|c| matches!(c, '<' | '>' | '"' | '|' | '?' | '*') || c.is_control())
    {
        return Err(recusa("o caminho tem caracteres que o Windows não aceita"));
    }
    let atual = chave(&s);
    let protegidas: Vec<String> = [
        "SystemRoot",
        "WINDIR",
        "ProgramFiles",
        "ProgramFiles(x86)",
        "ProgramW6432",
        "USERPROFILE",
    ]
    .iter()
    .filter_map(|nome| ambiente.valor(nome))
    .map(chave)
    .chain(["Desktop", "Documents"].iter().filter_map(|pasta| {
        ambiente
            .valor("USERPROFILE")
            .map(|u| chave(&format!("{u}\\{pasta}")))
    }))
    .chain(
        ["LOCALAPPDATA", "APPDATA", "ProgramData", "PUBLIC"]
            .iter()
            .filter_map(|nome| ambiente.valor(nome))
            .map(chave),
    )
    .chain(
        ambiente
            .valor("USERPROFILE")
            .and_then(|u| Path::new(u).parent())
            .map(|p| chave(&p.display().to_string())),
    )
    .collect();
    if protegidas.contains(&atual) {
        return Err(recusa(
            "é uma pasta protegida do Windows ou do usuário; escolha uma subpasta",
        ));
    }
    Ok(())
}

/// `true` se a pasta fica estritamente dentro de `%ProgramFiles%` (a própria pasta não conta).
/// Sem a variável, `false`. Não diferencia maiúsculas nem barras, como o resto deste módulo. Segmento
/// vazio (barra repetida) é ignorado, como em `validar_pasta`; `.` e `..` não podem aparecer.
pub fn dentro_de_arquivos_de_programas(pasta: &Path, ambiente: &Ambiente) -> bool {
    let (Some(base), Some(atual)) = (ambiente.valor("ProgramFiles"), pasta.to_str()) else {
        return false;
    };
    let limite = format!("{}\\", chave(base));
    let atual = chave(atual);
    let Some(resto) = atual.strip_prefix(&limite) else {
        return false;
    };
    let segmentos: Vec<&str> = resto.split('\\').filter(|x| !x.is_empty()).collect();
    !segmentos.is_empty() && !segmentos.iter().any(|x| *x == "." || *x == "..")
}

/// Recusa a pasta que o escopo não aceita. Para "Todos os usuários" ela tem de ficar dentro de
/// `%ProgramFiles%`: a ACL padrão dali impede que um usuário comum plante um diário numa pasta que
/// um administrador depois recupera. Para "Só para mim" não há ganho de privilégio, então nada a
/// conferir. Ver também `diario::conferir_diario`.
pub fn conferir_pasta_do_escopo(
    pasta: &Path,
    escopo: Escopo,
    ambiente: &Ambiente,
) -> Resultado<()> {
    if escopo == Escopo::SoParaMim || dentro_de_arquivos_de_programas(pasta, ambiente) {
        return Ok(());
    }
    Err(Erro::new(
        Codigo::PastaNaoPermitida,
        "Para todos os usuários, a pasta precisa estar dentro de Arquivos de Programas (por exemplo C:\\Program Files\\Axiordos\\Arq). Escolha outra pasta ou instale só para mim.",
    )
    .em(pasta))
}

/// Os atalhos: o do Menu Iniciar (sempre) e o da área de trabalho (opcional).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Atalhos {
    pub menu: Option<PathBuf>,
    pub area_de_trabalho: Option<PathBuf>,
}

/// Onde ficam os atalhos para o escopo: pasta do usuário (só para mim) ou pastas públicas (todos).
pub fn atalhos(escopo: Escopo, ambiente: &Ambiente) -> Atalhos {
    match escopo {
        Escopo::SoParaMim => Atalhos {
            menu: ambiente.caminho("APPDATA").map(|p| {
                p.join("Microsoft")
                    .join("Windows")
                    .join("Start Menu")
                    .join("Programs")
                    .join(NOME_ATALHO)
            }),
            area_de_trabalho: ambiente
                .caminho("USERPROFILE")
                .map(|p| p.join("Desktop").join(NOME_ATALHO)),
        },
        Escopo::TodosUsuarios => Atalhos {
            menu: ambiente.caminho("ProgramData").map(|p| {
                p.join("Microsoft")
                    .join("Windows")
                    .join("Start Menu")
                    .join("Programs")
                    .join(NOME_ATALHO)
            }),
            area_de_trabalho: ambiente
                .caminho("PUBLIC")
                .map(|p| p.join("Desktop").join(NOME_ATALHO)),
        },
    }
}

/// A pasta de configuração do usuário (`%APPDATA%\AxiordosArq`), que a desinstalação só apaga
/// com a opção de apagar a configuração.
pub fn pasta_de_configuracao(ambiente: &Ambiente) -> Option<PathBuf> {
    ambiente
        .caminho("APPDATA")
        .map(|p| p.join(PASTA_DO_PROGRAMA))
}

/// Quanto espaço livre é preciso para os arquivos do tamanho dado.
pub fn espaco_necessario(tamanho_dos_arquivos: u64) -> u64 {
    tamanho_dos_arquivos.saturating_add(MARGEM_DE_ESPACO)
}

#[cfg(test)]
mod testes {
    use super::*;

    fn amb() -> Ambiente {
        Ambiente::de(&[
            ("LOCALAPPDATA", "C:\\Users\\ana\\AppData\\Local"),
            ("USERPROFILE", "C:\\Users\\ana"),
            ("APPDATA", "C:\\Users\\ana\\AppData\\Roaming"),
            ("SystemRoot", "C:\\Windows"),
            ("ProgramFiles", "C:\\Program Files"),
            ("ProgramData", "C:\\ProgramData"),
            ("PUBLIC", "C:\\Users\\Public"),
        ])
    }

    #[test]
    fn padroes_por_escopo() {
        let esperado_so_para_mim = PathBuf::from("C:\\Users\\ana\\AppData\\Local")
            .join("Programs")
            .join("Axiordos")
            .join("Arq");
        assert_eq!(
            pasta_padrao(Escopo::SoParaMim, &amb()),
            Some(esperado_so_para_mim)
        );
        let esperado_todos = PathBuf::from("C:\\Program Files")
            .join("Axiordos")
            .join("Arq");
        assert_eq!(
            pasta_padrao(Escopo::TodosUsuarios, &amb()),
            Some(esperado_todos)
        );
        assert_eq!(pasta_padrao(Escopo::SoParaMim, &Ambiente::de(&[])), None);
    }

    #[test]
    fn aceita_subpastas_comuns() {
        for p in [
            "C:\\Users\\ana\\AppData\\Local\\Programs\\Axiordos\\Arq",
            "C:\\Program Files\\Axiordos\\Arq",
            "D:\\Marcenaria\\Programa",
        ] {
            assert!(validar_pasta(Path::new(p), &amb()).is_ok(), "{p}");
        }
    }

    #[test]
    fn recusa_raiz_relativa_unc_e_componentes_perigosos() {
        for p in [
            "C:\\",
            "D:/",
            "Programas\\Axiordos",
            "\\\\servidor\\share\\pasta",
            "C:\\Users\\ana\\..\\Public",
            "C:\\Programas\\x:fluxo",
            "C:\\Programas\\a<b",
            "C:",
        ] {
            let erro = validar_pasta(Path::new(p), &amb()).expect_err(p);
            assert_eq!(erro.codigo, Codigo::PastaNaoPermitida, "{p}");
        }
    }

    #[cfg(windows)]
    #[test]
    fn recusa_caminho_sem_unidade_no_windows() {
        let erro = validar_pasta(Path::new("\\meu\\caminho"), &amb()).expect_err("sem unidade");
        assert_eq!(erro.codigo, Codigo::PastaNaoPermitida);
    }

    #[test]
    fn recusa_a_propria_pasta_do_windows_e_do_usuario() {
        for p in [
            "C:\\Windows",
            "c:\\windows\\",
            "C:\\Program Files",
            "C:\\Users\\ana",
            "C:\\Users\\ana\\Desktop",
            "C:\\Users\\ana\\Documents\\",
        ] {
            assert!(
                validar_pasta(Path::new(p), &amb()).is_err(),
                "{p} deveria ser recusado"
            );
        }
    }

    #[test]
    fn atalhos_por_escopo() {
        let menu_do_usuario = PathBuf::from("C:\\Users\\ana\\AppData\\Roaming")
            .join("Microsoft")
            .join("Windows")
            .join("Start Menu")
            .join("Programs")
            .join(NOME_ATALHO);
        let a = atalhos(Escopo::SoParaMim, &amb());
        assert_eq!(a.menu, Some(menu_do_usuario));
        let area = PathBuf::from("C:\\Users\\ana")
            .join("Desktop")
            .join(NOME_ATALHO);
        assert_eq!(a.area_de_trabalho, Some(area));
        let publico = atalhos(Escopo::TodosUsuarios, &amb());
        let menu_publico = PathBuf::from("C:\\ProgramData")
            .join("Microsoft")
            .join("Windows")
            .join("Start Menu")
            .join("Programs")
            .join(NOME_ATALHO);
        assert_eq!(publico.menu, Some(menu_publico));
    }

    #[test]
    fn todos_usuarios_so_dentro_de_arquivos_de_programas() {
        for p in [
            "C:\\Program Files\\Axiordos\\Arq",
            "c:\\PROGRAM FILES\\Axiordos\\Arq",
            "C:/Program Files/Axiordos/Arq",
        ] {
            assert!(
                conferir_pasta_do_escopo(Path::new(p), Escopo::TodosUsuarios, &amb()).is_ok(),
                "{p}"
            );
        }
        for p in [
            "D:\\Marcenaria\\Programa",
            "C:\\Program Files",
            "C:\\Program Files Extra\\Arq",
            "C:\\Users\\ana\\AppData\\Local\\Programs\\Axiordos\\Arq",
            "C:\\Program Files\\..\\Users\\ana",
        ] {
            let erro =
                conferir_pasta_do_escopo(Path::new(p), Escopo::TodosUsuarios, &amb()).expect_err(p);
            assert_eq!(erro.codigo, Codigo::PastaNaoPermitida, "{p}");
        }
    }

    #[test]
    fn recusa_ponto_na_escolha_da_pasta_e_aceita_barra_repetida() {
        for p in [
            "D:\\Marcenaria\\.",
            "D:\\Marcenaria\\Programa\\.",
            "D:\\Marcenaria\\.\\Programa",
        ] {
            let erro = validar_pasta(Path::new(p), &amb()).expect_err(p);
            assert_eq!(erro.codigo, Codigo::PastaNaoPermitida, "{p}");
        }
        // Barra repetida vinda da linha de comando (instalações antigas) é ignorada, não recusada.
        for p in [
            "D:\\Marcenaria\\\\Programa",
            "D:\\Marcenaria\\Programa\\\\",
            "D:\\Marcenaria\\Programa\\",
        ] {
            assert!(validar_pasta(Path::new(p), &amb()).is_ok(), "{p}");
        }
    }

    #[test]
    fn dentro_de_arquivos_de_programas_recusa_ponto_e_aceita_barra_repetida() {
        for p in [
            "C:\\Program Files\\.",
            "C:\\Program Files\\Axiordos\\.",
            "C:\\Program Files\\.\\Axiordos",
            "C:\\Program Files\\Axiordos\\..\\Users",
        ] {
            assert!(
                !dentro_de_arquivos_de_programas(Path::new(p), &amb()),
                "{p}"
            );
            assert!(
                conferir_pasta_do_escopo(Path::new(p), Escopo::TodosUsuarios, &amb()).is_err(),
                "{p}"
            );
        }
        for p in [
            "C:\\Program Files\\\\Axiordos",
            "C:\\Program Files\\Axiordos\\Arq\\",
        ] {
            assert!(dentro_de_arquivos_de_programas(Path::new(p), &amb()), "{p}");
        }
    }

    #[test]
    fn so_para_mim_nao_tem_a_regra_de_arquivos_de_programas() {
        assert!(
            conferir_pasta_do_escopo(Path::new("D:\\Marcenaria"), Escopo::SoParaMim, &amb())
                .is_ok()
        );
    }

    #[test]
    fn sem_arquivos_de_programas_no_ambiente_todos_usuarios_recusa() {
        let sem = Ambiente::de(&[]);
        assert!(
            conferir_pasta_do_escopo(
                Path::new("C:\\Program Files\\Axiordos\\Arq"),
                Escopo::TodosUsuarios,
                &sem
            )
            .is_err()
        );
    }

    #[test]
    fn configuracao_e_espaco() {
        assert_eq!(
            pasta_de_configuracao(&amb()).unwrap().file_name().unwrap(),
            PASTA_DO_PROGRAMA
        );
        assert_eq!(espaco_necessario(10), 10 + MARGEM_DE_ESPACO);
    }
}
