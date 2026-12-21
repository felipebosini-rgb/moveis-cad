//! Nomes dos projetos guardados no iPad (T0-c3): o nome base de um arquivo `.axarq`, a
//! escolha de um nome livre e a conta de quais arquivos pertencem a um projeto. Sem web_sys:
//! roda no `cargo test -p web` do Linux.
//!
//! Um projeto é um nome base (`cozinha-silva`) com os arquivos `cozinha-silva.axarq` e os do
//! diário (`cozinha-silva.recuperacao`, e os de outras gravações, `cozinha-silva.recuperacao.*`).

/// A extensão do arquivo do projeto.
pub const EXTENSAO: &str = ".axarq";

/// Teto do nome base (em caracteres): o nome aparece na lista e no nome do arquivo exportado.
const TAMANHO_MAXIMO: usize = 60;

/// Nome base quando nada sobra do nome do arquivo (só símbolos, por exemplo).
const NOME_PADRAO: &str = "projeto";

/// O nome base seguro para um arquivo escolhido pela pessoa: tira o caminho e a extensão,
/// troca tudo que não é letra, número, `-` ou `_` por `-` (sem espaço, sem ponto, sem barra),
/// corta nas bordas e no tamanho. Nunca sai vazio.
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
    let aparado: String = trocado
        .trim_matches(|c| c == '-' || c == '_')
        .chars()
        .take(TAMANHO_MAXIMO)
        .collect();
    let aparado = aparado.trim_matches(|c| c == '-' || c == '_');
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

/// O nome base de um arquivo `<base>.axarq`, ou `None` se o nome não é desse formato.
pub fn base_do_axarq(nome: &str) -> Option<&str> {
    nome.strip_suffix(EXTENSAO)
        .filter(|base| !base.is_empty() && !base.contains('.'))
}

/// `true` se o arquivo `nome` pertence ao projeto `base`: o `.axarq` ou qualquer arquivo do
/// diário (`<base>.recuperacao`, `<base>.recuperacao.<rotulo>.<data>`).
pub fn e_do_projeto(base: &str, nome: &str) -> bool {
    nome == format!("{base}{EXTENSAO}") || nome.starts_with(&format!("{base}."))
}

/// Um nome base que ainda não aparece em `nomes` (todos os arquivos guardados): `base` se livre,
/// senão `base-2`, `base-3`, ...
pub fn escolher_base_livre(base: &str, nomes: &[String]) -> String {
    let ocupado = |candidato: &str| nomes.iter().any(|nome| e_do_projeto(candidato, nome));
    if !ocupado(base) {
        return base.to_owned();
    }
    let mut n = 2;
    loop {
        let candidato = format!("{base}-{n}");
        if !ocupado(&candidato) {
            return candidato;
        }
        n += 1;
    }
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
    fn nome_base_mantem_letras_acentuadas_e_corta() {
        assert_eq!(nome_base_seguro("Movéis São João.axarq"), "Movéis-São-João");
        let longo = "a".repeat(200) + ".axarq";
        assert_eq!(nome_base_seguro(&longo).chars().count(), TAMANHO_MAXIMO);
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
    fn arquivos_do_projeto_sao_os_do_diario_e_o_axarq() {
        assert!(e_do_projeto("obra", "obra.axarq"));
        assert!(e_do_projeto("obra", "obra.recuperacao"));
        assert!(e_do_projeto("obra", "obra.recuperacao.versao-3.2026"));
        assert!(!e_do_projeto("obra", "obra-2.axarq"));
        assert!(!e_do_projeto("obra", "obraprima.axarq"));
    }

    #[test]
    fn nome_livre_ganha_sufixo_sem_colidir() {
        let nomes = |v: &[&str]| v.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        assert_eq!(escolher_base_livre("obra", &nomes(&[])), "obra");
        assert_eq!(
            escolher_base_livre("obra", &nomes(&["obra.axarq"])),
            "obra-2"
        );
        assert_eq!(
            escolher_base_livre("obra", &nomes(&["obra.axarq", "obra-2.axarq"])),
            "obra-3"
        );
        // Um diário sobrando também ocupa o nome: não se importa por cima dele.
        assert_eq!(
            escolher_base_livre("obra", &nomes(&["obra.recuperacao"])),
            "obra-2"
        );
        assert_eq!(
            escolher_base_livre("obra", &nomes(&["obra-2.axarq"])),
            "obra"
        );
    }
}
