//! Relatório em Markdown de todos os arquivos .dwg de uma pasta (sem descer em subpastas).
//!
//! ```text
//! cargo run -p leitor_dwg --release --example relatorio -- <pasta> [--com-nomes] [--ida-e-volta]
//! ```
//!
//! Por arquivo: versão, tamanho, entidades por tipo (modelo, folhas e blocos), quantidade de
//! camadas, blocos e estilos, avisos por gravidade (nunca o texto do aviso), tempo de leitura e
//! pico de memória.
//!
//! - Por padrão a saída é **anonimizada**: "Arquivo 1", "Arquivo 2"...; nenhum nome de arquivo,
//!   de camada, de bloco ou texto do desenho aparece, nem coordenadas ou medidas (as diferenças saem só
//!   com tipo e campo) nem mensagens da `acadrust` (os erros do DXF saem só como categoria fixa). `--com-nomes` mostra os nomes dos
//!   arquivos e os textos dos avisos (que podem conter nomes do desenho): só para quem é dono
//!   dos arquivos.
//! - Se existir um `.dxf` com o mesmo nome na pasta, o desenho lido do DWG é comparado com o do DXF.
//! - `--ida-e-volta`: o desenho lido do DWG é gravado como DXF pela `acadrust`, em memória, lido de
//!   novo pelo `DxfReader` dela e comparado com o original. Isso mede só a **consistência
//!   interna da `acadrust`** (o que ela grava, ela relê igual?). Não compara com nenhum
//!   programa de desenho: um erro que a leitura do DWG e a gravação do DXF tenham em comum passa
//!   despercebido.
//!
//! # Por que há `unsafe` aqui
//!
//! O pico de memória é medido com um alocador global que embrulha o `System` e conta os bytes
//! vivos. Implementar `GlobalAlloc` exige `unsafe impl`. Isso fica **só neste exemplo** (um
//! programa à parte, que não entra no produto): a biblioteca `leitor_dwg` continua com
//! `#![forbid(unsafe_code)]` e não tem alocador próprio. O alocador só delega ao `System` e
//! atualiza contadores atômicos; não mexe nos ponteiros nem no conteúdo.

use std::alloc::{GlobalAlloc, Layout, System};
use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::io::Cursor;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{Duration, Instant};

use acadrust::{CadDocument, DxfReader, DxfWriter};
use leitor_dwg::comparacao::{Comparacao, comparar};
use leitor_dwg::relatorio::{ContagemPorTipo, TipoAviso};
use leitor_dwg::{Opcoes, Relatorio, leituras_em_andamento, ler_arquivo};

/// Alocador que conta os bytes vivos e o maior valor que essa conta atingiu.
struct Contador;

/// Bytes alocados agora (soma das alocações ainda não liberadas).
static ATUAL: AtomicUsize = AtomicUsize::new(0);
/// Maior valor de [`ATUAL`] desde o último [`zerar_pico`].
static PICO: AtomicUsize = AtomicUsize::new(0);

fn somar(bytes: usize) {
    let agora = ATUAL.fetch_add(bytes, Ordering::Relaxed) + bytes;
    PICO.fetch_max(agora, Ordering::Relaxed);
}

fn subtrair(bytes: usize) {
    ATUAL.fetch_sub(bytes, Ordering::Relaxed);
}

// SAFETY: cada método só delega ao `System` com os mesmos argumentos e devolve o ponteiro dele
// sem alterá-lo; as contas ficam em contadores atômicos. Os contratos de `GlobalAlloc`
// (layout, ponteiro vindo do mesmo alocador, realloc) passam intactos para o `System`.
unsafe impl GlobalAlloc for Contador {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        // SAFETY: o chamador cumpre o contrato de `alloc`; repassado ao `System`.
        let ptr = unsafe { System.alloc(layout) };
        if !ptr.is_null() {
            somar(layout.size());
        }
        ptr
    }

    unsafe fn alloc_zeroed(&self, layout: Layout) -> *mut u8 {
        // SAFETY: o chamador cumpre o contrato de `alloc_zeroed`; repassado ao `System`.
        let ptr = unsafe { System.alloc_zeroed(layout) };
        if !ptr.is_null() {
            somar(layout.size());
        }
        ptr
    }

    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        // SAFETY: `ptr` e `layout` vêm de uma alocação nossa, que foi do `System`.
        unsafe { System.dealloc(ptr, layout) };
        subtrair(layout.size());
    }

    unsafe fn realloc(&self, ptr: *mut u8, layout: Layout, novo_tamanho: usize) -> *mut u8 {
        // SAFETY: o chamador cumpre o contrato de `realloc`; repassado ao `System`.
        let novo = unsafe { System.realloc(ptr, layout, novo_tamanho) };
        if !novo.is_null() {
            subtrair(layout.size());
            somar(novo_tamanho);
        }
        novo
    }
}

#[global_allocator]
static ALOCADOR: Contador = Contador;

/// Começa uma medição: o pico passa a valer o que está alocado agora.
fn zerar_pico() {
    PICO.store(ATUAL.load(Ordering::Relaxed), Ordering::Relaxed);
}

/// Maior quantidade de bytes vivos desde [`zerar_pico`].
fn pico() -> u64 {
    PICO.load(Ordering::Relaxed) as u64
}

/// Opções da linha de comando.
struct Argumentos {
    pasta: PathBuf,
    com_nomes: bool,
    ida_e_volta: bool,
}

fn ler_argumentos() -> Result<Argumentos, String> {
    let mut pasta = None;
    let mut com_nomes = false;
    let mut ida_e_volta = false;
    for argumento in std::env::args().skip(1) {
        match argumento.as_str() {
            "--com-nomes" => com_nomes = true,
            "--ida-e-volta" => ida_e_volta = true,
            "-h" | "--help" => return Err(String::new()),
            outro if outro.starts_with("--") => return Err(format!("opção desconhecida: {outro}")),
            outro => {
                if pasta.replace(PathBuf::from(outro)).is_some() {
                    return Err("informe uma só pasta".to_string());
                }
            }
        }
    }
    let pasta = pasta.ok_or_else(|| "faltou a pasta".to_string())?;
    Ok(Argumentos {
        pasta,
        com_nomes,
        ida_e_volta,
    })
}

/// Arquivos com a extensão pedida, só da pasta indicada (sem recursão), em ordem de nome.
fn listar(pasta: &Path, extensao: &str) -> std::io::Result<Vec<PathBuf>> {
    let mut lista: Vec<PathBuf> = std::fs::read_dir(pasta)?
        .filter_map(Result::ok)
        .map(|e| e.path())
        .filter(|p| p.is_file())
        .filter(|p| {
            p.extension()
                .is_some_and(|x| x.eq_ignore_ascii_case(extensao))
        })
        .collect();
    lista.sort();
    Ok(lista)
}

/// O `.dxf` de mesmo nome que o `.dwg`, se existir na pasta (maiúsculas e minúsculas contam
/// igual na extensão).
fn dxf_do_mesmo_nome(dwg: &Path, dxfs: &[PathBuf]) -> Option<PathBuf> {
    dxfs.iter()
        .find(|d| d.file_stem() == dwg.file_stem())
        .cloned()
}

fn mib(bytes: u64) -> String {
    format!("{:.1} MiB", bytes as f64 / (1024.0 * 1024.0))
}

fn tamanho_legivel(bytes: u64) -> String {
    if bytes >= 1024 * 1024 {
        mib(bytes)
    } else {
        format!("{:.1} KiB", bytes as f64 / 1024.0)
    }
}

fn texto_do_panic(carga: &(dyn std::any::Any + Send)) -> String {
    carga
        .downcast_ref::<String>()
        .cloned()
        .or_else(|| carga.downcast_ref::<&str>().map(|s| (*s).to_string()))
        .unwrap_or_else(|| "panic sem texto".to_string())
}

/// Falha ao lidar com um DXF. A `categoria` é um texto fixo, sempre seguro de imprimir. O
/// `detalhe` (mensagem da `acadrust`, texto de panic) pode ecoar linhas do arquivo, ou seja, nomes
/// e textos do desenho: só aparece com `--com-nomes`.
struct ErroDxf {
    categoria: &'static str,
    detalhe: String,
}

impl ErroDxf {
    fn novo(categoria: &'static str, detalhe: impl std::fmt::Display) -> Self {
        Self {
            categoria,
            detalhe: detalhe.to_string(),
        }
    }

    /// Texto para o relatório: no modo anônimo, só a categoria.
    fn texto(&self, anonimo: bool) -> String {
        if anonimo {
            self.categoria.to_string()
        } else {
            format!("{} ({})", self.categoria, self.detalhe)
        }
    }
}

/// Lê um DXF com a `acadrust`, sem deixar um panic derrubar o relatório.
fn ler_dxf(bytes: Vec<u8>) -> Result<CadDocument, ErroDxf> {
    let leitor = DxfReader::from_reader(Cursor::new(bytes))
        .map_err(|e| ErroDxf::novo("o DXF não abriu", e))?;
    match catch_unwind(AssertUnwindSafe(|| leitor.read())) {
        Ok(Ok(documento)) => Ok(documento),
        Ok(Err(e)) => Err(ErroDxf::novo("a leitura do DXF falhou", e)),
        Err(c) => Err(ErroDxf::novo(
            "a leitura do DXF deu panic",
            texto_do_panic(c.as_ref()),
        )),
    }
}

/// Resultado da ida e volta de um arquivo.
struct IdaEVolta {
    /// Comparação do original com o desenho relido, ou o motivo de não ter chegado lá.
    resultado: Result<Comparacao, ErroDxf>,
    tamanho_dxf: usize,
    tempo: Duration,
    pico: u64,
}

/// DWG lido -> DXF gravado pela `acadrust` em memória -> lido com `DxfReader` -> comparado.
/// Roda numa thread com pilha grande (a leitura de DXF e a gravação são recursivas em alguns
/// objetos), com proteção contra panic.
fn ida_e_volta(documento: &CadDocument, anonimo: bool) -> IdaEVolta {
    zerar_pico();
    let inicio = Instant::now();
    let mut tamanho_dxf = 0usize;
    let resultado = std::thread::scope(|escopo| {
        let tarefa = std::thread::Builder::new()
            .stack_size(64 * 1024 * 1024)
            .spawn_scoped(escopo, || {
                catch_unwind(AssertUnwindSafe(|| {
                    let bytes = DxfWriter::new(documento)
                        .write_to_vec()
                        .map_err(|e| ErroDxf::novo("a gravação do DXF falhou", e))?;
                    let tamanho = bytes.len();
                    let lido = ler_dxf(bytes)?;
                    Ok::<_, ErroDxf>((tamanho, comparar(documento, &lido, anonimo, 8)))
                }))
                .unwrap_or_else(|c| {
                    Err(ErroDxf::novo(
                        "a gravação do DXF deu panic",
                        texto_do_panic(c.as_ref()),
                    ))
                })
            });
        match tarefa {
            Ok(t) => t
                .join()
                .unwrap_or_else(|_| Err(ErroDxf::novo("a thread da ida e volta caiu", ""))),
            Err(e) => Err(ErroDxf::novo(
                "não foi possível criar a thread da ida e volta",
                e,
            )),
        }
    });
    let resultado = resultado.map(|(tamanho, comparacao)| {
        tamanho_dxf = tamanho;
        comparacao
    });
    IdaEVolta {
        resultado,
        tamanho_dxf,
        tempo: inicio.elapsed(),
        pico: pico(),
    }
}

/// Espera as threads de leitura soltas (de um `TempoEsgotado` anterior) terminarem, por até 5
/// minutos. Devolve quanto esperou, ou `None` se não havia nada para esperar.
fn aguardar_leituras_soltas() -> Option<Duration> {
    if leituras_em_andamento() == 0 {
        return None;
    }
    let inicio = Instant::now();
    while leituras_em_andamento() > 0 && inicio.elapsed() < Duration::from_secs(300) {
        std::thread::sleep(Duration::from_millis(20));
    }
    Some(inicio.elapsed())
}

/// Tudo o que o relatório guarda de um arquivo para o resumo final.
#[derive(Default)]
struct Totais {
    abriram: usize,
    nao_abriram: usize,
    tempo_maximo: Duration,
    memoria_maxima: u64,
    memoria_maxima_arquivo: usize,
    tempo_maximo_arquivo: usize,
    ida_volta_iguais: usize,
    ida_volta_diferentes: usize,
    ida_volta_falhas: usize,
    dwg_dxf_iguais: usize,
    dwg_dxf_diferentes: usize,
    dwg_dxf_falhas: usize,
}

fn tabela_de_entidades(saida: &mut String, r: &Relatorio) {
    let grupos: [(&str, &ContagemPorTipo); 3] = [
        ("modelo", &r.entidades_modelo),
        ("folhas", &r.entidades_folhas),
        ("blocos", &r.entidades_blocos),
    ];
    let mut tipos: BTreeMap<&str, [usize; 3]> = BTreeMap::new();
    for (coluna, (_, contagem)) in grupos.iter().enumerate() {
        for (tipo, quantidade) in *contagem {
            tipos.entry(tipo.as_str()).or_default()[coluna] += quantidade;
        }
    }
    let soma = |c: &ContagemPorTipo| c.values().sum::<usize>();
    let _ = writeln!(
        saida,
        "- Entidades: **{}** no total (modelo {}, folhas {}, blocos {}, sem dono {})",
        r.total_entidades(),
        soma(&r.entidades_modelo),
        soma(&r.entidades_folhas),
        soma(&r.entidades_blocos),
        r.entidades_sem_dono
    );
    if tipos.is_empty() {
        return;
    }
    let _ = writeln!(
        saida,
        "\n  | Tipo | Modelo | Folhas | Blocos |\n  |---|---:|---:|---:|"
    );
    for (tipo, [m, f, b]) in tipos {
        let _ = writeln!(saida, "  | {tipo} | {m} | {f} | {b} |");
    }
    saida.push('\n');
}

fn avisos(saida: &mut String, r: &Relatorio, com_nomes: bool) {
    let por_tipo = r.avisos_por_tipo();
    let texto: Vec<String> = [
        TipoAviso::Erro,
        TipoAviso::Aviso,
        TipoAviso::NaoImplementado,
        TipoAviso::NaoSuportado,
    ]
    .iter()
    .map(|t| format!("{} {}", por_tipo.get(t).copied().unwrap_or(0), t.nome()))
    .collect();
    let _ = writeln!(
        saida,
        "- Avisos da biblioteca: {} ({}); não guardados pela biblioteca: {}",
        r.avisos.len(),
        texto.join(", "),
        r.avisos_omitidos
    );
    if !r.diagnosticos.is_empty() {
        let codigos: Vec<String> = r
            .diagnosticos
            .iter()
            .map(|(codigo, n)| format!("`{codigo}` x{n}"))
            .collect();
        let _ = writeln!(saida, "- Diagnósticos por código: {}", codigos.join(", "));
    }
    let _ = writeln!(
        saida,
        "- Registros: {} no arquivo, {} decodificados, {} pulados, {} erros recuperados; dados utilizáveis: {}",
        r.registros_origem,
        r.registros_decodificados,
        r.registros_pulados,
        r.erros_recuperados,
        if r.dados_utilizaveis { "sim" } else { "não" }
    );
    if com_nomes {
        for aviso in r.avisos.iter().take(10) {
            let _ = writeln!(saida, "  - ({}) {}", aviso.tipo.nome(), aviso.mensagem);
        }
    }
}

fn comparacao_em_texto(saida: &mut String, c: &Comparacao) {
    let _ = writeln!(
        saida,
        "{} entidades comparadas, {} iguais, {} diferenças",
        c.total_comparado, c.iguais, c.total_diferencas
    );
    for d in &c.diferencas {
        let _ = writeln!(saida, "  - {d}");
    }
}

fn main() {
    let argumentos = match ler_argumentos() {
        Ok(a) => a,
        Err(motivo) => {
            if !motivo.is_empty() {
                eprintln!("erro: {motivo}");
            }
            eprintln!(
                "uso: cargo run -p leitor_dwg --release --example relatorio -- <pasta> [--com-nomes] [--ida-e-volta]"
            );
            std::process::exit(2);
        }
    };
    let anonimo = !argumentos.com_nomes;
    let dwgs = match listar(&argumentos.pasta, "dwg") {
        Ok(l) => l,
        Err(e) => {
            eprintln!("erro: não consegui listar a pasta ({:?})", e.kind());
            std::process::exit(1);
        }
    };
    let dxfs = listar(&argumentos.pasta, "dxf").unwrap_or_default();

    let opcoes = Opcoes::default();
    let mut saida = String::new();
    let _ = writeln!(saida, "# Relatório de leitura de arquivos .dwg\n");
    let _ = writeln!(
        saida,
        "- Pasta: {}",
        if anonimo {
            "(omitida)".to_string()
        } else {
            argumentos.pasta.display().to_string()
        }
    );
    let _ = writeln!(
        saida,
        "- Arquivos .dwg encontrados: {}; arquivos .dxf na pasta: {}",
        dwgs.len(),
        dxfs.len()
    );
    let _ = writeln!(
        saida,
        "- Compilação: {}",
        if cfg!(debug_assertions) {
            "debug (os tempos não valem; use --release)"
        } else {
            "release"
        }
    );
    let _ = writeln!(
        saida,
        "- Limites: arquivo {}, descomprimido {}, {} s por arquivo, {} entidades; modo tolerante {}",
        mib(opcoes.tamanho_maximo_arquivo),
        mib(opcoes.total_descomprimido_maximo),
        opcoes.tempo_maximo.as_secs(),
        opcoes.entidades_maximas,
        if opcoes.tolerante {
            "ligado"
        } else {
            "desligado"
        }
    );
    let _ = writeln!(
        saida,
        "- Nomes: {}",
        if anonimo {
            "anonimizado (sem nomes de arquivo, camada, bloco ou texto do desenho)"
        } else {
            "COM nomes de arquivo e texto dos avisos: não divulgue este relatório"
        }
    );
    let _ = writeln!(
        saida,
        "- Memória: pico de bytes alocados (alocador contador) desde antes de ler o arquivo, incluindo os bytes do arquivo e o desenho lido; zerado antes de cada arquivo"
    );
    if argumentos.ida_e_volta {
        let _ = writeln!(
            saida,
            "- Ida e volta: DWG lido -> gravado como DXF pela `acadrust` em memória -> lido com o `DxfReader` dela -> comparado com o original. **Mede só a consistência interna da `acadrust`** (o que ela grava, ela relê igual?); não prova que o desenho está igual ao do programa que o criou"
        );
    }
    saida.push('\n');

    let mut totais = Totais::default();
    for (i, caminho) in dwgs.iter().enumerate() {
        let n = i + 1;
        let titulo = if anonimo {
            format!("Arquivo {n}")
        } else {
            let nome = caminho
                .file_name()
                .map(|s| s.to_string_lossy().into_owned())
                .unwrap_or_default();
            format!("Arquivo {n}: {nome}")
        };
        let _ = writeln!(saida, "## {titulo}\n");

        // Uma leitura anterior abandonada por tempo esgotado ainda pode estar viva (e gastando memória, que
        // entraria no pico deste arquivo, além de ser recusada com `Ocupado`): espera ela terminar.
        match aguardar_leituras_soltas() {
            Some(espera) if espera > Duration::from_millis(500) => {
                let _ = writeln!(
                    saida,
                    "- Aguardei {:.1} s a thread solta da leitura anterior terminar antes de ler este arquivo\n",
                    espera.as_secs_f64()
                );
            }
            _ => {}
        }
        zerar_pico();
        let inicio = Instant::now();
        let resultado = ler_arquivo(caminho, &opcoes);
        let tempo_total = inicio.elapsed();
        let pico_leitura = pico();

        let leitura = match resultado {
            Ok(l) => l,
            Err(erro) => {
                totais.nao_abriram += 1;
                let _ = writeln!(saida, "- Resultado: **não abriu**: {erro}");
                if !anonimo && let Some(detalhe) = erro.detalhe_tecnico() {
                    let _ = writeln!(saida, "- Detalhe técnico: {detalhe}");
                }
                let _ = writeln!(
                    saida,
                    "- Tempo até o erro: {:.2} s; pico de memória: {}\n",
                    tempo_total.as_secs_f64(),
                    mib(pico_leitura)
                );
                continue;
            }
        };
        totais.abriram += 1;
        let mut relatorio = leitura.relatorio.clone();
        relatorio.pico_memoria = Some(pico_leitura);
        if tempo_total > totais.tempo_maximo {
            totais.tempo_maximo = tempo_total;
            totais.tempo_maximo_arquivo = n;
        }
        if pico_leitura > totais.memoria_maxima {
            totais.memoria_maxima = pico_leitura;
            totais.memoria_maxima_arquivo = n;
        }

        let _ = writeln!(saida, "- Resultado: **abriu**");
        let _ = writeln!(
            saida,
            "- Versão: {} ({}); tamanho: {} ({} bytes)",
            relatorio.versao_codigo,
            relatorio.versao_nome,
            tamanho_legivel(relatorio.tamanho_arquivo),
            relatorio.tamanho_arquivo
        );
        let _ = writeln!(
            saida,
            "- Tempo: {:.3} s no total (disco {:.3} s, interpretação e contagem {:.3} s)",
            tempo_total.as_secs_f64(),
            relatorio.tempo_disco.map_or(0.0, |t| t.as_secs_f64()),
            relatorio.tempo_leitura.as_secs_f64()
        );
        let _ = writeln!(
            saida,
            "- Pico de memória: **{}** ({} bytes)",
            mib(pico_leitura),
            pico_leitura
        );
        tabela_de_entidades(&mut saida, &relatorio);
        let _ = writeln!(
            saida,
            "- Camadas: {}; blocos: {}; folhas: {}; estilos de texto: {}; estilos de cota: {}; tipos de linha: {}",
            relatorio.camadas,
            relatorio.blocos,
            relatorio.folhas,
            relatorio.estilos_texto,
            relatorio.estilos_cota,
            relatorio.tipos_linha
        );
        avisos(&mut saida, &relatorio, !anonimo);

        // DWG x DXF do mesmo nome.
        if let Some(dxf) = dxf_do_mesmo_nome(caminho, &dxfs) {
            let comparado = std::fs::read(&dxf)
                .map_err(|e| ErroDxf::novo("não li o DXF", format!("{:?}", e.kind())))
                .and_then(ler_dxf)
                .map(|doc| comparar(&leitura.documento, &doc, anonimo, 8));
            match comparado {
                Ok(c) => {
                    if c.sao_iguais() {
                        totais.dwg_dxf_iguais += 1;
                    } else {
                        totais.dwg_dxf_diferentes += 1;
                    }
                    let _ = write!(saida, "- DWG x DXF do mesmo nome: ");
                    comparacao_em_texto(&mut saida, &c);
                }
                Err(motivo) => {
                    totais.dwg_dxf_falhas += 1;
                    let _ = writeln!(
                        saida,
                        "- DWG x DXF do mesmo nome: **falhou**: {}",
                        motivo.texto(anonimo)
                    );
                }
            }
        }

        if argumentos.ida_e_volta {
            let ida = ida_e_volta(&leitura.documento, anonimo);
            match &ida.resultado {
                Ok(c) => {
                    if c.sao_iguais() {
                        totais.ida_volta_iguais += 1;
                    } else {
                        totais.ida_volta_diferentes += 1;
                    }
                    let _ = write!(
                        saida,
                        "- Ida e volta (DWG -> DXF {} -> leitura -> comparação; {:.2} s; pico {}): ",
                        tamanho_legivel(ida.tamanho_dxf as u64),
                        ida.tempo.as_secs_f64(),
                        mib(ida.pico)
                    );
                    comparacao_em_texto(&mut saida, c);
                }
                Err(motivo) => {
                    totais.ida_volta_falhas += 1;
                    let _ = writeln!(
                        saida,
                        "- Ida e volta: **falhou**: {} ({:.2} s)",
                        motivo.texto(anonimo),
                        ida.tempo.as_secs_f64()
                    );
                }
            }
        }
        saida.push('\n');
        // O desenho deste arquivo some aqui, antes do próximo (o pico do próximo parte do que sobrou).
        drop(leitura);
    }

    let _ = writeln!(saida, "## Resumo\n");
    let _ = writeln!(
        saida,
        "- Abriram: **{} de {}** (não abriram: {})",
        totais.abriram,
        dwgs.len(),
        totais.nao_abriram
    );
    if totais.abriram > 0 {
        let _ = writeln!(
            saida,
            "- Maior tempo de leitura: **{:.3} s** (arquivo {})",
            totais.tempo_maximo.as_secs_f64(),
            totais.tempo_maximo_arquivo
        );
        let _ = writeln!(
            saida,
            "- Maior pico de memória: **{}** (arquivo {})",
            mib(totais.memoria_maxima),
            totais.memoria_maxima_arquivo
        );
    }
    if argumentos.ida_e_volta {
        let _ = writeln!(
            saida,
            "- Ida e volta: {} sem diferença, {} com diferenças, {} falharam",
            totais.ida_volta_iguais, totais.ida_volta_diferentes, totais.ida_volta_falhas
        );
    }
    if totais.dwg_dxf_iguais + totais.dwg_dxf_diferentes + totais.dwg_dxf_falhas > 0 {
        let _ = writeln!(
            saida,
            "- DWG x DXF do mesmo nome: {} sem diferença, {} com diferenças, {} falharam",
            totais.dwg_dxf_iguais, totais.dwg_dxf_diferentes, totais.dwg_dxf_falhas
        );
    }
    print!("{saida}");
}
