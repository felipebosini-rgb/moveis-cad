//! Os links de `tests/dados/protocolo-v1/links.json` (aceitos e recusados) e as propriedades do
//! leitor do link: nunca entra em pânico, lê o que monta, recusa o que sai do alfabeto.

use ligacao::endereco::{ErroLink, ErroServidor, LinkAbrir, Servidor};
use proptest::prelude::*;
use serde_json::Value;

fn exemplos_links() -> Value {
    let caminho = format!(
        "{}/tests/dados/protocolo-v1/links.json",
        env!("CARGO_MANIFEST_DIR")
    );
    let texto = std::fs::read_to_string(&caminho).expect("links.json existe");
    serde_json::from_str(&texto).expect("links.json é JSON")
}

/// Nome do caso do erro, em snake_case, com `servidor:` na frente quando é do servidor.
fn motivo(erro: ErroLink) -> String {
    match erro {
        ErroLink::VersaoMaisNova => "versao_mais_nova".into(),
        ErroLink::Tamanho => "tamanho".into(),
        ErroLink::Caractere => "caractere".into(),
        ErroLink::Forma => "forma".into(),
        ErroLink::Codigo => "codigo".into(),
        ErroLink::Servidor(s) => format!("servidor:{}", motivo_servidor(s)),
    }
}

fn motivo_servidor(erro: ErroServidor) -> &'static str {
    match erro {
        ErroServidor::Vazio => "vazio",
        ErroServidor::Tamanho => "tamanho",
        ErroServidor::Caractere => "caractere",
        ErroServidor::SemPonto => "sem_ponto",
        ErroServidor::Rotulo => "rotulo",
        ErroServidor::NomeDisfarcado => "nome_disfarcado",
        ErroServidor::EnderecoIp => "endereco_ip",
        ErroServidor::Porta => "porta",
        ErroServidor::PortaObrigatoria => "porta_obrigatoria",
    }
}

#[test]
fn links_aceitos_sao_lidos_como_no_arquivo() {
    let dados = exemplos_links();
    let aceitos = dados["aceitos"].as_array().expect("lista de aceitos");
    assert!(aceitos.len() >= 8);
    for item in aceitos {
        let link = item["link"].as_str().unwrap();
        let lido = LinkAbrir::ler(link).unwrap_or_else(|e| panic!("recusou um aceito: {e}"));
        assert_eq!(
            lido.servidor.como_texto(),
            item["servidor"].as_str().unwrap()
        );
        assert_eq!(lido.servidor.url_base(), item["url_base"].as_str().unwrap());
    }
}

#[test]
fn links_recusados_dao_o_motivo_do_arquivo() {
    let dados = exemplos_links();
    let recusados = dados["recusados"].as_array().expect("lista de recusados");
    assert!(recusados.len() >= 30);
    for item in recusados {
        let link = item["link"].as_str().unwrap();
        let motivo_esperado = item["motivo"].as_str().unwrap();
        let erro = LinkAbrir::ler(link)
            .err()
            .unwrap_or_else(|| panic!("aceitou um recusado: {motivo_esperado}"));
        assert_eq!(motivo(erro), motivo_esperado, "link: {link}");
    }
}

fn alfabeto_do_link() -> impl Strategy<Value = String> {
    // Pedaços do link, do que é válido e do que quase é, para a leitura ser exercitada.
    "(axiordos://|v[0-9]{1,5}/|abrir\\?|s=|c=|&|/|\\?|=|[a-zA-Z0-9.:_-]|é|😀|%| |#|\\+){0,140}"
}

fn servidor_valido() -> impl Strategy<Value = (String, Option<u16>)> {
    (
        prop::collection::vec("[a-z][a-z0-9]{0,8}", 1..=3),
        "[a-z]{2,6}",
        prop::option::of(1u16..=65535),
    )
        .prop_map(|(rotulos, tld, porta)| {
            let mut nome = rotulos.join(".");
            nome.push('.');
            nome.push_str(&tld);
            (nome, porta)
        })
}

fn codigo_valido() -> impl Strategy<Value = String> {
    (
        "[A-Za-z0-9_-]{42}",
        prop::sample::select(b"AEIMQUYcgkosw048".to_vec()),
    )
        .prop_map(|(inicio, fim)| format!("{inicio}{}", fim as char))
}

proptest! {
    #[test]
    fn leitura_nunca_entra_em_panico(texto in any::<String>()) {
        let _ = LinkAbrir::ler(&texto);
    }

    #[test]
    fn texto_parecido_com_link_nao_entra_em_panico(texto in alfabeto_do_link()) {
        let _ = LinkAbrir::ler(&format!("axiordos://{texto}"));
        let _ = LinkAbrir::ler(&texto);
    }

    #[test]
    fn link_montado_de_partes_validas_devolve_as_mesmas_partes(
        (nome, porta) in servidor_valido(),
        codigo in codigo_valido(),
    ) {
        let s = match porta {
            Some(p) => format!("{nome}:{p}"),
            None => nome.clone(),
        };
        let link = format!("axiordos://v1/abrir?s={s}&c={codigo}");
        let lido = LinkAbrir::ler(&link).map_err(|e| TestCaseError::fail(e.to_string()))?;
        prop_assert_eq!(lido.servidor.nome(), nome.as_str());
        prop_assert_eq!(lido.servidor.porta(), porta.unwrap_or(443));
        prop_assert_eq!(lido.codigo.expor(), codigo.as_str());
    }

    #[test]
    fn caractere_fora_do_alfabeto_sempre_recusa(
        (nome, porta) in servidor_valido(),
        codigo in codigo_valido(),
        posicao in any::<prop::sample::Index>(),
        trocado in prop::sample::select(vec!['%', ' ', '"', '\\', 'é', '#', '+', '\'']),
    ) {
        let s = match porta {
            Some(p) => format!("{nome}:{p}"),
            None => nome.clone(),
        };
        let link = format!("axiordos://v1/abrir?s={s}&c={codigo}");
        let mut caracteres: Vec<char> = link.chars().collect();
        let i = posicao.index(caracteres.len());
        caracteres[i] = trocado;
        let alterado: String = caracteres.into_iter().collect();
        // Depois de `axiordos://v1/` a troca tem de dar `Caractere`; antes disso, basta ser erro.
        // O prefixo é ASCII, então o índice do caractere é também o índice em bytes.
        const PREFIXO: usize = "axiordos://v1/".len();
        if i >= PREFIXO {
            prop_assert_eq!(LinkAbrir::ler(&alterado).err(), Some(ErroLink::Caractere));
        } else {
            prop_assert!(LinkAbrir::ler(&alterado).is_err());
        }
    }

    #[test]
    fn servidor_aceito_relido_do_texto_canonico_da_o_mesmo_valor(
        texto in "[a-z0-9.:-]{0,40}",
    ) {
        if let Ok(servidor) = Servidor::ler(&texto) {
            let relido = Servidor::ler(servidor.como_texto());
            prop_assert_eq!(relido, Ok(servidor));
        }
    }
}
