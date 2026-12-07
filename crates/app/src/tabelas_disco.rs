//! As tabelas de penas da empresa no disco (etapa 6C): onde ficam, como ler (sem nunca falhar) e
//! como gravar (de forma atômica).
//!
//! O pacote `editor` só conhece o *texto* JSON (`GerenciadorDeTabelas`); a pasta e o arquivo
//! moram aqui, ao lado de `configuracao.json`, na pasta de configuração do usuário.
//!
//! - **Ler** ([`carregar`]): arquivo ausente = sem tabelas da empresa, sem aviso. Arquivo que não
//!   se lê, que não é JSON ou com tabela inválida: as prontas continuam valendo, as tabelas boas
//!   do mesmo arquivo ficam e a lista de **avisos** (em português) volta para a tela mostrar. Antes
//!   de qualquer regravação, uma **cópia** do arquivo com defeito fica em
//!   `tabelas_de_penas.estragado.json`, para a pessoa não perder o que digitou.
//! - **Gravar** ([`gravar_se_mudou`]): só se mudou; escreve num arquivo ao lado, sincroniza e
//!   renomeia por cima ([`gravar_atomico`]), então o arquivo nunca fica pela metade. Se a gravação
//!   falha, a marca de "alterado" volta, e a próxima tentativa grava de novo.
//!
//! A tela (parte 2) chama [`carregar`] ao abrir o programa e [`gravar_se_mudou`] depois de cada
//! edição de tabela.

use std::io::Write;
use std::path::{Path, PathBuf};

use editor::Sessao;

use crate::configuracao_disco::pasta_de_configuracao;

/// O arquivo das tabelas da empresa.
pub const ARQUIVO: &str = "tabelas_de_penas.json";
/// A cópia do arquivo que estava com defeito.
pub const ARQUIVO_ESTRAGADO: &str = "tabelas_de_penas.estragado.json";

/// O caminho completo do arquivo das tabelas.
pub fn caminho_do_arquivo() -> Option<PathBuf> {
    pasta_de_configuracao().map(|p| p.join(ARQUIVO))
}

/// Grava `bytes` em `caminho` sem deixar o arquivo pela metade: cria a pasta, escreve num
/// arquivo ao lado (com o número do processo no nome), sincroniza e renomeia por cima. Em caso de
/// erro o temporário é apagado.
pub fn gravar_atomico(caminho: &Path, bytes: &[u8]) -> std::io::Result<()> {
    if let Some(pasta) = caminho.parent() {
        std::fs::create_dir_all(pasta)?;
    }
    let mut nome = caminho
        .file_name()
        .map(|n| n.to_os_string())
        .unwrap_or_default();
    nome.push(format!(".{}.tmp", std::process::id()));
    let temporario = caminho.with_file_name(nome);
    let resultado = (|| {
        let mut f = std::fs::File::create(&temporario)?;
        f.write_all(bytes)?;
        f.sync_all()?;
        drop(f);
        std::fs::rename(&temporario, caminho)
    })();
    if resultado.is_err() {
        let _ = std::fs::remove_file(&temporario);
    }
    resultado
}

/// O texto do arquivo. `Ok(None)`: não existe. `Err`: existe e não se lê (permissão, não é UTF-8).
pub fn ler(caminho: &Path) -> Result<Option<String>, String> {
    match std::fs::read(caminho) {
        Ok(bytes) => String::from_utf8(bytes)
            .map(Some)
            .map_err(|_| "o arquivo não está em UTF-8".to_owned()),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(e.to_string()),
    }
}

/// Lê as tabelas da empresa do arquivo para a sessão. **Nunca falha**: devolve os avisos para a
/// tela mostrar (vazio se tudo certo ou se o arquivo não existe). Se o arquivo tem defeito, guarda
/// uma cópia dele ao lado antes que a próxima gravação o substitua.
pub fn carregar(sessao: &mut Sessao, caminho: Option<&Path>) -> Vec<String> {
    let Some(caminho) = caminho else {
        return Vec::new();
    };
    let texto = match ler(caminho) {
        Ok(Some(t)) => t,
        Ok(None) => return Vec::new(),
        Err(motivo) => {
            guardar_copia_do_estragado(caminho);
            return vec![format!(
                "Não deu para ler as tabelas de penas da empresa ({motivo}): valem só as prontas."
            )];
        }
    };
    let avisos = sessao.prancha_com(|e, _| e.carregar_tabelas(&texto));
    if !avisos.is_empty() {
        guardar_copia_do_estragado(caminho);
    }
    avisos
}

fn guardar_copia_do_estragado(caminho: &Path) {
    let _ = std::fs::copy(caminho, caminho.with_file_name(ARQUIVO_ESTRAGADO));
}

/// Grava as tabelas da empresa se mudaram desde a última gravação. `Ok(true)`: gravou.
/// `Ok(false)`: nada mudou. `Err`: não gravou (a marca de alterado volta).
pub fn gravar_se_mudou(sessao: &mut Sessao, caminho: Option<&Path>) -> Result<bool, String> {
    let Some(texto) = sessao.prancha_com(|e, _| e.tomar_tabelas_para_gravar()) else {
        return Ok(false);
    };
    let Some(caminho) = caminho else {
        sessao.prancha_com(|e, _| e.remarcar_tabelas_para_gravar());
        return Err("Não achei a pasta de configuração: as tabelas não foram gravadas.".to_owned());
    };
    match gravar_atomico(caminho, texto.as_bytes()) {
        Ok(()) => Ok(true),
        Err(e) => {
            sessao.prancha_com(|e, _| e.remarcar_tabelas_para_gravar());
            Err(format!("Não deu para gravar as tabelas de penas: {e}."))
        }
    }
}

#[cfg(test)]
mod testes {
    use super::*;
    use editor::prancha::tabelas::{MudancaDePena, espessura_de_texto};

    fn pasta_temporaria(nome: &str) -> PathBuf {
        let p =
            std::env::temp_dir().join(format!("axiordos-tabelas-{nome}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&p);
        p
    }

    fn nova_tabela(s: &mut Sessao, nome: &str) {
        s.prancha_com(|e, _| e.editar_tabelas(|g| g.criar(nome)))
            .unwrap();
    }

    #[test]
    fn grava_e_le_de_volta_e_so_grava_se_mudou() {
        let pasta = pasta_temporaria("ida-e-volta");
        let caminho = pasta.join("sub").join(ARQUIVO);
        let mut s = Sessao::nova();
        assert_eq!(gravar_se_mudou(&mut s, Some(&caminho)), Ok(false));
        assert!(!caminho.exists());
        nova_tabela(&mut s, "Da obra");
        assert_eq!(gravar_se_mudou(&mut s, Some(&caminho)), Ok(true));
        assert_eq!(gravar_se_mudou(&mut s, Some(&caminho)), Ok(false));
        let mut outra = Sessao::nova();
        assert!(carregar(&mut outra, Some(&caminho)).is_empty());
        assert!(outra.prancha().tabelas().existe("Da obra"));
        // Sem arquivo ou sem pasta: sem tabelas, sem aviso.
        let mut vazia = Sessao::nova();
        assert!(carregar(&mut vazia, Some(&pasta.join("nao-existe.json"))).is_empty());
        assert!(carregar(&mut vazia, None).is_empty());
        assert!(vazia.prancha().tabelas().da_empresa().is_empty());
        let _ = std::fs::remove_dir_all(&pasta);
    }

    #[test]
    fn arquivo_estragado_cai_nas_prontas_com_aviso_e_guarda_uma_copia() {
        let pasta = pasta_temporaria("estragado");
        std::fs::create_dir_all(&pasta).unwrap();
        let caminho = pasta.join(ARQUIVO);
        std::fs::write(&caminho, "{ isto não é json").unwrap();
        let mut s = Sessao::nova();
        let avisos = carregar(&mut s, Some(&caminho));
        assert!(!avisos.is_empty());
        assert!(s.prancha().tabelas().da_empresa().is_empty());
        assert_eq!(
            std::fs::read_to_string(pasta.join(ARQUIVO_ESTRAGADO)).unwrap(),
            "{ isto não é json"
        );
        // O arquivo não foi tocado pela leitura; a próxima gravação o substitui.
        assert_eq!(
            std::fs::read_to_string(&caminho).unwrap(),
            "{ isto não é json"
        );
        nova_tabela(&mut s, "Nova");
        assert_eq!(gravar_se_mudou(&mut s, Some(&caminho)), Ok(true));
        let mut outra = Sessao::nova();
        assert!(carregar(&mut outra, Some(&caminho)).is_empty());
        assert!(outra.prancha().tabelas().existe("Nova"));
        let _ = std::fs::remove_dir_all(&pasta);
    }

    #[test]
    fn arquivo_que_nao_e_utf8_e_binario_viram_aviso_sem_panico() {
        let pasta = pasta_temporaria("binario");
        std::fs::create_dir_all(&pasta).unwrap();
        let caminho = pasta.join(ARQUIVO);
        std::fs::write(&caminho, [0xFFu8, 0xFE, 0x00, 0x80, 0x81]).unwrap();
        let mut s = Sessao::nova();
        assert!(!carregar(&mut s, Some(&caminho)).is_empty());
        assert!(pasta.join(ARQUIVO_ESTRAGADO).exists());
        let _ = std::fs::remove_dir_all(&pasta);
    }

    #[test]
    fn tabela_boa_de_um_arquivo_com_tabela_ruim_fica() {
        let pasta = pasta_temporaria("misto");
        std::fs::create_dir_all(&pasta).unwrap();
        let caminho = pasta.join(ARQUIVO);
        let mut s = Sessao::nova();
        nova_tabela(&mut s, "Boa");
        nova_tabela(&mut s, "Ruim");
        s.prancha_com(|e, _| {
            e.editar_tabelas(|g| {
                g.editar_pena(
                    "Ruim",
                    1,
                    MudancaDePena {
                        espessura: Some(espessura_de_texto("0,25").unwrap()),
                        ..MudancaDePena::default()
                    },
                )
            })
        })
        .unwrap();
        let texto = s.prancha_com(|e, _| e.tomar_tabelas_para_gravar()).unwrap();
        // Estraga a espessura da tabela "Ruim" (fora de 0 a 25 mm).
        assert_eq!(texto.matches("0.25").count(), 1, "{texto}");
        std::fs::write(&caminho, texto.replace("0.25", "999.0")).unwrap();
        let mut outra = Sessao::nova();
        let avisos = carregar(&mut outra, Some(&caminho));
        assert!(!avisos.is_empty(), "a tabela ruim avisa");
        assert!(outra.prancha().tabelas().existe("Boa"));
        assert!(!outra.prancha().tabelas().existe("Ruim"));
        let _ = std::fs::remove_dir_all(&pasta);
    }

    #[test]
    fn gravacao_que_falha_devolve_a_marca_de_alterado() {
        let pasta = pasta_temporaria("falha");
        std::fs::create_dir_all(&pasta).unwrap();
        // O "arquivo" é uma pasta: o rename por cima falha.
        let caminho = pasta.join(ARQUIVO);
        std::fs::create_dir_all(&caminho).unwrap();
        let mut s = Sessao::nova();
        nova_tabela(&mut s, "X");
        assert!(gravar_se_mudou(&mut s, Some(&caminho)).is_err());
        assert!(s.prancha().tabelas().alterado(), "a mudança não se perdeu");
        std::fs::remove_dir_all(&caminho).unwrap();
        assert_eq!(gravar_se_mudou(&mut s, Some(&caminho)), Ok(true));
        // Sem temporário sobrando.
        let sobras = std::fs::read_dir(&pasta)
            .unwrap()
            .filter(|e| {
                e.as_ref()
                    .unwrap()
                    .file_name()
                    .to_string_lossy()
                    .ends_with(".tmp")
            })
            .count();
        assert_eq!(sobras, 0);
        // Sem pasta de configuração: avisa e também não perde a marca.
        nova_tabela(&mut s, "Y");
        assert!(gravar_se_mudou(&mut s, None).is_err());
        assert!(s.prancha().tabelas().alterado());
        let _ = std::fs::remove_dir_all(&pasta);
    }
}
