//! Nomes dos projetos guardados no iPad (T0-c3): o nome base de um arquivo `.axarq`, os nomes
//! candidatos para um projeto novo, e a lista de projetos a partir dos arquivos do armazenamento.
//! Sem web_sys: roda no `cargo test -p web` do Linux.
//!
//! Um projeto é um nome base (`cozinha-silva`) com os arquivos `cozinha-silva.axarq`, o temporário
//! `cozinha-silva.axarq.tmp` de uma troca (ver o worker) e os do diário (`cozinha-silva.recuperacao`,
//! e as cópias `cozinha-silva.recuperacao.*`). Como a base não tem ponto, o que vem antes do
//! primeiro ponto do nome é sempre a base ([`base_do_arquivo`]).

use std::cmp::Ordering;
use std::collections::BTreeMap;

/// A extensão do arquivo do projeto.
pub const EXTENSAO: &str = ".axarq";

/// Sufixo do temporário de uma gravação (o worker grava `<nome>.tmp` antes de trocar).
pub const SUFIXO_TEMPORARIO: &str = ".tmp";

/// Teto do nome base em bytes: o nome aparece na lista, no nome do arquivo exportado e nos nomes das
/// cópias do diário, que somam uns 130 bytes e precisam caber nos 255 do sistema de arquivos.
pub const TAMANHO_MAXIMO_BYTES: usize = 80;

/// Quantos nomes candidatos um projeto importado tenta (`base`, `base-2`, ...).
pub const MAXIMO_DE_CANDIDATOS: usize = 99;

/// Nome base quando nada sobra do nome do arquivo (só símbolos, por exemplo).
const NOME_PADRAO: &str = "projeto";

/// O nome base seguro para um arquivo escolhido pela pessoa: tira o caminho e a extensão, troca tudo
/// que não é letra, número, `-` ou `_` por `-` (sem espaço, sem ponto, sem barra), corta nas bordas e
/// no tamanho em bytes. Nunca sai vazio. O chamador normaliza o nome (NFC) antes, no navegador.
pub fn nome_base_seguro(nome_do_arquivo: &str) -> String {
    let ultimo = nome_do_arquivo.rsplit(['/', '\\']).next().unwrap_or("");
    let sem_extensao = tirar_extensao(ultimo);
    let trocado: String = sem_extensao
        .chars()
        .map(|c| {
            if c.is_alphanumeric() || c == '-' || c == '_' {
                c
            } else {
                '-'
            }
        })
        .collect();
    let mut cortado = String::new();
    for c in trocado.trim_matches(|c| c == '-' || c == '_').chars() {
        if cortado.len() + c.len_utf8() > TAMANHO_MAXIMO_BYTES {
            break;
        }
        cortado.push(c);
    }
    let aparado = cortado.trim_matches(|c| c == '-' || c == '_');
    if aparado.is_empty() {
        NOME_PADRAO.to_owned()
    } else {
        aparado.to_owned()
    }
}

/// Tira a extensão `.axarq` (sem diferenciar maiúscula) do fim do nome, se ela estiver lá.
fn tirar_extensao(nome: &str) -> &str {
    let tamanho = EXTENSAO.len();
    if nome.len() >= tamanho && nome.is_char_boundary(nome.len() - tamanho) {
        let fim = &nome[nome.len() - tamanho..];
        if fim.eq_ignore_ascii_case(EXTENSAO) {
            return &nome[..nome.len() - tamanho];
        }
    }
    nome
}

/// A base de um arquivo guardado: o que vem antes do primeiro ponto (a base não tem ponto).
pub fn base_do_arquivo(nome: &str) -> &str {
    nome.split('.').next().unwrap_or(nome)
}

/// O nome base de um arquivo `<base>.axarq`, ou `None` se o nome não é desse formato.
pub fn base_do_axarq(nome: &str) -> Option<&str> {
    nome.strip_suffix(EXTENSAO)
        .filter(|base| !base.is_empty() && !base.contains('.'))
}

/// A base de um arquivo que entra na lista: o `.axarq` ou o temporário dele (uma troca que não
/// terminou também é um projeto, ver a abertura).
pub fn base_da_lista(nome: &str) -> Option<&str> {
    base_do_axarq(nome).or_else(|| nome.strip_suffix(SUFIXO_TEMPORARIO).and_then(base_do_axarq))
}

/// `true` se o arquivo `nome` pertence ao projeto `base`: o `.axarq` ou qualquer arquivo do diário
/// (`<base>.recuperacao`, `<base>.recuperacao.<rotulo>.<data>`) ou o temporário.
pub fn e_do_projeto(base: &str, nome: &str) -> bool {
    nome == format!("{base}{EXTENSAO}") || nome.starts_with(&format!("{base}."))
}

/// Os nomes base que um projeto importado tenta, em ordem: `base`, `base-2`, `base-3`, ... O primeiro
/// que não tem arquivos no armazenamento é o escolhido (a escolha é feita pelo worker, que confere o
/// OPFS e não a lista da tela).
pub fn candidatos_de(base: &str) -> Vec<String> {
    std::iter::once(base.to_owned())
        .chain((2..=MAXIMO_DE_CANDIDATOS + 1).map(|n| format!("{base}-{n}")))
        .collect()
}

/// Um projeto da lista da tela inicial.
#[derive(Clone, Debug, PartialEq)]
pub struct Guardado {
    pub base: String,
    /// A data (ms) da última gravação do `.axarq`; `None` se o navegador não a deu.
    pub gravado_em: Option<f64>,
}

/// A lista de projetos a partir dos arquivos do armazenamento (nome e data de cada um), mais
/// recentes primeiro. A data do `.axarq` vale; sem ele (só o temporário), a do temporário.
pub fn lista(entradas: &[(String, f64)]) -> Vec<Guardado> {
    let mut datas: BTreeMap<String, Option<f64>> = BTreeMap::new();
    for (nome, data) in entradas {
        let Some(base) = base_da_lista(nome) else {
            continue;
        };
        let data = (*data > 0.0).then_some(*data);
        let atual = datas.entry(base.to_owned()).or_insert(None);
        // O `.axarq` manda; o temporário só vale enquanto não há o `.axarq`.
        if nome.ends_with(EXTENSAO) || atual.is_none() {
            *atual = data;
        }
    }
    let mut itens: Vec<Guardado> = datas
        .into_iter()
        .map(|(base, gravado_em)| Guardado { base, gravado_em })
        .collect();
    itens.sort_by(|a, b| {
        b.gravado_em
            .partial_cmp(&a.gravado_em)
            .unwrap_or(Ordering::Equal)
            .then_with(|| a.base.cmp(&b.base))
    });
    itens
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn nome_base_tira_caminho_e_extensao() {
        assert_eq!(nome_base_seguro("cozinha-silva.axarq"), "cozinha-silva");
        assert_eq!(nome_base_seguro("Cozinha.AXARQ"), "Cozinha");
        assert_eq!(nome_base_seguro("/pasta/x/obra.axarq"), "obra");
        assert_eq!(nome_base_seguro("C:\\obra.axarq"), "obra");
    }

    #[test]
    fn nome_base_troca_caracteres_perigosos() {
        assert_eq!(nome_base_seguro("a b/c.d.axarq"), "c-d");
        assert_eq!(nome_base_seguro("casa nova.axarq"), "casa-nova");
        assert_eq!(nome_base_seguro("..axarq"), "projeto");
        assert_eq!(nome_base_seguro("???.axarq"), "projeto");
        assert_eq!(nome_base_seguro(".axarq"), "projeto");
        assert_eq!(nome_base_seguro("x\0y.axarq"), "x-y");
    }

    #[test]
    fn nome_base_mantem_letras_acentuadas() {
        assert_eq!(nome_base_seguro("Movéis São João.axarq"), "Movéis-São-João");
    }

    #[test]
    fn nome_base_corta_em_bytes_e_nao_no_meio_de_um_caractere() {
        // 60 letras de 4 bytes cada: o teto de 80 bytes deixa 20 letras (80 bytes), não 60.
        let longo = "𝒜".repeat(60) + ".axarq";
        let base = nome_base_seguro(&longo);
        assert!(base.len() <= TAMANHO_MAXIMO_BYTES, "{} bytes", base.len());
        assert_eq!(base.chars().count(), TAMANHO_MAXIMO_BYTES / 4);
        // Com ASCII, o corte é de 80 caracteres.
        let ascii = "a".repeat(200) + ".axarq";
        assert_eq!(nome_base_seguro(&ascii).len(), TAMANHO_MAXIMO_BYTES);
    }

    #[test]
    fn nome_base_nunca_tem_ponto_nem_barra() {
        for ruim in ["..", "a..b.axarq", "../../x.axarq", "a/../b.axarq"] {
            let base = nome_base_seguro(ruim);
            assert!(
                !base.contains('.') && !base.contains('/') && !base.is_empty(),
                "{ruim:?}"
            );
        }
    }

    #[test]
    fn base_do_axarq_so_aceita_o_formato_do_projeto() {
        assert_eq!(base_do_axarq("obra.axarq"), Some("obra"));
        assert_eq!(base_do_axarq("obra.recuperacao"), None);
        assert_eq!(base_do_axarq(".axarq"), None);
        assert_eq!(base_do_axarq("a.b.axarq"), None);
    }

    #[test]
    fn a_base_de_um_arquivo_e_o_que_vem_antes_do_primeiro_ponto() {
        assert_eq!(base_do_arquivo("obra.axarq"), "obra");
        assert_eq!(base_do_arquivo("obra.axarq.tmp"), "obra");
        assert_eq!(
            base_do_arquivo("obra.recuperacao.versao-3.2026-12-21"),
            "obra"
        );
        assert_eq!(base_do_arquivo("obraprima.axarq"), "obraprima");
    }

    #[test]
    fn arquivos_do_projeto_sao_os_do_diario_o_temporario_e_o_axarq() {
        assert!(e_do_projeto("obra", "obra.axarq"));
        assert!(e_do_projeto("obra", "obra.axarq.tmp"));
        assert!(e_do_projeto("obra", "obra.recuperacao"));
        assert!(e_do_projeto("obra", "obra.recuperacao.versao-3.2026"));
        assert!(!e_do_projeto("obra", "obra-2.axarq"));
        assert!(!e_do_projeto("obra", "obraprima.axarq"));
    }

    #[test]
    fn candidatos_comecam_pelo_nome_e_seguem_com_sufixo() {
        let c = candidatos_de("obra");
        assert_eq!(c[0], "obra");
        assert_eq!(c[1], "obra-2");
        assert_eq!(c[2], "obra-3");
        assert_eq!(c.len(), MAXIMO_DE_CANDIDATOS + 1);
    }

    #[test]
    fn lista_agrupa_por_base_e_usa_a_data_do_axarq() {
        let entradas = vec![
            ("obra.axarq".to_owned(), 300.0),
            ("obra.recuperacao".to_owned(), 900.0),
            ("obra.axarq.tmp".to_owned(), 950.0),
            ("casa.axarq".to_owned(), 100.0),
            ("so-tmp.axarq.tmp".to_owned(), 500.0),
            ("sobra.recuperacao".to_owned(), 999.0),
        ];
        let itens = lista(&entradas);
        let bases: Vec<&str> = itens.iter().map(|i| i.base.as_str()).collect();
        // `sobra` não é um projeto (só diário). `so-tmp` entra pelo temporário.
        assert_eq!(bases, vec!["so-tmp", "obra", "casa"]);
        assert_eq!(itens[1].gravado_em, Some(300.0));
        assert_eq!(itens[0].gravado_em, Some(500.0));
    }

    #[test]
    fn lista_sem_data_fica_sem_data() {
        let itens = lista(&[("obra.axarq".to_owned(), 0.0)]);
        assert_eq!(itens[0].gravado_em, None);
    }

    #[test]
    fn tirar_extensao_respeita_os_limites_de_caractere() {
        // Um nome que termina em caractere de 2 bytes não pode ser cortado no meio.
        assert_eq!(nome_base_seguro("ção.axarq"), "ção");
    }
}
