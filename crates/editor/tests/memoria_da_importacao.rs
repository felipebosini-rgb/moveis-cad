//! Medida de memória da importação de um .skp pelo caminho do programa (`ler_em_fundo`, em
//! `crates/app/src/importacao_fundo.rs`): o arquivo entra como `Arc<[u8]>`, a importação é preparada e
//! aquecida, a prévia é feita, as decisões são respondidas, a importação é confirmada e a vista é
//! montada. Segue o programa, mas não inclui a placa de vídeo nem a janela. Só mede: não muda o programa.
//!
//! Etapas, nesta ordem: arquivo na memória, preparada, prévia, decidida, confirmada, na vista, importação
//! solta. A prévia sai junto com a importação (`drop(importacao)`), como no programa, onde a tela fecha
//! depois de a vista montar (`crates/app/src/main.rs`).
//!
//! Depois das medidas, o filho imprime `glb limpo <rótulo>: <16 hex>` (o hash dos bytes do `.glb`
//! guardado na sessão) e `laudo <rótulo>: <16 hex>` (o hash do `{:?}` do laudo, calculado antes de soltar
//! a importação). São a prova de que a importação sai igual no próximo PR. Nunca sai texto.
//!
//! Como rodar:
//! - `cargo test -p editor --locked --test memoria_da_importacao`: roda sempre, com um .skp pequeno.
//! - Arquivos reais (sem `LEITOR_SKP_REAIS` o teste escreve NÃO RODOU e passa):
//!   `LEITOR_SKP_REAIS=<pasta> LEITOR_SKP_RELATORIO=<arquivo.md> cargo test --release -p editor --locked --test memoria_da_importacao -- --ignored --nocapture memoria_da_importacao_reais`
//!
//! Cada arquivo real roda em processo filho, um de cada vez (um arquivo pode chegar a 7 GB). Se um filho
//! morre, o pai escreve `real-N: o processo caiu (sem memória?)`, segue para o próximo e reprova no fim.
#![cfg(feature = "skp")]

#[path = "../../leitor_skp/tests/comum/memoria.rs"]
mod memoria;

use std::collections::BTreeMap;
use std::ffi::OsStr;
use std::fmt::Write as _;
use std::hash::{DefaultHasher, Hasher};
use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use editor::{ComoEntra, ErroImportar, Sessao};
use importador::Acompanhamento;
use importador::recursos::SemRecursos;
use memoria::{Medida, Medidor, tabela};
use openskp::create::{DefinitionOptions, FaceOptions, InstanceOptions, create};

/// Ordem das etapas da importação pelo caminho do programa.
const ETAPAS: [&str; 7] = [
    "arquivo na memória",
    "preparada",
    "prévia",
    "decidida",
    "confirmada",
    "na vista",
    "importação solta",
];

/// O alocador e o pico são do processo inteiro: uma medida por vez neste binário.
static TRAVA: Mutex<()> = Mutex::new(());

fn escrever_stderr(texto: &str) {
    std::io::stderr()
        .write_all(texto.as_bytes())
        .expect("escrever no stderr");
}

/// Categoria do erro: a primeira palavra do `{:?}` (letras e `_`), nunca o texto.
fn categoria(erro: &ErroImportar) -> String {
    format!("{erro:?}")
        .chars()
        .take_while(|c| c.is_alphabetic() || *c == '_')
        .collect()
}

/// Os .skp da pasta, ordenados por nome (como `comum::listar_skp` do leitor).
fn listar_skp(pasta: &Path) -> Vec<PathBuf> {
    let mut arquivos: Vec<PathBuf> = std::fs::read_dir(pasta)
        .unwrap_or_else(|e| panic!("pasta de arquivos .skp ilegível: {e}"))
        .filter_map(Result::ok)
        .map(|entrada| entrada.path())
        .filter(|caminho| {
            caminho.is_file()
                && caminho
                    .extension()
                    .is_some_and(|ext| ext.eq_ignore_ascii_case("skp"))
        })
        .collect();
    arquivos.sort();
    arquivos
}

/// Um .skp pequeno e sintético, igual ao de `tests/leitura_de_modelo.rs`: uma face de 100 x 100 na
/// raiz e a definição "Caixa" (uma face de 50 x 50) colocada uma vez.
fn skp_pequeno() -> Vec<u8> {
    let mut b = create();
    let mut definicao = b
        .add_component_definition("Caixa", &DefinitionOptions::default())
        .expect("definição");
    definicao
        .add_face(
            &[
                [0.0, 0.0, 0.0],
                [50.0, 0.0, 0.0],
                [50.0, 50.0, 0.0],
                [0.0, 50.0, 0.0],
            ],
            &FaceOptions::default(),
        )
        .expect("face da definição");
    let handle = definicao.close().expect("fechar a definição");
    b.add_face(
        &[
            [0.0, 0.0, 0.0],
            [100.0, 0.0, 0.0],
            [100.0, 100.0, 0.0],
            [0.0, 100.0, 0.0],
        ],
        &FaceOptions::default(),
    )
    .expect("face da raiz");
    b.add_instance(
        handle,
        &InstanceOptions {
            translation: [200.0, 0.0, 0.0],
            ..Default::default()
        },
    )
    .expect("instância");
    b.to_bytes().expect("bytes do .skp")
}

/// Os arquivos externos de cada recurso, do jeito que o pacote `arquivo` os guarda (como em
/// `tests/leitura_de_modelo.rs`).
fn recursos_do_arquivo(s: &Sessao) -> BTreeMap<String, Vec<u8>> {
    s.arquivos_dos_recursos()
        .iter()
        .map(|(hash, a)| {
            (
                format!("{hash}.{}", a.extensao_no_arquivo()),
                a.conteudo_no_arquivo().into_owned(),
            )
        })
        .collect()
}

/// Hash dos bytes de todos os `.glb` guardados na sessão; `None` se não há nenhum.
fn hash_do_glb(sessao: &Sessao) -> Option<u64> {
    let mut hasher = DefaultHasher::new();
    let mut achou = false;
    for (nome, bytes) in recursos_do_arquivo(sessao) {
        if nome.ends_with(".glb") {
            hasher.write(&bytes);
            achou = true;
        }
    }
    achou.then(|| hasher.finish())
}

/// Escreve no hasher o que passa por `fmt::Write` (o `{:?}` do laudo, sem montar a `String`).
struct PassaAoHasher<'a>(&'a mut DefaultHasher);

impl std::fmt::Write for PassaAoHasher<'_> {
    fn write_str(&mut self, texto: &str) -> std::fmt::Result {
        self.0.write(texto.as_bytes());
        Ok(())
    }
}

/// Saída de uma importação medida: a sessão (para o `.glb`) e o hash do laudo, calculado antes de
/// soltar a importação. `laudo` é `None` só se a importação não tiver laudo.
struct Feito {
    sessao: Sessao,
    laudo: Option<u64>,
}

/// Passa pelas etapas do caminho do programa, marcando cada uma. Devolve a sessão e o laudo, ou a
/// categoria do erro. O `Arc` do arquivo é dono do buffer; o `Vec` de quem chama sai antes da marca.
fn importar_etapas(bytes: Vec<u8>, medidor: &Medidor) -> Result<Feito, String> {
    // Como `ler_em_fundo`: o `Vec` vira `Arc<[u8]>` e sai; a importação guarda só o `Arc`.
    let bytes: Arc<[u8]> = Arc::from(bytes);
    medidor.marcar("arquivo na memória");

    let mut sessao = Sessao::nova();
    let pedido = sessao.pedido_de_importacao().map_err(|e| categoria(&e))?;
    let mut importacao = pedido
        .preparar_compartilhado(
            bytes,
            "projeto.skp",
            &SemRecursos,
            &Acompanhamento::default(),
        )
        .map_err(|e| categoria(&e))?;
    importacao.aquecer_impressao_de_geometria();
    medidor.marcar("preparada");

    let mut previa = importacao.previa();
    medidor.marcar("prévia");

    for i in 0..importacao.decisoes().len() {
        importacao
            .responder_decisao(i, false)
            .map_err(|e| categoria(&e))?;
    }
    if !importacao.pode_confirmar() {
        return Err("faltam decisões".to_string());
    }
    // Como a tela do programa, que refaz a prévia depois das decisões.
    drop(previa);
    previa = importacao.previa();
    medidor.marcar("decidida");

    sessao
        .confirmar_importacao(&importacao, ComoEntra::Decoracao)
        .map_err(|e| categoria(&e))?;
    medidor.marcar("confirmada");

    let vista = sessao.cena();
    medidor.marcar("na vista");

    // Calculado depois das medidas e antes de soltar a importação; sem montar a `String`.
    let laudo = importacao.laudo().map(|l| {
        let mut hasher = DefaultHasher::new();
        let _ = write!(PassaAoHasher(&mut hasher), "{l:?}");
        hasher.finish()
    });

    drop(vista);
    drop(previa);
    drop(importacao);
    medidor.marcar("importação solta");
    Ok(Feito { sessao, laudo })
}

/// Mede a importação de um arquivo pelo caminho do programa, um por vez. Devolve as medidas e o
/// resultado; as impressões (`.glb` e laudo) são feitas por quem chama, depois das medidas.
fn importar_medindo(bytes: Vec<u8>) -> (Vec<Medida>, Result<Feito, String>) {
    let _trava = TRAVA.lock().unwrap_or_else(|p| p.into_inner());
    let medidor = Medidor::novo();
    let resultado = importar_etapas(bytes, &medidor);
    (medidor.linhas(), resultado)
}

#[test]
fn etapas_da_importacao_saem_na_ordem() {
    let (medidas, resultado) = importar_medindo(skp_pequeno());
    let feito = match resultado {
        Ok(feito) => feito,
        Err(motivo) => panic!("a importação do .skp de teste não entrou ({motivo})"),
    };
    let nomes: Vec<&str> = medidas.iter().map(|m| m.etapa).collect();
    assert_eq!(nomes, ETAPAS);
    for m in &medidas {
        assert!(
            m.vivos <= m.pico_da_etapa,
            "{}: bytes vivos acima do pico da etapa",
            m.etapa
        );
    }
    escrever_stderr(&tabela("gerado pequeno", &medidas));

    // Prova de igualdade: sem `.glb` ou sem laudo, a comparação abaixo não provaria nada.
    assert!(
        hash_do_glb(&feito.sessao).is_some(),
        "a importação não deixou .glb na sessão"
    );
    assert!(feito.laudo.is_some(), "a importação não tem laudo");

    let (_, segunda) = importar_medindo(skp_pequeno());
    let segunda = match segunda {
        Ok(segunda) => segunda,
        Err(motivo) => panic!("a segunda importação não entrou ({motivo})"),
    };
    assert_eq!(
        hash_do_glb(&feito.sessao),
        hash_do_glb(&segunda.sessao),
        "duas importações do mesmo arquivo deram .glb diferentes"
    );
    assert_eq!(
        feito.laudo, segunda.laudo,
        "duas importações do mesmo arquivo deram laudos diferentes"
    );
}

#[test]
#[ignore]
fn memoria_da_importacao_de_um_arquivo() {
    let Some(caminho) = std::env::var_os("LEITOR_SKP_UM_ARQUIVO") else {
        escrever_stderr("NÃO RODOU: LEITOR_SKP_UM_ARQUIVO não definida\n");
        return;
    };
    let rotulo = std::env::var("LEITOR_SKP_ROTULO").unwrap_or_else(|_| "real".to_string());
    let bytes = match std::fs::read(Path::new(&caminho)) {
        Ok(bytes) => bytes,
        Err(_) => {
            escrever_stderr(&format!("{rotulo}: não entrou (disco)\n"));
            return;
        }
    };
    let (medidas, resultado) = importar_medindo(bytes);
    escrever_stderr(&tabela(&rotulo, &medidas));
    match resultado {
        Ok(feito) => {
            match hash_do_glb(&feito.sessao) {
                Some(hash) => escrever_stderr(&format!("glb limpo {rotulo}: {hash:016x}\n")),
                None => escrever_stderr(&format!("glb limpo {rotulo}: sem .glb guardado\n")),
            }
            match feito.laudo {
                Some(hash) => escrever_stderr(&format!("laudo {rotulo}: {hash:016x}\n")),
                None => escrever_stderr(&format!("laudo {rotulo}: sem laudo\n")),
            }
        }
        Err(motivo) => escrever_stderr(&format!("{rotulo}: não entrou ({motivo})\n")),
    }
}

#[test]
#[ignore]
fn memoria_da_importacao_reais() {
    let Some(pasta) = std::env::var_os("LEITOR_SKP_REAIS") else {
        escrever_stderr(
            "NÃO RODOU: LEITOR_SKP_REAIS não definida; medida dos arquivos reais pulada\n",
        );
        return;
    };
    let arquivos = listar_skp(Path::new(&pasta));
    // A variável foi pedida de propósito: pasta sem .skp é erro de configuração, não um teste verde.
    assert!(
        !arquivos.is_empty(),
        "LEITOR_SKP_REAIS aponta para uma pasta sem arquivos .skp: nenhuma medida foi feita."
    );
    let executavel = std::env::current_exe().expect("caminho deste binário de teste");
    let mut relatorio =
        String::from("# Medida de memória da importação dos arquivos reais (anônimo)\n\n");
    let mut caidos = Vec::new();
    for (i, caminho) in arquivos.iter().enumerate() {
        let rotulo = format!("real-{}", i + 1);
        let saida = std::process::Command::new(&executavel)
            .args([
                "memoria_da_importacao_de_um_arquivo",
                "--ignored",
                "--exact",
                "--nocapture",
                "--test-threads=1",
            ])
            .env("LEITOR_SKP_UM_ARQUIVO", caminho.as_os_str())
            .env("LEITOR_SKP_ROTULO", OsStr::new(rotulo.as_str()))
            .output()
            .expect("abrir o processo filho da medida");
        let partes = if saida.status.success() {
            let texto = format!(
                "{}{}",
                String::from_utf8_lossy(&saida.stdout),
                String::from_utf8_lossy(&saida.stderr)
            );
            let mut partes = String::new();
            for linha in texto.lines().filter(|l| {
                l.starts_with('|')
                    || l.starts_with("glb limpo ")
                    || l.starts_with("laudo ")
                    || l.contains("não entrou")
            }) {
                partes.push_str(linha);
                partes.push('\n');
            }
            partes
        } else {
            caidos.push(rotulo.clone());
            format!("{rotulo}: o processo caiu (sem memória?)\n")
        };
        escrever_stderr(&partes);
        relatorio.push_str(&format!("## {rotulo}\n\n{partes}\n"));
        if let Some(destino) = std::env::var_os("LEITOR_SKP_RELATORIO") {
            std::fs::write(&destino, &relatorio).expect("gravar o relatório da medida");
        }
    }
    assert!(
        caidos.is_empty(),
        "o processo filho caiu em: {caidos:?} (as medidas dos outros arquivos estão no relatório)"
    );
}
