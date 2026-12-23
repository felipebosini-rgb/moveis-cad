//! Manifesto do acervo (`acervo/acervo.json`): tipos, limites e validação.
//!
//! O manifesto é a fonte de verdade: cada item registra origem, licença, autor, o que foi alterado
//! e cada arquivo com sha256 e tamanho. [`validar_manifesto`] recusa tudo o que não obedece às
//! regras, e a mensagem diz qual item e por quê. Nenhum arquivo é aberto aqui: isso é da pasta.

use std::collections::HashSet;

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use crate::erro::ErroAcervo;

/// Versão do formato do manifesto. Quem não souber ler esta versão recusa o arquivo.
pub const FORMATO: u32 = 1;
/// Códigos SPDX aceitos. Qualquer outra licença é recusada.
pub const LICENCAS_PERMITIDAS: [&str; 2] = ["CC0-1.0", "Apache-2.0"];
/// Soma dos tamanhos de todos os arquivos do pacote principal (`acervo/`): 600 MiB (Felipe, card de 10/12/2026: tudo em 2K e teto maior).
pub const TETO_TOTAL_BYTES: u64 = 600 * 1024 * 1024;
/// Soma dos tamanhos de todos os arquivos do pacote de objetos (`acervo-objetos/`): 400 MiB.
pub const TETO_OBJETOS_BYTES: u64 = 400 * 1024 * 1024;
/// Tamanho máximo de um GLB no pacote de objetos: 3 MiB (o pacote principal aceita até [`ARQUIVO_MAXIMO_BYTES`]).
pub const GLB_OBJETO_MAXIMO_BYTES: u64 = 3 * 1024 * 1024;
/// Começo da versão do pacote de objetos (`acervo-objetos-v1`). Versão que não começa assim é do pacote principal.
pub const PREFIXO_VERSAO_OBJETOS: &str = "acervo-objetos-";
/// Começo da versão do pacote extra (`acervo-extra-v1`): só objetos, só CC-BY-4.0, com crédito.
pub const PREFIXO_VERSAO_EXTRA: &str = "acervo-extra-";
/// Teto da soma dos arquivos do pacote extra: 400 MiB, como o de objetos.
pub const TETO_EXTRA_BYTES: u64 = 400 * 1024 * 1024;
/// Código SPDX da única licença do pacote extra. Exige crédito (autor, título, link, alterações).
pub const LICENCA_CC_BY: &str = "CC-BY-4.0";
/// Tamanho máximo de um arquivo.
pub const ARQUIVO_MAXIMO_BYTES: u64 = 64 * 1024 * 1024;

/// Qual pacote do acervo é: o principal (`acervo/`, materiais, céus, objetos de decoração), o de
/// objetos (`acervo-objetos/`, objetos da biblioteca com subcategoria, apoio, medida e miniatura) ou o
/// extra (`acervo-extra/`, só objetos sob CC-BY-4.0, com crédito). Deduzido da `versao` do manifesto.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum TipoDePacote {
    Principal,
    Objetos,
    Extra,
}

impl TipoDePacote {
    /// Todos os tipos, na ordem em que os pacotes aparecem no programa (Principal, Objetos e Extra).
    pub const TODOS: [TipoDePacote; 3] = [
        TipoDePacote::Principal,
        TipoDePacote::Objetos,
        TipoDePacote::Extra,
    ];

    /// Tipo de pacote pela versão do manifesto: `acervo-objetos-…` é Objetos, `acervo-extra-…` é Extra; o
    /// resto é Principal.
    pub fn da_versao(versao: &str) -> Self {
        if versao.starts_with(PREFIXO_VERSAO_EXTRA) {
            Self::Extra
        } else if versao.starts_with(PREFIXO_VERSAO_OBJETOS) {
            Self::Objetos
        } else {
            Self::Principal
        }
    }

    /// Teto da soma dos tamanhos dos arquivos deste tipo.
    pub fn teto_bytes(self) -> u64 {
        match self {
            Self::Principal => TETO_TOTAL_BYTES,
            Self::Objetos => TETO_OBJETOS_BYTES,
            Self::Extra => TETO_EXTRA_BYTES,
        }
    }

    /// Nome da pasta do pacote, ao lado do executável (e na raiz do repositório, em depuração).
    pub fn nome_da_pasta(self) -> &'static str {
        match self {
            Self::Principal => "acervo",
            Self::Objetos => "acervo-objetos",
            Self::Extra => "acervo-extra",
        }
    }

    /// Rótulo em português, para mensagens e para a tela.
    pub fn rotulo(self) -> &'static str {
        match self {
            Self::Principal => "acervo",
            Self::Objetos => "acervo de objetos",
            Self::Extra => "acervo extra",
        }
    }
}

/// Textos de licença que a pasta de cada tipo tem sempre. Sem eles a pasta não abre. O pacote extra
/// tem só o da CC-BY-4.0.
pub fn textos_de_licenca_da_pasta(tipo: TipoDePacote) -> &'static [&'static str] {
    match tipo {
        TipoDePacote::Principal | TipoDePacote::Objetos => {
            &["LICENCAS/CC0-1.0.txt", "LICENCAS/Apache-2.0.txt"]
        }
        TipoDePacote::Extra => &["LICENCAS/CC-BY-4.0.txt"],
    }
}
/// Tamanho máximo do próprio `acervo.json` antes de ser analisado.
pub const MANIFESTO_MAXIMO_BYTES: usize = 4 * 1024 * 1024;
/// Número máximo de itens no manifesto.
pub const ITENS_MAXIMOS: usize = 2000;
/// Número máximo de arquivos no manifesto (limite do pacote do instalador).
pub const ARQUIVOS_MAXIMOS: usize = 2000;

const TAMANHO_MM_MINIMO: f64 = 10.0;
const TAMANHO_MM_MAXIMO: f64 = 20_000.0;
/// Menor lado da caixa de um objeto (`medida_mm`): 1 mm. Um objeto de 10 mm (um botão) é aceito.
pub(crate) const MEDIDA_OBJETO_MM_MINIMO: f64 = 1.0;
/// Maior lado da caixa de um objeto (`medida_mm`): 20 m. Também usado pela curadoria.
pub(crate) const MEDIDA_OBJETO_MM_MAXIMO: f64 = 20_000.0;

/// Manifesto inteiro: formato, versão do acervo e os itens.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Manifesto {
    pub formato: u32,
    /// Ex.: `acervo-v1`. Vira o nome do ZIP da release.
    pub versao: String,
    pub itens: Vec<Item>,
}

impl Manifesto {
    /// Tipo de pacote deste manifesto (deduzido da `versao`).
    pub fn tipo(&self) -> TipoDePacote {
        TipoDePacote::da_versao(&self.versao)
    }
}

/// Um item do acervo: um material, um céu ou um objeto, com o registro completo da origem.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Item {
    /// `fonte/codigo`, ex.: `ambientcg/Wood049` ou `polyhaven/quarry_01`.
    pub id: String,
    /// Revisão do item (1 ou mais). Sobe quando algum arquivo muda.
    pub revisao: u32,
    /// Nome em português, para a interface.
    pub nome: String,
    pub categoria: Categoria,
    /// Nome de quem publicou, ex.: "Poly Haven" ou "ambientCG".
    pub fonte: String,
    /// Página de origem (https).
    pub url: String,
    pub autor: String,
    /// Código SPDX: `CC0-1.0` ou `Apache-2.0` (no pacote extra, `CC-BY-4.0`).
    pub licenca: String,
    /// Título da obra original, em CC-BY-4.0 (obrigatório ali). Campo opcional no formato.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub titulo_original: Option<String>,
    /// Aviso que o licenciador pôs junto da obra (copyright, isenção de garantia), em texto, até 600
    /// caracteres. Campo opcional: o crédito do objeto o leva e a tela e a cópia o mostram.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub aviso_do_licenciador: Option<String>,
    /// Caminho relativo a `acervo/` do texto de aviso (NOTICE). Obrigatório em Apache-2.0.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub aviso: Option<String>,
    /// Data em que o original foi obtido, `AAAA-MM-DD`.
    pub obtido_em: String,
    pub arquivos: Vec<ArquivoDoItem>,
    /// Tamanho físico do material em milímetros (largura, altura). Obrigatório em materiais com imagem.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tamanho_mm: Option<[f64; 2]>,
    /// Valores físicos (PBR) do material, quando houver.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub valores: Option<Valores>,
    /// O que foi mudado no original. Pode ser "sem alteração", nunca vazio.
    pub alterado: String,
    /// Subcategoria do objeto (só em `Categoria::Objeto`). Opcional na leitura.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub subcategoria: Option<Subcategoria>,
    /// Caixa do modelo como o programa o insere: largura (X), profundidade (Y) e altura (Z), em mm, com Z
    /// para cima. Só em `Categoria::Objeto`; cada lado em [1, 20000].
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub medida_mm: Option<[f64; 3]>,
    /// Onde o objeto se apoia (só em `Categoria::Objeto`). Opcional na leitura.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub apoio: Option<Apoio>,
}

/// Subcategoria de um objeto do acervo (nome em minúsculas, como no JSON). A ordem é a da tela.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Subcategoria {
    Sofa,
    Cadeira,
    Mesa,
    Cama,
    Armario,
    Luminaria,
    Planta,
    Eletro,
    Louca,
    Tapete,
    Decoracao,
}

impl Subcategoria {
    /// Todas as subcategorias, na ordem do enum (a ordem em que a tela as mostra).
    pub const TODAS: [Subcategoria; 11] = [
        Self::Sofa,
        Self::Cadeira,
        Self::Mesa,
        Self::Cama,
        Self::Armario,
        Self::Luminaria,
        Self::Planta,
        Self::Eletro,
        Self::Louca,
        Self::Tapete,
        Self::Decoracao,
    ];

    /// Nome da subcategoria como aparece no JSON.
    pub fn nome(self) -> &'static str {
        match self {
            Self::Sofa => "sofa",
            Self::Cadeira => "cadeira",
            Self::Mesa => "mesa",
            Self::Cama => "cama",
            Self::Armario => "armario",
            Self::Luminaria => "luminaria",
            Self::Planta => "planta",
            Self::Eletro => "eletro",
            Self::Louca => "louca",
            Self::Tapete => "tapete",
            Self::Decoracao => "decoracao",
        }
    }

    /// Rótulo em português, para a interface.
    pub fn rotulo(self) -> &'static str {
        match self {
            Self::Sofa => "Sofás e poltronas",
            Self::Cadeira => "Cadeiras e bancos",
            Self::Mesa => "Mesas",
            Self::Cama => "Camas",
            Self::Armario => "Armários e estantes",
            Self::Luminaria => "Luminárias",
            Self::Planta => "Plantas",
            Self::Eletro => "Eletros e eletrônicos",
            Self::Louca => "Louças e metais",
            Self::Tapete => "Tapetes",
            Self::Decoracao => "Decoração",
        }
    }
}

/// Onde um objeto se apoia no ambiente. Nome em minúsculas, como no JSON.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Apoio {
    Chao,
    Parede,
    Teto,
    Bancada,
}

impl Apoio {
    /// Rótulo em português, para a interface.
    pub fn rotulo(self) -> &'static str {
        match self {
            Self::Chao => "Chão",
            Self::Parede => "Parede",
            Self::Teto => "Teto",
            Self::Bancada => "Bancada ou mesa",
        }
    }
}

/// Categoria do item (nome em minúsculas, sem acento, como no JSON).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Categoria {
    Madeira,
    Pedra,
    Piso,
    Parede,
    Metal,
    Vidro,
    Tecido,
    Plastico,
    Ceu,
    Objeto,
    Valores,
}

/// Papel de um arquivo dentro do item.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Papel {
    Cor,
    Relevo,
    Rugosidade,
    Miniatura,
    Ceu,
    Objeto,
    Valores,
}

/// Um arquivo registrado: caminho relativo a `acervo/` (com `/`), papel, sha256 e tamanho exato.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ArquivoDoItem {
    pub caminho: String,
    pub papel: Papel,
    /// sha256 em 64 caracteres hexadecimais minúsculos.
    pub sha256: String,
    pub bytes: u64,
}

/// Valores físicos de um material. Todos opcionais; cada um tem uma faixa.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Valores {
    /// Rugosidade física, em [0, 1].
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rugosidade: Option<f64>,
    /// Metalicidade, em [0, 1].
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub metal: Option<f64>,
    /// Transparência, em [0, 1].
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub transparencia: Option<f64>,
    /// Índice de refração, em [1, 3].
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub indice_refracao: Option<f64>,
}

impl Categoria {
    /// Material: tem cor, relevo e rugosidade, com tamanho físico. Céu, objeto e valores não são.
    pub fn e_material(self) -> bool {
        matches!(
            self,
            Self::Madeira
                | Self::Pedra
                | Self::Piso
                | Self::Parede
                | Self::Metal
                | Self::Vidro
                | Self::Tecido
                | Self::Plastico
        )
    }

    /// Se materiais desta categoria podem ser aplicados no piso de um cômodo (`piso`, `pedra`, `madeira`).
    pub fn serve_para_piso(self) -> bool {
        matches!(self, Self::Piso | Self::Pedra | Self::Madeira)
    }

    /// Se materiais desta categoria podem ser aplicados no forro de um cômodo (`parede`, `pedra`).
    pub fn serve_para_forro(self) -> bool {
        matches!(self, Self::Parede | Self::Pedra)
    }

    /// Nome da categoria como aparece no JSON.
    pub fn nome(self) -> &'static str {
        match self {
            Self::Madeira => "madeira",
            Self::Pedra => "pedra",
            Self::Piso => "piso",
            Self::Parede => "parede",
            Self::Metal => "metal",
            Self::Vidro => "vidro",
            Self::Tecido => "tecido",
            Self::Plastico => "plastico",
            Self::Ceu => "ceu",
            Self::Objeto => "objeto",
            Self::Valores => "valores",
        }
    }
}

impl Papel {
    /// Nome do papel como aparece no JSON.
    pub fn nome(self) -> &'static str {
        match self {
            Self::Cor => "cor",
            Self::Relevo => "relevo",
            Self::Rugosidade => "rugosidade",
            Self::Miniatura => "miniatura",
            Self::Ceu => "ceu",
            Self::Objeto => "objeto",
            Self::Valores => "valores",
        }
    }

    /// Extensões aceitas para o papel (minúsculas).
    fn extensoes(self) -> &'static [&'static str] {
        match self {
            Self::Cor | Self::Relevo | Self::Rugosidade | Self::Miniatura => {
                &["jpg", "jpeg", "png"]
            }
            Self::Ceu => &["hdr"],
            Self::Objeto => &["glb"],
            Self::Valores => &["json"],
        }
    }
}

/// Lê o manifesto de bytes: recusa acima do limite antes de analisar, depois valida tudo.
/// JSON inválido vira erro (nunca pânico).
pub fn ler_manifesto(bytes: &[u8]) -> Result<Manifesto, ErroAcervo> {
    if bytes.len() > MANIFESTO_MAXIMO_BYTES {
        return Err(ErroAcervo::Manifesto(format!(
            "tem {} bytes, acima do limite de {MANIFESTO_MAXIMO_BYTES}",
            bytes.len()
        )));
    }
    let manifesto: Manifesto = serde_json::from_slice(bytes)
        .map_err(|erro| ErroAcervo::Manifesto(format!("JSON inválido: {erro}")))?;
    validar_manifesto(&manifesto)?;
    Ok(manifesto)
}

/// Confere todas as regras do manifesto. Na primeira violação, devolve o item e o motivo.
pub fn validar_manifesto(manifesto: &Manifesto) -> Result<(), ErroAcervo> {
    conferir_manifesto(manifesto).map_err(ErroAcervo::Manifesto)
}

/// sha256 de bytes em hexadecimal minúsculo (64 caracteres).
pub fn sha256_hex(bytes: &[u8]) -> String {
    hexadecimal(&Sha256::digest(bytes))
}

pub(crate) fn hexadecimal(bytes: &[u8]) -> String {
    const DIGITOS: &[u8; 16] = b"0123456789abcdef";
    let mut texto = String::with_capacity(bytes.len() * 2);
    for b in bytes {
        texto.push(char::from(DIGITOS[usize::from(b >> 4)]));
        texto.push(char::from(DIGITOS[usize::from(b & 0x0f)]));
    }
    texto
}

fn conferir_manifesto(m: &Manifesto) -> Result<(), String> {
    let tipo = m.tipo();
    if m.formato != FORMATO {
        return Err(format!(
            "formato {} não é aceito (o esperado é {FORMATO})",
            m.formato
        ));
    }
    validar_versao(&m.versao)?;
    if m.itens.is_empty() {
        return Err("o manifesto não tem nenhum item".into());
    }
    if m.itens.len() > ITENS_MAXIMOS {
        return Err(format!(
            "{} itens, acima do limite de {ITENS_MAXIMOS}",
            m.itens.len()
        ));
    }

    let mut ids = HashSet::new();
    let mut caminhos = HashSet::new();
    let mut total_arquivos = 0usize;
    let mut total_bytes = 0u64;
    for item in &m.itens {
        validar_item(item, tipo).map_err(|erro| format!("item \"{}\": {erro}", item.id))?;
        if !ids.insert(item.id.as_str()) {
            return Err(format!("id duplicado: {}", item.id));
        }
        for arquivo in &item.arquivos {
            if !caminhos.insert(arquivo.caminho.to_ascii_lowercase()) {
                return Err(format!(
                    "caminho repetido (sem diferenciar maiúsculas): {}",
                    arquivo.caminho
                ));
            }
            total_bytes = total_bytes
                .checked_add(arquivo.bytes)
                .ok_or_else(|| "a soma dos tamanhos estoura".to_string())?;
        }
        total_arquivos += item.arquivos.len();
    }
    // Um caminho não pode ser arquivo e, ao mesmo tempo, pasta de outro (nos dois sentidos).
    // `caminhos` já tem os caminhos em minúsculas; cada prefixo de pasta de um arquivo é conferido contra ele.
    for item in &m.itens {
        for arquivo in &item.arquivos {
            let partes: Vec<&str> = arquivo.caminho.split('/').collect();
            for fim in 1..partes.len() {
                let pasta = partes[..fim].join("/").to_lowercase();
                if caminhos.contains(&pasta) {
                    return Err(format!(
                        "{} é arquivo e pasta ao mesmo tempo (outro arquivo do manifesto usa o mesmo caminho como pasta)",
                        arquivo.caminho
                    ));
                }
            }
        }
    }
    if total_arquivos > ARQUIVOS_MAXIMOS {
        return Err(format!(
            "{total_arquivos} arquivos, acima do limite de {ARQUIVOS_MAXIMOS}"
        ));
    }
    if total_bytes > tipo.teto_bytes() {
        return Err(format!(
            "a soma dos arquivos ({total_bytes} bytes) passa do teto de {} bytes",
            tipo.teto_bytes()
        ));
    }
    Ok(())
}

fn validar_versao(versao: &str) -> Result<(), String> {
    let valida = !versao.is_empty()
        && versao.len() <= 40
        && versao
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || matches!(c, '.' | '-'));
    if valida {
        Ok(())
    } else {
        Err("versão do acervo: use só letras minúsculas, dígitos, ponto e hífen (até 40)".into())
    }
}

/// Regras de um item. A mensagem de erro não leva o id: quem chama o põe na frente.
fn validar_item(item: &Item, tipo: TipoDePacote) -> Result<(), String> {
    validar_id(&item.id)?;
    if item.revisao == 0 {
        return Err("revisão deve ser 1 ou mais".into());
    }
    validar_texto("nome", &item.nome, 120)?;
    validar_texto("fonte", &item.fonte, 300)?;
    validar_texto("autor", &item.autor, 300)?;
    validar_texto("alterado", &item.alterado, 600)?;
    validar_url(&item.url)?;
    validar_licenca_do_tipo(item, tipo)?;
    if let Some(titulo) = &item.titulo_original {
        validar_texto("titulo_original", titulo, 300)?;
    }
    if let Some(aviso) = &item.aviso_do_licenciador {
        validar_texto("aviso_do_licenciador", aviso, 600)?;
    }
    validar_aviso(item)?;
    validar_data(&item.obtido_em)?;
    if let Some(tamanho) = item.tamanho_mm {
        validar_tamanho(tamanho)?;
    }
    if let Some(valores) = &item.valores {
        validar_valores(valores)?;
    }
    validar_campos_de_objeto(item)?;
    for arquivo in &item.arquivos {
        validar_arquivo(arquivo, item.categoria)?;
    }
    validar_coerencia(item)?;
    if matches!(tipo, TipoDePacote::Objetos | TipoDePacote::Extra) {
        validar_item_do_pacote_de_objetos(item)?;
    }
    if item.licenca == LICENCA_CC_BY {
        validar_credito_cc_by(item)?;
    }
    Ok(())
}

/// Licença do item conforme o pacote: Principal e Objetos aceitam CC0 e Apache (e recusam CC-BY); o
/// extra aceita só CC-BY-4.0.
fn validar_licenca_do_tipo(item: &Item, tipo: TipoDePacote) -> Result<(), String> {
    let licenca = item.licenca.as_str();
    if tipo == TipoDePacote::Extra {
        return if licenca == LICENCA_CC_BY {
            Ok(())
        } else {
            Err(format!(
                "licença \"{licenca}\" não é aceita no acervo extra (use CC-BY-4.0, exatamente assim)"
            ))
        };
    }
    if licenca == LICENCA_CC_BY {
        return Err(
            "licença CC-BY-4.0 só vale no acervo extra (acervo-extra/), que leva crédito".into(),
        );
    }
    if LICENCAS_PERMITIDAS.contains(&licenca) {
        return Ok(());
    }
    Err(format!(
        "licença \"{licenca}\" não é aceita (use CC0-1.0 ou Apache-2.0, exatamente assim)"
    ))
}

/// Crédito que a CC-BY-4.0 exige: autor real (não genérico, nem o da fonte), título da obra original
/// e alterações descritas. A url https e o `alterado` não vazio já são conferidos antes, em [`validar_item`].
fn validar_credito_cc_by(item: &Item) -> Result<(), String> {
    const GENERICOS: [&str; 13] = [
        "desconhecido",
        "desconhecida",
        "vários",
        "vários autores",
        "varios",
        "varios autores",
        "anônimo",
        "anônima",
        "anonimo",
        "autor desconhecido",
        "unknown",
        "anonymous",
        "n/a",
    ];
    let autor = item.autor.trim().to_lowercase();
    if GENERICOS.contains(&autor.as_str()) || !autor.chars().any(char::is_alphabetic) {
        return Err(format!(
            "CC-BY-4.0 exige o autor real da obra: \"{}\" não serve",
            item.autor
        ));
    }
    if autor == item.fonte.trim().to_lowercase() {
        return Err(
            "CC-BY-4.0 exige o autor da obra, e o autor não pode ser igual à fonte (o site)".into(),
        );
    }
    if !item.alterado.chars().any(char::is_alphabetic) {
        return Err(
            "CC-BY-4.0 exige a descrição do que foi alterado (não pode ser um traço)".into(),
        );
    }
    match &item.titulo_original {
        None => Err(
            "CC-BY-4.0 exige titulo_original (o título da obra original, sem alterações)".into(),
        ),
        Some(titulo) => validar_texto("titulo_original", titulo, 300),
    }
}

/// Regras só do pacote de objetos: só `Categoria::Objeto`, com subcategoria, apoio, medida e miniatura
/// (uma), e o GLB de até 3 MiB. O pacote principal não exige nada disso.
fn validar_item_do_pacote_de_objetos(item: &Item) -> Result<(), String> {
    if item.categoria != Categoria::Objeto {
        return Err("o pacote de objetos só traz objetos (categoria objeto)".into());
    }
    if item.subcategoria.is_none() {
        return Err("objeto sem subcategoria (obrigatória no pacote de objetos)".into());
    }
    if item.apoio.is_none() {
        return Err("objeto sem apoio (obrigatório no pacote de objetos)".into());
    }
    if item.medida_mm.is_none() {
        return Err("objeto sem medida_mm (obrigatória no pacote de objetos)".into());
    }
    let miniaturas = item
        .arquivos
        .iter()
        .filter(|a| a.papel == Papel::Miniatura)
        .count();
    if miniaturas != 1 {
        return Err(format!(
            "objeto precisa de exatamente 1 miniatura no pacote de objetos (tem {miniaturas})"
        ));
    }
    for arquivo in item.arquivos.iter().filter(|a| a.papel == Papel::Objeto) {
        if arquivo.bytes > GLB_OBJETO_MAXIMO_BYTES {
            return Err(format!(
                "{} tem {} bytes: o GLB de objeto passa de 3 MiB ({GLB_OBJETO_MAXIMO_BYTES} bytes)",
                arquivo.caminho, arquivo.bytes
            ));
        }
    }
    Ok(())
}

/// Subcategoria, apoio e medida só valem para objeto. A medida tem cada lado finito, em [1, 20000] mm.
fn validar_campos_de_objeto(item: &Item) -> Result<(), String> {
    if item.categoria != Categoria::Objeto {
        if item.subcategoria.is_some() || item.apoio.is_some() || item.medida_mm.is_some() {
            return Err(
                "subcategoria, apoio e medida_mm só valem para objeto (categoria objeto)".into(),
            );
        }
        return Ok(());
    }
    if let Some(medida) = item.medida_mm {
        for lado in medida {
            let valido = lado.is_finite()
                && (MEDIDA_OBJETO_MM_MINIMO..=MEDIDA_OBJETO_MM_MAXIMO).contains(&lado);
            if !valido {
                return Err(format!(
                    "medida_mm {lado} fora da faixa [{MEDIDA_OBJETO_MM_MINIMO}, {MEDIDA_OBJETO_MM_MAXIMO}] mm"
                ));
            }
        }
    }
    Ok(())
}

pub(crate) fn validar_id(id: &str) -> Result<(), String> {
    if id.len() > 100 {
        return Err("id com mais de 100 caracteres".into());
    }
    let partes: Vec<&str> = id.split('/').collect();
    let [fonte, codigo] = partes[..] else {
        return Err("id deve ter exatamente uma barra: fonte/codigo".into());
    };
    let fonte_valida = !fonte.is_empty()
        && fonte
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-');
    if !fonte_valida {
        return Err("a fonte do id usa só letras minúsculas, dígitos e hífen".into());
    }
    let codigo_valido = !codigo.is_empty()
        && !codigo.starts_with('.')
        && codigo
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '.' | '-'));
    if !codigo_valido {
        return Err("o código do id usa letras, dígitos, _, . e -, e não começa com ponto".into());
    }
    Ok(())
}

fn validar_texto(campo: &str, valor: &str, maximo: usize) -> Result<(), String> {
    if valor.trim().is_empty() {
        return Err(format!("{campo} não pode ficar vazio"));
    }
    if valor.chars().count() > maximo {
        return Err(format!("{campo} tem mais de {maximo} caracteres"));
    }
    if valor.chars().any(char::is_control) {
        return Err(format!("{campo} tem caractere de controle"));
    }
    if valor.chars().any(caractere_de_formatacao_invisivel) {
        return Err(format!(
            "{campo} tem caractere de formatação de direção ou invisível (bidi, U+FEFF)"
        ));
    }
    Ok(())
}

/// Marcas de direção (bidi), largura zero, separadores de linha e BOM: mudam a ordem de leitura ou somem
/// na tela, então não entram em texto exibido. A mesma lista vale no modelo (leitura do crédito).
fn caractere_de_formatacao_invisivel(c: char) -> bool {
    matches!(
        c,
        '\u{061C}'
            | '\u{200B}'..='\u{200F}'
            | '\u{202A}'..='\u{202E}'
            | '\u{2028}'
            | '\u{2029}'
            | '\u{2066}'..='\u{2069}'
            | '\u{FEFF}'
    )
}

/// Url de página de origem: https, até 300 caracteres, só ASCII (sem espaço, sem caractere de controle
/// e sem caractere que se confunda com outro), e sem `@` no servidor (`https://site@outro/` engana).
fn validar_url(url: &str) -> Result<(), String> {
    let prefixo = "https://";
    let sem_prefixo = url.strip_prefix(prefixo).unwrap_or("");
    let servidor = sem_prefixo.split('/').next().unwrap_or("");
    let valida = url.starts_with(prefixo)
        && url.len() > prefixo.len()
        && url.len() <= 300
        && url.is_ascii()
        && !url.chars().any(|c| c.is_whitespace() || c.is_control())
        && !servidor.is_empty()
        && !servidor.contains('@');
    if valida {
        Ok(())
    } else {
        Err(
            "url precisa começar com https://, ser só ASCII, não ter espaços nem @ no servidor"
                .into(),
        )
    }
}

fn validar_aviso(item: &Item) -> Result<(), String> {
    match (item.licenca.as_str(), &item.aviso) {
        ("Apache-2.0", None) => Err("licença Apache-2.0 exige o campo aviso".into()),
        (_, Some(aviso)) => validar_arquivo_de_aviso(aviso),
        _ => Ok(()),
    }
}

/// Aviso (NOTICE ou texto de terceiros): `LICENCAS/<nome>.txt`, direto na pasta, com nome ASCII seguro.
/// Não pode ser um dos textos de licença que a própria pasta já tem.
fn validar_arquivo_de_aviso(aviso: &str) -> Result<(), String> {
    validar_caminho_arquivo(aviso).map_err(|motivo| format!("aviso {aviso}: {motivo}"))?;
    let nome = aviso
        .strip_prefix("LICENCAS/")
        .ok_or_else(|| format!("aviso {aviso} precisa estar em LICENCAS/"))?;
    let base = nome
        .strip_suffix(".txt")
        .ok_or_else(|| format!("aviso {aviso} precisa ter extensão .txt"))?;
    let base_valida = base.starts_with(|c: char| c.is_ascii_alphanumeric())
        && base
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'.' | b'-'));
    if !base_valida {
        return Err(format!(
            "aviso {aviso}: o nome precisa ser ASCII seguro (A-Z, a-z, 0-9, _, . e -) e ficar direto em LICENCAS/, sem subpasta"
        ));
    }
    if TipoDePacote::TODOS
        .into_iter()
        .flat_map(textos_de_licenca_da_pasta)
        .any(|texto| texto.eq_ignore_ascii_case(aviso))
    {
        return Err(format!(
            "aviso {aviso}: não pode ser um dos textos de licença da pasta (CC0-1.0.txt, Apache-2.0.txt, CC-BY-4.0.txt)"
        ));
    }
    Ok(())
}

fn validar_data(data: &str) -> Result<(), String> {
    let bytes = data.as_bytes();
    let formato_ok = bytes.len() == 10
        && bytes[4] == b'-'
        && bytes[7] == b'-'
        && bytes
            .iter()
            .enumerate()
            .all(|(i, c)| i == 4 || i == 7 || c.is_ascii_digit());
    if !formato_ok {
        return Err(format!(
            "data \"{data}\" precisa estar no formato AAAA-MM-DD"
        ));
    }
    let (Ok(ano), Ok(mes), Ok(dia)) = (
        data[0..4].parse::<u32>(),
        data[5..7].parse::<u32>(),
        data[8..10].parse::<u32>(),
    ) else {
        return Err(format!("data \"{data}\" inválida"));
    };
    if (1..=12).contains(&mes) && (1..=dias_no_mes(ano, mes)).contains(&dia) {
        Ok(())
    } else {
        Err(format!(
            "data \"{data}\" inválida (o mês vai de 1 a 12, e o dia tem de existir nele)"
        ))
    }
}

/// Quantos dias tem o mês (fevereiro com 29 nos anos bissextos do calendário gregoriano).
fn dias_no_mes(ano: u32, mes: u32) -> u32 {
    match mes {
        2 if ano.is_multiple_of(4) && (!ano.is_multiple_of(100) || ano.is_multiple_of(400)) => 29,
        2 => 28,
        4 | 6 | 9 | 11 => 30,
        _ => 31,
    }
}

fn validar_tamanho(tamanho: [f64; 2]) -> Result<(), String> {
    for lado in tamanho {
        let valido = lado.is_finite() && (TAMANHO_MM_MINIMO..=TAMANHO_MM_MAXIMO).contains(&lado);
        if !valido {
            return Err(format!(
                "tamanho_mm {lado} fora da faixa [{TAMANHO_MM_MINIMO}, {TAMANHO_MM_MAXIMO}] mm"
            ));
        }
    }
    Ok(())
}

fn validar_valores(valores: &Valores) -> Result<(), String> {
    let faixas = [
        ("rugosidade", valores.rugosidade, 0.0, 1.0),
        ("metal", valores.metal, 0.0, 1.0),
        ("transparencia", valores.transparencia, 0.0, 1.0),
        ("indice_refracao", valores.indice_refracao, 1.0, 3.0),
    ];
    for (nome, valor, minimo, maximo) in faixas {
        if let Some(x) = valor
            && (!x.is_finite() || x < minimo || x > maximo)
        {
            return Err(format!(
                "valores.{nome} = {x} fora da faixa [{minimo}, {maximo}]"
            ));
        }
    }
    Ok(())
}

fn validar_arquivo(arquivo: &ArquivoDoItem, categoria: Categoria) -> Result<(), String> {
    validar_caminho_arquivo(&arquivo.caminho)?;
    let pasta = pasta_do_papel(categoria, arquivo.papel).ok_or_else(|| {
        format!(
            "o papel {} não cabe na categoria {}",
            arquivo.papel.nome(),
            categoria.nome()
        )
    })?;
    if !arquivo.caminho.starts_with(pasta) {
        return Err(format!(
            "o arquivo {} (papel {}) deve ficar na pasta {pasta}",
            arquivo.caminho,
            arquivo.papel.nome()
        ));
    }
    let extensao_ok =
        extensao(&arquivo.caminho).is_some_and(|ext| arquivo.papel.extensoes().contains(&ext));
    if !extensao_ok {
        return Err(format!(
            "o arquivo {} não tem extensão aceita para o papel {} (minúsculas: {})",
            arquivo.caminho,
            arquivo.papel.nome(),
            arquivo.papel.extensoes().join(", ")
        ));
    }
    validar_sha256(&arquivo.sha256)?;
    if arquivo.bytes == 0 || arquivo.bytes > ARQUIVO_MAXIMO_BYTES {
        return Err(format!(
            "{} tem {} bytes (aceito: de 1 a {ARQUIVO_MAXIMO_BYTES})",
            arquivo.caminho, arquivo.bytes
        ));
    }
    Ok(())
}

/// Pasta (com `/` no fim) em que um papel pode ficar nesta categoria; `None` se o papel não cabe nela.
fn pasta_do_papel(categoria: Categoria, papel: Papel) -> Option<&'static str> {
    match papel {
        Papel::Cor | Papel::Relevo | Papel::Rugosidade if categoria.e_material() => {
            Some("materiais/")
        }
        Papel::Miniatura if categoria.e_material() => Some("materiais/"),
        Papel::Miniatura if categoria == Categoria::Ceu => Some("ceus/"),
        Papel::Miniatura if categoria == Categoria::Objeto => Some("objetos/"),
        Papel::Ceu if categoria == Categoria::Ceu => Some("ceus/"),
        Papel::Objeto if categoria == Categoria::Objeto => Some("objetos/"),
        Papel::Valores if categoria == Categoria::Valores => Some("valores/"),
        _ => None,
    }
}

/// Regras de caminho de arquivo: relativo, com `/`, sem nomes perigosos para Windows nem para o disco.
/// Copia a ideia de `instalador::pacote::validar_caminho_relativo`, sem depender do instalador.
pub(crate) fn validar_caminho_arquivo(caminho: &str) -> Result<(), String> {
    if caminho.is_empty() {
        return Err("caminho vazio".into());
    }
    if caminho.len() > 240 {
        return Err("caminho com mais de 240 bytes".into());
    }
    if caminho
        .chars()
        .any(|c| c.is_control() || matches!(c, '\\' | ':' | '<' | '>' | '"' | '|' | '?' | '*'))
    {
        return Err("caractere não permitido (\\, :, <, >, \", |, ?, *, controle)".into());
    }
    if caminho.starts_with('/') {
        return Err("caminho absoluto".into());
    }
    if caminho
        .as_bytes()
        .windows(2)
        .any(|par| par[0] == b'~' && par[1].is_ascii_digit())
    {
        return Err("nome curto (8.3) com ~ não é aceito".into());
    }
    for segmento in caminho.split('/') {
        if segmento.is_empty() {
            return Err("segmento vazio".into());
        }
        if segmento == "." || segmento == ".." {
            return Err("\".\" ou \"..\" no caminho".into());
        }
        if !segmento_ascii_seguro(segmento) {
            return Err(format!(
                "nome \"{segmento}\" fora do ASCII seguro (só A-Z, a-z, 0-9, _, . e -)"
            ));
        }
        if segmento.ends_with('.') || segmento.ends_with(' ') {
            return Err("nome termina com ponto ou espaço".into());
        }
        if segmento.len() > 200 {
            return Err("nome com mais de 200 bytes".into());
        }
        if nome_reservado_windows(segmento) {
            return Err(format!("nome reservado pelo Windows: {segmento}"));
        }
    }
    Ok(())
}

/// Só ASCII seguro: letras, dígitos, `_`, `.` e `-`. A curadoria gera só isso; o resto (acento, espaço,
/// bidi, largura zero, sobrescritos) fica de fora, o que também evita NFC/NFD e caixa Unicode.
fn segmento_ascii_seguro(segmento: &str) -> bool {
    segmento
        .bytes()
        .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'.' | b'-'))
}

/// Nomes que o Windows trata como dispositivo: CON, PRN, AUX, NUL, CONIN$, CONOUT$, COM0-9 e LPT0-9.
/// Compara a base (antes do primeiro ponto, sem espaços nem pontos finais), sem diferenciar maiúsculas.
fn nome_reservado_windows(segmento: &str) -> bool {
    let base = segmento
        .split('.')
        .next()
        .unwrap_or("")
        .trim_end_matches([' ', '.'])
        .to_ascii_uppercase();
    if matches!(
        base.as_str(),
        "CON" | "PRN" | "AUX" | "NUL" | "CONIN$" | "CONOUT$"
    ) {
        return true;
    }
    let bytes = base.as_bytes();
    bytes.len() == 4
        && (base.starts_with("COM") || base.starts_with("LPT"))
        && bytes[3].is_ascii_digit()
}

/// Extensão em minúsculas do último segmento, se houver nome antes do ponto.
fn extensao(caminho: &str) -> Option<&str> {
    let nome = caminho.rsplit('/').next()?;
    let (raiz, ext) = nome.rsplit_once('.')?;
    (!raiz.is_empty()).then_some(ext)
}

fn validar_sha256(sha: &str) -> Result<(), String> {
    let valido = sha.len() == 64
        && sha
            .chars()
            .all(|c| c.is_ascii_digit() || ('a'..='f').contains(&c));
    if valido {
        Ok(())
    } else {
        Err("sha256 precisa ter 64 caracteres hexadecimais minúsculos".into())
    }
}

/// Coerência por categoria: quantos arquivos de cada papel o item tem.
fn validar_coerencia(item: &Item) -> Result<(), String> {
    let conta = |papel: Papel| item.arquivos.iter().filter(|a| a.papel == papel).count();
    let categoria = item.categoria;

    if categoria.e_material() {
        // Exceção: material só de valores (sem imagem) em metal, vidro ou plástico.
        let so_valores = item.arquivos.is_empty()
            && item.valores.is_some()
            && matches!(
                categoria,
                Categoria::Metal | Categoria::Vidro | Categoria::Plastico
            );
        if so_valores {
            return Ok(());
        }
        let (cor, relevo, rugosidade, miniatura) = (
            conta(Papel::Cor),
            conta(Papel::Relevo),
            conta(Papel::Rugosidade),
            conta(Papel::Miniatura),
        );
        if cor != 1 {
            return Err(format!(
                "material precisa de exatamente 1 arquivo de cor (tem {cor})"
            ));
        }
        // Só a cor é obrigatória. Relevo, rugosidade e miniatura podem faltar, mas no máximo 1 de cada.
        if relevo > 1 {
            return Err(format!("material tem no máximo 1 relevo (tem {relevo})"));
        }
        if rugosidade > 1 {
            return Err(format!(
                "material tem no máximo 1 rugosidade (tem {rugosidade})"
            ));
        }
        if miniatura > 1 {
            return Err(format!(
                "material tem no máximo 1 miniatura (tem {miniatura})"
            ));
        }
        if item.tamanho_mm.is_none() {
            return Err("material exige tamanho_mm".into());
        }
        let somados = cor + relevo + rugosidade + miniatura;
        if item.arquivos.len() != somados {
            return Err("material tem arquivo que não é de imagem".into());
        }
        return Ok(());
    }

    match categoria {
        Categoria::Ceu | Categoria::Objeto => {
            let principal = if categoria == Categoria::Ceu {
                Papel::Ceu
            } else {
                Papel::Objeto
            };
            let (quantos, miniaturas) = (conta(principal), conta(Papel::Miniatura));
            if quantos != 1 {
                return Err(format!(
                    "{} precisa de exatamente 1 arquivo principal",
                    categoria.nome()
                ));
            }
            if miniaturas > 1 {
                return Err("no máximo 1 miniatura".into());
            }
            if item.arquivos.len() != 1 + miniaturas {
                return Err("arquivo que não cabe nesta categoria".into());
            }
        }
        _ => {
            // Valores: exatamente 1 arquivo de valores e nenhum outro.
            if item.arquivos.len() != 1 || conta(Papel::Valores) != 1 {
                return Err("valores precisa de exatamente 1 arquivo de valores".into());
            }
        }
    }
    Ok(())
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn nomes_reservados_do_windows_sao_reconhecidos() {
        assert!(nome_reservado_windows("CON"));
        assert!(nome_reservado_windows("con.jpg"));
        assert!(nome_reservado_windows("Lpt9.hdr"));
        assert!(nome_reservado_windows("COM0"));
        assert!(nome_reservado_windows("LPT0.jpg"));
        assert!(nome_reservado_windows("CON .jpg"));
        assert!(nome_reservado_windows("nul. "));
        assert!(nome_reservado_windows("CONIN$"));
        assert!(nome_reservado_windows("CONOUT$.hdr"));
        assert!(!nome_reservado_windows("COM10"));
        assert!(!nome_reservado_windows("CONTA.jpg"));
    }

    #[test]
    fn sha256_conhecido() {
        assert_eq!(
            sha256_hex(b"abc"),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
    }

    #[test]
    fn subcategorias_na_ordem_da_tela_com_nome_e_rotulo_do_produto() {
        let rotulos: Vec<&str> = Subcategoria::TODAS.iter().map(|s| s.rotulo()).collect();
        assert_eq!(
            rotulos,
            [
                "Sofás e poltronas",
                "Cadeiras e bancos",
                "Mesas",
                "Camas",
                "Armários e estantes",
                "Luminárias",
                "Plantas",
                "Eletros e eletrônicos",
                "Louças e metais",
                "Tapetes",
                "Decoração",
            ]
        );
        // O nome é o que vai no JSON: serde e `nome()` dizem a mesma coisa.
        for sub in Subcategoria::TODAS {
            assert_eq!(serde_json::to_value(sub).expect("serializa"), sub.nome());
        }
        assert!(Subcategoria::TODAS.windows(2).all(|par| par[0] < par[1]));
    }

    #[test]
    fn rotulos_do_apoio() {
        assert_eq!(Apoio::Chao.rotulo(), "Chão");
        assert_eq!(Apoio::Parede.rotulo(), "Parede");
        assert_eq!(Apoio::Teto.rotulo(), "Teto");
        assert_eq!(Apoio::Bancada.rotulo(), "Bancada ou mesa");
    }

    #[test]
    fn elegibilidade_de_categorias_para_piso_e_forro() {
        // Piso: piso, pedra e madeira.
        for cat in [Categoria::Piso, Categoria::Pedra, Categoria::Madeira] {
            assert!(cat.serve_para_piso(), "{cat:?} deveria servir para piso");
        }
        for cat in [
            Categoria::Parede,
            Categoria::Metal,
            Categoria::Vidro,
            Categoria::Tecido,
            Categoria::Plastico,
            Categoria::Ceu,
            Categoria::Objeto,
            Categoria::Valores,
        ] {
            assert!(
                !cat.serve_para_piso(),
                "{cat:?} não deveria servir para piso"
            );
        }

        // Forro: parede e pedra.
        for cat in [Categoria::Parede, Categoria::Pedra] {
            assert!(cat.serve_para_forro(), "{cat:?} deveria servir para forro");
        }
        for cat in [
            Categoria::Piso,
            Categoria::Madeira,
            Categoria::Metal,
            Categoria::Vidro,
            Categoria::Tecido,
            Categoria::Plastico,
            Categoria::Ceu,
            Categoria::Objeto,
            Categoria::Valores,
        ] {
            assert!(
                !cat.serve_para_forro(),
                "{cat:?} não deveria servir para forro"
            );
        }
    }
}
