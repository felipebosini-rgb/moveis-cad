//! Medida de memória da importação de um .skp pelo caminho do programa (`ler_em_fundo`, em
//! `crates/app/src/importacao_fundo.rs`): o arquivo é lido do disco, a importação é preparada e
//! aquecida, a prévia é feita, as decisões são respondidas, a importação é confirmada e a vista é
//! montada. Depois a importação é solta, o projeto é salvo numa pasta temporária e reaberto. Segue o
//! programa, mas não inclui a placa de vídeo nem a janela. Só mede: não muda o programa.
//!
//! Etapas, nesta ordem: preparada, prévia, decidida, confirmada, na vista, importação
//! solta, salva, reaberta. A prévia sai junto com a importação (`drop(importacao)`), como no programa, onde a
//! tela fecha depois de a vista montar (`crates/app/src/main.rs`).
//!
//! Depois das medidas, o filho imprime `glb limpo <rótulo>: <16 hex>` (o hash dos bytes do `.glb`
//! guardado na sessão antes de soltá-la), `laudo <rótulo>: <16 hex>` (o hash do `{:?}` do laudo, calculado
//! antes de soltar a importação), `compactação <rótulo>: ...` (o `.glb` limpo guardado no contêiner com e
//! sem compactação, com os tempos), `desenho <rótulo>: ...` (os triângulos da vista de volta, depois do
//! teto de desenho) e `reabrir <rótulo>: cenas A antes e B depois, triângulos C antes e D depois, avisos N`
//! (o que mudou ao reabrir o projeto; nunca o texto dos avisos). São a prova de que a importação sai igual no
//! próximo PR. Nunca sai texto.
//!
//! Com `LEITOR_SKP_RODADAS` (de 1 a 9, ausente = 1), cada arquivo real roda essa quantidade de vezes e o
//! relatório dá, por etapa, a mediana dos segundos, a duração (a diferença para a marca anterior, em cada
//! rodada, e a mediana delas), o maior valor de cada coluna de memória, e a mediana dos quatro tempos da
//! compactação, com a linha `rodadas: N`. As linhas de `glb limpo` e `laudo` têm de ser iguais em todas as
//! rodadas.
//!
//! O pico residente é do processo inteiro até ali: em `salva` e `reaberta` ele pode ser herdado de etapa
//! anterior. Nos arquivos reais, a pasta da medida é criada e apagada pelo processo pai (variável
//! `LEITOR_SKP_PASTA_TEMPORARIA`), para não sobrar projeto de cliente se o filho cair. O pai reprova no fim
//! se um arquivo não entra, se `reabrir` não confere (cenas ou triângulos diferentes, ou avisos) ou se a
//! pasta não some; reprova depois de gravar o relatório.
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

use std::ffi::OsStr;
use std::fmt::Write as _;
use std::hash::{DefaultHasher, Hasher};
use std::io::{Cursor, Write as _};
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{Duration, Instant};

use arquivo::{
    Aberto, Abertura, Configuracao, Conteiner, ConteinerZip, Documento, Entrada, Limites,
};
use editor::{ComoEntra, ErroImportar, Sessao};
use importador::Acompanhamento;
use importador::recursos::SemRecursos;
use memoria::{Medida, Medidor, tabela};
use openskp::create::{DefinitionOptions, FaceOptions, InstanceOptions, create};
use vista3d::limite_de_malha::{TETO_TOTAL_TRIANGULOS, ajustar_ao_teto_de_triangulos};

/// Ordem das etapas da importação pelo caminho do programa.
const ETAPAS: [&str; 8] = [
    "preparada",
    "prévia",
    "decidida",
    "confirmada",
    "na vista",
    "importação solta",
    "salva",
    "reaberta",
];

/// Cabeçalho da tabela de medida, igual ao de `memoria::tabela` (o relatório agregado usa o mesmo).
const CABECALHO_DA_TABELA: &str = "| arquivo | etapa | vivos no fim (MB) | pico na etapa (MB) | residente (MB) | pico residente (MB) | reservada (MB) | pico reservada (MB) | segundos |\n|---|---|---:|---:|---:|---:|---:|---:|---:|\n";

/// O alocador e o pico são do processo inteiro: uma medida por vez neste binário.
static TRAVA: Mutex<()> = Mutex::new(());

/// Dá nome único às pastas temporárias da medida dentro do processo.
static CONTADOR_DE_PASTAS: AtomicUsize = AtomicUsize::new(0);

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

/// Grava o .skp pequeno na pasta da medida (como `projeto.skp`) e devolve o caminho.
fn gravar_skp_pequeno(pasta: &PastaTemporaria) -> PathBuf {
    let caminho = pasta.caminho.join("projeto.skp");
    std::fs::write(&caminho, skp_pequeno()).expect("gravar o .skp de teste");
    caminho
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

/// Hash dos bytes de todos os `.glb` guardados na sessão, na ordem da chave (o hash do recurso); `None`
/// se não há nenhum. Lê sem copiar: o conteúdo sai emprestado quando está na memória.
fn hash_do_glb(sessao: &Sessao) -> Option<u64> {
    let mut hasher = DefaultHasher::new();
    let mut achou = false;
    for a in sessao.arquivos_dos_recursos().values() {
        if a.extensao_no_arquivo() == "glb" {
            hasher.write(&a.conteudo_no_arquivo());
            achou = true;
        }
    }
    achou.then(|| hasher.finish())
}

/// Os bytes do primeiro `.glb` guardado na sessão (a compactação mede um só).
fn bytes_do_glb(sessao: &Sessao) -> Option<Vec<u8>> {
    sessao
        .arquivos_dos_recursos()
        .values()
        .find(|a| a.extensao_no_arquivo() == "glb")
        .map(|a| a.conteudo_no_arquivo().into_owned())
}

/// Escreve no hasher o que passa por `fmt::Write` (o `{:?}` do laudo, sem montar a `String`).
struct PassaAoHasher<'a>(&'a mut DefaultHasher);

impl std::fmt::Write for PassaAoHasher<'_> {
    fn write_str(&mut self, texto: &str) -> std::fmt::Result {
        self.0.write(texto.as_bytes());
        Ok(())
    }
}

/// Variável com o caminho da pasta da medida. Nos arquivos reais quem cria e apaga a pasta é o processo pai;
/// o filho só a usa, para que nada do projeto do cliente fique para trás se o filho cair.
const VARIAVEL_DA_PASTA: &str = "LEITOR_SKP_PASTA_TEMPORARIA";

/// Pasta da medida: dona (criada aqui e apagada ao sair, também em falha) ou emprestada do pai pela variável
/// `VARIAVEL_DA_PASTA` (esta guarda não apaga nada).
struct PastaTemporaria {
    caminho: PathBuf,
    dona: bool,
}

/// Cria uma pasta nova para a medida, dentro da pasta temporária do sistema.
fn criar_pasta_da_medida() -> Result<PathBuf, String> {
    let n = CONTADOR_DE_PASTAS.fetch_add(1, Ordering::Relaxed);
    let pasta = std::env::temp_dir().join(format!(
        "axiordos_medida_importacao_{}_{n}",
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&pasta);
    std::fs::create_dir_all(&pasta).map_err(|_| "salvar".to_string())?;
    Ok(pasta)
}

/// Apaga a pasta da medida, repetindo por até 3 s (espera de 100 ms): no Windows o antivírus pode segurar um
/// arquivo. Devolve `false` se a pasta ainda existe no fim.
fn apagar_com_espera(pasta: &Path) -> bool {
    let prazo = Instant::now() + Duration::from_secs(3);
    loop {
        let _ = std::fs::remove_dir_all(pasta);
        if !pasta.exists() {
            return true;
        }
        if Instant::now() >= prazo {
            return false;
        }
        std::thread::sleep(Duration::from_millis(100));
    }
}

impl PastaTemporaria {
    /// Pasta nova, que esta guarda apaga ao sair.
    fn nova() -> Result<Self, String> {
        Ok(Self {
            caminho: criar_pasta_da_medida()?,
            dona: true,
        })
    }

    /// Pasta que o pai criou: esta guarda não apaga nada.
    fn emprestada(caminho: PathBuf) -> Self {
        Self {
            caminho,
            dona: false,
        }
    }
}

impl Drop for PastaTemporaria {
    fn drop(&mut self) {
        if self.dona {
            // No Windows o antivírus pode segurar o arquivo recém-gravado.
            let _ = apagar_com_espera(&self.caminho);
        }
    }
}

/// Os números de uma vista desenhada: triângulos com o teto aplicado, e objetos e triângulos fora dele.
#[derive(Debug, Clone, Copy)]
struct Desenho {
    triangulos_na_vista: u64,
    omitidos: usize,
    triangulos_omitidos: u64,
}

/// A compactação do `.glb` limpo no contêiner: o tamanho cru, o pacote com a entrada sem compactar (como
/// o pacote grava hoje) e com a entrada compactada, os tempos de gravar e de ler (em ms) e se a leitura
/// devolveu os mesmos bytes.
#[derive(Debug, Clone, Copy)]
struct Compactacao {
    cru: usize,
    sem_compactar: usize,
    compactado: usize,
    ms_gravar_cru: f64,
    ms_gravar_compactado: f64,
    ms_ler_cru: f64,
    ms_ler_compactado: f64,
    igual: bool,
}

/// Saída de uma importação medida. Não leva a sessão: só os números, e a pasta da medida, que some
/// quando o `Feito` sai.
struct Feito {
    glb: Option<u64>,
    laudo: Option<u64>,
    triangulos_antes: u64,
    triangulos_depois: u64,
    cenas_antes: usize,
    cenas_depois: usize,
    avisos_ao_reabrir: usize,
    desenho: Desenho,
    compactacao: Option<Compactacao>,
    pasta: PastaTemporaria,
}

/// Triângulos de uma vista, sem copiar nada.
fn triangulos_da_vista(vista: &vista3d::CenaVista) -> u64 {
    vista
        .objetos
        .iter()
        .map(|o| o.malha.triangulos.len() as u64)
        .sum()
}

/// A vista como o desenho a recebe, com o teto de triângulos. A cópia (se a vista passar do teto) sai
/// com a função: só os números ficam.
fn desenho_da_vista(sessao: &mut Sessao) -> Desenho {
    let vista = sessao.cena();
    let (ajustada, excesso) = ajustar_ao_teto_de_triangulos(vista, TETO_TOTAL_TRIANGULOS);
    Desenho {
        triangulos_na_vista: triangulos_da_vista(&ajustada),
        omitidos: excesso.as_ref().map_or(0, |e| e.omitidos.len()),
        triangulos_omitidos: excesso.as_ref().map_or(0, |e| e.triangulos_omitidos),
    }
}

/// Entrega ao documento o conteúdo dos recursos que o projeto cita, como `entregar_recursos` do programa
/// (`crates/app/src/projeto_aberto.rs`). Qualquer falha vira a categoria "salvar".
fn entregar_recursos(sessao: &Sessao, documento: &mut Documento) -> Result<(), String> {
    for (id, linha) in sessao.projeto().recursos().iter() {
        let (conteudo, nome_arquivo) =
            if let Some(a) = sessao.arquivos_dos_recursos().get(&linha.hash) {
                (a.conteudo_no_arquivo().into_owned(), a.nome_arquivo.clone())
            } else if let Some(bytes) = sessao.imagens_dos_materiais().get(&id) {
                (bytes.to_vec(), linha.nome_original.clone())
            } else {
                continue;
            };
        let recurso = documento
            .adicionar_recurso(conteudo, &linha.extensao, &nome_arquivo)
            .map_err(|_| "salvar".to_string())?;
        if recurso.hash != linha.hash {
            return Err("salvar".to_string());
        }
    }
    Ok(())
}

/// Passa pelas etapas do caminho do programa, marcando cada uma. Devolve os números da importação, ou a
/// categoria do erro. O arquivo é lido do disco pelo `preparar_do_disco`, como no programa.
fn importar_etapas(
    caminho: &Path,
    medidor: &Medidor,
    pasta: PastaTemporaria,
) -> Result<Feito, String> {
    let mut sessao = Sessao::nova();
    let pedido = sessao.pedido_de_importacao().map_err(|e| categoria(&e))?;
    let mut importacao = pedido
        .preparar_do_disco(
            caminho,
            "projeto.skp",
            &SemRecursos,
            &Acompanhamento::default(),
        )
        .map_err(|e| categoria(&e))?;
    importacao.aquecer_impressao_de_geometria();
    importacao.aquecer_indice_do_arquiteto();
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
    // Só contagens, sem copiar nada: a vista de antes de salvar e o número de cenas.
    let triangulos_antes = triangulos_da_vista(&vista);
    let cenas_antes = sessao.cenas_importadas().len();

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

    // Salvar e reabrir, como o programa: o projeto vai para a pasta da medida, com a recuperação ao lado.
    let caminho = pasta.caminho.join("projeto.axarq");
    let cfg = Configuracao {
        pasta_recuperacao: Some(pasta.caminho.join("recuperacao")),
        ..Configuracao::padrao()
    };
    let mut documento =
        Documento::novo(sessao.projeto(), cfg.clone()).map_err(|_| "salvar".to_string())?;
    entregar_recursos(&sessao, &mut documento)?;
    documento.definir_laudos(sessao.laudos().clone());
    documento
        .salvar_como(&caminho, sessao.projeto())
        .map_err(|_| "salvar".to_string())?;
    medidor.marcar("salva");
    let glb = hash_do_glb(&sessao);
    drop(documento);
    drop(sessao);
    // Sem isto, o pico da etapa `reaberta` herda o que acabou de ser solto (o pico só zera nas marcas).
    memoria::zerar_pico();

    let Abertura::Aberto(aberto) =
        Documento::abrir(&caminho, cfg).map_err(|_| "reabrir".to_string())?
    else {
        return Err("reabrir".to_string());
    };
    let Aberto {
        documento: doc_reaberto,
        projeto,
        ..
    } = *aberto;
    let (mut reaberta, avisos) = Sessao::de_arquivo_com_laudos_e_pulo(
        projeto,
        doc_reaberto.recursos(),
        doc_reaberto.laudos(),
        &Acompanhamento::default(),
        None,
    )
    .ok_or_else(|| "reabrir".to_string())?;
    let vista_reaberta = reaberta.cena();
    let triangulos_depois = triangulos_da_vista(&vista_reaberta);
    let cenas_depois = reaberta.cenas_importadas().len();
    drop(vista_reaberta);
    // A duração desta etapa inclui a impressão digital do `.glb` e soltar documento e sessão.
    // Marcada com o documento ainda aberto, como no programa, que o mantém aberto.
    medidor.marcar("reaberta");
    drop(doc_reaberto);

    // Depois da última marca: o que sai aqui não entra em nenhuma medida.
    let desenho = desenho_da_vista(&mut reaberta);
    let compact = bytes_do_glb(&reaberta).map(|glb| compactacao(&glb));
    Ok(Feito {
        glb,
        laudo,
        triangulos_antes,
        triangulos_depois,
        cenas_antes,
        cenas_depois,
        avisos_ao_reabrir: avisos.len(),
        desenho,
        compactacao: compact,
        pasta,
    })
}

/// Mede a importação de um arquivo pelo caminho do programa, um por vez. Devolve as medidas e o
/// resultado; as impressões são feitas por quem chama, depois das medidas.
fn importar_medindo(
    caminho: &Path,
    pasta: PastaTemporaria,
) -> (Vec<Medida>, Result<Feito, String>) {
    let _trava = TRAVA.lock().unwrap_or_else(|p| p.into_inner());
    let medidor = Medidor::novo();
    let resultado = importar_etapas(caminho, &medidor, pasta);
    (medidor.linhas(), resultado)
}

/// Grava o `.glb` como única entrada de um contêiner com o nome dado e lê de volta. Devolve o tamanho
/// do pacote, o tempo de gravar e de ler (em ms) e se a leitura deu os mesmos bytes.
fn ida_e_volta(nome: &str, glb: &[u8]) -> (usize, f64, f64, bool) {
    let entradas = [Entrada {
        nome: nome.to_string(),
        bytes: glb.to_vec(),
    }];
    let inicio = Instant::now();
    let mut cursor = Cursor::new(Vec::new());
    ConteinerZip
        .escrever(&entradas, &mut cursor)
        .expect("gravar o pacote da compactação");
    let ms_gravar = inicio.elapsed().as_secs_f64() * 1000.0;
    let pacote = cursor.into_inner();
    let tamanho = pacote.len();

    let inicio = Instant::now();
    let lidas = ConteinerZip
        .ler(&mut Cursor::new(pacote), &Limites::default())
        .expect("ler o pacote da compactação");
    let ms_ler = inicio.elapsed().as_secs_f64() * 1000.0;
    let igual = lidas.len() == 1 && lidas[0].nome == nome && lidas[0].bytes == glb;
    (tamanho, ms_gravar, ms_ler, igual)
}

/// Compacta o `.glb` de duas formas: sem compactar (a extensão `glb` faz o contêiner gravar cru, como o
/// pacote faz hoje) e compactado (`m.bin`, Deflate nível 6).
fn compactacao(glb: &[u8]) -> Compactacao {
    let (sem_compactar, ms_gravar_cru, ms_ler_cru, igual_cru) = ida_e_volta("m.glb", glb);
    let (compactado, ms_gravar_compactado, ms_ler_compactado, igual_compactado) =
        ida_e_volta("m.bin", glb);
    Compactacao {
        cru: glb.len(),
        sem_compactar,
        compactado,
        ms_gravar_cru,
        ms_gravar_compactado,
        ms_ler_cru,
        ms_ler_compactado,
        igual: igual_cru && igual_compactado,
    }
}

fn mb(bytes: usize) -> f64 {
    bytes as f64 / (1024.0 * 1024.0)
}

fn linha_compactacao(rotulo: &str, c: &Compactacao) -> String {
    let por_cento = if c.cru == 0 {
        0.0
    } else {
        c.compactado as f64 * 100.0 / c.cru as f64
    };
    let igual = if c.igual { "sim" } else { "não" };
    format!(
        "compactação {rotulo}: cru {:.3} MB, no pacote hoje {:.3} MB, compactado {:.3} MB ({por_cento:.1}% do cru), gravar {:.1} ms hoje e {:.1} ms compactado, ler {:.1} ms e {:.1} ms, idêntico: {igual}\n",
        mb(c.cru),
        mb(c.sem_compactar),
        mb(c.compactado),
        c.ms_gravar_cru,
        c.ms_gravar_compactado,
        c.ms_ler_cru,
        c.ms_ler_compactado,
    )
}

fn linha_desenho(rotulo: &str, d: &Desenho) -> String {
    format!(
        "desenho {rotulo}: {} triângulos na vista, teto {TETO_TOTAL_TRIANGULOS}, fora do desenho {} objetos com {} triângulos\n",
        d.triangulos_na_vista, d.omitidos, d.triangulos_omitidos
    )
}

/// Linha do que mudou ao reabrir o projeto: cenas e triângulos antes e depois, e os avisos (só o número).
fn linha_reabrir(rotulo: &str, f: &Feito) -> String {
    format!(
        "reabrir {rotulo}: cenas {} antes e {} depois, triângulos {} antes e {} depois, avisos {}\n",
        f.cenas_antes, f.cenas_depois, f.triangulos_antes, f.triangulos_depois, f.avisos_ao_reabrir
    )
}

/// Os cinco números da linha `reabrir` (cenas antes e depois, triângulos antes e depois, avisos), na ordem.
fn numeros_da_linha_de_reabrir(linha: &str) -> Option<[u64; 5]> {
    let (_, resto) = linha.split_once(": ")?;
    let numeros = resto
        .split(|c: char| !c.is_ascii_digit())
        .filter(|t| !t.is_empty())
        .map(|t| t.parse::<u64>().ok())
        .collect::<Option<Vec<u64>>>()?;
    <[u64; 5]>::try_from(numeros).ok()
}

/// Reabrir confere: as cenas e os triângulos são os mesmos de antes de salvar, e não há aviso. Linha sem os
/// cinco números reprova.
fn reabrir_confere(linha: &str) -> bool {
    let Some(
        [
            cenas_antes,
            cenas_depois,
            triangulos_antes,
            triangulos_depois,
            avisos,
        ],
    ) = numeros_da_linha_de_reabrir(linha)
    else {
        return false;
    };
    cenas_antes == cenas_depois && triangulos_antes == triangulos_depois && avisos == 0
}

/// Se a saída de um filho tem a linha `reabrir` e ela não confere.
fn reabrir_reprovado_na_saida(saida: &str) -> bool {
    saida
        .lines()
        .find(|l| l.starts_with("reabrir "))
        .is_some_and(|l| !reabrir_confere(l))
}

#[test]
fn etapas_da_importacao_saem_na_ordem() {
    let pasta = PastaTemporaria::nova().expect("criar a pasta da medida");
    let caminho = gravar_skp_pequeno(&pasta);
    let (medidas, resultado) = importar_medindo(&caminho, pasta);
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
        feito.glb.is_some(),
        "a importação não deixou .glb na sessão"
    );
    assert!(feito.laudo.is_some(), "a importação não tem laudo");

    // Reabrir devolve a mesma importação: as cenas e os triângulos da vista são os de antes de salvar.
    assert_eq!(
        feito.cenas_depois, feito.cenas_antes,
        "o projeto reaberto tem outro número de cenas importadas"
    );
    assert_eq!(
        feito.triangulos_depois, feito.triangulos_antes,
        "a vista reaberta tem outros triângulos"
    );
    assert!(
        feito.triangulos_antes > 0,
        "a vista da importação não tem triângulos: o teste não provaria nada"
    );
    assert_eq!(feito.avisos_ao_reabrir, 0, "reabrir o projeto deu avisos");
    // A pasta da medida existe enquanto o `Feito` vive e some quando ele sai.
    let pasta = feito.pasta.caminho.clone();
    assert!(pasta.is_dir(), "a pasta da medida não existe");

    let c = feito
        .compactacao
        .expect("a importação reaberta não tem .glb para compactar");
    escrever_stderr(&linha_compactacao("gerado pequeno", &c));
    escrever_stderr(&linha_desenho("gerado pequeno", &feito.desenho));
    assert!(c.igual, "a compactação não devolveu os bytes do .glb");
    assert!(
        c.compactado < c.sem_compactar,
        "a compactação não encolheu o .glb ({} >= {})",
        c.compactado,
        c.sem_compactar
    );

    let pasta_segunda = PastaTemporaria::nova().expect("criar a pasta da medida");
    let caminho_segundo = gravar_skp_pequeno(&pasta_segunda);
    let (_, segunda) = importar_medindo(&caminho_segundo, pasta_segunda);
    let segunda = match segunda {
        Ok(segunda) => segunda,
        Err(motivo) => panic!("a segunda importação não entrou ({motivo})"),
    };
    assert_eq!(
        feito.glb, segunda.glb,
        "duas importações do mesmo arquivo deram .glb diferentes"
    );
    assert_eq!(
        feito.laudo, segunda.laudo,
        "duas importações do mesmo arquivo deram laudos diferentes"
    );
    drop(feito);
    assert!(!pasta.exists(), "a pasta da medida não foi apagada");
}

#[test]
#[ignore]
fn memoria_da_importacao_de_um_arquivo() {
    let Some(caminho) = std::env::var_os("LEITOR_SKP_UM_ARQUIVO") else {
        escrever_stderr("NÃO RODOU: LEITOR_SKP_UM_ARQUIVO não definida\n");
        return;
    };
    let rotulo = std::env::var("LEITOR_SKP_ROTULO").unwrap_or_else(|_| "real".to_string());
    let caminho = Path::new(&caminho);
    let pasta = match std::env::var_os(VARIAVEL_DA_PASTA) {
        Some(caminho) => PastaTemporaria::emprestada(PathBuf::from(caminho)),
        None => PastaTemporaria::nova().expect("criar a pasta da medida"),
    };
    let (medidas, resultado) = importar_medindo(caminho, pasta);
    escrever_stderr(&tabela(&rotulo, &medidas));
    match resultado {
        Ok(feito) => {
            escrever_stderr(&linha_reabrir(&rotulo, &feito));
            match feito.glb {
                Some(hash) => escrever_stderr(&format!("glb limpo {rotulo}: {hash:016x}\n")),
                None => escrever_stderr(&format!("glb limpo {rotulo}: sem .glb guardado\n")),
            }
            match feito.laudo {
                Some(hash) => escrever_stderr(&format!("laudo {rotulo}: {hash:016x}\n")),
                None => escrever_stderr(&format!("laudo {rotulo}: sem laudo\n")),
            }
            match &feito.compactacao {
                Some(c) => escrever_stderr(&linha_compactacao(&rotulo, c)),
                None => escrever_stderr(&format!("compactação {rotulo}: sem .glb\n")),
            }
            escrever_stderr(&linha_desenho(&rotulo, &feito.desenho));
        }
        Err(motivo) => escrever_stderr(&format!("{rotulo}: não entrou ({motivo})\n")),
    }
}

/// Uma linha da tabela de medida, lida da saída de um filho (só as colunas que o agregado usa).
#[derive(Debug, Clone, PartialEq)]
struct LinhaMedida {
    etapa: String,
    vivos: Option<u64>,
    pico: Option<u64>,
    residente: Option<u64>,
    pico_residente: Option<u64>,
    reservada: Option<u64>,
    pico_reservada: Option<u64>,
    segundos: f64,
}

/// Lê uma linha `| rotulo | etapa | ... | segundos |` da saída do filho; `None` para as outras linhas.
fn linha_de_medida(rotulo: &str, linha: &str) -> Option<LinhaMedida> {
    if !linha.starts_with('|') {
        return None;
    }
    let c: Vec<String> = linha
        .trim()
        .trim_matches('|')
        .split('|')
        .map(|celula| celula.trim().to_string())
        .collect();
    if c.len() != 9 || c[0] != rotulo {
        return None;
    }
    Some(LinhaMedida {
        etapa: c[1].clone(),
        vivos: c[2].parse().ok(),
        pico: c[3].parse().ok(),
        residente: c[4].parse().ok(),
        pico_residente: c[5].parse().ok(),
        reservada: c[6].parse().ok(),
        pico_reservada: c[7].parse().ok(),
        segundos: c[8].parse().ok()?,
    })
}

/// A mediana de uma lista não vazia: o do meio, ou a média dos dois do meio.
fn mediana(valores: &[f64]) -> f64 {
    assert!(!valores.is_empty(), "mediana de nenhuma rodada");
    let mut ordenados = valores.to_vec();
    ordenados.sort_by(f64::total_cmp);
    let meio = ordenados.len() / 2;
    if ordenados.len() % 2 == 1 {
        ordenados[meio]
    } else {
        (ordenados[meio - 1] + ordenados[meio]) / 2.0
    }
}

/// Duração de cada etapa, a partir das marcas acumuladas de segundos: a primeira é ela mesma, as outras são a
/// diferença para a marca anterior. `[1, 4, 9]` dá `[1, 3, 5]`.
fn duracoes(marcas: &[f64]) -> Vec<f64> {
    let mut anterior = 0.0;
    marcas
        .iter()
        .map(|&marca| {
            let duracao = marca - anterior;
            anterior = marca;
            duracao
        })
        .collect()
}

/// As durações de uma rodada, com o nome da etapa de cada uma.
fn duracoes_de_uma_rodada(linhas: &[LinhaMedida]) -> Vec<(String, f64)> {
    let marcas: Vec<f64> = linhas.iter().map(|l| l.segundos).collect();
    linhas
        .iter()
        .zip(duracoes(&marcas))
        .map(|(l, duracao)| (l.etapa.clone(), duracao))
        .collect()
}

/// Os quatro tempos da linha `compactação`, em ms: gravar sem compactar e compactado, ler sem compactar e
/// compactado. `None` se a linha não tem essa forma (`sem .glb`, por exemplo).
fn tempos_da_compactacao(linha: &str) -> Option<[f64; 4]> {
    let trecho = linha.split_once("gravar ")?.1;
    let mut partes = trecho.split(',');
    // "A ms hoje e B ms compactado" e " ler C ms e D ms"
    let gravar: Vec<&str> = partes.next()?.split_whitespace().collect();
    let ler: Vec<&str> = partes.next()?.split_whitespace().collect();
    Some([
        gravar.first()?.parse().ok()?,
        gravar.get(4)?.parse().ok()?,
        ler.get(1)?.parse().ok()?,
        ler.get(4)?.parse().ok()?,
    ])
}

/// O maior valor conhecido; `None` se nenhum valor é conhecido ("-" no relatório).
fn maior(valores: impl IntoIterator<Item = Option<u64>>) -> Option<u64> {
    valores.into_iter().flatten().max()
}

fn texto_opcional(valor: Option<u64>) -> String {
    valor.map_or_else(|| "-".to_string(), |v| v.to_string())
}

/// O relatório de um arquivo medido em mais de uma rodada: por etapa, a mediana dos segundos e o maior
/// valor de cada coluna de memória. As linhas que não são de tabela saem da primeira rodada.
fn agregar_rodadas(rotulo: &str, saidas: &[String]) -> String {
    let rodadas: Vec<Vec<LinhaMedida>> = saidas
        .iter()
        .map(|s| {
            s.lines()
                .filter_map(|l| linha_de_medida(rotulo, l))
                .collect()
        })
        .collect();
    let mut s = String::from(CABECALHO_DA_TABELA);
    for primeira in &rodadas[0] {
        let da_etapa: Vec<&LinhaMedida> = rodadas
            .iter()
            .filter_map(|r| r.iter().find(|l| l.etapa == primeira.etapa))
            .collect();
        let segundos: Vec<f64> = da_etapa.iter().map(|l| l.segundos).collect();
        let _ = writeln!(
            s,
            "| {rotulo} | {} | {} | {} | {} | {} | {} | {} | {:.1} |",
            primeira.etapa,
            texto_opcional(maior(da_etapa.iter().map(|l| l.vivos))),
            texto_opcional(maior(da_etapa.iter().map(|l| l.pico))),
            texto_opcional(maior(da_etapa.iter().map(|l| l.residente))),
            texto_opcional(maior(da_etapa.iter().map(|l| l.pico_residente))),
            texto_opcional(maior(da_etapa.iter().map(|l| l.reservada))),
            texto_opcional(maior(da_etapa.iter().map(|l| l.pico_reservada))),
            mediana(&segundos),
        );
    }
    let _ = writeln!(s, "rodadas: {}", saidas.len());
    s.push_str("\n| arquivo | etapa | duração mediana (s) |\n|---|---|---:|\n");
    for primeira in &rodadas[0] {
        let duracoes_da_etapa: Vec<f64> = rodadas
            .iter()
            .filter_map(|r| {
                duracoes_de_uma_rodada(r)
                    .into_iter()
                    .find(|(etapa, _)| *etapa == primeira.etapa)
                    .map(|(_, duracao)| duracao)
            })
            .collect();
        let _ = writeln!(
            s,
            "| {rotulo} | {} | {:.1} |",
            primeira.etapa,
            mediana(&duracoes_da_etapa)
        );
    }
    let compactacoes: Vec<[f64; 4]> = saidas
        .iter()
        .filter_map(|texto| {
            texto
                .lines()
                .find(|l| l.starts_with("compactação "))
                .and_then(tempos_da_compactacao)
        })
        .collect();
    if !compactacoes.is_empty() {
        let med = |k: usize| mediana(&compactacoes.iter().map(|c| c[k]).collect::<Vec<f64>>());
        let _ = writeln!(
            s,
            "compactação {rotulo} (mediana de {} rodadas): gravar {:.1} ms hoje e {:.1} ms compactado, ler {:.1} ms e {:.1} ms",
            compactacoes.len(),
            med(0),
            med(1),
            med(2),
            med(3)
        );
    }
    for linha in saidas[0].lines() {
        if !linha.starts_with('|') && !linha.starts_with("rodadas: ") {
            // A compactação crua é de uma rodada só: com mais de uma, diz qual é.
            if saidas.len() > 1 && linha.starts_with("compactação ") {
                let _ = writeln!(s, "1ª rodada: {linha}");
            } else {
                let _ = writeln!(s, "{linha}");
            }
        }
    }
    s
}

/// As rodadas do mesmo arquivo têm de dar o mesmo `.glb` limpo e o mesmo laudo.
fn rodadas_iguais(saidas: &[String]) -> bool {
    let provas = |s: &String| -> Vec<String> {
        s.lines()
            .filter(|l| l.starts_with("glb limpo ") || l.starts_with("laudo "))
            .map(str::to_string)
            .collect()
    };
    let primeira = provas(&saidas[0]);
    saidas.iter().all(|s| provas(s) == primeira)
}

/// Quantas rodadas cada arquivo real tem (`LEITOR_SKP_RODADAS`): ausente vale 1; de 1 a 9.
fn interpretar_rodadas(texto: Option<&str>) -> Result<usize, String> {
    let Some(texto) = texto else {
        return Ok(1);
    };
    match texto.trim().parse::<usize>() {
        Ok(n) if (1..=9).contains(&n) => Ok(n),
        _ => Err("LEITOR_SKP_RODADAS inválido: use um número de 1 a 9".to_string()),
    }
}

/// Roda a medida de um arquivo num processo filho e devolve as linhas dela (tabela, glb, laudo,
/// compactação, desenho e "não entrou"). `None` se o filho saiu com erro (caiu, sem memória, por exemplo).
fn saida_do_filho(executavel: &Path, caminho: &Path, rotulo: &str, pasta: &Path) -> Option<String> {
    let saida = std::process::Command::new(executavel)
        .args([
            "memoria_da_importacao_de_um_arquivo",
            "--ignored",
            "--exact",
            "--nocapture",
            "--test-threads=1",
        ])
        .env("LEITOR_SKP_UM_ARQUIVO", caminho.as_os_str())
        .env("LEITOR_SKP_ROTULO", OsStr::new(rotulo))
        .env(VARIAVEL_DA_PASTA, pasta.as_os_str())
        .output()
        .expect("abrir o processo filho da medida");
    if !saida.status.success() {
        return None;
    }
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
            || l.starts_with("compactação ")
            || l.starts_with("desenho ")
            || l.starts_with("reabrir ")
            || l.contains("não entrou")
    }) {
        partes.push_str(linha);
        partes.push('\n');
    }
    Some(partes)
}

#[test]
#[ignore]
fn memoria_da_importacao_reais() {
    let rodadas = match interpretar_rodadas(std::env::var("LEITOR_SKP_RODADAS").ok().as_deref()) {
        Ok(rodadas) => rodadas,
        Err(motivo) => panic!("{motivo}"),
    };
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
    let mut relatorio = String::from(
        "# Medida de memória da importação dos arquivos reais (anônimo)\n\nO pico residente é do processo inteiro até ali: em 'salva' e 'reaberta' ele pode ser herdado de etapa anterior.\n\n",
    );
    let mut caidos = Vec::new();
    let mut divergentes = Vec::new();
    let mut nao_entraram = Vec::new();
    let mut reabrir_reprovado = Vec::new();
    let mut pastas_sobradas = Vec::new();
    for (i, caminho) in arquivos.iter().enumerate() {
        let rotulo = format!("real-{}", i + 1);
        let mut saidas = Vec::new();
        let mut caiu = false;
        for _ in 0..rodadas {
            // O pai cria a pasta de cada rodada e a apaga; o filho só a usa.
            let pasta_da_rodada = criar_pasta_da_medida().expect("criar a pasta da medida");
            let saida = saida_do_filho(&executavel, caminho, &rotulo, &pasta_da_rodada);
            if !apagar_com_espera(&pasta_da_rodada) {
                pastas_sobradas.push(rotulo.clone());
            }
            match saida {
                Some(texto) => saidas.push(texto),
                None => {
                    caiu = true;
                    break;
                }
            }
        }
        let partes = if caiu {
            caidos.push(rotulo.clone());
            format!("{rotulo}: o processo caiu (sem memória?)\n")
        } else {
            if !rodadas_iguais(&saidas) {
                divergentes.push(rotulo.clone());
            }
            if saidas.iter().any(|texto| texto.contains("não entrou")) {
                nao_entraram.push(rotulo.clone());
            }
            if saidas.iter().any(|texto| reabrir_reprovado_na_saida(texto)) {
                reabrir_reprovado.push(rotulo.clone());
            }
            agregar_rodadas(&rotulo, &saidas)
        };
        escrever_stderr(&partes);
        relatorio.push_str(&format!("## {rotulo}\n\n{partes}\n"));
        if let Some(destino) = std::env::var_os("LEITOR_SKP_RELATORIO") {
            std::fs::write(&destino, &relatorio).expect("gravar o relatório da medida");
        }
    }
    // Reprova só depois de gravar o relatório: as medidas dos outros arquivos ficam no disco.
    assert!(
        caidos.is_empty(),
        "o processo filho caiu em: {caidos:?} (as medidas dos outros arquivos estão no relatório)"
    );
    assert!(
        nao_entraram.is_empty(),
        "arquivo real que não entrou: {nao_entraram:?} (a causa está no relatório)"
    );
    assert!(
        reabrir_reprovado.is_empty(),
        "reabrir não confere (cenas ou triângulos diferentes, ou avisos) em: {reabrir_reprovado:?}"
    );
    assert!(
        divergentes.is_empty(),
        "as rodadas deram .glb limpo ou laudo diferentes em: {divergentes:?}"
    );
    assert!(
        pastas_sobradas.is_empty(),
        "a pasta da medida não foi apagada em: {pastas_sobradas:?}"
    );
}

#[test]
fn mediana_das_rodadas() {
    assert_eq!(mediana(&[5.0, 1.0, 9.0, 3.0, 7.0]), 5.0);
    assert_eq!(mediana(&[4.0]), 4.0);
    assert_eq!(mediana(&[2.0, 4.0]), 3.0);
}

#[test]
fn maior_das_rodadas_ignora_o_que_nao_se_mediu() {
    assert_eq!(maior([Some(3), None, Some(7), Some(5)]), Some(7));
    assert_eq!(maior([Some(0)]), Some(0));
    assert_eq!(maior([None, None]), None);
}

#[test]
fn rodadas_do_ambiente() {
    assert_eq!(interpretar_rodadas(None), Ok(1));
    assert_eq!(interpretar_rodadas(Some("1")), Ok(1));
    assert_eq!(interpretar_rodadas(Some(" 5 ")), Ok(5));
    assert_eq!(interpretar_rodadas(Some("9")), Ok(9));
    assert!(interpretar_rodadas(Some("0")).is_err());
    assert!(interpretar_rodadas(Some("10")).is_err());
    assert!(interpretar_rodadas(Some("x")).is_err());
}

#[test]
fn agregado_das_rodadas_tem_mediana_e_maximo() {
    let uma = "| real-1 | preparada | 10 | 20 | 30 | 40 | - | - | 1.0 |\n".to_string();
    let duas = "| real-1 | preparada | 12 | 18 | 31 | 35 | - | - | 3.0 |\n".to_string();
    let texto = agregar_rodadas("real-1", &[uma, duas]);
    assert!(
        texto.contains("| real-1 | preparada | 12 | 20 | 31 | 40 | - | - | 2.0 |"),
        "agregado errado:\n{texto}"
    );
    assert!(texto.contains("rodadas: 2"), "faltou a linha rodadas: 2");
}

#[test]
fn duracoes_saem_da_diferenca_entre_marcas() {
    assert_eq!(duracoes(&[1.0, 4.0, 9.0]), vec![1.0, 3.0, 5.0]);
    assert!(duracoes(&[]).is_empty());
}

#[test]
fn tempos_da_compactacao_saem_da_linha() {
    let linha = "compactação real-1: cru 1.000 MB, no pacote hoje 1.100 MB, compactado 0.500 MB (50.0% do cru), gravar 1.2 ms hoje e 3.4 ms compactado, ler 5.6 ms e 7.8 ms, idêntico: sim\n";
    assert_eq!(tempos_da_compactacao(linha), Some([1.2, 3.4, 5.6, 7.8]));
    assert_eq!(tempos_da_compactacao("compactação real-1: sem .glb"), None);
}

#[test]
fn reabrir_confere_cenas_triangulos_e_avisos() {
    let ok =
        "reabrir real-1: cenas 3 antes e 3 depois, triângulos 120 antes e 120 depois, avisos 0";
    assert_eq!(numeros_da_linha_de_reabrir(ok), Some([3, 3, 120, 120, 0]));
    assert!(reabrir_confere(ok));
    assert!(!reabrir_confere(
        "reabrir real-1: cenas 3 antes e 2 depois, triângulos 120 antes e 120 depois, avisos 0"
    ));
    assert!(!reabrir_confere(
        "reabrir real-1: cenas 3 antes e 3 depois, triângulos 120 antes e 119 depois, avisos 0"
    ));
    assert!(!reabrir_confere(
        "reabrir real-1: cenas 3 antes e 3 depois, triângulos 120 antes e 120 depois, avisos 1"
    ));
    assert!(!reabrir_confere("reabrir real-1: sem números"));
}
