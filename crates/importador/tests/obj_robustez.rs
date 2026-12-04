//! Robustez: nenhum arquivo OBJ corrompido pode causar pânico, estouro de pilha, laço
//! infinito ou alocação desproporcional. A função só pode devolver `Ok` ou `Err`.
//!
//! Os casos vêm de um gerador pseudoaleatório simples (xorshift64*) com semente fixa,
//! para o teste ser reproduzível e sem dependências.

use importador::cena::{ErroCena, Opcoes};
use importador::obj::{ErroObj, ler_obj};
use importador::recursos::{RecursosEmMemoria, SemRecursos};
use std::time::{Duration, Instant};

struct Gerador(u64);

impl Gerador {
    fn proximo(&mut self) -> u64 {
        self.0 ^= self.0 >> 12;
        self.0 ^= self.0 << 25;
        self.0 ^= self.0 >> 27;
        self.0.wrapping_mul(0x2545_F491_4F6C_DD1D)
    }

    fn ate(&mut self, limite: usize) -> usize {
        (self.proximo() % limite as u64) as usize
    }
}

/// Limites apertados: a robustez inclui não gastar tempo nem memória demais.
fn opcoes() -> Opcoes {
    let mut opcoes = Opcoes::default();
    opcoes.limites.tamanho_max_bytes = 1 << 22;
    opcoes.limites.max_nos = 10_000;
    opcoes.limites.max_triangulos_lidos = 100_000;
    opcoes.limites.max_triangulos_medidos = 1_000_000;
    opcoes
}

fn tentar(bytes: &[u8]) -> bool {
    let recursos = RecursosEmMemoria::novo().com("m.mtl", MTL);
    ler_obj(bytes, &recursos, &opcoes()).is_ok()
}

const MTL: &str = "newmtl Madeira\nKd 0.5 0.4 0.3\nd 0.9\nmap_Kd -s 1 1 1 madeira.jpg\n";

const EXEMPLO: &str = "# Exportado\nmtllib m.mtl\no Painel\nv 0 0 0\nv 600 0 0\nv 600 400 0\n\
v 0 400 0\nv 0 0 18\nv 600 0 18\nv 600 400 18\nv 0 400 18\nvt 0 0\nvt 1 0\nvt 1 1\nvt 0 1\n\
vn 0 0 -1\nvn 0 0 1\nusemtl Madeira\ng topo\n\
f 1/1/1 4/4/1 3/3/1 2/2/1\nf 5/1/2 6/2/2 7/3/2 8/4/2\ng lados\n\
f 1 2 6 5\nf 4 8 7 3\nf 1 5 8 4\nf 2 3 7 6\nf -1 -2 -3 \\\n -4\n";

#[test]
fn o_exemplo_sem_alteracao_e_lido() {
    assert!(tentar(EXEMPLO.as_bytes()));
}

#[test]
fn truncado_em_todos_os_comprimentos() {
    let bytes = EXEMPLO.as_bytes();
    for tamanho in 0..=bytes.len() {
        // O resultado não importa; só não pode haver pânico.
        tentar(&bytes[..tamanho]);
    }
}

#[test]
fn bytes_alterados_em_posicoes_aleatorias() {
    let mut g = Gerador(0x9E37_79B9_7F4A_7C15);
    let mut aceitos = 0;
    let casos = 5000;
    for _ in 0..casos {
        let mut bytes = EXEMPLO.as_bytes().to_vec();
        for _ in 0..1 + g.ate(4) {
            let posicao = g.ate(bytes.len());
            match g.ate(3) {
                0 => bytes[posicao] ^= 1u8 << g.ate(8),
                1 => bytes[posicao] = g.ate(256) as u8,
                _ => {
                    bytes.remove(posicao);
                }
            }
        }
        if tentar(&bytes) {
            aceitos += 1;
        }
    }
    // Há alterações inofensivas (comentários, nomes), mas não todas.
    assert!(aceitos > 0 && aceitos < casos, "aceitos: {aceitos}");
}

#[test]
fn bytes_aleatorios_nao_dao_panico() {
    let mut g = Gerador(0x1234_5678_9ABC_DEF1);
    for _ in 0..2000 {
        let tamanho = g.ate(400);
        let bytes: Vec<u8> = (0..tamanho).map(|_| g.ate(256) as u8).collect();
        tentar(&bytes);
    }
    // Lixo que lembra OBJ: diretivas e números embaralhados.
    let pedacos = [
        "v ", "f ", "vt ", "vn ", "o ", "g ", "usemtl ", "mtllib ", "-", "1", "0", "99", "/", "//",
        " ", "\n", "\r", "\\\n", "1e9", "nan", "#", "m.mtl",
    ];
    for _ in 0..3000 {
        let mut texto = String::new();
        for _ in 0..g.ate(60) {
            texto += pedacos[g.ate(pedacos.len())];
        }
        tentar(texto.as_bytes());
    }
}

#[test]
fn linha_gigantesca_nao_estoura() {
    // 3 milhões de bytes numa linha só (um comentário, um número, uma face).
    let comentario = format!("#{}\n", "x".repeat(3_000_000));
    assert!(tentar(comentario.as_bytes()));
    let numero = format!("v {} 0 0\n", "9".repeat(3_000_000));
    assert!(!tentar(numero.as_bytes()));
    let nome = format!(
        "o {}\nv 0 0 0\nv 1 0 0\nv 1 1 0\nf 1 2 3\n",
        "n".repeat(3_000_000)
    );
    assert!(tentar(nome.as_bytes()));
    let face = format!("v 0 0 0\nv 1 0 0\nv 1 1 0\nf{}\n", " 1".repeat(1_500_000));
    assert!(!tentar(face.as_bytes()));
}

#[test]
fn continuacoes_sem_fim_nao_estouram() {
    let texto = "v 0 \\\n".repeat(500_000);
    let inicio = Instant::now();
    tentar(texto.as_bytes());
    assert!(inicio.elapsed() < Duration::from_secs(10));
}

#[test]
fn um_milhao_de_faces_degeneradas_respeita_os_limites_e_o_tempo() {
    let mut texto = String::from("v 0 0 0\n");
    for _ in 0..1_000_000 {
        texto += "f 1 1 1 1\n";
    }
    let inicio = Instant::now();
    // Faces de quatro pontos iguais são puladas (nenhum triângulo) com um aviso só.
    let mut folgado = Opcoes::default();
    folgado.limites.max_triangulos_lidos = 1_000;
    let cena = ler_obj(texto.as_bytes(), &SemRecursos, &folgado).unwrap();
    assert!(cena.nos.is_empty());
    assert!(
        cena.avisos[0].starts_with("1000000 faces inválidas"),
        "{:?}",
        cena.avisos
    );
    assert!(inicio.elapsed() < Duration::from_secs(20));

    // Triângulos de verdade (mesmo degenerados) passam do limite e param a leitura.
    let mut texto = String::from("v 0 0 0\n");
    for _ in 0..1_000_000 {
        texto += "f 1 1 1\n";
    }
    let inicio = Instant::now();
    let mut apertado = Opcoes::default();
    apertado.limites.max_triangulos_lidos = 100_000;
    let erro = ler_obj(texto.as_bytes(), &SemRecursos, &apertado).unwrap_err();
    assert!(matches!(
        erro,
        ErroObj::Cena(ErroCena::LimiteExcedido {
            maximo: 100_000,
            ..
        })
    ));
    assert!(inicio.elapsed() < Duration::from_secs(10));
}

#[test]
fn muitos_objetos_param_no_limite_de_nos() {
    let mut texto = String::from("v 0 0 0\nv 1 0 0\nv 1 1 0\n");
    for _ in 0..20_000 {
        texto += "o X\nf 1 2 3\n";
    }
    let erro = ler_obj(texto.as_bytes(), &SemRecursos, &opcoes()).unwrap_err();
    assert!(matches!(
        erro,
        ErroObj::Cena(ErroCena::LimiteExcedido {
            limite: "o número de nós",
            ..
        })
    ));
}

#[test]
fn poligonos_enormes_tem_teto_de_trabalho() {
    // Um polígono de 9 mil vértices (círculo) é triangulado (9000² = 81 milhões, abaixo
    // do teto de 200 milhões); vários deles passam do teto e viram erro em vez de levar
    // minutos.
    let n = 9_000usize;
    let mut texto = String::new();
    for i in 0..n {
        let a = i as f64 / n as f64 * std::f64::consts::TAU;
        texto += &format!("v {} {} 0\n", a.cos() * 100.0, a.sin() * 100.0);
    }
    let mut face = String::from("f");
    for i in 1..=n {
        face += &format!(" {i}");
    }
    face += "\n";
    let inicio = Instant::now();
    let um = format!("{texto}{face}");
    assert!(ler_obj(um.as_bytes(), &SemRecursos, &Opcoes::default()).is_ok());
    let mut muitos = texto.clone();
    for _ in 0..200 {
        muitos += &face;
    }
    let mut folgado = Opcoes::default();
    folgado.limites.max_triangulos_lidos = 10_000_000;
    let resultado = ler_obj(muitos.as_bytes(), &SemRecursos, &folgado);
    assert!(
        matches!(
            resultado,
            Err(ErroObj::Cena(ErroCena::LimiteExcedido { .. }))
        ),
        "{:?}",
        resultado.map(|c| c.nos.len())
    );
    assert!(inicio.elapsed() < Duration::from_secs(60));
}
