#![cfg(feature = "skp")]
//! Prova da ponte arquiteto-marcenaria (B0): mede `.skp` reais que ficam fora do repositório e
//! responde às quatro perguntas da B0 (plano, seção 6, e itens 1, 2, 4 e 13 da 0.1).
//!
//! O que se mede, por projeto, passando pelo caminho do produto (`Sessao::preparar_importacao`,
//! decisões recusadas, `confirmar_importacao`):
//! - os blocos (nós que não são raiz, com triângulos visíveis nele ou abaixo dele), com a caixa de
//!   cada um (retângulo mínimo e eixos do próprio nó), Z mínimo e máximo, e a impressão de geometria
//!   (não muda ao mover ou girar; muda ao esticar);
//! - um móvel é um bloco? (classes, níveis, triângulos soltos na raiz);
//! - a caixa acerta a prancha? (erros por dimensão, em faixas, e o critério do plano: 5 mm);
//! - as revisões se casam? (por guid, definição, nome, impressão e posição, contra o gabarito);
//! - o peso (nós, triângulos, bytes do `.skp`, do `.axarq` e do índice, tempo, vista, quarentena).
//!
//! Variáveis (sem elas o teste avisa "NÃO RODOU" e passa):
//! - `PROVA_PONTE_PASTA`: pasta com os `.skp` e o `gabarito.json`. Fica fora do repositório.
//! - `PROVA_PONTE_SAIDA`: pasta de saída. Também fora do repositório. Recusa-se antes de escrever
//!   qualquer coisa se alguma das duas estiver dentro do repositório.
//!
//! Gabarito (`gabarito.json` na PASTA; `deny_unknown_fields`). Exemplo inventado:
//!
//! ```json
//! {"projetos":[
//!   {"arquivo":"a.skp",
//!    "moveis":[{"id":"m1","largura":3600.0,"profundidade":600.0,"altura":850.0,"em_l":false,"blocos":[12]}]},
//!   {"arquivo":"a-rev2.skp","revisao_de":"a.skp",
//!    "moveis":[{"id":"m1","largura":3560.0,"profundidade":600.0,"altura":null,"blocos":[14]}]}
//! ]}
//! ```
//!
//! - As medidas são as da prancha, em mm; `null` quando a prancha não cota. `em_l` é opcional
//!   (falso). `blocos` são os `indice` do inventário; vazio = o móvel não é bloco nenhum.
//! - Mesmo `id` nos dois arquivos = mesmo móvel nas duas revisões.
//! - Número do projeto = posição no gabarito (1 é o primeiro). O inventário `inventario-<n>.csv`
//!   usa o `n` do arquivo na ordem de nome da PASTA (1 é o primeiro `.skp` por nome).
//! - "Móvel" é a peça que a prancha nomeia ou cota como conjunto (uma porta, um balcão, um aéreo),
//!   não o módulo da marcenaria. Antes de abrir o inventário, escreva no gabarito as medidas da
//!   prancha: a caixa do inventário não serve de gabarito.
//! - O nome que o produto vê é `projeto-<n>.skp`: o nome real do arquivo nunca entra no programa.
//! - Um projeto que não abre não derruba a prova: sai como "não entrou (categoria)" e os móveis
//!   dele contam como não atingidos. Se nenhum projeto abrir, o teste falha depois de gravar.
//!
//! Dois testes `#[ignore]`:
//! 1. `inventario_privado`: escreve `inventario-<n>.csv` em SAIDA, uma linha por bloco, com
//!    `indice;pai;profundidade;nome;definicao;etiqueta;largura_mm;profundidade_mm;altura_mm;base_mm;centro_x;centro_y;triangulos`,
//!    e `mapa.csv` (`n;arquivo`), que liga o número do projeto ao nome real do arquivo.
//!    Os dois são PRIVADOS (têm nomes): servem para montar o gabarito à mão. Nada deles entra no
//!    relatório, e nenhum dos dois vai para o Git nem para um PR.
//! 2. `relatorio_anonimo`: lê `gabarito.json` da PASTA e escreve `relatorio.md` em SAIDA (e na tela).
//!
//! Uso:
//!
//! ```text
//! PROVA_PONTE_PASTA=<pasta com os .skp e gabarito.json> PROVA_PONTE_SAIDA=<pasta de saída> \
//!   cargo test --release -p editor --test prova_ponte_reais -- --ignored --nocapture
//! ```

#[path = "prova_ponte/medida.rs"]
mod medida;

#[path = "prova_ponte/gabarito.rs"]
mod gabarito;

#[path = "prova_ponte/relatorio.rs"]
mod relatorio;

use std::path::{Path, PathBuf};

const VAR_PASTA: &str = "PROVA_PONTE_PASTA";
const VAR_SAIDA: &str = "PROVA_PONTE_SAIDA";

/// As pastas das variáveis, ou `None` quando uma delas falta (aí o teste diz NÃO RODOU).
fn configuracao() -> Option<(PathBuf, PathBuf)> {
    let pasta = std::env::var_os(VAR_PASTA)?;
    let saida = std::env::var_os(VAR_SAIDA)?;
    Some((PathBuf::from(pasta), PathBuf::from(saida)))
}

/// A raiz do repositório: `CARGO_MANIFEST_DIR/../..` (de `crates/editor`).
fn raiz_do_repositorio() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("..").join("..")
}

/// O caminho absoluto de `p`, mesmo que o fim ainda não exista: canoniza a parte que existe e
/// junta o resto. Um `..` na parte que não existe devolve `None`: a recusa é a escolha segura.
fn absoluto(p: &Path) -> Option<PathBuf> {
    let base = if p.is_absolute() {
        p.to_path_buf()
    } else {
        std::env::current_dir().ok()?.join(p)
    };
    let mut existente: &Path = base.as_path();
    let mut resto: Vec<&std::ffi::OsStr> = Vec::new();
    loop {
        if let Ok(canonico) = existente.canonicalize() {
            let mut saida = canonico;
            for pedaco in resto.iter().rev() {
                saida.push(pedaco);
            }
            return Some(saida);
        }
        match (existente.file_name(), existente.parent()) {
            (Some(nome), Some(pai)) => {
                resto.push(nome);
                existente = pai;
            }
            _ => return None,
        }
    }
}

/// Se `caminho` está dentro de `raiz`. Um caminho que não se resolve conta como dentro.
fn dentro_do_repositorio(caminho: &Path, raiz: &Path) -> bool {
    match (absoluto(caminho), absoluto(raiz)) {
        (Some(c), Some(r)) => c.starts_with(r),
        _ => true,
    }
}

/// Recusa PASTA ou SAIDA dentro do repositório. A mensagem não traz caminho nenhum.
fn verificar_pastas(pasta: &Path, saida: &Path) -> Result<(), String> {
    let raiz = raiz_do_repositorio();
    if dentro_do_repositorio(pasta, &raiz) {
        return Err(
            "PROVA_PONTE_PASTA está dentro do repositório: recusado antes de escrever".into(),
        );
    }
    if dentro_do_repositorio(saida, &raiz) {
        return Err(
            "PROVA_PONTE_SAIDA está dentro do repositório: recusado antes de escrever".into(),
        );
    }
    Ok(())
}

/// Tira o que quebraria o CSV (`;` e quebra de linha).
fn limpa(texto: &str) -> String {
    texto
        .chars()
        .map(|c| {
            if c == ';' || c == '\n' || c == '\r' {
                ' '
            } else {
                c
            }
        })
        .collect()
}

/// O inventário privado de um projeto: uma linha por bloco, com os nomes (por isso é privado).
fn inventario_csv(blocos: &[medida::BlocoMedido]) -> String {
    let mut texto = String::from(
        "indice;pai;profundidade;nome;definicao;etiqueta;largura_mm;profundidade_mm;altura_mm;base_mm;centro_x;centro_y;triangulos\n",
    );
    for b in blocos {
        let pai = b.pai.map(|p| p.to_string()).unwrap_or_default();
        texto.push_str(&format!(
            "{};{};{};{};{};{};{:.3};{:.3};{:.3};{:.3};{:.3};{:.3};{}\n",
            b.indice,
            pai,
            b.profundidade,
            limpa(&b.nome),
            limpa(&b.definicao),
            limpa(&b.etiqueta),
            b.minimo.lado_u,
            b.minimo.lado_v,
            b.altura(),
            b.z_min,
            b.minimo.centro[0],
            b.minimo.centro[1],
            b.triangulos
        ));
    }
    texto
}

#[test]
#[ignore = "prova real: precisa de PROVA_PONTE_PASTA e PROVA_PONTE_SAIDA"]
fn inventario_privado() {
    let Some((pasta, saida)) = configuracao() else {
        println!("NÃO RODOU: defina PROVA_PONTE_PASTA e PROVA_PONTE_SAIDA");
        return;
    };
    verificar_pastas(&pasta, &saida).unwrap_or_else(|e| panic!("{e}"));
    let skps = relatorio::listar_skps(&pasta).unwrap_or_else(|e| panic!("{e}"));
    assert!(!skps.is_empty(), "a PASTA não tem nenhum .skp");
    std::fs::create_dir_all(&saida).unwrap_or_else(|_| panic!("a SAIDA não pôde ser criada"));
    let mut abriram = 0usize;
    for (k, nome) in skps.iter().enumerate() {
        let n = k + 1;
        let medido = match std::fs::read(pasta.join(nome)) {
            Err(erro) => Err(format!("ler: {:?}", erro.kind())),
            Ok(bytes) => medida::medir_projeto(&bytes, &format!("projeto-{n}.skp")),
        };
        match medido {
            Err(categoria) => println!("projeto {n}: não entrou ({categoria})"),
            Ok(medido) => {
                std::fs::write(
                    saida.join(format!("inventario-{n}.csv")),
                    inventario_csv(&medido.blocos),
                )
                .unwrap_or_else(|_| panic!("projeto {n}: o inventário não pôde ser gravado"));
                println!("projeto {n}: {} blocos no inventário", medido.blocos.len());
                abriram += 1;
            }
        }
    }
    std::fs::write(saida.join("mapa.csv"), mapa_csv(&skps))
        .unwrap_or_else(|_| panic!("o mapa não pôde ser gravado"));
    assert!(abriram > 0, "nenhum projeto abriu: não há inventário");
}

/// O mapa privado: `n;arquivo`, com o número do projeto (a posição na ordem por nome) e o nome
/// real. Só para quem monta o gabarito; o relatório nunca o usa.
fn mapa_csv(skps: &[String]) -> String {
    let mut texto = String::from("n;arquivo\n");
    for (k, nome) in skps.iter().enumerate() {
        texto.push_str(&format!("{};{}\n", k + 1, limpa(nome)));
    }
    texto
}

#[test]
#[ignore = "prova real: precisa de PROVA_PONTE_PASTA e PROVA_PONTE_SAIDA"]
fn relatorio_anonimo() {
    let Some((pasta, saida)) = configuracao() else {
        println!("NÃO RODOU: defina PROVA_PONTE_PASTA e PROVA_PONTE_SAIDA");
        return;
    };
    verificar_pastas(&pasta, &saida).unwrap_or_else(|e| panic!("{e}"));
    let texto = std::fs::read_to_string(pasta.join("gabarito.json"))
        .unwrap_or_else(|_| panic!("a PASTA não tem gabarito.json"));
    let gabarito = gabarito::ler(&texto).unwrap_or_else(|e| panic!("{e}"));
    let preparado =
        relatorio::preparar_e_gerar(&pasta, &gabarito).unwrap_or_else(|e| panic!("{e}"));
    std::fs::create_dir_all(&saida).unwrap_or_else(|_| panic!("a SAIDA não pôde ser criada"));
    std::fs::write(saida.join("relatorio.md"), &preparado.relatorio)
        .unwrap_or_else(|_| panic!("o relatório não pôde ser gravado"));
    println!("{}", preparado.relatorio);
    // Gravado antes: se nenhum projeto abriu, o relatório ainda está na SAIDA para ver o motivo.
    assert!(
        preparado.abriram > 0,
        "nenhum projeto abriu: veja o relatório"
    );
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn pasta_dentro_do_repositorio_e_recusada() {
        let raiz = raiz_do_repositorio();
        assert!(dentro_do_repositorio(&raiz.join("crates"), &raiz));
        // Ainda não existe, e continua dentro: a recusa vale antes de criar a pasta.
        assert!(dentro_do_repositorio(
            &raiz.join("nao-existe-ainda").join("saida"),
            &raiz
        ));
        // Um `..` que volta para dentro também é dentro.
        assert!(dentro_do_repositorio(
            &raiz.join("crates").join("..").join("crates"),
            &raiz
        ));
        let fora = medida::geracao::pasta_temporaria("fora");
        assert!(!dentro_do_repositorio(&fora, &raiz));
        let erro = verificar_pastas(&raiz.join("crates"), &fora).expect_err("pasta no repositório");
        assert!(!erro.contains(raiz.to_string_lossy().as_ref()), "{erro}");
        verificar_pastas(&fora, &fora).expect("pastas fora do repositório passam");
        let _ = std::fs::remove_dir_all(&fora);
    }

    #[test]
    fn csv_do_inventario_tem_cabecalho_e_uma_linha_por_bloco() {
        let skp = medida::geracao::skp_de_caixas(
            &[(
                "Caixa",
                [1200.0, 600.0, 700.0],
                medida::geracao::Colocacao::na_origem(),
            )],
            false,
        );
        let medido = medida::medir_projeto(&skp, "caixa.skp").expect("medir");
        let csv = inventario_csv(&medido.blocos);
        let linhas: Vec<&str> = csv.lines().collect();
        assert_eq!(
            linhas[0],
            "indice;pai;profundidade;nome;definicao;etiqueta;largura_mm;profundidade_mm;altura_mm;base_mm;centro_x;centro_y;triangulos"
        );
        assert_eq!(linhas.len(), 1 + medido.blocos.len());
        assert_eq!(linhas[1].split(';').count(), 13);
    }

    #[test]
    fn mapa_liga_numero_ao_arquivo_na_ordem_por_nome() {
        let nomes = vec!["a.skp".to_string(), "b;marcado.skp".to_string()];
        assert_eq!(mapa_csv(&nomes), "n;arquivo\n1;a.skp\n2;b marcado.skp\n");
    }

    #[test]
    fn limpa_tira_separador_do_csv() {
        assert_eq!(limpa("a;b\nc\r"), "a b c ");
    }
}
