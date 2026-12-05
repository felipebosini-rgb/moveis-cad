//! Capacidade do histórico com desenho grande (etapa 4A): o custo de **mover 1 linha** num desenho
//! de 100 mil linhas, pelo `Projeto::transacao` e pelo `Historico`.
//!
//! São medidas, não regressão de CI: os testes pesados são `#[ignore]` e rodam à mão, em release,
//! com `cargo test -p cad2d --release --test historico_capacidade -- --ignored --nocapture
//! --test-threads=1`. Os números (antes e depois do registro por diferença) estão em
//! `docs/cad2d-rastreio.md`, "Etapa 4A".
//!
//! O teste leve (`registro_de_mover_uma_linha_e_pequeno`, 2 mil linhas) roda no CI e garante que
//! o registro de mover 1 linha **não cresce com o tamanho do desenho**.
//!
//! A memória é a de um alocador que conta os bytes vivos (`ContaBytes`): é o que o passo do
//! histórico segura de verdade, sem depender do `VmHWM` do processo.

mod comum;

use std::alloc::{GlobalAlloc, Layout, System};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Instant;

use cad2d::GanchosCotas;
use cad2d::documento::{Documento2D, Entidade2D, Forma2D, Id, Linha, Vetor3D};
use cad2d::edicao::{TipoAlca, alcas_da_selecao, editar_desenho, mover_alca};
use cad2d::selecao::Selecao;
use comum::edicao::projeto_com;
use modelo::{Desenho2D, Historico, Ponto2D, Projeto, Registro};

/// Alocador que soma os bytes vivos (e guarda o pico desde o último `zerar_pico`).
struct ContaBytes;

static VIVOS: AtomicUsize = AtomicUsize::new(0);
static PICO: AtomicUsize = AtomicUsize::new(0);

// SAFETY: só repassa ao alocador do sistema e conta; não muda o contrato do `GlobalAlloc`.
unsafe impl GlobalAlloc for ContaBytes {
    unsafe fn alloc(&self, l: Layout) -> *mut u8 {
        // SAFETY: mesmo contrato do `System`.
        let p = unsafe { System.alloc(l) };
        if !p.is_null() {
            let v = VIVOS.fetch_add(l.size(), Ordering::Relaxed) + l.size();
            PICO.fetch_max(v, Ordering::Relaxed);
        }
        p
    }
    unsafe fn dealloc(&self, p: *mut u8, l: Layout) {
        VIVOS.fetch_sub(l.size(), Ordering::Relaxed);
        // SAFETY: `p` veio de `alloc` com este `l`.
        unsafe { System.dealloc(p, l) }
    }
    unsafe fn realloc(&self, p: *mut u8, l: Layout, novo: usize) -> *mut u8 {
        // SAFETY: mesmo contrato do `System`.
        let q = unsafe { System.realloc(p, l, novo) };
        if !q.is_null() {
            if novo >= l.size() {
                let v = VIVOS.fetch_add(novo - l.size(), Ordering::Relaxed) + (novo - l.size());
                PICO.fetch_max(v, Ordering::Relaxed);
            } else {
                VIVOS.fetch_sub(l.size() - novo, Ordering::Relaxed);
            }
        }
        q
    }
}

#[global_allocator]
static ALOCADOR: ContaBytes = ContaBytes;

fn vivos() -> usize {
    VIVOS.load(Ordering::Relaxed)
}

fn zerar_pico() {
    PICO.store(vivos(), Ordering::Relaxed);
}

fn pico_acima_de(base: usize) -> usize {
    PICO.load(Ordering::Relaxed).saturating_sub(base)
}

fn mb(bytes: usize) -> f64 {
    bytes as f64 / (1024.0 * 1024.0)
}

fn ms(t: Instant) -> f64 {
    t.elapsed().as_secs_f64() * 1000.0
}

/// A melhor de `n` execuções, em ms (o ruído só aumenta o tempo).
fn melhor_de(n: usize, mut f: impl FnMut()) -> f64 {
    let mut melhor = f64::MAX;
    for _ in 0..n {
        let t = Instant::now();
        f();
        melhor = melhor.min(ms(t));
    }
    melhor
}

/// `n` linhas simples numa grade, sem cotas.
fn documento_de_linhas(n: usize) -> Documento2D {
    let mut d = Documento2D::novo();
    d.modelo.reserve(n);
    for i in 0..n {
        let x = (i % 1000) as f64 * 10.0;
        let y = (i / 1000) as f64 * 10.0;
        d.modelo.push(Entidade2D::nova(Forma2D::Linha(Linha {
            inicio: Vetor3D::novo(x, y, 0.0),
            fim: Vetor3D::novo(x + 5.0, y + 5.0, 0.0),
        })));
    }
    d
}

/// Move a linha `k` à mão (sem índice, sem alças): isola o custo da transação.
fn deslocar_linha(d: &mut Documento2D, k: usize, dx: f64) {
    if let Forma2D::Linha(l) = &mut d.modelo[k].forma {
        l.inicio.x += dx;
        l.fim.x += dx;
    }
}

fn nome_do_projeto(projeto: &mut Projeto, nome: &str) -> Registro {
    let (_, r) = projeto
        .transacao("renomear", |tx| {
            tx.alterar_meta(|m| m.nome = nome.to_owned());
            Ok(())
        })
        .expect("renomear");
    r
}

/// Uma transação que move a linha `k` à mão; devolve o registro.
fn mover_a_mao(projeto: &mut Projeto, desenho: Id<Desenho2D>, k: usize, dx: f64) -> Registro {
    let (_, r) = projeto
        .transacao("mover linha", |tx| {
            tx.alterar(desenho, |d: &mut Desenho2D| {
                deslocar_linha(&mut d.documento, k, dx)
            })
        })
        .expect("mover");
    r
}

/// O registro de mover 1 linha não pode crescer com o desenho: 2 mil e 20 mil linhas dão
/// registros do mesmo tamanho (poucos KB), e o passo do histórico também.
#[test]
fn registro_de_mover_uma_linha_e_pequeno() {
    let mut tamanhos = Vec::new();
    for n in [2_000, 20_000] {
        let (mut projeto, desenho) = projeto_com(documento_de_linhas(n));
        let r = mover_a_mao(&mut projeto, desenho, n / 2, 3.0);
        let bytes = serde_json::to_vec(&r).expect("json").len();
        assert!(
            bytes < 8 * 1024,
            "{n} linhas: o registro de mover 1 linha tem {bytes} bytes"
        );
        tamanhos.push(bytes);
    }
    // (só os dígitos dos tamanhos das listas mudam)
    assert!(
        tamanhos[0].abs_diff(tamanhos[1]) <= 8,
        "o registro não pode crescer com o desenho: {tamanhos:?}"
    );
}

/// As medidas da etapa 4A. Rode em release: `--release --ignored --nocapture --test-threads=1`.
#[test]
#[ignore = "medida de desempenho com 100 mil linhas: rode em release, à mão"]
fn medidas_com_100_mil_linhas() {
    medir(100_000);
}

#[test]
#[ignore = "medida de desempenho com 10 mil linhas: rode em release, à mão"]
fn medidas_com_10_mil_linhas() {
    medir(10_000);
}

fn medir(n: usize) {
    println!("=== {n} linhas ===");
    let doc = documento_de_linhas(n);
    let t = Instant::now();
    let (mut projeto, desenho) = projeto_com(doc);
    println!("inserir o desenho (valida o projeto): {:.1} ms", ms(t));

    // Transação que não toca no desenho.
    let mut i = 0;
    let t_fora = melhor_de(5, || {
        i += 1;
        nome_do_projeto(&mut projeto, &format!("p{i}"));
    });
    println!("transação que não toca no desenho: {t_fora:.1} ms");

    // Transação que toca no desenho sem mudar nada (o `alterar` e a validação).
    let t_nada = melhor_de(5, || {
        projeto
            .transacao("nada", |tx| tx.alterar(desenho, |_: &mut Desenho2D| ()))
            .expect("nada");
    });
    println!("transação que toca no desenho e não muda nada: {t_nada:.1} ms");

    // As duas partes que sobram na transação de um desenho: copiar o "antes" e comparar.
    {
        let atual = projeto.obter(desenho).expect("desenho").clone();
        let t_clone = melhor_de(3, || {
            std::hint::black_box(projeto.obter(desenho).expect("desenho").clone());
        });
        let outra = atual.clone();
        let t_comparar = melhor_de(3, || {
            std::hint::black_box(modelo::AlteracaoDesenho::calcular(desenho, &atual, &outra));
        });
        println!(
            "copiar o desenho (o \"antes\"): {t_clone:.1} ms; comparar com a cópia: {t_comparar:.1} ms"
        );
    }

    // Mover 1 linha à mão: registro, bytes e memória.
    let k = n / 2;
    let base = vivos();
    zerar_pico();
    let t = Instant::now();
    let registro = mover_a_mao(&mut projeto, desenho, k, 3.0);
    let t_mover = ms(t);
    let retido = vivos().saturating_sub(base);
    let pico = pico_acima_de(base);
    let bytes_json = serde_json::to_vec(&registro).expect("json").len();
    let bytes_pretty = serde_json::to_vec_pretty(&registro).expect("json").len();
    println!(
        "mover 1 linha à mão (transação): {t_mover:.1} ms; registro em memória: {:.3} MB \
         ({retido} bytes); pico da transação: {:.1} MB; JSON compacto: {bytes_json} bytes; \
         JSON pretty: {bytes_pretty} bytes",
        mb(retido),
        mb(pico),
    );
    let mut historico = Historico::novo(200);
    historico.registrar(registro);

    // Mover 1 linha pelas alças do programa, com o histórico (`editar_desenho`).
    let alvo = projeto.obter(desenho).expect("desenho").documento.modelo[k + 1].id;
    let mut selecao = Selecao::nova();
    selecao.somar(alvo);
    let ganchos = GanchosCotas::default();
    let mut vezes = 0.0;
    let t_alca = melhor_de(3, || {
        vezes += 1.0;
        editar_desenho(&mut projeto, &mut historico, desenho, "Mover alça", |d| {
            let alcas = alcas_da_selecao(d, &selecao);
            let n_alca = alcas
                .iter()
                .position(|a| a.alca.tipo == TipoAlca::Ponta && a.alca.indice == 0)
                .expect("a linha tem a alça da ponta 0");
            mover_alca(
                d,
                &selecao,
                n_alca,
                Ponto2D::novo(-50.0 - vezes, -50.0),
                &ganchos,
            )
        })
        .expect("editar")
        .mudou
        .then_some(())
        .expect("mudou");
    });
    println!("mover 1 linha pelas alças (editar_desenho): {t_alca:.1} ms");

    // Desfazer e refazer (um passo cada, depois de gravar de novo).
    let t_desfazer = melhor_de(1, || {
        historico.desfazer(&mut projeto).expect("desfazer");
    });
    let t_refazer = melhor_de(1, || {
        historico.refazer(&mut projeto).expect("refazer");
    });
    println!("desfazer: {t_desfazer:.1} ms; refazer: {t_refazer:.1} ms");

    // Memória do histórico com 20 passos de mover 1 linha.
    let mut historico = Historico::novo(200);
    let base = vivos();
    for j in 0..20 {
        let r = mover_a_mao(&mut projeto, desenho, k + 10 + j, 1.0);
        historico.registrar(r);
    }
    let por_passo = vivos().saturating_sub(base) / 20;
    println!(
        "memória por passo no histórico (média de 20): {:.3} MB ({por_passo} bytes)",
        mb(por_passo)
    );
    // Apagar 1 linha do meio da lista (a lista inteira anda uma posição) e desfazer e refazer.
    {
        let mut historico = Historico::novo(200);
        let t = Instant::now();
        let (_, r) = projeto
            .transacao("apagar linha", |tx| {
                tx.alterar(desenho, |d: &mut Desenho2D| {
                    d.documento.modelo.remove(k + 200);
                })
            })
            .expect("apagar");
        let t_apagar = ms(t);
        let bytes = serde_json::to_vec(&r).expect("json").len();
        historico.registrar(r);
        let t = Instant::now();
        historico.desfazer(&mut projeto).expect("desfazer");
        let t_desfazer = ms(t);
        let t = Instant::now();
        historico.refazer(&mut projeto).expect("refazer");
        let t_refazer = ms(t);
        println!(
            "apagar 1 linha do meio: transação {t_apagar:.1} ms (registro {bytes} bytes); \
             desfazer {t_desfazer:.1} ms; refazer {t_refazer:.1} ms"
        );
        historico.desfazer(&mut projeto).expect("voltar");
    }

    // Um arrasto: 30 movimentos da mesma linha fundidos num passo só (o custo da fusão).
    let mut historico = Historico::novo(200);
    historico.iniciar_grupo("Arrasto");
    let mut t_fundir = 0.0_f64;
    for j in 0..30 {
        let r = mover_a_mao(&mut projeto, desenho, k + 100, 1.0 + j as f64);
        let t = Instant::now();
        historico.registrar_no_grupo(r).expect("fundir");
        t_fundir = t_fundir.max(ms(t));
    }
    historico.encerrar_grupo();
    println!(
        "arrasto de 30 movimentos: {} passo; a fusão mais lenta: {t_fundir:.3} ms",
        historico.passos_desfazer()
    );
    historico
        .desfazer(&mut projeto)
        .expect("desfazer o arrasto");

    // Desfazer tudo: volta ao estado antes dos 20 passos.
    let t = Instant::now();
    while historico.pode_desfazer() {
        historico.desfazer(&mut projeto).expect("desfazer");
    }
    println!("desfazer os 20 passos: {:.1} ms", ms(t));
}

/// Etapa 5A (M6): a estimativa de bytes do registro contra o que o alocador conta de verdade, e o
/// limite em bytes agindo no pior caso do desenho ("selecionar tudo + enviar para trás": toda a
/// lista vira removido + inserido). Rode em release:
/// `cargo test -p cad2d --release --test historico_capacidade -- --ignored --nocapture
/// --test-threads=1 limite_em_bytes`.
#[test]
#[ignore = "medida de memória com 100 mil linhas: rode em release, à mão"]
fn limite_em_bytes_contra_o_alocador() {
    for n in [10_000usize, 100_000] {
        println!("=== {n} linhas ===");
        let (mut projeto, desenho) = projeto_com(documento_de_linhas(n));

        // 1. Mover 1 linha: o registro é pequeno.
        let base = vivos();
        let r = mover_a_mao(&mut projeto, desenho, n / 2, 3.0);
        let real = vivos().saturating_sub(base);
        println!(
            "mover 1 linha: estimado {} bytes; alocador {real} bytes",
            r.bytes_estimados()
        );

        // 2. Enviar tudo para trás (inverte a ordem da lista): removidos + inseridos de tudo.
        let base = vivos();
        let (_, r) = projeto
            .transacao("enviar para trás", |tx| {
                tx.alterar(desenho, |d: &mut Desenho2D| d.documento.modelo.reverse())
            })
            .expect("reordenar");
        let real = vivos().saturating_sub(base);
        let estimado = r.bytes_estimados();
        println!(
            "inverter a ordem de {n} entidades: estimado {:.1} MB; alocador {:.1} MB (razão {:.2})",
            mb(estimado),
            mb(real),
            estimado as f64 / real.max(1) as f64
        );

        // 3. O limite em bytes: com o padrão (256 MiB) cabem poucos passos assim.
        let mut historico = Historico::default();
        let mut projeto2 = projeto.clone();
        for j in 0..6 {
            let (_, r) = projeto2
                .transacao("enviar para trás", |tx| {
                    tx.alterar(desenho, |d: &mut Desenho2D| d.documento.modelo.reverse())
                })
                .expect("reordenar");
            historico.registrar(r);
            println!(
                "  passo {}: {} passos guardados, {:.1} MB estimados, {} descartados por memória",
                j + 1,
                historico.passos_desfazer(),
                mb(historico.bytes_desfazer()),
                historico.passos_descartados_por_memoria()
            );
        }
    }
}
