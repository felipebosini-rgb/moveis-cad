//! O carimbo da empresa no disco (etapa 6D, parte 2): onde fica, como ler (sem nunca falhar) e como
//! gravar (de forma atômica), no mesmo molde das tabelas de penas ([`crate::tabelas_disco`]).
//!
//! Dois arquivos na pasta de configuração do usuário (`<config>/AxiordosArq/`), ao lado de
//! `configuracao.json`:
//!
//! - `carimbo_da_empresa.dxf`: o bloco do carimbo (e o que ele usa), gravado pelo gravador de DXF
//!   do programa;
//! - `carimbo_da_empresa.json`: o nome do bloco, o casamento de cada etiqueta e o SHA-256 do DXF.
//!
//! O pacote `editor` só conhece bytes e texto ([`editor::prancha::carimbo_empresa`]); a pasta e os
//! arquivos moram aqui.
//!
//! - **Ler** ([`carregar`]): nenhum dos dois arquivos = sem carimbo da empresa, sem aviso. Par que
//!   não se lê, que não confere (DXF de outro dia, só o JSON, JSON estragado) ou cujo DXF o
//!   leitor recusa: **aviso em português** e o carimbo padrão continua valendo; **só o DXF**, sem o
//!   JSON, é ignorado sem aviso (sem o JSON não há carimbo: é o que sobra de uma primeira gravação
//!   interrompida); uma **cópia** do que
//!   estava lá fica ao lado (`carimbo_da_empresa.estragado.json` e `.estragado.dxf`) antes de a
//!   próxima gravação substituir o par.
//! - **Gravar** ([`gravar_se_mudou`]): só se mudou. O DXF é gravado **primeiro** e o JSON por
//!   último, cada um de forma atômica ([`gravar_atomico`]: arquivo ao lado, sincroniza, renomeia por
//!   cima); o JSON tem o SHA-256 do DXF, então uma gravação que parou entre os dois deixa um par que
//!   a leitura recusa, nunca um carimbo pela metade. Tirar o carimbo da empresa apaga o JSON e
//!   depois o DXF. Se a gravação falha, a marca de "alterado" fica e a próxima tentativa grava de
//!   novo.
//!
//! Duas instâncias do programa abertas ao mesmo tempo: vale a última gravação (o carimbo é **um**
//! por usuário, não uma lista; não há o que juntar como nas tabelas de penas).

use std::io::Read;
use std::path::{Path, PathBuf};

use editor::Sessao;
use editor::prancha::carimbo_empresa::MAX_BYTES_DO_JSON;

use crate::configuracao_disco::pasta_de_configuracao;
use crate::tabelas_disco::gravar_atomico;

/// O JSON do carimbo da empresa.
pub const ARQUIVO_JSON: &str = "carimbo_da_empresa.json";
/// O DXF do carimbo da empresa.
pub const ARQUIVO_DXF: &str = "carimbo_da_empresa.dxf";
/// As cópias do par que estava com defeito.
pub const ARQUIVO_JSON_ESTRAGADO: &str = "carimbo_da_empresa.estragado.json";
pub const ARQUIVO_DXF_ESTRAGADO: &str = "carimbo_da_empresa.estragado.dxf";

/// Teto do DXF lido do disco: o mesmo do importador de carimbo (32 MiB), sem o `app` depender do
/// `cad2d`.
const MAX_BYTES_DO_DXF: u64 = 32 * 1024 * 1024;

/// O caminho do JSON do carimbo (o DXF fica ao lado, com a extensão `.dxf`).
pub fn caminho_do_arquivo() -> Option<PathBuf> {
    pasta_de_configuracao().map(|p| p.join(ARQUIVO_JSON))
}

/// O caminho do DXF que acompanha o JSON em `json`.
fn caminho_do_dxf(json: &Path) -> PathBuf {
    json.with_file_name(ARQUIVO_DXF)
}

/// Lê um arquivo regular de até `maximo` bytes. `Ok(None)`: não existe. `Err`: existe e não se lê,
/// não é arquivo regular (pasta, FIFO, dispositivo) ou passa do teto.
fn ler_limitado(caminho: &Path, maximo: u64) -> Result<Option<Vec<u8>>, String> {
    let meta = match std::fs::metadata(caminho) {
        Ok(m) => m,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(e.to_string()),
    };
    if !meta.is_file() {
        return Err("não é um arquivo comum".to_owned());
    }
    let f = std::fs::File::open(caminho).map_err(|e| e.to_string())?;
    let mut bytes = Vec::new();
    f.take(maximo + 1)
        .read_to_end(&mut bytes)
        .map_err(|e| e.to_string())?;
    if bytes.len() as u64 > maximo {
        return Err(format!("passa de {} bytes", maximo));
    }
    Ok(Some(bytes))
}

/// Lê o carimbo da empresa dos arquivos para a sessão. **Nunca falha**: devolve os avisos para a
/// tela mostrar (vazio se tudo certo ou se não há carimbo). Se o par tem defeito, guarda uma cópia
/// dele ao lado antes que a próxima gravação o substitua.
pub fn carregar(sessao: &mut Sessao, caminho: Option<&Path>) -> Vec<String> {
    let Some(json) = caminho else {
        sessao.prancha_com(|e, _| e.carregar_carimbo_da_empresa(None, None));
        return Vec::new();
    };
    let dxf = caminho_do_dxf(json);
    let texto = ler_limitado(json, MAX_BYTES_DO_JSON as u64)
        .and_then(|o| match o {
            Some(b) => String::from_utf8(b)
                .map(Some)
                .map_err(|_| "o arquivo não está em UTF-8".to_owned()),
            None => Ok(None),
        })
        .map_err(|m| format!("a configuração do carimbo: {m}"));
    let bytes = ler_limitado(&dxf, MAX_BYTES_DO_DXF).map_err(|m| format!("o DXF do carimbo: {m}"));
    let avisos = match (texto, bytes) {
        // Só o DXF (a primeira gravação parou antes do JSON, ou o carimbo foi tirado e a remoção
        // parou no meio): sem o JSON não há carimbo da empresa, e não é defeito a avisar a cada
        // início. A próxima gravação substitui o DXF.
        (Ok(None), _) => {
            sessao.prancha_com(|e, _| e.carregar_carimbo_da_empresa(None, None));
            return Vec::new();
        }
        (Ok(t), Ok(b)) => {
            sessao.prancha_com(|e, _| e.carregar_carimbo_da_empresa(t.as_deref(), b.as_deref()))
        }
        (Err(m), _) | (_, Err(m)) => {
            sessao.prancha_com(|e, _| e.carregar_carimbo_da_empresa(None, None));
            vec![format!(
                "Não deu para ler o carimbo da empresa ({m}). As pranchas novas usam o carimbo \
                 padrão."
            )]
        }
    };
    if !avisos.is_empty() {
        guardar_copia_do_estragado(json);
    }
    avisos
}

/// Passa o carimbo da empresa para a sessão `nova` na troca de projeto. Se o da sessão `antiga`
/// ainda está **por gravar** (uma gravação anterior falhou e a nova tentativa, feita pelo chamador
/// antes de trocar, também), ele vai junto, com a marca de "alterado", e não se perde: ler o disco
/// o descartaria. Senão vale o do disco ([`carregar`]).
pub fn carregar_na_troca(
    antiga: &Sessao,
    nova: &mut Sessao,
    caminho: Option<&Path>,
) -> Vec<String> {
    if antiga.prancha().carimbo_da_empresa_alterado() {
        let carimbo = antiga.prancha().carimbo_da_empresa().cloned();
        nova.prancha_com(|e, _| e.definir_carimbo_da_empresa(carimbo));
        return vec![
            "O carimbo da empresa ainda não foi gravado no disco; o programa tenta de novo."
                .to_owned(),
        ];
    }
    carregar(nova, caminho)
}

fn guardar_copia_do_estragado(json: &Path) {
    let _ = std::fs::copy(json, json.with_file_name(ARQUIVO_JSON_ESTRAGADO));
    let _ = std::fs::copy(
        caminho_do_dxf(json),
        json.with_file_name(ARQUIVO_DXF_ESTRAGADO),
    );
}

/// Remove um arquivo; o que não existe já está removido.
fn remover(caminho: &Path) -> std::io::Result<()> {
    match std::fs::remove_file(caminho) {
        Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(e),
        _ => Ok(()),
    }
}

/// Grava (ou apaga) o carimbo da empresa se mudou desde a última gravação. `Ok(true)`: gravou.
/// `Ok(false)`: nada mudou. `Err`: não gravou (a marca de alterado fica).
pub fn gravar_se_mudou(sessao: &mut Sessao, caminho: Option<&Path>) -> Result<bool, String> {
    if !sessao.prancha().carimbo_da_empresa_alterado() {
        return Ok(false);
    }
    let Some(json) = caminho else {
        return Err(
            "Não achei a pasta de configuração: o carimbo da empresa não foi gravado.".to_owned(),
        );
    };
    let Some(pedido) = sessao.prancha().tomar_carimbo_da_empresa_para_gravar() else {
        return Ok(false);
    };
    let dxf = caminho_do_dxf(json);
    let resultado = match pedido {
        Ok(Some(a)) => {
            // O DXF primeiro; o JSON, que o descreve, por último.
            gravar_atomico(&dxf, &a.dxf).and_then(|()| gravar_atomico(json, a.json.as_bytes()))
        }
        // Voltou ao padrão: o JSON sai primeiro (sem ele o DXF sozinho é ignorado).
        Ok(None) => remover(json).and_then(|()| remover(&dxf)),
        Err(e) => return Err(format!("Não deu para gravar o carimbo da empresa: {e}")),
    };
    match resultado {
        Ok(()) => {
            sessao.prancha_com(|e, _| e.confirmar_gravacao_do_carimbo_da_empresa());
            Ok(true)
        }
        Err(e) => Err(format!("Não deu para gravar o carimbo da empresa: {e}.")),
    }
}

#[cfg(test)]
mod testes {
    use super::*;
    use editor::prancha::carimbo_empresa::{CarimboDaEmpresa, importar_do_dxf};

    fn pasta_temporaria(nome: &str) -> PathBuf {
        let p =
            std::env::temp_dir().join(format!("axiordos-carimbo-{nome}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&p);
        p
    }

    /// Uma sessão que acabou de guardar o carimbo de exemplo como o da empresa.
    fn sessao_com_carimbo() -> Sessao {
        let importado =
            importar_do_dxf(&editor::exemplo::dxf_do_carimbo_da_empresa(), Some("c.dxf")).unwrap();
        let c = &importado.candidatos[0];
        let mut s = Sessao::nova();
        s.prancha_com(|e, _| {
            e.definir_carimbo_da_empresa(Some(
                CarimboDaEmpresa::novo(&c.pacote, &c.destinos_sugeridos()).unwrap(),
            ))
        });
        s
    }

    fn nome_do_carimbo(s: &Sessao) -> Option<String> {
        s.prancha()
            .carimbo_da_empresa()
            .map(|c| c.nome().to_owned())
    }

    #[test]
    fn grava_e_le_de_volta_e_so_grava_se_mudou() {
        let pasta = pasta_temporaria("ida-e-volta");
        let json = pasta.join("sub").join(ARQUIVO_JSON);
        let mut s = Sessao::nova();
        assert_eq!(gravar_se_mudou(&mut s, Some(&json)), Ok(false));
        assert!(!json.exists());
        let mut s = sessao_com_carimbo();
        assert_eq!(gravar_se_mudou(&mut s, Some(&json)), Ok(true));
        assert_eq!(gravar_se_mudou(&mut s, Some(&json)), Ok(false));
        assert!(json.exists());
        assert!(json.with_file_name(ARQUIVO_DXF).exists());
        let mut outra = Sessao::nova();
        assert!(carregar(&mut outra, Some(&json)).is_empty());
        assert_eq!(nome_do_carimbo(&outra).as_deref(), Some("CARIMBO-EMPRESA"));
        assert!(
            !outra.prancha().carimbo_da_empresa_alterado(),
            "o que veio do disco não está por gravar"
        );
        // Sem arquivo ou sem pasta: sem carimbo, sem aviso.
        let mut vazia = sessao_com_carimbo();
        assert!(carregar(&mut vazia, Some(&pasta.join("nao-existe.json"))).is_empty());
        assert!(nome_do_carimbo(&vazia).is_none());
        let mut vazia = sessao_com_carimbo();
        assert!(carregar(&mut vazia, None).is_empty());
        assert!(nome_do_carimbo(&vazia).is_none());
        let _ = std::fs::remove_dir_all(&pasta);
    }

    #[test]
    fn tirar_o_carimbo_apaga_os_dois_arquivos() {
        let pasta = pasta_temporaria("apagar");
        let json = pasta.join(ARQUIVO_JSON);
        let mut s = sessao_com_carimbo();
        assert_eq!(gravar_se_mudou(&mut s, Some(&json)), Ok(true));
        s.prancha_com(|e, _| e.definir_carimbo_da_empresa(None));
        assert_eq!(gravar_se_mudou(&mut s, Some(&json)), Ok(true));
        assert!(!json.exists());
        assert!(!json.with_file_name(ARQUIVO_DXF).exists());
        // Sem arquivos para apagar também é "gravado".
        s.prancha_com(|e, _| e.definir_carimbo_da_empresa(None));
        assert_eq!(gravar_se_mudou(&mut s, Some(&json)), Ok(false));
        let mut outra = Sessao::nova();
        assert!(carregar(&mut outra, Some(&json)).is_empty());
        assert!(nome_do_carimbo(&outra).is_none());
        let _ = std::fs::remove_dir_all(&pasta);
    }

    #[test]
    fn json_estragado_cai_no_padrao_com_aviso_e_guarda_uma_copia() {
        let pasta = pasta_temporaria("estragado");
        let json = pasta.join(ARQUIVO_JSON);
        let mut s = sessao_com_carimbo();
        gravar_se_mudou(&mut s, Some(&json)).unwrap();
        std::fs::write(&json, "{ isto não é json").unwrap();
        let mut outra = Sessao::nova();
        let avisos = carregar(&mut outra, Some(&json));
        assert_eq!(avisos.len(), 1, "{avisos:?}");
        assert!(avisos[0].contains("carimbo padrão"), "{avisos:?}");
        assert!(nome_do_carimbo(&outra).is_none());
        assert_eq!(
            std::fs::read_to_string(pasta.join(ARQUIVO_JSON_ESTRAGADO)).unwrap(),
            "{ isto não é json"
        );
        assert!(pasta.join(ARQUIVO_DXF_ESTRAGADO).exists());
        // A leitura não tocou nos arquivos; a próxima gravação substitui o par.
        assert_eq!(std::fs::read_to_string(&json).unwrap(), "{ isto não é json");
        let mut nova = sessao_com_carimbo();
        assert_eq!(gravar_se_mudou(&mut nova, Some(&json)), Ok(true));
        let mut lida = Sessao::nova();
        assert!(carregar(&mut lida, Some(&json)).is_empty());
        assert!(nome_do_carimbo(&lida).is_some());
        let _ = std::fs::remove_dir_all(&pasta);
    }

    #[test]
    fn dxf_de_outro_dia_so_um_arquivo_e_binario_viram_aviso_sem_panico() {
        let pasta = pasta_temporaria("par");
        let json = pasta.join(ARQUIVO_JSON);
        let dxf = pasta.join(ARQUIVO_DXF);
        let mut s = sessao_com_carimbo();
        gravar_se_mudou(&mut s, Some(&json)).unwrap();
        let bom = std::fs::read(&dxf).unwrap();
        // DXF trocado (a gravação parou entre os dois arquivos).
        let mut trocado = bom.clone();
        trocado.extend_from_slice(b"\n");
        std::fs::write(&dxf, &trocado).unwrap();
        let mut o = Sessao::nova();
        assert_eq!(carregar(&mut o, Some(&json)).len(), 1);
        assert!(nome_do_carimbo(&o).is_none());
        // Só o JSON.
        std::fs::remove_file(&dxf).unwrap();
        let mut o = Sessao::nova();
        assert_eq!(carregar(&mut o, Some(&json)).len(), 1);
        assert!(nome_do_carimbo(&o).is_none());
        // Só o DXF (o JSON sumiu): sem JSON não há carimbo da empresa, e isso não é defeito
        // (revisão do PR 6D, O4): nenhum aviso, a cada início.
        std::fs::write(&dxf, &bom).unwrap();
        std::fs::remove_file(&json).unwrap();
        let mut o = Sessao::nova();
        assert!(carregar(&mut o, Some(&json)).is_empty());
        assert!(nome_do_carimbo(&o).is_none());
        // JSON binário (não é UTF-8).
        std::fs::write(&json, [0xFFu8, 0xFE, 0x00, 0x80]).unwrap();
        let mut o = Sessao::nova();
        assert_eq!(carregar(&mut o, Some(&json)).len(), 1);
        assert!(nome_do_carimbo(&o).is_none());
        // O "arquivo" é uma pasta.
        std::fs::remove_file(&json).unwrap();
        std::fs::create_dir_all(&json).unwrap();
        let mut o = Sessao::nova();
        assert_eq!(carregar(&mut o, Some(&json)).len(), 1);
        let _ = std::fs::remove_dir_all(&pasta);
    }

    #[test]
    fn gravacao_que_falha_deixa_a_marca_e_a_proxima_tentativa_grava() {
        let pasta = pasta_temporaria("falha");
        std::fs::create_dir_all(&pasta).unwrap();
        let json = pasta.join(ARQUIVO_JSON);
        // O JSON é uma pasta: o rename por cima falha (o DXF já foi).
        std::fs::create_dir_all(&json).unwrap();
        let mut s = sessao_com_carimbo();
        assert!(gravar_se_mudou(&mut s, Some(&json)).is_err());
        assert!(
            s.prancha().carimbo_da_empresa_alterado(),
            "a mudança não se perdeu"
        );
        std::fs::remove_dir_all(&json).unwrap();
        assert_eq!(gravar_se_mudou(&mut s, Some(&json)), Ok(true));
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
        s.prancha_com(|e, _| e.definir_carimbo_da_empresa(None));
        assert!(gravar_se_mudou(&mut s, None).is_err());
        assert!(s.prancha().carimbo_da_empresa_alterado());
        let _ = std::fs::remove_dir_all(&pasta);
    }

    /// O4: trocar de projeto com o carimbo da empresa por gravar (uma gravação anterior falhou)
    /// não o descarta: ele vai para a sessão nova, ainda por gravar, e a próxima tentativa grava.
    #[test]
    fn trocar_de_projeto_com_o_carimbo_por_gravar_leva_o_carimbo_junto() {
        let pasta = pasta_temporaria("troca");
        std::fs::create_dir_all(&pasta).unwrap();
        let json = pasta.join(ARQUIVO_JSON);
        std::fs::create_dir_all(&json).unwrap(); // a gravação falha: o JSON é uma pasta
        let mut antiga = sessao_com_carimbo();
        assert!(gravar_se_mudou(&mut antiga, Some(&json)).is_err());
        let mut nova = Sessao::nova();
        let avisos = carregar_na_troca(&antiga, &mut nova, Some(&json));
        assert_eq!(avisos.len(), 1, "{avisos:?}");
        assert_eq!(nome_do_carimbo(&nova).as_deref(), Some("CARIMBO-EMPRESA"));
        assert!(nova.prancha().carimbo_da_empresa_alterado());
        // Consertado o disco, a sessão nova grava o que a antiga não conseguiu.
        std::fs::remove_dir_all(&json).unwrap();
        assert_eq!(gravar_se_mudou(&mut nova, Some(&json)), Ok(true));
        // Sem nada por gravar, vale o disco.
        let mut outra = Sessao::nova();
        assert!(carregar_na_troca(&nova, &mut outra, Some(&json)).is_empty());
        assert_eq!(nome_do_carimbo(&outra).as_deref(), Some("CARIMBO-EMPRESA"));
        assert!(!outra.prancha().carimbo_da_empresa_alterado());
        let _ = std::fs::remove_dir_all(&pasta);
    }

    #[test]
    fn dxf_gigante_e_recusado_sem_ser_lido_inteiro() {
        let pasta = pasta_temporaria("gigante");
        std::fs::create_dir_all(&pasta).unwrap();
        let arquivo = pasta.join("grande.bin");
        std::fs::write(&arquivo, vec![b'x'; 2048]).unwrap();
        assert!(ler_limitado(&arquivo, 1024).is_err());
        assert_eq!(ler_limitado(&arquivo, 4096).unwrap().unwrap().len(), 2048);
        assert_eq!(ler_limitado(&pasta.join("nao-existe"), 10), Ok(None));
        let _ = std::fs::remove_dir_all(&pasta);
    }
}
