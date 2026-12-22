//! Medição do modelo livre como geometria no projeto (etapa 1B). Não é teste de comportamento: roda só com
//! `cargo test --release -p modelo_livre --test medicao -- --ignored --nocapture` e imprime uma tabela.
//! Mede, para cerca de 5 mil e cerca de 200 mil entidades: o tempo da transação, os bytes do registro
//! (`Registro::bytes_estimados`) para puxar uma face e para mover o objeto por fora, o salvar e o abrir (com o
//! tamanho do `.axarq`), e quantos passos cabem em 256 MiB de histórico (pela conta do primeiro passo).
//!
//! A memória real vem de um alocador contador (este binário de teste): bytes vivos da geometria e pico de
//! bytes vivos durante a transação de puxar, para comparar com a estimativa (`bytes_estimados`).

use std::alloc::{GlobalAlloc, Layout, System};
use std::io::Cursor;
use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};
use std::time::Instant;

use arquivo::{Conteiner, ConteinerZip, DataHora, Limites, Manifesto, NOME_FORMATO, Pacote};
use glam::DVec3;
use modelo::{
    Ambiente, GeometriaLivre, Historico, Id, ObjetoLivre, Projeto, Transformacao, Uuid,
    VERSAO_FORMATO,
};
use modelo_livre::{ModeloLivre, contar_entidades, de_geometria, para_geometria};
use sketchcraft::csg;

const MIB: f64 = 1024.0 * 1024.0;

/// Alocador que conta os bytes vivos e o pico, só para a medição.
struct Contador;

static VIVO: AtomicUsize = AtomicUsize::new(0);
static PICO: AtomicUsize = AtomicUsize::new(0);

fn subir(n: usize) {
    let vivo = VIVO.fetch_add(n, Relaxed) + n;
    PICO.fetch_max(vivo, Relaxed);
}

// SAFETY: repassa tudo ao alocador do sistema; só soma os tamanhos.
unsafe impl GlobalAlloc for Contador {
    unsafe fn alloc(&self, l: Layout) -> *mut u8 {
        let p = unsafe { System.alloc(l) };
        if !p.is_null() {
            subir(l.size());
        }
        p
    }
    unsafe fn dealloc(&self, p: *mut u8, l: Layout) {
        unsafe { System.dealloc(p, l) };
        VIVO.fetch_sub(l.size(), Relaxed);
    }
    unsafe fn realloc(&self, p: *mut u8, l: Layout, novo: usize) -> *mut u8 {
        let q = unsafe { System.realloc(p, l, novo) };
        if !q.is_null() {
            if novo >= l.size() {
                subir(novo - l.size());
            } else {
                VIVO.fetch_sub(l.size() - novo, Relaxed);
            }
        }
        q
    }
}

#[global_allocator]
static GLOBAL: Contador = Contador;

/// Bytes vivos agora.
fn vivos() -> usize {
    VIVO.load(Relaxed)
}

/// Zera o pico para o nível atual e devolve esse nível.
fn zerar_pico() -> usize {
    let agora = vivos();
    PICO.store(agora, Relaxed);
    agora
}

fn caixa(x: f64, y: f64) -> Vec<csg::Poly> {
    let base = [
        DVec3::new(x, y, 0.0),
        DVec3::new(x + 0.6, y, 0.0),
        DVec3::new(x + 0.6, y + 0.4, 0.0),
        DVec3::new(x, y + 0.4, 0.0),
    ];
    csg::prism(&base, DVec3::new(0.0, 0.0, 0.72), None)
}

/// Um modelo com caixas em grade até chegar perto de `alvo` entidades (uma caixa tem 26).
fn construir(alvo: usize) -> ModeloLivre {
    let caixas = alvo / 26;
    let lado = (caixas as f64).sqrt().ceil() as usize;
    let mut polys = Vec::new();
    for i in 0..caixas {
        polys.extend(caixa((i % lado) as f64, (i / lado) as f64));
    }
    let mut m = ModeloLivre::novo();
    m.operar(None, |m| csg::to_group(m, &polys, "massa"))
        .expect("a grade de caixas entra");
    m
}

fn projeto_com(geometria: GeometriaLivre) -> (Projeto, Id<ObjetoLivre>, modelo::Registro) {
    let mut projeto = Projeto::novo("medicao");
    let (ambiente, _) = projeto
        .transacao("ambiente", |tx| {
            Ok(tx.inserir(Ambiente {
                codigo: 0,
                nome: "Sala".into(),
                pe_direito: 2600.0,
                ordem: 1,
                nivel: None,
                etiquetas: vec![],
            }))
        })
        .unwrap();
    let (id, registro) = projeto
        .transacao("modelo livre", |tx| {
            Ok(tx.inserir(ObjetoLivre {
                ambiente,
                nome: "Massa".into(),
                posicao: Transformacao::default(),
                geometria: geometria.clone(),
                etiquetas: Vec::new(),
            }))
        })
        .unwrap();
    (projeto, id, registro)
}

fn medir(alvo: usize) {
    let t = Instant::now();
    let mut m = construir(alvo);
    let construcao = t.elapsed().as_secs_f64();
    let entidades = contar_entidades(m.modelo());

    let antes_geometria = vivos();
    let geo = para_geometria(&m).unwrap();
    let memoria_geometria_real = vivos().saturating_sub(antes_geometria);
    let bytes_json = geo.bytes_json();
    let antes_projeto = vivos();
    let (mut projeto, id, registro_inserir) = projeto_com(geo.clone());
    let memoria_projeto_real = vivos().saturating_sub(antes_projeto);
    let memoria_geometria = registro_inserir.bytes_estimados();
    let mut historico = Historico::novo(100);

    // Puxar uma face de cima: o núcleo faz a operação; depois a transação com a geometria nova.
    let topo = m
        .modelo()
        .faces
        .iter()
        .find(|(_, f)| f.outer.iter().all(|v| m.modelo().vertices[v].p.z > 0.7))
        .map(|(id, _)| *id)
        .expect("uma face de cima");
    let t = Instant::now();
    m.operar_mantendo_solido(None, |m| m.pushpull(topo, 0.2))
        .expect("puxar");
    let nucleo = t.elapsed().as_secs_f64();
    let t = Instant::now();
    let nova = para_geometria(&m).unwrap();
    let para_geometria_puxar = t.elapsed().as_secs_f64();
    let t = Instant::now();
    let base_pico = zerar_pico();
    let (_, registro_puxar) = projeto
        .transacao("puxar", |tx| tx.alterar(id, |o| o.geometria = nova.clone()))
        .expect("a transação de puxar passa");
    let pico_puxar = PICO.load(Relaxed).saturating_sub(base_pico);
    let transacao_puxar = t.elapsed().as_secs_f64();
    let bytes_puxar = registro_puxar.bytes_estimados();
    historico.registrar(registro_puxar);

    // Mover o objeto por fora: só a posição muda; a geometria fica como está.
    let t = Instant::now();
    let (_, registro_mover) = projeto
        .transacao("mover", |tx| {
            tx.alterar(id, |o| {
                o.posicao = Transformacao {
                    translacao: [1.0, 0.0, 0.0],
                    ..Transformacao::default()
                }
            })
        })
        .expect("mover passa");
    let transacao_mover = t.elapsed().as_secs_f64();
    let bytes_mover = registro_mover.bytes_estimados();
    historico.registrar(registro_mover);

    // Salvar e abrir.
    let pacote = Pacote {
        manifesto: Manifesto {
            formato: NOME_FORMATO.into(),
            versao_formato: VERSAO_FORMATO,
            versao_programa: "medicao".into(),
            criado_em: DataHora::de_segundos(0),
            gravado_em: DataHora::de_segundos(0),
            id_projeto: Uuid::from_u128(1),
            id_gravacao: Uuid::from_u128(2),
        },
        projeto: projeto.clone(),
        miniatura: None,
        recursos: Default::default(),
        recursos_corrompidos: Vec::new(),
        laudos: Default::default(),
    };
    let t = Instant::now();
    let entradas = pacote.para_entradas().unwrap();
    let mut arquivo = Cursor::new(Vec::new());
    ConteinerZip.escrever(&entradas, &mut arquivo).unwrap();
    let bytes = arquivo.into_inner();
    let salvar = t.elapsed().as_secs_f64();

    let t = Instant::now();
    let lidas = ConteinerZip
        .ler(&mut Cursor::new(bytes.as_slice()), &Limites::default())
        .unwrap();
    let relido = Pacote::de_entradas(lidas, &Limites::default()).unwrap();
    let abrir = t.elapsed().as_secs_f64();
    assert_eq!(relido.projeto, projeto, "o arquivo devolve o mesmo projeto");
    let geo_relida = relido.projeto.vista().obter(id).unwrap().geometria.clone();
    let (_, reparos) = de_geometria(&geo_relida).unwrap();
    assert!(reparos.is_empty());

    // Quantos passos de puxar cabem em 256 MiB (pela conta do primeiro passo).
    let passos = (256.0 * MIB / bytes_puxar as f64).floor() as usize;

    eprintln!(
        "memória da geometria: real {:.2} MiB ({:.0} B por entidade, alocador), estimada {:.2} MiB ({:.0} B por entidade); no projeto real {:.2} MiB",
        memoria_geometria_real as f64 / MIB,
        memoria_geometria_real as f64 / entidades as f64,
        memoria_geometria as f64 / MIB,
        memoria_geometria as f64 / entidades as f64,
        memoria_projeto_real as f64 / MIB,
    );
    eprintln!(
        "| {entidades} | {:.1} | {:.1} | {:.2} | {:.2} | {:.2} | {:.4} | {:.2} | {:.4} | {bytes_puxar} | {bytes_mover} | {:.4} | {:.4} | {:.2} | {:.2} | {passos} |",
        bytes_json as f64 / MIB,
        memoria_geometria_real as f64 / MIB,
        memoria_geometria as f64 / MIB,
        nucleo,
        para_geometria_puxar,
        transacao_puxar,
        pico_puxar as f64 / MIB,
        transacao_mover,
        salvar,
        abrir,
        bytes.len() as f64 / MIB,
        construcao,
    );
}

#[test]
#[ignore = "medição de release: rodar com --release --ignored --nocapture"]
fn medir_modelo_livre_em_escala() {
    eprintln!(
        "| entidades | JSON (MiB) | memória real (MiB) | memória estimada (MiB) | núcleo puxar (s) | para_geometria (s) | transação puxar (s) | pico da transação puxar (MiB) | transação mover (s) | registro puxar (B) | registro mover (B) | salvar (s) | abrir (s) | arquivo (MiB) | construir (s) | passos em 256 MiB |"
    );
    eprintln!("|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|");
    medir(5_000);
    medir(200_000);
}
