//! Robustez: nenhum arquivo corrompido pode causar pânico, estouro de pilha, laço
//! infinito ou alocação gigante. A função só pode devolver `Ok` ou `Err`.
//!
//! Os casos vêm de um gerador pseudoaleatório simples (xorshift64*) com semente fixa,
//! para o teste ser reproduzível e sem dependências.

mod gltf_comum;
use gltf_comum::*;

use serde_json::json;

const EXEMPLO: &[u8] = include_bytes!("dados/exemplo.glb");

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
    Opcoes {
        limites: limites(|l| {
            l.tamanho_max_bytes = 1 << 20;
            l.max_nos = 10_000;
            l.max_triangulos_lidos = 100_000;
            l.max_triangulos_medidos = 1_000_000;
        }),
        ..Opcoes::default()
    }
}

fn tentar(bytes: &[u8]) -> bool {
    // O resultado não importa; só não pode haver pânico.
    ler_glb(bytes, &opcoes()).is_ok()
}

#[test]
fn o_exemplo_sem_alteracao_e_lido() {
    assert!(tentar(EXEMPLO));
}

#[test]
fn truncado_em_todos_os_comprimentos() {
    let mut erros = 0;
    for tamanho in 0..EXEMPLO.len() {
        if !tentar(&EXEMPLO[..tamanho]) {
            erros += 1;
        }
    }
    // Truncar sempre invalida o comprimento declarado.
    assert_eq!(erros, EXEMPLO.len());
}

#[test]
fn bytes_invertidos_em_posicoes_aleatorias() {
    let mut g = Gerador(0x9E37_79B9_7F4A_7C15);
    let mut aceitos = 0;
    let casos = 3000;
    for _ in 0..casos {
        let mut bytes = EXEMPLO.to_vec();
        for _ in 0..1 + g.ate(4) {
            let posicao = g.ate(bytes.len());
            let mascara = 1u8 << g.ate(8);
            bytes[posicao] ^= mascara;
        }
        if tentar(&bytes) {
            aceitos += 1;
        }
    }
    // Há alterações inofensivas (preenchimento, normais, nomes), mas não todas.
    assert!(aceitos > 0 && aceitos < casos, "aceitos: {aceitos}");
}

#[test]
fn bytes_trocados_por_valores_extremos() {
    let mut g = Gerador(0xDEAD_BEEF_CAFE_F00D);
    let extremos = [0x00u8, 0xFF, 0x7F, 0x80, 0x01];
    for _ in 0..2000 {
        let mut bytes = EXEMPLO.to_vec();
        for _ in 0..1 + g.ate(3) {
            let posicao = g.ate(bytes.len());
            bytes[posicao] = extremos[g.ate(extremos.len())];
        }
        tentar(&bytes);
    }
}

#[test]
fn digitos_do_json_trocados_mantendo_o_arquivo_bem_formado() {
    // Troca dígitos dentro do bloco JSON: o JSON continua válido e os números
    // (índices, contagens, deslocamentos, comprimentos) ficam absurdos.
    let tamanho_json = u32::from_le_bytes(EXEMPLO[12..16].try_into().unwrap()) as usize;
    let json = 20..20 + tamanho_json;
    let posicoes: Vec<usize> = json
        .clone()
        .filter(|i| EXEMPLO[*i].is_ascii_digit())
        .collect();
    assert!(posicoes.len() > 100);
    let mut g = Gerador(0x0123_4567_89AB_CDEF);
    let mut erros_estruturais = 0;
    for _ in 0..3000 {
        let mut bytes = EXEMPLO.to_vec();
        for _ in 0..1 + g.ate(3) {
            let i = posicoes[g.ate(posicoes.len())];
            bytes[i] = b'0' + g.ate(10) as u8;
        }
        if !tentar(&bytes) {
            erros_estruturais += 1;
        }
    }
    assert!(erros_estruturais > 0);
}

#[test]
fn cabecalhos_de_bloco_e_comprimentos_aleatorios() {
    let mut g = Gerador(42);
    for _ in 0..2000 {
        let mut bytes = EXEMPLO.to_vec();
        // Campos de 4 bytes do cabeçalho e dos cabeçalhos de bloco.
        let tamanho_json = u32::from_le_bytes(EXEMPLO[12..16].try_into().unwrap()) as usize;
        let campos = [4usize, 8, 12, 16, 20 + tamanho_json, 24 + tamanho_json];
        let campo = campos[g.ate(campos.len())];
        let valor = match g.ate(4) {
            0 => u32::MAX,
            1 => 0,
            2 => g.proximo() as u32,
            _ => (EXEMPLO.len() as u32)
                .wrapping_add(g.ate(9) as u32)
                .wrapping_sub(4),
        };
        bytes[campo..campo + 4].copy_from_slice(&valor.to_le_bytes());
        tentar(&bytes);
    }
}

#[test]
fn cadeia_profunda_de_nos_nao_estoura_a_pilha() {
    // 100 mil nós, cada um filho do anterior: sem recursão na leitura (nem no `Drop`
    // do resultado).
    let n = 100_000usize;
    let mut doc = Doc::novo();
    for i in 0..n {
        let no = if i + 1 < n {
            json!({"children": [i + 1], "translation": [0.001, 0.0, 0.0]})
        } else {
            json!({})
        };
        doc.no(no);
    }
    doc.raizes(&[0]);
    let bytes = doc.glb();
    let opcoes = Opcoes {
        limites: limites(|l| l.max_nos = n),
        ..Opcoes::default()
    };
    let cena = ler_glb(&bytes, &opcoes).expect("cadeia deveria ser lida");
    assert_eq!(cena.nos.len(), n);
    assert_eq!(cena.nos[n - 1].pai, Some(n - 2));
    let ultimo = cena.nos[n - 1].matriz_global[12];
    assert!((ultimo - 0.001 * (n - 1) as f64).abs() < 1e-6, "{ultimo}");
}

#[test]
fn malha_com_milhares_de_indices_repetidos_dentro_dos_limites() {
    // Muitos triângulos apontando sempre para os mesmos vértices: ok, e sem erro de índice.
    let mut doc = Doc::novo();
    let pos = doc.acessor_posicoes(&[[0.0; 3], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0]]);
    let indices: Vec<u16> = (0..30_000).map(|i| (i % 3) as u16).collect();
    let ind = doc.acessor_indices_u16(&indices);
    let prim = Doc::primitiva(pos, None, Some(ind), 4, None);
    let m = doc.malha(vec![prim]);
    let n = doc.no(json!({"mesh": m}));
    doc.raizes(&[n]);
    let cena = doc.ler_ok();
    assert_eq!(cena.malhas[0].triangulos.len(), 10_000);
}
