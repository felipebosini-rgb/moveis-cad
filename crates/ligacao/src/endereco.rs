//! Link `axiordos://` lido com segurança: o servidor (nome e porta) e o código de uso único.
//!
//! Forma aceita: `axiordos://v1/abrir?s=<servidor>&c=<codigo>`. A ordem das conferências está
//! em [`LinkAbrir::ler`]; a primeira falha decide o erro.
//!
//! Por que o último caractere do código é restrito: o código tem 32 bytes aleatórios (256 bits),
//! e 43 caracteres de base64url carregam 258 bits. Os 2 bits que sobram precisam ser zero, o que
//! deixa só os caracteres cujo valor no alfabeto é múltiplo de 4. Assim, cada código tem uma única
//! escrita válida, e um código copiado com um caractere trocado não passa por engano.

#![forbid(unsafe_code)]

use std::fmt;

use serde::{Deserialize, Deserializer, Serialize, Serializer};

/// Tamanho máximo do link inteiro, em bytes.
pub const TAMANHO_MAXIMO_DO_LINK: usize = 300;
/// Tamanho do código de uso único e da sessão: 32 bytes em base64url, sem enchimento.
pub const TAMANHO_DO_SEGREDO: usize = 43;

/// Porta padrão do https: quando é a porta do nome, some do texto canônico.
const PORTA_PADRAO: u16 = 443;
/// Único endereço numérico aceito: o próprio computador, com porta obrigatória.
const NESTE_COMPUTADOR: &str = "127.0.0.1";
/// Caracteres que o último caractere do segredo pode ter: os de índice múltiplo de 4 no alfabeto
/// base64url (A E I M Q U Y c g k o s w 0 4 8).
const ULTIMO_DO_SEGREDO: &[u8] = b"AEIMQUYcgkosw048";
const ESQUEMA: &str = "axiordos:";
const PREFIXO_DO_LINK: &str = "axiordos://";
const CAMINHO_DO_LINK: &str = "/abrir?";

/// O argumento da linha de comando pede o modo link? Começa por `axiordos:`, sem diferença de
/// maiúsculas. Não corta espaço: um argumento com espaço antes não é link.
pub fn parece_link(argumento: &str) -> bool {
    let b = argumento.as_bytes();
    b.len() >= ESQUEMA.len() && b[..ESQUEMA.len()].eq_ignore_ascii_case(ESQUEMA.as_bytes())
}

/// Confere um segredo de 43 caracteres base64url (código de uso único ou sessão).
pub(crate) fn segredo_valido(texto: &str) -> bool {
    let b = texto.as_bytes();
    b.len() == TAMANHO_DO_SEGREDO
        && b.iter()
            .all(|c| c.is_ascii_alphanumeric() || *c == b'-' || *c == b'_')
        && ULTIMO_DO_SEGREDO.contains(&b[TAMANHO_DO_SEGREDO - 1])
}

/// Servidor do marceneiro.app: nome, porta e o texto canônico.
///
/// Só aceita nome de site com pelo menos um ponto (`a.com`), com porta opcional, e o endereço
/// `127.0.0.1` com porta obrigatória. Endereço numérico em geral é recusado, porque o Windows
/// entende vários deles como endereço (`10.0.0.1`, `2130706433`, `0x7f.1`) e nenhuma terminação
/// real de site tem número.
///
/// O nome aceito aqui **não** serve direto como nome de pasta no Windows: `aux.exemplo.com.br`
/// é um nome válido de site, e o tamanho do caminho também pesa. Quem decide o nome da pasta é a
/// cópia de trabalho do programa.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Servidor {
    /// Texto canônico: sem `:443` (é o mesmo servidor de sem porta).
    texto: String,
    /// Nome sem a porta.
    nome: String,
    porta: u16,
}

impl Servidor {
    /// Lê o texto do servidor do link. Ver [`ErroServidor`] para cada recusa.
    pub fn ler(texto: &str) -> Result<Servidor, ErroServidor> {
        if texto.is_empty() {
            return Err(ErroServidor::Vazio);
        }
        if !texto
            .bytes()
            .all(|c| matches!(c, b'a'..=b'z' | b'0'..=b'9' | b'.' | b':' | b'-'))
        {
            return Err(ErroServidor::Caractere);
        }
        let (nome, porta_do_texto) = match texto.split_once(':') {
            None => (texto, None),
            Some((nome, resto)) => {
                if resto.contains(':') {
                    return Err(ErroServidor::Porta);
                }
                (nome, Some(resto))
            }
        };
        let porta = match porta_do_texto {
            None => None,
            Some(p) => Some(porta_de(p).ok_or(ErroServidor::Porta)?),
        };

        if nome == NESTE_COMPUTADOR {
            let porta = porta.ok_or(ErroServidor::PortaObrigatoria)?;
            return Ok(Servidor::montar(nome, porta));
        }

        confere_nome_de_site(nome)?;
        Ok(Servidor::montar(nome, porta.unwrap_or(PORTA_PADRAO)))
    }

    fn montar(nome: &str, porta: u16) -> Servidor {
        // A porta 443 some só nos nomes de site; em 127.0.0.1 ela fica sempre.
        let texto = if nome == NESTE_COMPUTADOR || porta != PORTA_PADRAO {
            format!("{nome}:{porta}")
        } else {
            nome.to_string()
        };
        Servidor {
            texto,
            nome: nome.to_string(),
            porta,
        }
    }

    /// Texto canônico, o mesmo que [`Display`](fmt::Display) escreve.
    pub fn como_texto(&self) -> &str {
        &self.texto
    }

    /// Nome do servidor, sem a porta.
    pub fn nome(&self) -> &str {
        &self.nome
    }

    /// Porta usada; 443 quando o link não traz porta.
    pub fn porta(&self) -> u16 {
        self.porta
    }

    /// `true` só para `127.0.0.1` (o próprio computador).
    pub fn neste_computador(&self) -> bool {
        self.nome == NESTE_COMPUTADOR
    }

    /// Endereço base das rotas do protocolo. Para `127.0.0.1` é `http`; para os demais, `https`.
    pub fn url_base(&self) -> String {
        if self.neste_computador() {
            format!("http://127.0.0.1:{}/axiordos/v1/", self.porta)
        } else {
            format!("https://{}/axiordos/v1/", self.texto)
        }
    }
}

impl fmt::Display for Servidor {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.texto)
    }
}

/// Porta de 1 a 5 dígitos, sem zero à esquerda, de 1 a 65535.
fn porta_de(texto: &str) -> Option<u16> {
    let b = texto.as_bytes();
    if b.is_empty() || b.len() > 5 || !b.iter().all(u8::is_ascii_digit) || b[0] == b'0' {
        return None;
    }
    let n: u32 = texto.parse().ok()?;
    u16::try_from(n).ok()
}

/// Confere um nome de site (sem porta) que não é `127.0.0.1`.
fn confere_nome_de_site(nome: &str) -> Result<(), ErroServidor> {
    if nome.len() > 253 {
        return Err(ErroServidor::Tamanho);
    }
    if !nome.contains('.') {
        return Err(ErroServidor::SemPonto);
    }
    // Rótulo vazio cobre ponto no começo, no fim e dois pontos seguidos.
    for rotulo in nome.split('.') {
        if rotulo.is_empty()
            || rotulo.len() > 63
            || rotulo.starts_with('-')
            || rotulo.ends_with('-')
        {
            return Err(ErroServidor::Rotulo);
        }
    }
    // `xn--` é o prefixo de nome com acento em código IDN: um nome assim pode imitar outro.
    if nome.split('.').any(|rotulo| rotulo.starts_with("xn--")) {
        return Err(ErroServidor::NomeDisfarcado);
    }
    let ultimo = nome.rsplit('.').next().unwrap_or_default();
    if ultimo.len() < 2 || !ultimo.bytes().all(|c| c.is_ascii_lowercase()) {
        return Err(ErroServidor::EnderecoIp);
    }
    Ok(())
}

/// Código de uso único, que o link carrega. Vale como senha de troca: não aparece em `Debug`.
#[derive(Clone, PartialEq, Eq)]
pub struct Codigo(String);

impl Codigo {
    /// Lê o código; `None` se ele não tem 43 caracteres base64url com o último válido.
    pub fn ler(texto: &str) -> Option<Codigo> {
        segredo_valido(texto).then(|| Codigo(texto.to_string()))
    }

    /// O texto do código. Use só para mandar ao servidor; nunca para mostrar ou gravar em log.
    pub fn expor(&self) -> &str {
        &self.0
    }
}

impl fmt::Debug for Codigo {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("Codigo(***)")
    }
}

impl Serialize for Codigo {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        s.serialize_str(&self.0)
    }
}

impl<'de> Deserialize<'de> for Codigo {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        let texto = String::deserialize(d)?;
        Codigo::ler(&texto).ok_or_else(|| serde::de::Error::custom("código inválido"))
    }
}

/// Link `axiordos://v1/abrir?s=...&c=...` já conferido.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LinkAbrir {
    pub servidor: Servidor,
    pub codigo: Codigo,
}

impl LinkAbrir {
    /// Lê o link inteiro. A primeira conferência que falha decide o erro, nesta ordem:
    /// esquema, versão, tamanho, caracteres, forma, servidor e código.
    pub fn ler(texto: &str) -> Result<LinkAbrir, ErroLink> {
        let resto = texto.strip_prefix(PREFIXO_DO_LINK).ok_or(ErroLink::Forma)?;
        // A versão vai até a próxima barra (ou até o fim). Um programa mais novo pode mudar o
        // resto do link: por isso a versão nova é decidida antes de olhar o resto.
        let (versao, depois) = match resto.find('/') {
            Some(i) => (&resto[..i], &resto[i..]),
            None => (resto, ""),
        };
        confere_versao(versao)?;
        if texto.len() > TAMANHO_MAXIMO_DO_LINK {
            return Err(ErroLink::Tamanho);
        }
        if !texto.bytes().all(|c| {
            c.is_ascii_alphanumeric()
                || matches!(c, b'.' | b':' | b'/' | b'?' | b'=' | b'&' | b'-' | b'_')
        }) {
            return Err(ErroLink::Caractere);
        }

        // Exatamente `/abrir?s=<...>&c=<...>`: nenhum `&`, `=`, `?` ou `/` a mais.
        let parametros = depois
            .strip_prefix(CAMINHO_DO_LINK)
            .ok_or(ErroLink::Forma)?;
        let (s, c) = parametros.split_once('&').ok_or(ErroLink::Forma)?;
        let s = s.strip_prefix("s=").ok_or(ErroLink::Forma)?;
        let c = c.strip_prefix("c=").ok_or(ErroLink::Forma)?;
        let sobra = |t: &str| t.contains(['&', '=', '?', '/']);
        if sobra(s) || sobra(c) {
            return Err(ErroLink::Forma);
        }

        let servidor = Servidor::ler(s).map_err(ErroLink::Servidor)?;
        let codigo = Codigo::ler(c).ok_or(ErroLink::Codigo)?;
        Ok(LinkAbrir { servidor, codigo })
    }
}

/// Versão do link: `v1` segue; `v` seguido de 1 a 4 dígitos, sem zero à esquerda e maior que 1,
/// é de um programa mais novo; qualquer outra coisa é forma errada.
fn confere_versao(versao: &str) -> Result<(), ErroLink> {
    let numero = versao.strip_prefix('v').ok_or(ErroLink::Forma)?;
    let b = numero.as_bytes();
    if b.is_empty() || b.len() > 4 || !b.iter().all(u8::is_ascii_digit) || b[0] == b'0' {
        return Err(ErroLink::Forma);
    }
    let n: u32 = numero.parse().map_err(|_| ErroLink::Forma)?;
    if n == 1 {
        Ok(())
    } else {
        Err(ErroLink::VersaoMaisNova)
    }
}

/// Por que o link não vale. Nenhum caso guarda pedaço do texto recebido.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ErroLink {
    /// Versão mais nova que a deste programa.
    VersaoMaisNova,
    /// Link maior que [`TAMANHO_MAXIMO_DO_LINK`].
    Tamanho,
    /// Caractere fora do conjunto permitido.
    Caractere,
    /// Estrutura diferente de `axiordos://v1/abrir?s=...&c=...`.
    Forma,
    /// O servidor do link não vale.
    Servidor(ErroServidor),
    /// O código do link não vale.
    Codigo,
}

impl fmt::Display for ErroLink {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ErroLink::VersaoMaisNova => f.write_str("Este link pede um Axiordos mais novo."),
            ErroLink::Tamanho => f.write_str("O link é longo demais."),
            ErroLink::Caractere => f.write_str("O link tem um caractere que não pode estar nele."),
            ErroLink::Forma => f.write_str("O link não está no formato esperado."),
            ErroLink::Servidor(e) => write!(f, "Endereço do servidor recusado: {e}"),
            ErroLink::Codigo => f.write_str("O código do link não é válido."),
        }
    }
}

impl std::error::Error for ErroLink {}

/// Por que o endereço do servidor não vale. Nenhum caso guarda pedaço do texto recebido.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ErroServidor {
    /// Nada depois de `s=`.
    Vazio,
    /// Nome de site com mais de 253 caracteres.
    Tamanho,
    /// Caractere fora de `a-z 0-9 . : -` (maiúscula inclusive).
    Caractere,
    /// Nome de site sem nenhum ponto.
    SemPonto,
    /// Parte do nome vazia, longa demais, ou com hífen no começo ou no fim.
    Rotulo,
    /// Parte começando por `xn--` (nome com acento que pode imitar outro).
    NomeDisfarcado,
    /// Endereço numérico, ou terminação que não é letras.
    EnderecoIp,
    /// Porta que não é de 1 a 65535, sem zero à esquerda, ou mais de um `:`.
    Porta,
    /// `127.0.0.1` sem porta.
    PortaObrigatoria,
}

impl fmt::Display for ErroServidor {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            ErroServidor::Vazio => "falta o endereço",
            ErroServidor::Tamanho => "o endereço é longo demais",
            ErroServidor::Caractere => {
                "use só letras minúsculas, números, ponto, hífen e dois-pontos"
            }
            ErroServidor::SemPonto => "o endereço precisa ter pelo menos um ponto",
            ErroServidor::Rotulo => "uma parte do endereço está mal formada",
            ErroServidor::NomeDisfarcado => "partes começando por xn-- não são aceitas",
            ErroServidor::EnderecoIp => "endereço numérico (IP) não é aceito; use o nome do site",
            ErroServidor::Porta => "a porta não é válida",
            ErroServidor::PortaObrigatoria => "este computador (127.0.0.1) exige a porta",
        })
    }
}

impl std::error::Error for ErroServidor {}

#[cfg(test)]
mod testes {
    use super::*;

    const SEGREDO: &str = "BBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBB";
    const CODIGO_BOM: &str = "AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA";

    fn link(s: &str, c: &str) -> String {
        format!("axiordos://v1/abrir?s={s}&c={c}")
    }

    #[test]
    fn ultimo_caractere_do_segredo_so_aceita_os_de_bits_zerados() {
        assert!(Codigo::ler(CODIGO_BOM).is_some());
        // 'B' é índice 1 no alfabeto (2 bits de baixa ordem diferentes de zero).
        assert!(Codigo::ler(SEGREDO).is_none());
        assert!(Codigo::ler(&"A".repeat(42)).is_none());
        assert!(Codigo::ler(&format!("{}+", "A".repeat(42))).is_none());
        // '-' é índice 62 (múltiplo de 2, não de 4): recusado. '0' é índice 52: aceito.
        assert!(Codigo::ler(&format!("{}-", "A".repeat(42))).is_none());
        assert!(Codigo::ler(&format!("{}0", "A".repeat(42))).is_some());
    }

    #[test]
    fn debug_do_link_nao_mostra_o_codigo() {
        let l = LinkAbrir::ler(&link("exemplo.marceneiro.app", CODIGO_BOM)).unwrap();
        let texto = format!("{l:?}");
        assert!(!texto.contains(CODIGO_BOM));
        assert!(texto.contains("exemplo.marceneiro.app"));
        assert!(!format!("{:?}", l.codigo).contains(CODIGO_BOM));
    }

    #[test]
    fn mensagens_de_erro_nao_mostram_o_codigo() {
        let erros = [
            ErroLink::VersaoMaisNova,
            ErroLink::Tamanho,
            ErroLink::Caractere,
            ErroLink::Forma,
            ErroLink::Codigo,
            ErroLink::Servidor(ErroServidor::Porta),
        ];
        for e in erros {
            assert!(!e.to_string().contains(SEGREDO));
            assert!(!format!("{e:?}").contains(SEGREDO));
        }
        let servidor = [
            ErroServidor::Vazio,
            ErroServidor::Tamanho,
            ErroServidor::Caractere,
            ErroServidor::SemPonto,
            ErroServidor::Rotulo,
            ErroServidor::NomeDisfarcado,
            ErroServidor::EnderecoIp,
            ErroServidor::Porta,
            ErroServidor::PortaObrigatoria,
        ];
        for e in servidor {
            assert!(!e.to_string().contains(SEGREDO));
            assert!(!format!("{e:?}").contains(SEGREDO));
        }
        let ruim = link("exemplo.marceneiro.app", SEGREDO);
        let erro = LinkAbrir::ler(&ruim).unwrap_err();
        assert!(!erro.to_string().contains(SEGREDO));
        assert!(!format!("{erro:?}").contains(SEGREDO));
    }

    #[test]
    fn versao_e_forma_do_link() {
        assert_eq!(
            LinkAbrir::ler(&format!("axiordos://v2/abrir?s=a.com&c={CODIGO_BOM}")),
            Err(ErroLink::VersaoMaisNova)
        );
        // Versão mais nova vence até do resto estranho ou comprido.
        assert_eq!(
            LinkAbrir::ler("axiordos://v9999/qualquer coisa muito longa"),
            Err(ErroLink::VersaoMaisNova)
        );
        assert_eq!(
            LinkAbrir::ler(&format!("axiordos://v01/abrir?s=a.com&c={CODIGO_BOM}")),
            Err(ErroLink::Forma)
        );
        assert_eq!(
            LinkAbrir::ler(&format!("AXIORDOS://v1/abrir?s=a.com&c={CODIGO_BOM}")),
            Err(ErroLink::Forma)
        );
        assert_eq!(
            LinkAbrir::ler(&format!("axiordos://v1/abrir?c={CODIGO_BOM}&s=a.com")),
            Err(ErroLink::Forma)
        );
        assert_eq!(
            LinkAbrir::ler(&format!("axiordos://v1/abrir?s=a.com&c={CODIGO_BOM}&x=1")),
            Err(ErroLink::Forma)
        );
        assert_eq!(
            LinkAbrir::ler(&format!("axiordos://v1/abrir?s=a.com/b&c={CODIGO_BOM}")),
            Err(ErroLink::Forma)
        );
    }

    #[test]
    fn tamanho_do_link_no_limite_e_um_acima() {
        // Link = 22 (`axiordos://v1/abrir?s=`) + servidor + 3 (`&c=`) + 43 (código): servidor de 232.
        let rotulo = "a".repeat(63);
        let s = format!("{rotulo}.{rotulo}.{rotulo}.{}.com", "a".repeat(36));
        let no_limite = link(&s, CODIGO_BOM);
        assert_eq!(no_limite.len(), TAMANHO_MAXIMO_DO_LINK);
        assert!(LinkAbrir::ler(&no_limite).is_ok());
        let acima = link(&format!("{s}a"), CODIGO_BOM);
        assert_eq!(acima.len(), TAMANHO_MAXIMO_DO_LINK + 1);
        assert_eq!(LinkAbrir::ler(&acima), Err(ErroLink::Tamanho));
    }

    #[test]
    fn servidor_porta_e_texto_canonico() {
        let com_443 = Servidor::ler("a.com:443").unwrap();
        assert_eq!(com_443, Servidor::ler("a.com").unwrap());
        assert_eq!(com_443.como_texto(), "a.com");
        assert_eq!(com_443.porta(), 443);
        assert_eq!(Servidor::ler("a.com:80").unwrap().como_texto(), "a.com:80");
        assert_eq!(
            Servidor::ler("a.com:80").unwrap().url_base(),
            "https://a.com:80/axiordos/v1/"
        );
        let local = Servidor::ler("127.0.0.1:443").unwrap();
        assert_eq!(local.como_texto(), "127.0.0.1:443");
        assert!(local.neste_computador());
        assert_eq!(local.url_base(), "http://127.0.0.1:443/axiordos/v1/");
    }

    #[test]
    fn servidor_recusas_por_motivo() {
        let caso = |t: &str| Servidor::ler(t).unwrap_err();
        assert_eq!(caso(""), ErroServidor::Vazio);
        assert_eq!(caso("A.com"), ErroServidor::Caractere);
        assert_eq!(caso("a.com:0"), ErroServidor::Porta);
        assert_eq!(caso("a.com:065"), ErroServidor::Porta);
        assert_eq!(caso("a.com:65536"), ErroServidor::Porta);
        assert_eq!(caso("a.com:1:2"), ErroServidor::Porta);
        assert_eq!(caso("localhost"), ErroServidor::SemPonto);
        assert_eq!(caso("a..com"), ErroServidor::Rotulo);
        assert_eq!(caso("a.com."), ErroServidor::Rotulo);
        assert_eq!(caso("-a.com"), ErroServidor::Rotulo);
        assert_eq!(caso("a-.com"), ErroServidor::Rotulo);
        assert_eq!(
            caso(&format!("{}.com", "a".repeat(64))),
            ErroServidor::Rotulo
        );
        assert_eq!(caso("xn--a.com"), ErroServidor::NomeDisfarcado);
        assert_eq!(caso("a.xn--p1ai"), ErroServidor::NomeDisfarcado);
        assert_eq!(caso("10.0.0.1"), ErroServidor::EnderecoIp);
        assert_eq!(caso("0x7f.1"), ErroServidor::EnderecoIp);
        assert_eq!(caso("127.0.0.1"), ErroServidor::PortaObrigatoria);
        assert_eq!(caso("127.0.0.1:0"), ErroServidor::Porta);
        let r = "a".repeat(63);
        let longo = format!("{r}.{r}.{r}.{r}.com");
        assert_eq!(caso(&longo), ErroServidor::Tamanho);
    }

    #[test]
    fn parece_link_pede_o_esquema_sem_diferenca_de_maiusculas() {
        for argumento in ["axiordos:", "AXIORDOS://x", "Axiordos:x"] {
            assert!(parece_link(argumento), "{argumento}");
        }
        for argumento in [" axiordos:", "axiordos", "", "é", "C:\\a.axarq"] {
            assert!(!parece_link(argumento), "{argumento:?}");
        }
    }

    #[test]
    fn nome_com_253_caracteres_e_aceito() {
        let rotulo = "a".repeat(63);
        let nome = format!("{rotulo}.{rotulo}.{rotulo}.{}", "a".repeat(61));
        assert_eq!(nome.len(), 253);
        assert!(Servidor::ler(&nome).is_ok());
        assert_eq!(
            Servidor::ler(&format!("{nome}a")).unwrap_err(),
            ErroServidor::Tamanho
        );
    }
}
