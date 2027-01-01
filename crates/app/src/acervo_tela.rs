//! A lógica da tela do acervo e dos créditos, sem janela: as abas por categoria, a busca (sem
//! diferenciar caixa nem acento), a ordem, a lista de créditos (todos os itens do manifesto), as
//! fontes que aparecem no manifesto, os textos de licença e de aviso lidos da pasta, e as
//! miniaturas (a do arquivo Miniatura, ou a reduzida da cor, sempre com 256 px no maior lado).
//!
//! Nada aqui fala com o Slint: `acervo_ui.rs` só leva o que este módulo decide para a tela.

use std::fs;
use std::io::Read;
use std::path::Path;

use acervo::{Acervos, Apoio, Categoria, Item, Papel, Subcategoria, TipoDePacote};
use vista3d::realista::texturas::imagem::{ImagemRgba8, decodificar};

/// Maior lado da miniatura, em pixels (a do arquivo ou a reduzida da cor).
pub const LADO_DA_MINIATURA: u32 = 256;

/// Tamanho máximo de um texto de licença ou de aviso lido para a tela. Acima disso, a tela diz que o
/// texto é grande demais em vez de carregar o arquivo inteiro.
pub const LIMITE_DO_TEXTO: u64 = 1024 * 1024;

/// O título do quadro da tela (e dos créditos) quando o acervo não está instalado. O motivo vem depois.
pub const SEM_ACERVO: &str = "O acervo não está instalado.";

/// A nota da troca de aparência, sob o botão "Aplicar": o que sai com a aparência antiga.
pub const NOTA_DA_TROCA: &str =
    "Substitui a aparência atual do material (padrão e reflexo incluídos).";

/// O texto de cima da tela nas abas de material: o que "Aplicar" muda.
pub const TEXTO_DO_CABECALHO_DE_MATERIAL: &str =
    "Aplicar muda só a aparência: medida, código, preço, fita e fabricação não mudam.";

/// O texto de cima da tela na aba Céus: o que "Usar este céu" muda (só o céu do Realista do projeto).
pub const TEXTO_DO_CABECALHO_DOS_CEUS: &str =
    "Usar este céu troca o céu do Realista deste projeto; peças, medidas e preços não mudam.";

/// O texto de cima da tela na aba Objetos: o que "Inserir" faz.
pub const TEXTO_DO_CABECALHO_DOS_OBJETOS: &str =
    "Inserir coloca uma cópia do objeto no projeto, como decoração.";

/// O texto de cima da tela para a aba escolhida (o que o botão de ação da aba faz).
pub fn texto_do_cabecalho(aba: Aba) -> &'static str {
    match aba {
        Aba::Categoria(_) => TEXTO_DO_CABECALHO_DE_MATERIAL,
        Aba::Ceus => TEXTO_DO_CABECALHO_DOS_CEUS,
        Aba::Objetos => TEXTO_DO_CABECALHO_DOS_OBJETOS,
    }
}

/// O título que a tela mostra para um texto de `LICENCAS/`: o nome do arquivo sem a pasta e o `.txt`.
fn titulo_da_licenca(caminho: &str) -> String {
    caminho
        .strip_prefix("LICENCAS/")
        .unwrap_or(caminho)
        .trim_end_matches(".txt")
        .to_owned()
}

/// As fontes que o acervo pode citar, na ordem em que aparecem na frase de créditos. Só entram na
/// frase as que o manifesto de fato tem (e as outras, se houver, depois, em ordem alfabética).
const FONTES_CONHECIDAS: [&str; 6] = [
    "Poly Haven",
    "ambientCG",
    "Physically Based",
    "AMD GPUOpen",
    "Kenney",
    "Quaternius",
];

/// Uma aba da tela: uma categoria de material, ou os céus e os objetos (só para ver; aplicar é de
/// outros passos).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Aba {
    Categoria(Categoria),
    Ceus,
    Objetos,
}

impl Aba {
    /// As abas na ordem da tela: as oito categorias de material, depois céus e objetos.
    pub const TODAS: [Aba; 10] = [
        Aba::Categoria(Categoria::Madeira),
        Aba::Categoria(Categoria::Pedra),
        Aba::Categoria(Categoria::Piso),
        Aba::Categoria(Categoria::Parede),
        Aba::Categoria(Categoria::Metal),
        Aba::Categoria(Categoria::Vidro),
        Aba::Categoria(Categoria::Tecido),
        Aba::Categoria(Categoria::Plastico),
        Aba::Ceus,
        Aba::Objetos,
    ];

    /// O rótulo da aba, em português.
    pub fn rotulo(self) -> &'static str {
        match self {
            Aba::Categoria(Categoria::Madeira) => "Madeira",
            Aba::Categoria(Categoria::Pedra) => "Pedra",
            Aba::Categoria(Categoria::Piso) => "Piso",
            Aba::Categoria(Categoria::Parede) => "Parede",
            Aba::Categoria(Categoria::Metal) => "Metal",
            Aba::Categoria(Categoria::Vidro) => "Vidro",
            Aba::Categoria(Categoria::Tecido) => "Tecido",
            Aba::Categoria(Categoria::Plastico) => "Plástico",
            Aba::Categoria(_) => "Outros",
            Aba::Ceus => "Céus",
            Aba::Objetos => "Objetos",
        }
    }

    /// A posição da aba na tela (o índice em [`Aba::TODAS`]).
    pub fn indice(self) -> usize {
        Aba::TODAS.iter().position(|a| *a == self).unwrap_or(0)
    }

    /// A aba de uma posição da tela, se ela existe.
    pub fn do_indice(indice: usize) -> Option<Aba> {
        Aba::TODAS.get(indice).copied()
    }

    /// Se um item de categoria `categoria` aparece nesta aba.
    pub fn contem(self, categoria: Categoria) -> bool {
        match self {
            Aba::Categoria(c) => c == categoria,
            Aba::Ceus => categoria == Categoria::Ceu,
            Aba::Objetos => categoria == Categoria::Objeto,
        }
    }
}

/// Largura, em px, da linha de filtros da aba Objetos (a janela tem 1080 px; sobra margem para o estilo).
pub const LARGURA_DA_LINHA_DE_FILTROS: f32 = 960.0;

/// O filtro por subcategoria da aba Objetos: "Todos", uma subcategoria, ou "Outros" (objeto sem
/// subcategoria). Só vale na aba Objetos; a aba volta a "Todos" quando é trocada.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum FiltroDeObjeto {
    #[default]
    Todos,
    Subcategoria(Subcategoria),
    Outros,
}

impl FiltroDeObjeto {
    /// O rótulo do filtro na tela.
    pub fn rotulo(self) -> &'static str {
        match self {
            Self::Todos => "Todos",
            Self::Subcategoria(sub) => sub.rotulo(),
            Self::Outros => "Outros",
        }
    }

    /// Se o item passa no filtro.
    pub fn aceita(self, item: &Item) -> bool {
        match self {
            Self::Todos => true,
            Self::Subcategoria(sub) => item.subcategoria == Some(sub),
            Self::Outros => item.subcategoria.is_none(),
        }
    }
}

/// Os filtros da aba Objetos no acervo instalado: "Todos", as subcategorias que existem (na ordem do enum)
/// e "Outros" se há objeto sem subcategoria. Sem objeto, só "Todos" (a tela esconde a linha então).
pub fn filtros_de_objetos(acervo: &Acervos) -> Vec<FiltroDeObjeto> {
    let objetos: Vec<&Item> = acervo
        .itens()
        .into_iter()
        .filter(|item| item.categoria == Categoria::Objeto)
        .collect();
    let mut filtros = vec![FiltroDeObjeto::Todos];
    filtros.extend(
        Subcategoria::TODAS
            .into_iter()
            .filter(|sub| objetos.iter().any(|i| i.subcategoria == Some(*sub)))
            .map(FiltroDeObjeto::Subcategoria),
    );
    if objetos.iter().any(|i| i.subcategoria.is_none()) {
        filtros.push(FiltroDeObjeto::Outros);
    }
    filtros
}

/// A forma de comparar textos na busca: minúsculas, sem acento, com espaços simples.
pub fn normalizar_busca(texto: &str) -> String {
    texto
        .chars()
        .flat_map(char::to_lowercase)
        .map(sem_acento)
        // Acento decomposto (NFD: a letra seguida do acento combinante, U+0300 a U+036F) sai também.
        .filter(|c| !('\u{300}'..='\u{36f}').contains(c))
        .collect::<String>()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

fn sem_acento(c: char) -> char {
    match c {
        'à' | 'á' | 'â' | 'ã' | 'ä' | 'å' => 'a',
        'ç' => 'c',
        'è' | 'é' | 'ê' | 'ë' => 'e',
        'ì' | 'í' | 'î' | 'ï' => 'i',
        'ñ' => 'n',
        'ò' | 'ó' | 'ô' | 'õ' | 'ö' => 'o',
        'ù' | 'ú' | 'û' | 'ü' => 'u',
        'ý' | 'ÿ' => 'y',
        outro => outro,
    }
}

/// Os campos em que a busca procura, já normalizados: nome, id, e o rótulo da subcategoria e do apoio (no
/// apoio bancada, a palavra é só "bancada", ver a nota no corpo).
fn campos_de_busca(item: &Item) -> Vec<String> {
    let mut campos = vec![normalizar_busca(&item.nome), normalizar_busca(&item.id)];
    if let Some(sub) = item.subcategoria {
        campos.push(normalizar_busca(sub.rotulo()));
    }
    if let Some(apoio) = item.apoio {
        // O rótulo da tela é "Bancada ou mesa", mas na busca a bancada só casa com "bancada": senão "mesa"
        // traria todo objeto que fica sobre a bancada (vasos, livros, castiçais).
        let termo = match apoio {
            Apoio::Bancada => "bancada",
            outro => outro.rotulo(),
        };
        campos.push(normalizar_busca(termo));
    }
    campos
}

/// Os itens de uma aba que a busca e o filtro aceitam, na ordem da tela (pelo nome normalizado, depois
/// pelo id). Cada palavra da busca tem de aparecer em algum campo do item (qualquer ordem), sem diferenciar
/// caixa nem acento: "mesa redonda" acha "Mesa de centro redonda". Busca vazia aceita tudo. O filtro só
/// vale na aba Objetos.
pub fn itens_da_tela<'a>(
    acervo: &'a Acervos,
    aba: Aba,
    busca: &str,
    filtro: FiltroDeObjeto,
) -> Vec<&'a Item> {
    let termo = normalizar_busca(busca);
    let palavras: Vec<&str> = termo.split(' ').filter(|p| !p.is_empty()).collect();
    let mut itens: Vec<&Item> = acervo
        .itens()
        .into_iter()
        .filter(|item| aba.contem(item.categoria))
        .filter(|item| aba != Aba::Objetos || filtro.aceita(item))
        .filter(|item| {
            let campos = campos_de_busca(item);
            palavras
                .iter()
                .all(|palavra| campos.iter().any(|campo| campo.contains(palavra)))
        })
        .collect();
    itens.sort_by(|a, b| {
        normalizar_busca(&a.nome)
            .cmp(&normalizar_busca(&b.nome))
            .then_with(|| a.id.cmp(&b.id))
    });
    itens
}

/// Os itens de uma aba que a busca aceita, sem filtro de subcategoria (ver [`itens_da_tela`]).
pub fn itens_da_aba<'a>(acervo: &'a Acervos, aba: Aba, busca: &str) -> Vec<&'a Item> {
    itens_da_tela(acervo, aba, busca, FiltroDeObjeto::Todos)
}

/// A escolha que sobra depois de mudar a busca: o item escolhido continua só se a busca e o filtro ainda o
/// deixam na grade. (A grade da tela, com a biblioteca da empresa, usa `biblioteca_tela::escolha_que_sobra`;
/// esta regra segue para o acervo sozinho e é testada aqui.) Busca que o esconde limpa a escolha, como o filtro faz.
#[cfg(test)]
pub fn escolha_depois_da_busca(
    acervo: &Acervos,
    aba: Aba,
    busca: &str,
    filtro: FiltroDeObjeto,
    escolhido: Option<&str>,
) -> Option<String> {
    let id = escolhido?;
    itens_da_tela(acervo, aba, busca, filtro)
        .iter()
        .any(|item| item.id == id)
        .then(|| id.to_owned())
}

/// Uma linha da lista de créditos: o que o crédito de um item exige.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LinhaDeCredito {
    pub id: String,
    pub nome: String,
    pub fonte: String,
    pub autor: String,
    pub licenca: String,
    pub url: String,
    /// O caminho do texto de aviso (NOTICE) do item, quando ele tem um.
    pub aviso: Option<String>,
}

/// Os créditos de **todos** os itens dos pacotes instalados, na ordem da tela.
pub fn creditos(acervo: &Acervos) -> Vec<LinhaDeCredito> {
    let mut itens: Vec<&Item> = acervo.itens();
    itens.sort_by(|a, b| {
        normalizar_busca(&a.nome)
            .cmp(&normalizar_busca(&b.nome))
            .then_with(|| a.id.cmp(&b.id))
    });
    itens
        .into_iter()
        .map(|item| LinhaDeCredito {
            id: item.id.clone(),
            nome: item.nome.clone(),
            fonte: item.fonte.clone(),
            autor: item.autor.clone(),
            licenca: item.licenca.clone(),
            url: item.url.clone(),
            aviso: item.aviso.clone(),
        })
        .collect()
}

/// A linha geral dos créditos: uma frase por licença. As fontes de CC0 e Apache (o que não é CC BY) saem na
/// frase de sempre; as de CC BY 4.0 saem numa frase própria, para a fonte CC BY nunca aparecer como CC0
/// ou Apache. Fontes na ordem de [`FONTES_CONHECIDAS`] e depois as outras em ordem alfabética.
pub fn frase_das_fontes(acervo: &Acervos) -> String {
    let (cc_by, livres): (Vec<&Item>, Vec<&Item>) = acervo
        .itens()
        .into_iter()
        .partition(|item| item.licenca == acervo::LICENCA_CC_BY);
    let mut frases = Vec::new();
    if !livres.is_empty() {
        let lista = lista_de_fontes(livres.iter().map(|item| item.fonte.as_str()));
        frases.push(format!(
            "Materiais, céus e objetos do acervo: {lista} (CC0 ou Apache-2.0)."
        ));
    }
    if !cc_by.is_empty() {
        let lista = lista_de_fontes(cc_by.iter().map(|item| item.fonte.as_str()));
        frases.push(format!(
            "Obras CC BY 4.0 do acervo extra: {lista}. Cada obra leva o seu crédito na lista abaixo."
        ));
    }
    if frases.is_empty() {
        return "Nenhuma fonte no acervo.".to_owned();
    }
    frases.join("\n")
}

/// As fontes dadas, sem repetição, na ordem de [`FONTES_CONHECIDAS`] e depois as outras, separadas por
/// vírgula e " e " antes da última.
fn lista_de_fontes<'a>(fontes: impl Iterator<Item = &'a str>) -> String {
    let presentes: Vec<String> = fontes.map(str::to_owned).collect();
    let mut nomes: Vec<String> = FONTES_CONHECIDAS
        .iter()
        .filter(|nome| presentes.iter().any(|p| p == *nome))
        .map(|nome| (*nome).to_owned())
        .collect();
    let mut outras: Vec<String> = presentes
        .into_iter()
        .filter(|p| !FONTES_CONHECIDAS.contains(&p.as_str()))
        .collect();
    outras.sort();
    outras.dedup();
    nomes.extend(outras);
    let ultima = nomes.pop().unwrap_or_default();
    if nomes.is_empty() {
        ultima
    } else {
        format!("{} e {ultima}", nomes.join(", "))
    }
}

/// Um texto de licença ou de aviso, lido da pasta, com o título que a tela mostra.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TextoDeLicenca {
    pub titulo: String,
    /// O caminho relativo à pasta do acervo (`LICENCAS/...`).
    pub caminho: String,
    pub texto: String,
}

/// Os textos integrais: `CC0-1.0`, `Apache-2.0` e cada aviso citado por um item, de cada pacote instalado.
/// Deduplica pelo **conteúdo**: um texto igual sai uma vez (o `CC0-1.0` dos dois pacotes). Caminho igual com texto
/// diferente sai duas vezes, e cada título leva o nome do pacote (para o leitor saber de qual é cada um).
pub fn textos_de_licenca(acervo: &Acervos) -> Vec<TextoDeLicenca> {
    // (pacote, título, caminho, texto), na ordem de sempre (principal antes de objetos).
    let mut lidos: Vec<(TipoDePacote, String, String, String)> = Vec::new();
    for (tipo, pacote) in acervo.instalados() {
        // Cada pacote traz os seus textos de licença (o extra, só o da CC BY 4.0).
        let mut caminhos: Vec<(String, String)> = acervo::textos_de_licenca_da_pasta(tipo)
            .iter()
            .map(|caminho| (titulo_da_licenca(caminho), (*caminho).to_owned()))
            .collect();
        let mut avisos: Vec<String> = pacote
            .manifesto()
            .itens
            .iter()
            .filter_map(|item| item.aviso.clone())
            .collect();
        avisos.sort();
        avisos.dedup();
        for aviso in avisos {
            if !caminhos.iter().any(|(_, c)| *c == aviso) {
                caminhos.push((titulo_da_licenca(&aviso), aviso));
            }
        }
        for (titulo, caminho) in caminhos {
            let texto = ler_texto(pacote.pasta(), &caminho);
            if lidos.iter().any(|(_, _, _, t)| *t == texto) {
                continue;
            }
            lidos.push((tipo, titulo, caminho, texto));
        }
    }
    let caminhos: Vec<String> = lidos.iter().map(|(_, _, c, _)| c.clone()).collect();
    lidos
        .into_iter()
        .map(|(tipo, titulo, caminho, texto)| {
            let repetido = caminhos.iter().filter(|c| **c == caminho).count() > 1;
            let titulo = if repetido {
                format!("{titulo} ({})", tipo.rotulo())
            } else {
                titulo
            };
            TextoDeLicenca {
                texto,
                titulo,
                caminho,
            }
        })
        .collect()
}

/// Lê um texto da pasta do acervo (o caminho é relativo a ela, já conferido pelo manifesto). Nunca
/// falha: o que não lê vira uma frase dizendo por que, e o que passa do limite também.
fn ler_texto(pasta: &Path, relativo: &str) -> String {
    let caminho = pasta.join(relativo);
    let mut bytes = Vec::new();
    let lido = fs::File::open(&caminho).and_then(|arquivo| {
        arquivo
            .take(LIMITE_DO_TEXTO + 1)
            .read_to_end(&mut bytes)
            .map(|_| ())
    });
    match lido {
        Ok(()) if bytes.len() as u64 <= LIMITE_DO_TEXTO => {
            String::from_utf8_lossy(&bytes).into_owned()
        }
        Ok(()) => format!("O texto {relativo} passa de {LIMITE_DO_TEXTO} bytes e não é mostrado."),
        Err(erro) => format!("Não foi possível ler {relativo}: {erro}"),
    }
}

/// O que a tela do acervo mostra: se o acervo está instalado (e, se não está, o título e o motivo), o
/// resumo, a linha de filtros (só na aba Objetos), e os itens da aba que a busca e o filtro aceitam.
/// Função pura: a janela só leva o resultado. A grade da janela junta a biblioteca da empresa, então
/// os campos de filtros e itens são lidos pelos testes; a janela usa `biblioteca_tela`.
#[cfg_attr(not(test), allow(dead_code))]
pub struct EstadoDaTela<'a> {
    pub instalado: bool,
    /// O título do quadro de "sem acervo" ([`SEM_ACERVO`]), ou vazio quando o acervo está instalado.
    pub titulo: String,
    /// Por que o acervo não abriu (vazio quando não há o que dizer).
    pub motivo: String,
    pub resumo: String,
    /// Os filtros da linha (vazio fora da aba Objetos, e a linha some).
    pub filtros: Vec<FiltroDeObjeto>,
    /// O filtro que vale agora ("Todos" fora da aba Objetos).
    pub filtro: FiltroDeObjeto,
    /// O texto da grade quando nada passa (diz se foi a busca ou o filtro).
    #[cfg_attr(test, allow(dead_code))]
    pub texto_vazio: String,
    pub itens: Vec<&'a Item>,
}

/// O estado da tela a partir do acervo instalado (`None` = não instalado, com o `motivo`).
pub fn estado_da_tela<'a>(
    acervo: Option<&'a Acervos>,
    motivo: Option<&str>,
    aba: Aba,
    busca: &str,
    filtro: FiltroDeObjeto,
) -> EstadoDaTela<'a> {
    match acervo {
        None => EstadoDaTela {
            instalado: false,
            titulo: SEM_ACERVO.to_owned(),
            motivo: motivo.unwrap_or_default().to_owned(),
            resumo: String::new(),
            filtros: Vec::new(),
            filtro: FiltroDeObjeto::Todos,
            texto_vazio: String::new(),
            itens: Vec::new(),
        },
        Some(acervo) => {
            let filtro = if aba == Aba::Objetos {
                filtro
            } else {
                FiltroDeObjeto::Todos
            };
            EstadoDaTela {
                instalado: true,
                titulo: String::new(),
                motivo: String::new(),
                resumo: match motivo.filter(|m| !m.is_empty()) {
                    Some(aviso) => format!("{} itens no acervo. {aviso}", acervo.total_de_itens()),
                    None => format!("{} itens no acervo", acervo.total_de_itens()),
                },
                filtros: if aba == Aba::Objetos {
                    filtros_de_objetos(acervo)
                } else {
                    Vec::new()
                },
                filtro,
                texto_vazio: texto_de_vazio(aba, busca, filtro),
                itens: itens_da_tela(acervo, aba, busca, filtro),
            }
        }
    }
}

/// O texto da grade quando nada passa: diz se o filtro ou a busca é que não acha nada.
pub fn texto_de_vazio(aba: Aba, busca: &str, filtro: FiltroDeObjeto) -> String {
    let busca = busca.trim();
    if aba == Aba::Objetos && filtro != FiltroDeObjeto::Todos {
        let rotulo = filtro.rotulo();
        return if busca.is_empty() {
            format!("Nenhum objeto em \"{rotulo}\" no acervo.")
        } else {
            format!("Nenhum objeto em \"{rotulo}\" com \"{busca}\".")
        };
    }
    if busca.is_empty() {
        "Nenhum item nesta aba.".to_owned()
    } else {
        format!("Nada encontrado com \"{busca}\" nesta aba.")
    }
}

/// Largura aproximada de um filtro na linha (texto de 13 px a ~7,5 px por letra, mais o recuo do chip).
fn largura_do_filtro(filtro: FiltroDeObjeto) -> f32 {
    filtro.rotulo().chars().count() as f32 * 7.5 + 26.0
}

/// Os filtros em linhas, sem passar de [`LARGURA_DA_LINHA_DE_FILTROS`] por linha. Com todas as
/// subcategorias e "Outros", a conta fecha em duas linhas (a tela tem duas faixas para isso).
pub fn linhas_de_filtros(filtros: &[FiltroDeObjeto]) -> Vec<Vec<FiltroDeObjeto>> {
    const ESPACO: f32 = 6.0;
    let mut linhas: Vec<Vec<FiltroDeObjeto>> = Vec::new();
    let mut largura = 0.0_f32;
    for &filtro in filtros {
        let proximo = largura_do_filtro(filtro) + ESPACO;
        if linhas.is_empty() || largura + proximo > LARGURA_DA_LINHA_DE_FILTROS {
            linhas.push(Vec::new());
            largura = 0.0;
        }
        if let Some(linha) = linhas.last_mut() {
            linha.push(filtro);
        }
        largura += proximo;
    }
    linhas
}

/// O link oficial da licença CC BY 4.0, que o crédito leva.
pub const LINK_DA_LICENCA_CC_BY: &str = "https://creativecommons.org/licenses/by/4.0/";

/// Um crédito na tela: a linha no formato "Título, autor, link, licença, alterações", o link da obra e o
/// aviso do licenciador (vazio quando não há). Só vira link clicável o que é https (ver [`link_https_ok`]).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LinhaCcBy {
    pub texto: String,
    pub link: String,
    pub link_clicavel: bool,
    pub aviso: String,
}

/// Só https, só ASCII, sem espaço nem controle, até 300 caracteres (o teto do acervo) e sem `@` no
/// servidor: o único link que a tela abre. Url que engana ou que foi cortada fica como texto.
pub fn link_https_ok(url: &str) -> bool {
    const PREFIXO: &str = "https://";
    let servidor = url
        .strip_prefix(PREFIXO)
        .unwrap_or("")
        .split('/')
        .next()
        .unwrap_or("");
    url.len() > PREFIXO.len()
        && url.len() <= 300
        && url.starts_with(PREFIXO)
        && url.is_ascii()
        && !servidor.is_empty()
        && !servidor.contains('@')
        && url.chars().all(|c| !c.is_whitespace() && !c.is_control())
}

/// A linha de um crédito: "Título, autor, link, licença, alterações". A licença sai como veio, com o
/// código da CC BY 4.0 traduzido para "CC BY 4.0". Campo vazio vira "não informado" (um projeto pode trazer
/// um crédito de fora).
pub fn linha_de_credito(
    titulo: &str,
    autor: &str,
    url: &str,
    licenca: &str,
    alterado: &str,
    aviso: &str,
) -> LinhaCcBy {
    fn campo(valor: &str) -> &str {
        let limpo = valor.trim();
        if limpo.is_empty() {
            "não informado"
        } else {
            limpo
        }
    }
    let licenca_na_tela = if licenca.trim() == acervo::LICENCA_CC_BY {
        "CC BY 4.0"
    } else {
        campo(licenca)
    };
    LinhaCcBy {
        texto: format!(
            "{}, {}, {}, {}, {}",
            campo(titulo),
            campo(autor),
            campo(url),
            licenca_na_tela,
            campo(alterado)
        ),
        link: url.trim().to_owned(),
        link_clicavel: link_https_ok(url.trim()),
        aviso: aviso.trim().to_owned(),
    }
}

fn titulo_do_item(item: &Item) -> &str {
    item.titulo_original.as_deref().unwrap_or(&item.nome)
}

/// Os itens CC BY 4.0 dos pacotes instalados, na ordem da tela (pelo título).
pub fn creditos_cc_by_do_acervo(acervo: &Acervos) -> Vec<LinhaCcBy> {
    let mut itens: Vec<&Item> = acervo
        .itens()
        .into_iter()
        .filter(|item| item.licenca == acervo::LICENCA_CC_BY)
        .collect();
    itens.sort_by(|a, b| {
        normalizar_busca(titulo_do_item(a))
            .cmp(&normalizar_busca(titulo_do_item(b)))
            .then_with(|| a.id.cmp(&b.id))
    });
    itens
        .into_iter()
        .map(|item| {
            linha_de_credito(
                titulo_do_item(item),
                &item.autor,
                &item.url,
                &item.licenca,
                &item.alterado,
                item.aviso_do_licenciador.as_deref().unwrap_or(""),
            )
        })
        .collect()
}

/// Os créditos dos objetos do projeto aberto, sem repetição (um por texto igual). Não depende de pacote
/// instalado: um projeto com crédito aberto num computador sem o acervo também os mostra.
pub fn creditos_do_projeto(projeto: &modelo::Projeto) -> Vec<LinhaCcBy> {
    creditos_dos_objetos(
        projeto
            .malhas()
            .iter()
            .filter_map(|(_, m)| m.credito.as_ref()),
    )
}

/// O núcleo de [`creditos_do_projeto`]: todo crédito gravado, com a licença como veio, uma linha por
/// texto igual (texto e aviso).
pub fn creditos_dos_objetos<'a>(
    creditos: impl Iterator<Item = &'a modelo::CreditoDoObjeto>,
) -> Vec<LinhaCcBy> {
    let mut vistos: std::collections::BTreeMap<String, LinhaCcBy> =
        std::collections::BTreeMap::new();
    for c in creditos {
        let aviso = c.aviso.as_deref().unwrap_or("");
        let linha = linha_de_credito(&c.titulo, &c.autor, &c.url, &c.licenca, &c.alterado, aviso);
        vistos
            .entry(format!("{}\u{1f}{}", linha.texto, linha.aviso))
            .or_insert(linha);
    }
    vistos.into_values().collect()
}

/// O que a tela dos créditos mostra: a lista, os textos e a frase das fontes (vazios sem acervo), se o
/// acervo está instalado (com o motivo quando não está), os itens CC BY do acervo e os do projeto aberto.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct EstadoDosCreditos {
    pub instalado: bool,
    pub motivo: String,
    pub linhas: Vec<LinhaDeCredito>,
    pub textos: Vec<TextoDeLicenca>,
    pub fontes: String,
    pub cc_by_acervo: Vec<LinhaCcBy>,
    pub cc_by_projeto: Vec<LinhaCcBy>,
    /// Aviso curto da última ação (por exemplo, um link que não se abre).
    pub aviso: String,
}

/// Os créditos a partir do acervo instalado (`None` = não instalado, com o `motivo`), e os CC BY do
/// projeto aberto (`cc_by_projeto`, de [`creditos_do_projeto`]).
pub fn estado_dos_creditos(
    acervo: Option<&Acervos>,
    motivo: Option<&str>,
    cc_by_projeto: Vec<LinhaCcBy>,
) -> EstadoDosCreditos {
    match acervo {
        None => EstadoDosCreditos {
            instalado: false,
            motivo: motivo.unwrap_or_default().to_owned(),
            cc_by_projeto,
            ..EstadoDosCreditos::default()
        },
        Some(acervo) => EstadoDosCreditos {
            instalado: true,
            motivo: String::new(),
            linhas: creditos(acervo),
            textos: textos_de_licenca(acervo),
            fontes: frase_das_fontes(acervo),
            cc_by_acervo: creditos_cc_by_do_acervo(acervo),
            cc_by_projeto,
            aviso: String::new(),
        },
    }
}

/// O aviso que a mensagem de sucesso de uma exportação mostra quando o projeto tem obra CC BY 4.0 (o
/// desenho não leva carimbo: quem leva o projeto para fora manda os créditos junto). `None` quando não tem.
/// Decisão única: todas as exportações de projeto chamam esta função.
pub fn aviso_de_credito_na_exportacao(projeto: &modelo::Projeto) -> Option<&'static str> {
    // A malha da remessa do arquiteto traz o crédito da obra dele, não do projeto: não leva o aviso.
    let do_arquiteto = projeto.malhas_do_arquiteto();
    projeto
        .malhas()
        .iter()
        .filter(|(id, _)| !do_arquiteto.contains(id))
        .any(|(_, m)| m.credito.as_ref().is_some_and(|c| e_cc_by(&c.licenca)))
        .then_some(AVISO_DE_CREDITO_NA_EXPORTACAO)
}

/// `true` quando a licença é a CC BY 4.0, escrita como "CC-BY-4.0" ou "CC BY 4.0" (um projeto trazido de
/// fora pode escrever de outro jeito, e leva o aviso do mesmo jeito).
fn e_cc_by(licenca: &str) -> bool {
    licenca
        .split_whitespace()
        .collect::<Vec<&str>>()
        .join("-")
        .eq_ignore_ascii_case(acervo::LICENCA_CC_BY)
}

/// Põe o aviso dos créditos à frente da mensagem de uma exportação: o caminho do arquivo fica depois, e a
/// faixa do rodapé corta o fim da mensagem, não o começo (N1). Sem aviso, a mensagem volta igual.
pub fn com_aviso_de_credito(mensagem: String, aviso: Option<&str>) -> String {
    match aviso {
        Some(aviso) => format!("{aviso} {mensagem}"),
        None => mensagem,
    }
}

/// O texto do aviso de [`aviso_de_credito_na_exportacao`].
pub const AVISO_DE_CREDITO_NA_EXPORTACAO: &str =
    "Este projeto usa obras CC BY: envie junto os créditos (Sobre > Créditos > Copiar créditos).";

/// O texto que o botão "Copiar créditos" põe na área de transferência: só os créditos do projeto aberto
/// (sem os itens do pacote instalado), cada um com o aviso do licenciador quando tem, e o link da licença
/// CC BY 4.0. Projeto sem crédito diz isso. Não carimba nada em imagem nem em PDF.
pub fn texto_para_copiar(c: &EstadoDosCreditos) -> String {
    if c.cc_by_projeto.is_empty() {
        return "Este projeto não tem obras CC BY 4.0 com crédito para copiar.".to_owned();
    }
    let mut linhas = vec!["Créditos das obras deste projeto:".to_owned()];
    for linha in &c.cc_by_projeto {
        linhas.push(linha.texto.clone());
        if !linha.aviso.is_empty() {
            linhas.push(format!("Aviso do licenciador: {}", linha.aviso));
        }
    }
    linhas.push(format!("Licença CC BY 4.0: {LINK_DA_LICENCA_CC_BY}"));
    linhas.join("\n")
}

/// Uma miniatura pronta para a tela: largura, altura e os pixels RGBA de 8 bits.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Miniatura {
    pub largura: u32,
    pub altura: u32,
    pub rgba: Vec<u8>,
}

/// A miniatura de um item: o arquivo de papel `Miniatura` se o item tem um; senão, a cor reduzida, sempre
/// com no máximo 256 px no maior lado. `None` quando a imagem não serve (o item não existe, o arquivo não
/// lê ou não decodifica): quem chama mostra o quadro cinza compartilhado. Nunca dá pânico.
pub fn miniatura_ou_nada(acervo: &Acervos, id: &str) -> Option<Miniatura> {
    let item = acervo.item(id)?;
    let papel = if item.arquivos.iter().any(|a| a.papel == Papel::Miniatura) {
        Papel::Miniatura
    } else {
        Papel::Cor
    };
    let bytes = acervo.ler_arquivo(id, papel).ok()?;
    let imagem = decodificar(&bytes).ok()?;
    Some(reduzir(&imagem, LADO_DA_MINIATURA))
}

/// Uma miniatura cinza de `LADO_DA_MINIATURA` (o que a tela mostra quando a imagem não serve).
pub fn quadro_cinza() -> Miniatura {
    let lado = LADO_DA_MINIATURA;
    let rgba = [0x8a, 0x8a, 0x8a, 0xff].repeat((lado * lado) as usize);
    Miniatura {
        largura: lado,
        altura: lado,
        rgba,
    }
}

/// Reduz a imagem para que o maior lado tenha no máximo `lado` pixels (sem aumentar), por média de
/// área: cada pixel de saída é a média do retângulo da origem que ele cobre.
pub fn reduzir(imagem: &ImagemRgba8, lado: u32) -> Miniatura {
    let (w, h) = (imagem.largura, imagem.altura);
    if w == 0 || h == 0 || imagem.dados.len() < (w as usize) * (h as usize) * 4 {
        return quadro_cinza();
    }
    let maior = w.max(h);
    let (dw, dh) = if maior <= lado {
        (w, h)
    } else {
        let escala = f64::from(lado) / f64::from(maior);
        let dw = ((f64::from(w) * escala).round() as u32).clamp(1, lado);
        let dh = ((f64::from(h) * escala).round() as u32).clamp(1, lado);
        (dw, dh)
    };
    let origem = |d: u32, dim_d: u32, dim_o: u32| -> (u32, u32) {
        let inicio = (u64::from(d) * u64::from(dim_o) / u64::from(dim_d)) as u32;
        let fim = (u64::from(d + 1) * u64::from(dim_o) / u64::from(dim_d)) as u32;
        (inicio.min(dim_o - 1), fim.clamp(inicio + 1, dim_o))
    };
    let mut rgba = Vec::with_capacity((dw as usize) * (dh as usize) * 4);
    for dy in 0..dh {
        let (y0, y1) = origem(dy, dh, h);
        for dx in 0..dw {
            let (x0, x1) = origem(dx, dw, w);
            let mut soma = [0u64; 4];
            for y in y0..y1 {
                for x in x0..x1 {
                    let i = ((y as usize) * (w as usize) + (x as usize)) * 4;
                    for (c, s) in soma.iter_mut().enumerate() {
                        *s += u64::from(imagem.dados[i + c]);
                    }
                }
            }
            let n = u64::from(y1 - y0) * u64::from(x1 - x0);
            rgba.extend(soma.iter().map(|s| (s / n) as u8));
        }
    }
    Miniatura {
        largura: dw,
        altura: dh,
        rgba,
    }
}

/// Um número de milímetros inteiro com ponto a cada três dígitos, como a tela mostra: "2.100".
pub(crate) fn milhar(mm: u64) -> String {
    let digitos = mm.to_string();
    let mut texto = String::with_capacity(digitos.len() + digitos.len() / 3);
    for (i, c) in digitos.chars().enumerate() {
        if i > 0 && (digitos.len() - i).is_multiple_of(3) {
            texto.push('.');
        }
        texto.push(c);
    }
    texto
}

/// As medidas de um objeto para a tela, L × P × A em mm sem casas: "2.100 × 900 × 780 mm". `None` sem medida.
pub fn medidas_do_objeto(item: &Item) -> Option<String> {
    item.medida_mm.map(|medida| {
        let lados: Vec<String> = medida
            .iter()
            .map(|lado| milhar(lado.round() as u64))
            .collect();
        format!("{} mm", lados.join(" × "))
    })
}

/// O apoio de um objeto para a tela ("Chão", "Parede"...), ou "não informado".
pub fn apoio_do_item(item: &Item) -> String {
    item.apoio.map_or_else(
        || "não informado".to_owned(),
        |apoio| apoio.rotulo().to_owned(),
    )
}

/// O detalhe de um item para a tela: a categoria e a fonte, e o tamanho físico quando há. No cartão de um
/// objeto com medida, a medida curta (L × P × A).
pub fn detalhe_do_item(item: &Item) -> String {
    if item.categoria == Categoria::Objeto
        && let Some(medidas) = medidas_do_objeto(item)
    {
        return medidas;
    }
    let categoria = Aba::TODAS
        .iter()
        .find(|aba| aba.contem(item.categoria))
        .map_or("", |aba| aba.rotulo());
    format!("{categoria} · {}", item.fonte)
}

/// O tamanho físico de um item, em milímetros, para a tela (`None` se o item não tem).
pub fn tamanho_do_item(item: &Item) -> Option<String> {
    item.tamanho_mm.map(|[largura, altura]| {
        format!(
            "{} × {} mm",
            milhar(largura.round() as u64),
            milhar(altura.round() as u64)
        )
    })
}

/// Se a tela oferece "Inserir no projeto": só na aba dos objetos, com um objeto escolhido (a
/// categoria do item escolhido, se há um).
pub fn pode_inserir_no_projeto(aba: Aba, categoria_escolhida: Option<Categoria>) -> bool {
    aba == Aba::Objetos && categoria_escolhida == Some(Categoria::Objeto)
}

/// Estado dos botões "Aplicar no piso" e "Aplicar no forro" na tela do acervo.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct EstadoRevestimento {
    /// Exibe o botão "Aplicar no piso" (há cômodo selecionado e a categoria serve para piso).
    pub mostra_piso: bool,
    /// Habilita o botão "Aplicar no piso" (o cômodo selecionado tem pelo menos um piso).
    pub pode_aplicar_piso: bool,
    /// Exibe o botão "Aplicar no forro" (há cômodo selecionado e a categoria serve para forro).
    pub mostra_forro: bool,
    /// Habilita o botão "Aplicar no forro" (o cômodo selecionado tem pelo menos um forro).
    pub pode_aplicar_forro: bool,
    /// Dica clara quando não há cômodo selecionado, quando a categoria é incompatível ou quando o
    /// cômodo não possui o revestimento correspondente.
    pub dica: String,
}

/// Decide visibilidade, habilitação e dica dos botões "Aplicar no piso" e "Aplicar no forro".
pub fn estado_revestimento(
    aba: Aba,
    categoria_escolhida: Option<Categoria>,
    comodo_selecionado: Option<&editor::ComodoParaRevestimento>,
    total_comodos: usize,
) -> EstadoRevestimento {
    if !matches!(aba, Aba::Categoria(_)) {
        return EstadoRevestimento::default();
    }
    let Some(categoria) = categoria_escolhida else {
        return EstadoRevestimento::default();
    };
    if total_comodos == 0 {
        return EstadoRevestimento {
            dica: "Nenhum cômodo cadastrado no projeto.".to_owned(),
            ..EstadoRevestimento::default()
        };
    }
    let Some(comodo) = comodo_selecionado else {
        return EstadoRevestimento {
            dica: "Selecione um cômodo para aplicar no piso ou no forro.".to_owned(),
            ..EstadoRevestimento::default()
        };
    };
    let eleg = editor::ElegibilidadeRevestimento::da_categoria(categoria);
    if !eleg.algum() {
        return EstadoRevestimento {
            dica: "Esta categoria não se aplica a piso (piso, pedra, madeira) nem a forro (parede, pedra)."
                .to_owned(),
            ..EstadoRevestimento::default()
        };
    }
    let mostra_piso = eleg.piso;
    let pode_aplicar_piso = eleg.piso && comodo.pisos > 0;
    let mostra_forro = eleg.forro;
    let pode_aplicar_forro = eleg.forro && comodo.forros > 0;
    let dica = match (
        mostra_piso && !pode_aplicar_piso,
        mostra_forro && !pode_aplicar_forro,
    ) {
        (true, true) => format!("O cômodo {} não tem piso nem forro.", comodo.nome),
        (true, false) => format!("O cômodo {} não tem piso.", comodo.nome),
        (false, true) => format!("O cômodo {} não tem forro.", comodo.nome),
        (false, false) => String::new(),
    };
    EstadoRevestimento {
        mostra_piso,
        pode_aplicar_piso,
        mostra_forro,
        pode_aplicar_forro,
        dica,
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn o_texto_de_cima_segue_a_aba() {
        assert_eq!(
            texto_do_cabecalho(Aba::Categoria(Categoria::Madeira)),
            TEXTO_DO_CABECALHO_DE_MATERIAL
        );
        assert!(texto_do_cabecalho(Aba::Categoria(Categoria::Madeira)).starts_with("Aplicar muda"));
        assert_eq!(
            texto_do_cabecalho(Aba::Objetos),
            TEXTO_DO_CABECALHO_DOS_OBJETOS
        );
        assert!(TEXTO_DO_CABECALHO_DOS_OBJETOS.starts_with("Inserir coloca uma cópia"));
        assert_eq!(texto_do_cabecalho(Aba::Ceus), TEXTO_DO_CABECALHO_DOS_CEUS);
        assert!(TEXTO_DO_CABECALHO_DOS_CEUS.contains("céu do Realista"));
        // A aba Objetos não fala de aplicar (o texto de material contradizia a inserção).
        assert!(!TEXTO_DO_CABECALHO_DOS_OBJETOS.contains("Aplicar"));
    }

    #[test]
    fn inserir_no_projeto_so_na_aba_objetos_com_um_objeto_escolhido() {
        assert!(pode_inserir_no_projeto(
            Aba::Objetos,
            Some(Categoria::Objeto)
        ));
        assert!(!pode_inserir_no_projeto(Aba::Objetos, None));
        assert!(!pode_inserir_no_projeto(Aba::Objetos, Some(Categoria::Ceu)));
        assert!(!pode_inserir_no_projeto(Aba::Ceus, Some(Categoria::Ceu)));
        assert!(!pode_inserir_no_projeto(
            Aba::Categoria(Categoria::Madeira),
            Some(Categoria::Madeira)
        ));
    }

    #[test]
    fn busca_sem_diferenciar_caixa_nem_acento() {
        assert_eq!(normalizar_busca("  Plástico   AZUL "), "plastico azul");
        assert_eq!(normalizar_busca("PLASTICO"), normalizar_busca("plástico"));
        assert_eq!(normalizar_busca("Carvalhão"), "carvalhao");
        assert_eq!(normalizar_busca(""), "");
    }

    /// Acento decomposto (NFD: a letra e o combinante) busca igual ao acento precomposto.
    #[test]
    fn busca_trata_o_acento_decomposto_nfd() {
        assert_eq!(normalizar_busca("Pla\u{301}stico"), "plastico");
        assert_eq!(
            normalizar_busca("Pla\u{301}stico"),
            normalizar_busca("Plástico")
        );
        assert_eq!(normalizar_busca("Cafe\u{301}"), normalizar_busca("café"));
        assert_eq!(normalizar_busca("C\u{327}a"), "ca");
    }

    /// Sem acervo, a tela diz que o acervo não está instalado e leva o motivo; não há itens nem resumo.
    #[test]
    fn sem_acervo_a_tela_diz_que_nao_esta_instalado_com_o_motivo() {
        let e = estado_da_tela(
            None,
            Some("a pasta do acervo não foi encontrada"),
            Aba::TODAS[0],
            "",
            FiltroDeObjeto::Todos,
        );
        assert!(!e.instalado);
        assert_eq!(e.titulo, "O acervo não está instalado.");
        assert_eq!(e.motivo, "a pasta do acervo não foi encontrada");
        assert!(e.itens.is_empty());
        assert!(e.resumo.is_empty());
        let sem_motivo = estado_da_tela(None, None, Aba::Objetos, "céu", FiltroDeObjeto::Todos);
        assert!(!sem_motivo.instalado);
        assert_eq!(sem_motivo.motivo, "");
    }

    /// Sem acervo, os créditos também não listam nada e levam o motivo.
    #[test]
    fn sem_acervo_os_creditos_levam_o_motivo_e_nao_listam_nada() {
        let c = estado_dos_creditos(None, Some("o manifesto está estragado"), Vec::new());
        assert!(!c.instalado);
        assert_eq!(c.motivo, "o manifesto está estragado");
        assert!(c.linhas.is_empty() && c.textos.is_empty());
        assert!(c.fontes.is_empty());
    }

    /// A linha CC BY segue "Título, autor, link, CC BY 4.0, alterações"; campo vazio diz "não informado".
    #[test]
    fn linha_de_credito_segue_o_formato_pedido() {
        let l = linha_de_credito(
            "Cadeira original",
            "Maria Teste",
            "https://commons.wikimedia.org/wiki/File:Cadeira.glb",
            "CC-BY-4.0",
            "redimensionada",
            "Copyright 2026 Maria Teste.",
        );
        assert_eq!(
            l.texto,
            "Cadeira original, Maria Teste, https://commons.wikimedia.org/wiki/File:Cadeira.glb, CC BY 4.0, redimensionada"
        );
        assert!(l.link_clicavel);
        assert_eq!(l.aviso, "Copyright 2026 Maria Teste.");
        let vazia = linha_de_credito("", "  ", "", "", "", "");
        assert_eq!(
            vazia.texto,
            "não informado, não informado, não informado, não informado, não informado"
        );
        assert!(!vazia.link_clicavel);
        // A licença como veio: a que não é a da CC BY sai como está escrita.
        let outra = linha_de_credito(
            "Obra",
            "Autora",
            "https://exemplo.org/o",
            "CC BY 4.0",
            "x",
            "",
        );
        assert!(outra.texto.contains(", CC BY 4.0, x"), "{}", outra.texto);
    }

    #[test]
    fn so_https_vira_link_clicavel() {
        assert!(link_https_ok(
            "https://creativecommons.org/licenses/by/4.0/"
        ));
        assert!(!link_https_ok("http://exemplo.org/obra"));
        assert!(!link_https_ok("javascript:alert(1)"));
        assert!(!link_https_ok("https://exemplo.org/obra com espaço"));
        assert!(!link_https_ok("https://exemplo.org/\u{0007}obra"));
        assert!(!link_https_ok("https://"));
        let longo = format!("https://exemplo.org/{}", "a".repeat(2100));
        assert!(!link_https_ok(&longo));
        // Url cortada no teto, fora do ASCII, com caractere que engana, ou com `@` no servidor: texto.
        let no_teto = format!("https://exemplo.org/{}", "a".repeat(300));
        assert!(!link_https_ok(&no_teto), "acima de 300 não é link");
        assert!(!link_https_ok("https://exemplo.org/obra\u{202E}ocaf"));
        assert!(!link_https_ok("https://exemplo.org/obra_ção"));
        assert!(!link_https_ok("https://site@outro.org/obra"));
        assert!(link_https_ok(
            "https://commons.wikimedia.org/wiki/File:Obra.glb"
        ));
    }

    /// Os créditos do projeto: todo crédito gravado, sem repetir o mesmo texto, com a licença como veio.
    #[test]
    fn creditos_dos_objetos_sem_repeticao_e_com_a_licenca_como_veio() {
        use modelo::CreditoDoObjeto;
        let credito = |titulo: &str, licenca: &str| CreditoDoObjeto {
            titulo: titulo.into(),
            autor: "Autora".into(),
            url: "https://exemplo.org/obra".into(),
            licenca: licenca.into(),
            alterado: "cortada".into(),
            fonte: "Fonte".into(),
            aviso: None,
        };
        let objetos = [
            credito("Obra B", "CC-BY-4.0"),
            credito("Obra A", "CC-BY-4.0"),
            credito("Obra A", "CC-BY-4.0"),
            credito("Obra zero", "CC0-1.0"),
        ];
        let linhas = creditos_dos_objetos(objetos.iter());
        assert_eq!(linhas.len(), 3, "{linhas:?}");
        assert!(linhas[0].texto.starts_with("Obra A"));
        assert!(linhas[1].texto.starts_with("Obra B"));
        assert!(
            linhas[2].texto.contains(", CC0-1.0, "),
            "{}",
            linhas[2].texto
        );
        assert!(creditos_dos_objetos(std::iter::empty()).is_empty());
    }

    #[test]
    fn a_nota_da_troca_diz_o_que_sai_com_a_aparencia_antiga() {
        assert_eq!(
            NOTA_DA_TROCA,
            "Substitui a aparência atual do material (padrão e reflexo incluídos)."
        );
    }

    #[test]
    fn abas_cobrem_as_categorias_e_nao_se_repetem() {
        assert_eq!(Aba::TODAS.len(), 10);
        assert_eq!(Aba::TODAS[0].rotulo(), "Madeira");
        assert_eq!(Aba::TODAS[7].rotulo(), "Plástico");
        assert_eq!(Aba::TODAS[8], Aba::Ceus);
        assert_eq!(Aba::TODAS[9], Aba::Objetos);
        for (i, aba) in Aba::TODAS.iter().enumerate() {
            assert_eq!(aba.indice(), i);
            assert_eq!(Aba::do_indice(i), Some(*aba));
        }
        assert_eq!(Aba::do_indice(10), None);
        assert!(Aba::Ceus.contem(Categoria::Ceu));
        assert!(!Aba::Ceus.contem(Categoria::Madeira));
        assert!(Aba::Categoria(Categoria::Madeira).contem(Categoria::Madeira));
        assert!(!Aba::Categoria(Categoria::Madeira).contem(Categoria::Ceu));
    }

    #[test]
    fn reduzir_nao_aumenta_e_faz_a_media_da_area() {
        // 4 x 2: pixels pretos à esquerda, brancos à direita. Reduzido a 2 px no maior lado: 2 x 1.
        let mut dados = Vec::new();
        for _ in 0..2 {
            for x in 0..4 {
                let v = if x < 2 { 0u8 } else { 255u8 };
                dados.extend_from_slice(&[v, v, v, 255]);
            }
        }
        let imagem = ImagemRgba8 {
            largura: 4,
            altura: 2,
            dados,
        };
        let r = reduzir(&imagem, 2);
        assert_eq!((r.largura, r.altura), (2, 1));
        assert_eq!(&r.rgba[0..4], &[0, 0, 0, 255]);
        assert_eq!(&r.rgba[4..8], &[255, 255, 255, 255]);
        // Já cabe: não muda o tamanho.
        let igual = reduzir(&imagem, 256);
        assert_eq!((igual.largura, igual.altura), (4, 2));
    }

    #[test]
    fn quadro_cinza_tem_256_e_imagem_vazia_vira_cinza() {
        let cinza = quadro_cinza();
        assert_eq!((cinza.largura, cinza.altura), (256, 256));
        assert_eq!(cinza.rgba.len(), 256 * 256 * 4);
        let vazia = ImagemRgba8 {
            largura: 0,
            altura: 0,
            dados: vec![],
        };
        assert_eq!(reduzir(&vazia, 256), quadro_cinza());
    }

    use crate::acervo_teste::{PastaDeTeste, montar_acervo_de_teste};
    use acervo::Categoria;

    fn ids(itens: &[&Item]) -> Vec<String> {
        itens.iter().map(|i| i.id.clone()).collect()
    }

    #[test]
    fn abas_filtram_por_categoria_e_a_busca_nao_diferencia_caixa_nem_acento() {
        let pasta = PastaDeTeste::nova("abas");
        let acervo = montar_acervo_de_teste(&pasta.caminho().join("acervo"));
        let madeira = itens_da_aba(&acervo, Aba::Categoria(Categoria::Madeira), "");
        assert_eq!(ids(&madeira), vec!["ambientcg/Wood049"]);
        assert_eq!(
            ids(&itens_da_aba(&acervo, Aba::Ceus, "")),
            vec!["polyhaven/quarry_01"]
        );
        assert_eq!(
            ids(&itens_da_aba(&acervo, Aba::Objetos, "")),
            vec![
                "quaternius/Cadeira01",
                "quaternius/Mesa01",
                "quaternius/Vaso01"
            ]
        );
        // Busca sem caixa e sem acento: "PLÁSTICO" acha o plástico; "carvalho" acha o carvalho.
        let plastico = itens_da_aba(&acervo, Aba::Categoria(Categoria::Plastico), "PLÁSTICO");
        assert_eq!(ids(&plastico), vec!["quaternius/Plastico01"]);
        assert_eq!(
            ids(&itens_da_aba(
                &acervo,
                Aba::Categoria(Categoria::Madeira),
                "CARVALHO"
            )),
            vec!["ambientcg/Wood049"]
        );
        // Busca que não acha nada, e busca que acha só pelo id.
        assert!(itens_da_aba(&acervo, Aba::Categoria(Categoria::Madeira), "zzz").is_empty());
        assert_eq!(
            ids(&itens_da_aba(
                &acervo,
                Aba::Categoria(Categoria::Madeira),
                "wood049"
            )),
            vec!["ambientcg/Wood049"]
        );
        assert_eq!(
            ids(&itens_da_aba(&acervo, Aba::Categoria(Categoria::Vidro), "")),
            vec!["ambientcg/Vidro01"]
        );
    }

    #[test]
    fn os_dois_pacotes_entram_juntos_na_lista_no_resumo_e_na_busca() {
        use crate::acervo_teste::montar_pacote_de_objetos_de_teste;
        let pasta = PastaDeTeste::nova("conjunto");
        let principal = pasta.caminho().join("acervo");
        let objetos = pasta.caminho().join("acervo-objetos");
        let so_principal = montar_acervo_de_teste(&principal);
        montar_pacote_de_objetos_de_teste(&objetos);
        let conjunto = Acervos::abrir(Some(&principal), Some(&objetos));
        // Os dois pacotes somam: o do programa (materiais, céus e objetos antigos) e os 2 do pacote de objetos.
        assert_eq!(conjunto.total_de_itens(), so_principal.total_de_itens() + 2);
        let do_objetos = ids(&itens_da_aba(&conjunto, Aba::Objetos, ""));
        assert!(
            do_objetos.contains(&"polyhaven/sofa_01".to_owned()),
            "{do_objetos:?}"
        );
        assert!(
            do_objetos.contains(&"quaternius/Vaso01".to_owned()),
            "{do_objetos:?}"
        );
        let tela = estado_da_tela(
            Some(&conjunto),
            None,
            Aba::Objetos,
            "",
            FiltroDeObjeto::Todos,
        );
        assert_eq!(
            tela.resumo,
            format!("{} itens no acervo", conjunto.total_de_itens())
        );
        // A busca acha um objeto do pacote de objetos sem diferenciar caixa nem acento.
        assert_eq!(
            ids(&itens_da_aba(&conjunto, Aba::Objetos, "SOFÁ")),
            vec!["polyhaven/sofa_01"]
        );
    }

    #[test]
    fn so_o_pacote_de_objetos_instalado_tem_as_abas_de_material_vazias() {
        use crate::acervo_teste::montar_pacote_de_objetos_de_teste;
        let pasta = PastaDeTeste::nova("so-objetos");
        let objetos = pasta.caminho().join("acervo-objetos");
        montar_pacote_de_objetos_de_teste(&objetos);
        let conjunto = Acervos::abrir(None, Some(&objetos));
        assert!(
            itens_da_aba(&conjunto, Aba::Categoria(Categoria::Madeira), "").is_empty(),
            "sem pacote principal, a aba de madeira fica vazia"
        );
        assert_eq!(ids(&itens_da_aba(&conjunto, Aba::Objetos, "")).len(), 2);
        let filtros = filtros_de_objetos(&conjunto);
        assert!(filtros.contains(&FiltroDeObjeto::Subcategoria(Subcategoria::Sofa)));
        assert!(filtros.contains(&FiltroDeObjeto::Subcategoria(Subcategoria::Decoracao)));
    }

    #[test]
    fn pacote_estragado_aparece_como_nota_no_resumo_com_o_outro_instalado() {
        use crate::acervo_teste::montar_pacote_de_objetos_de_teste;
        let pasta = PastaDeTeste::nova("estragado");
        let objetos = pasta.caminho().join("acervo-objetos");
        montar_pacote_de_objetos_de_teste(&objetos);
        let principal = pasta.caminho().join("acervo");
        fs::create_dir_all(&principal).unwrap();
        fs::write(principal.join("acervo.json"), b"{ nao e json").unwrap();
        let conjunto = Acervos::abrir(Some(&principal), Some(&objetos));
        let motivo = "O acervo não abriu: JSON inválido.";
        let tela = estado_da_tela(
            Some(&conjunto),
            Some(motivo),
            Aba::Objetos,
            "",
            FiltroDeObjeto::Todos,
        );
        assert!(tela.instalado, "os objetos instalados continuam na tela");
        assert!(tela.resumo.contains(motivo), "{}", tela.resumo);
        assert_eq!(
            ids(&tela.itens),
            ids(&itens_da_aba(&conjunto, Aba::Objetos, ""))
        );
    }

    #[test]
    fn textos_de_licenca_saem_uma_vez_mesmo_com_dois_pacotes() {
        use crate::acervo_teste::montar_pacote_de_objetos_de_teste;
        let pasta = PastaDeTeste::nova("licencas-dois");
        let principal = pasta.caminho().join("acervo");
        let objetos = pasta.caminho().join("acervo-objetos");
        montar_acervo_de_teste(&principal);
        montar_pacote_de_objetos_de_teste(&objetos);
        let conjunto = Acervos::abrir(Some(&principal), Some(&objetos));
        let textos = textos_de_licenca(&conjunto);
        let cc0 = textos
            .iter()
            .filter(|t| t.caminho == "LICENCAS/CC0-1.0.txt")
            .count();
        assert_eq!(
            cc0, 1,
            "o CC0-1.0 dos dois pacotes é o mesmo texto e sai uma vez"
        );
        let avisos = textos
            .iter()
            .filter(|t| t.caminho == "LICENCAS/AMD-aviso.txt")
            .count();
        assert_eq!(avisos, 1);
        assert!(
            textos
                .iter()
                .all(|t| !t.texto.starts_with("Não foi possível"))
        );
    }

    #[test]
    fn mesmo_caminho_com_texto_diferente_sai_duas_vezes_com_o_pacote_no_titulo() {
        use crate::acervo_teste::montar_pacote_de_objetos_de_teste;
        let pasta = PastaDeTeste::nova("licencas-conteudo");
        let principal = pasta.caminho().join("acervo");
        let objetos = pasta.caminho().join("acervo-objetos");
        montar_acervo_de_teste(&principal);
        montar_pacote_de_objetos_de_teste(&objetos);
        // O mesmo caminho, outro texto: o aviso do outro pacote não pode sumir.
        fs::create_dir_all(objetos.join("LICENCAS")).unwrap();
        fs::write(
            objetos.join("LICENCAS/CC0-1.0.txt"),
            "Texto de licença diferente do principal.",
        )
        .unwrap();
        let conjunto = Acervos::abrir(Some(&principal), Some(&objetos));
        let textos = textos_de_licenca(&conjunto);
        let iguais: Vec<&TextoDeLicenca> = textos
            .iter()
            .filter(|t| t.caminho == "LICENCAS/CC0-1.0.txt")
            .collect();
        assert_eq!(iguais.len(), 2, "textos diferentes saem os dois");
        assert!(
            iguais.iter().all(|t| t.titulo.contains("(acervo")),
            "{:?}",
            iguais.iter().map(|t| &t.titulo).collect::<Vec<_>>()
        );
        assert!(
            iguais
                .iter()
                .any(|t| t.titulo.contains("acervo de objetos"))
        );
    }

    #[test]
    fn itens_saem_na_ordem_do_nome_e_os_creditos_listam_todos() {
        let pasta = PastaDeTeste::nova("ordem");
        let acervo = montar_acervo_de_teste(&pasta.caminho().join("acervo"));
        let nomes: Vec<String> = creditos(&acervo).into_iter().map(|c| c.nome).collect();
        let mut ordenados = nomes.clone();
        ordenados.sort_by_key(|n| normalizar_busca(n));
        assert_eq!(nomes, ordenados, "os créditos saem pelo nome");
        // Todos os itens do manifesto, sem exceção (inclusive céu, objeto e o de Apache-2.0).
        let creditos = creditos(&acervo);
        assert_eq!(creditos.len(), acervo.total_de_itens());
        for item in acervo.itens() {
            assert!(
                creditos.iter().any(|c| c.id == item.id),
                "falta {}",
                item.id
            );
        }
        let tecido = creditos
            .iter()
            .find(|c| c.id == "amd-gpuopen/Tecido01")
            .unwrap();
        assert_eq!(tecido.licenca, "Apache-2.0");
        assert_eq!(tecido.aviso.as_deref(), Some("LICENCAS/AMD-aviso.txt"));
    }

    #[test]
    fn a_frase_das_fontes_so_cita_as_que_o_manifesto_tem() {
        let pasta = PastaDeTeste::nova("fontes");
        let acervo = montar_acervo_de_teste(&pasta.caminho().join("acervo"));
        let frase = frase_das_fontes(&acervo);
        for fonte in [
            "Poly Haven",
            "ambientCG",
            "AMD GPUOpen",
            "Kenney",
            "Quaternius",
        ] {
            assert!(frase.contains(fonte), "{frase}");
        }
        assert!(!frase.contains("Physically Based"), "{frase}");
        assert!(frase.contains("CC0 ou Apache-2.0"), "{frase}");
    }

    #[test]
    fn textos_de_licenca_leem_cc0_apache_e_cada_aviso() {
        let pasta = PastaDeTeste::nova("textos");
        let acervo = montar_acervo_de_teste(&pasta.caminho().join("acervo"));
        let textos = textos_de_licenca(&acervo);
        let titulos: Vec<&str> = textos.iter().map(|t| t.titulo.as_str()).collect();
        assert_eq!(titulos, vec!["CC0-1.0", "Apache-2.0", "AMD-aviso"]);
        assert!(textos[0].texto.contains("CC0"), "o texto integral da CC0");
        assert!(
            textos[1].texto.contains("Apache"),
            "o texto integral da Apache"
        );
        assert_eq!(
            textos[2].texto,
            "Aviso de teste (Apache-2.0): este texto só existe no acervo de teste.\n"
        );
        assert_eq!(textos[2].caminho, "LICENCAS/AMD-aviso.txt");
    }

    #[test]
    fn miniatura_vem_do_arquivo_miniatura_ou_da_cor_e_o_que_nao_le_vira_cinza() {
        let pasta = PastaDeTeste::nova("miniaturas");
        let raiz = pasta.caminho().join("acervo");
        let acervo = montar_acervo_de_teste(&raiz);
        // A da pedra vem do arquivo Miniatura (32 px); a da madeira, da cor (64 px). Nenhuma passa de 256.
        let pedra =
            miniatura_ou_nada(&acervo, "ambientcg/Stone001").expect("a pedra tem miniatura");
        assert_eq!((pedra.largura, pedra.altura), (32, 32));
        let madeira =
            miniatura_ou_nada(&acervo, "ambientcg/Wood049").expect("a madeira tem miniatura");
        assert_eq!((madeira.largura, madeira.altura), (64, 64));
        // Um arquivo trocado depois do manifesto (sha256 diferente) não é lido: não há miniatura (a tela
        // mostra o quadro cinza compartilhado, sem guardar 256 px por item).
        fs::write(raiz.join("materiais/Metal034_cor.png"), b"nao e png").unwrap();
        assert!(miniatura_ou_nada(&acervo, "ambientcg/Metal034").is_none());
        // Item que não existe: também sem miniatura, sem pânico.
        assert!(miniatura_ou_nada(&acervo, "ambientcg/NaoExiste").is_none());
        // E a miniatura de quem falha, quando é preciso uma, é o quadro cinza de 256 px.
        assert_eq!(quadro_cinza().largura, LADO_DA_MINIATURA);
    }

    #[test]
    fn reduzir_uma_imagem_grande_cabe_em_256() {
        let largura = 512u32;
        let altura = 256u32;
        let imagem = ImagemRgba8 {
            largura,
            altura,
            dados: vec![90u8; (largura * altura * 4) as usize],
        };
        let r = reduzir(&imagem, LADO_DA_MINIATURA);
        assert_eq!((r.largura, r.altura), (256, 128));
        assert!(r.rgba.iter().all(|b| *b == 90), "média de uma cor é a cor");
    }

    #[test]
    fn detalhe_e_tamanho_do_item_para_a_tela() {
        let pasta = PastaDeTeste::nova("detalhe");
        let acervo = montar_acervo_de_teste(&pasta.caminho().join("acervo"));
        let madeira = acervo.item("ambientcg/Wood049").unwrap();
        assert_eq!(detalhe_do_item(madeira), "Madeira · ambientCG");
        assert_eq!(
            tamanho_do_item(madeira).as_deref(),
            Some("2.750 × 1.850 mm")
        );
        let cadeira = acervo.item("quaternius/Cadeira01").unwrap();
        assert_eq!(tamanho_do_item(cadeira), None);
        assert_eq!(detalhe_do_item(cadeira), "450 × 500 × 900 mm");
        assert_eq!(
            medidas_do_objeto(cadeira).as_deref(),
            Some("450 × 500 × 900 mm")
        );
        assert_eq!(apoio_do_item(cadeira), "Chão");
        let vaso = acervo.item("quaternius/Vaso01").unwrap();
        assert_eq!(medidas_do_objeto(vaso), None);
        assert_eq!(apoio_do_item(vaso), "não informado");
    }

    #[test]
    fn medidas_do_objeto_separam_milhar_com_ponto() {
        let pasta = PastaDeTeste::nova("milhar");
        let acervo = montar_acervo_de_teste(&pasta.caminho().join("acervo"));
        let mesa = acervo.item("quaternius/Mesa01").unwrap();
        assert_eq!(
            medidas_do_objeto(mesa).as_deref(),
            Some("1.200 × 1.200 × 450 mm")
        );
        assert_eq!(milhar(0), "0");
        assert_eq!(milhar(999), "999");
        assert_eq!(milhar(1000), "1.000");
        assert_eq!(milhar(20000), "20.000");
    }

    #[test]
    fn filtros_da_aba_objetos_sao_todos_as_subcategorias_existentes_e_outros() {
        let pasta = PastaDeTeste::nova("filtros");
        let acervo = montar_acervo_de_teste(&pasta.caminho().join("acervo"));
        let filtros: Vec<&str> = filtros_de_objetos(&acervo)
            .iter()
            .map(|f| f.rotulo())
            .collect();
        // Na ordem do enum: só cadeira e mesa existem; o Vaso não tem subcategoria, então "Outros".
        assert_eq!(filtros, ["Todos", "Cadeiras e bancos", "Mesas", "Outros"]);
    }

    #[test]
    fn filtro_combina_com_a_busca_e_so_vale_na_aba_objetos() {
        let pasta = PastaDeTeste::nova("filtro-busca");
        let acervo = montar_acervo_de_teste(&pasta.caminho().join("acervo"));
        let mesas = FiltroDeObjeto::Subcategoria(Subcategoria::Mesa);
        assert_eq!(
            ids(&itens_da_tela(&acervo, Aba::Objetos, "", mesas)),
            vec!["quaternius/Mesa01"]
        );
        // Filtro de mesa com busca de cadeira: nada.
        assert!(itens_da_tela(&acervo, Aba::Objetos, "cadeira", mesas).is_empty());
        assert_eq!(
            ids(&itens_da_tela(
                &acervo,
                Aba::Objetos,
                "vaso",
                FiltroDeObjeto::Outros
            )),
            vec!["quaternius/Vaso01"]
        );
        // Fora da aba Objetos, o filtro não vale: o material aparece igual.
        assert_eq!(
            ids(&itens_da_tela(
                &acervo,
                Aba::Categoria(Categoria::Madeira),
                "",
                mesas
            )),
            vec!["ambientcg/Wood049"]
        );
        let tela = estado_da_tela(
            Some(&acervo),
            None,
            Aba::Categoria(Categoria::Madeira),
            "",
            mesas,
        );
        assert!(
            tela.filtros.is_empty(),
            "sem linha de filtros fora dos objetos"
        );
        assert_eq!(tela.filtro, FiltroDeObjeto::Todos);
    }

    #[test]
    fn busca_por_palavras_em_qualquer_ordem_e_campo() {
        let pasta = PastaDeTeste::nova("palavras");
        let acervo = montar_acervo_de_teste(&pasta.caminho().join("acervo"));
        // "mesa redonda" acha "Mesa de centro redonda" (duas palavras, no nome).
        assert_eq!(
            ids(&itens_da_aba(&acervo, Aba::Objetos, "mesa redonda")),
            vec!["quaternius/Mesa01"]
        );
        // Ordem invertida, sem caixa nem acento.
        assert_eq!(
            ids(&itens_da_aba(&acervo, Aba::Objetos, "REDONDA mésa")),
            vec!["quaternius/Mesa01"]
        );
        // A palavra vem do rótulo da subcategoria ("Mesas") e do apoio ("Chão"): a busca acha.
        assert_eq!(
            ids(&itens_da_aba(&acervo, Aba::Objetos, "mesas chao")),
            vec!["quaternius/Mesa01"]
        );
        // Uma palavra que não aparece em nenhum campo derruba o item.
        assert!(itens_da_aba(&acervo, Aba::Objetos, "mesa parede").is_empty());
        // Nome antigo continua valendo: "Cadeira" acha a cadeira.
        assert_eq!(
            ids(&itens_da_aba(&acervo, Aba::Objetos, "cadeira")),
            vec!["quaternius/Cadeira01"]
        );
    }

    #[test]
    fn busca_de_bancada_so_acha_bancada_e_nao_todo_objeto_com_mesa() {
        // O rótulo da tela é "Bancada ou mesa", mas a busca de apoio bancada só casa com "bancada": "mesa"
        // não acha vaso nem livro que fica sobre a bancada. "Parede" continua valendo.
        let pasta = PastaDeTeste::nova("bancada");
        let raiz = pasta.caminho().join("acervo");
        fs::create_dir_all(raiz.join("LICENCAS")).unwrap();
        fs::write(
            raiz.join("LICENCAS/CC0-1.0.txt"),
            include_bytes!("../../../acervo/LICENCAS/CC0-1.0.txt"),
        )
        .unwrap();
        fs::write(
            raiz.join("LICENCAS/Apache-2.0.txt"),
            include_bytes!("../../../acervo/LICENCAS/Apache-2.0.txt"),
        )
        .unwrap();
        // Cada objeto tem o seu GLB (o arquivo principal é conferido ao abrir o acervo).
        let objeto = |id: &str, nome: &str, apoio: &str, arquivo: &str| {
            let glb = b"modelo de teste";
            fs::create_dir_all(raiz.join("objetos")).unwrap();
            fs::write(raiz.join(arquivo), glb).unwrap();
            let sha = acervo::sha256_hex(glb);
            format!(
                r#"{{"id":"{id}","revisao":1,"nome":"{nome}","categoria":"objeto","fonte":"Quaternius","url":"https://exemplo.invalido/{id}","autor":"Quaternius","licenca":"CC0-1.0","obtido_em":"2026-12-05","arquivos":[{{"caminho":"{arquivo}","papel":"objeto","sha256":"{sha}","bytes":{}}}],"alterado":"sem alteração","apoio":"{apoio}"}}"#,
                glb.len()
            )
        };
        let itens = [
            objeto(
                "quaternius/Vaso02",
                "Vaso de sala",
                "bancada",
                "objetos/Vaso02.glb",
            ),
            objeto(
                "quaternius/Quadro01",
                "Quadro de sala",
                "parede",
                "objetos/Quadro01.glb",
            ),
        ];
        let manifesto = format!(
            r#"{{"formato":1,"versao":"acervo-v1","itens":[{}]}}"#,
            itens.join(",")
        );
        fs::write(raiz.join("acervo.json"), manifesto).unwrap();
        let acervo = Acervos::abrir_um(&raiz).expect("o acervo de teste abre");
        assert!(itens_da_aba(&acervo, Aba::Objetos, "mesa").is_empty());
        assert_eq!(
            ids(&itens_da_aba(&acervo, Aba::Objetos, "bancada")),
            vec!["quaternius/Vaso02"]
        );
        assert_eq!(
            ids(&itens_da_aba(&acervo, Aba::Objetos, "parede")),
            vec!["quaternius/Quadro01"]
        );
    }

    #[test]
    fn busca_que_esconde_o_item_escolhido_limpa_a_escolha() {
        let pasta = PastaDeTeste::nova("escolha");
        let acervo = montar_acervo_de_teste(&pasta.caminho().join("acervo"));
        let cadeira = Some("quaternius/Cadeira01");
        // A busca que ainda mostra a cadeira mantém a escolha.
        assert_eq!(
            escolha_depois_da_busca(
                &acervo,
                Aba::Objetos,
                "cadeira",
                FiltroDeObjeto::Todos,
                cadeira
            ),
            Some("quaternius/Cadeira01".to_owned())
        );
        // "mesa zzz" esconde a cadeira: a escolha sai (e "Inserir no projeto" some com ela).
        assert_eq!(
            escolha_depois_da_busca(
                &acervo,
                Aba::Objetos,
                "mesa zzz",
                FiltroDeObjeto::Todos,
                cadeira
            ),
            None
        );
        // O filtro de mesas também esconde a cadeira.
        let mesas = FiltroDeObjeto::Subcategoria(Subcategoria::Mesa);
        assert_eq!(
            escolha_depois_da_busca(&acervo, Aba::Objetos, "", mesas, cadeira),
            None
        );
        // Sem escolha, não há o que limpar.
        assert_eq!(
            escolha_depois_da_busca(
                &acervo,
                Aba::Objetos,
                "mesa zzz",
                FiltroDeObjeto::Todos,
                None
            ),
            None
        );
    }

    #[test]
    fn texto_de_vazio_diz_se_foi_o_filtro_ou_a_busca() {
        let mesas = FiltroDeObjeto::Subcategoria(Subcategoria::Mesa);
        assert_eq!(
            texto_de_vazio(Aba::Objetos, "", FiltroDeObjeto::Todos),
            "Nenhum item nesta aba."
        );
        assert_eq!(
            texto_de_vazio(Aba::Objetos, "zzz", FiltroDeObjeto::Todos),
            "Nada encontrado com \"zzz\" nesta aba."
        );
        assert_eq!(
            texto_de_vazio(
                Aba::Categoria(Categoria::Madeira),
                " zzz ",
                FiltroDeObjeto::Todos
            ),
            "Nada encontrado com \"zzz\" nesta aba."
        );
        assert_eq!(
            texto_de_vazio(Aba::Objetos, "", mesas),
            "Nenhum objeto em \"Mesas\" no acervo."
        );
        assert_eq!(
            texto_de_vazio(Aba::Objetos, " zzz ", mesas),
            "Nenhum objeto em \"Mesas\" com \"zzz\"."
        );
    }

    #[test]
    fn linhas_de_filtros_cabem_em_duas_com_todas_as_subcategorias() {
        let mut todos = vec![FiltroDeObjeto::Todos];
        todos.extend(
            Subcategoria::TODAS
                .into_iter()
                .map(FiltroDeObjeto::Subcategoria),
        );
        todos.push(FiltroDeObjeto::Outros);
        let linhas = linhas_de_filtros(&todos);
        assert!(linhas.len() <= 2, "a tela tem duas faixas: {linhas:?}");
        assert_eq!(linhas.iter().map(Vec::len).sum::<usize>(), todos.len());
        // Ordem preservada: a primeira linha começa em "Todos".
        assert_eq!(linhas[0][0], FiltroDeObjeto::Todos);
        assert!(linhas_de_filtros(&[]).is_empty());
    }

    #[test]
    fn estado_revestimento_respeita_comodo_selecionado_e_categorias() {
        let completo = editor::ComodoParaRevestimento {
            comodo: modelo::Id::novo(),
            nome: "Sala".into(),
            pisos: 1,
            forros: 1,
        };
        let so_piso = editor::ComodoParaRevestimento {
            comodo: modelo::Id::novo(),
            nome: "Varanda".into(),
            pisos: 1,
            forros: 0,
        };

        // Sem cômodos no projeto.
        let sem_comodos = estado_revestimento(
            Aba::Categoria(Categoria::Piso),
            Some(Categoria::Piso),
            None,
            0,
        );
        assert!(!sem_comodos.mostra_piso && !sem_comodos.mostra_forro);
        assert!(sem_comodos.dica.contains("Nenhum cômodo"));

        // Com cômodos no projeto, mas nenhum selecionado.
        let sem_selecao = estado_revestimento(
            Aba::Categoria(Categoria::Piso),
            Some(Categoria::Piso),
            None,
            1,
        );
        assert!(!sem_selecao.mostra_piso && !sem_selecao.mostra_forro);
        assert!(sem_selecao.dica.contains("Selecione um cômodo"));

        // Pedra serve para piso e forro.
        let pedra = estado_revestimento(
            Aba::Categoria(Categoria::Pedra),
            Some(Categoria::Pedra),
            Some(&completo),
            1,
        );
        assert!(pedra.mostra_piso && pedra.pode_aplicar_piso);
        assert!(pedra.mostra_forro && pedra.pode_aplicar_forro);
        assert!(pedra.dica.is_empty());

        // Madeira e Piso servem apenas para piso.
        for cat in [Categoria::Madeira, Categoria::Piso] {
            let e = estado_revestimento(Aba::Categoria(cat), Some(cat), Some(&completo), 1);
            assert!(e.mostra_piso && e.pode_aplicar_piso);
            assert!(!e.mostra_forro && !e.pode_aplicar_forro);
            assert!(e.dica.is_empty());
        }

        // Parede serve apenas para forro.
        let parede = estado_revestimento(
            Aba::Categoria(Categoria::Parede),
            Some(Categoria::Parede),
            Some(&completo),
            1,
        );
        assert!(!parede.mostra_piso && !parede.pode_aplicar_piso);
        assert!(parede.mostra_forro && parede.pode_aplicar_forro);
        assert!(parede.dica.is_empty());

        // Metal não serve para piso nem forro e mostra dica clara.
        let metal = estado_revestimento(
            Aba::Categoria(Categoria::Metal),
            Some(Categoria::Metal),
            Some(&completo),
            1,
        );
        assert!(!metal.mostra_piso && !metal.mostra_forro);
        assert!(metal.dica.contains("não se aplica"));

        // Cômodo sem forro: botão de forro aparece desabilitado com dica.
        let sem_forro = estado_revestimento(
            Aba::Categoria(Categoria::Parede),
            Some(Categoria::Parede),
            Some(&so_piso),
            1,
        );
        assert!(sem_forro.mostra_forro && !sem_forro.pode_aplicar_forro);
        assert!(sem_forro.dica.contains("Varanda"));
        assert!(sem_forro.dica.contains("forro"));
    }
}

#[cfg(test)]
mod creditos_de_teste {
    use super::*;
    use crate::acervo_teste::{
        PastaDeTeste, montar_acervo_de_teste, montar_pacote_de_objetos_de_teste,
        montar_pacote_extra_de_teste,
    };
    use modelo::CreditoDoObjeto;

    /// Os três pacotes montados (principal, objetos e extra) na pasta de teste.
    fn tres_pacotes(pasta: &PastaDeTeste) -> Acervos {
        let principal = pasta.caminho().join("acervo");
        let objetos = pasta.caminho().join("acervo-objetos");
        let extra = pasta.caminho().join("acervo-extra");
        montar_acervo_de_teste(&principal);
        montar_pacote_de_objetos_de_teste(&objetos);
        montar_pacote_extra_de_teste(&extra);
        Acervos::abrir_com_extra(Some(&principal), Some(&objetos), Some(&extra))
    }

    fn credito_do_projeto(titulo: &str, aviso: Option<&str>) -> CreditoDoObjeto {
        CreditoDoObjeto {
            titulo: titulo.into(),
            autor: "Maria de Teste".into(),
            url: "https://exemplo.org/obra".into(),
            licenca: "CC-BY-4.0".into(),
            alterado: "redimensionada".into(),
            fonte: "Exemplo".into(),
            aviso: aviso.map(str::to_owned),
        }
    }

    /// B1: a fonte CC BY nunca sai como CC0 ou Apache, na frase da tela e no texto copiado.
    #[test]
    fn fonte_cc_by_nao_aparece_como_cc0_nem_apache_na_tela_nem_na_copia() {
        let pasta = PastaDeTeste::nova("b1-fontes");
        let conjunto = tres_pacotes(&pasta);
        let frase = frase_das_fontes(&conjunto);
        let linha_livre = frase
            .lines()
            .find(|l| l.contains("CC0 ou Apache-2.0"))
            .expect("a frase das fontes livres");
        assert!(!linha_livre.contains("Wikimedia"), "{frase}");
        let linha_cc_by = frase
            .lines()
            .find(|l| l.contains("CC BY 4.0"))
            .expect("a frase das fontes CC BY");
        assert!(linha_cc_by.contains("Wikimedia Commons"), "{frase}");
        assert!(
            !linha_cc_by.contains("CC0") && !linha_cc_by.contains("Apache"),
            "{frase}"
        );
        // Copiar com um crédito CC BY do projeto: o texto não cita CC0 nem Apache.
        let estado = estado_dos_creditos(
            Some(&conjunto),
            None,
            creditos_dos_objetos([credito_do_projeto("Obra do projeto", None)].iter()),
        );
        let copia = texto_para_copiar(&estado);
        assert!(
            !copia.contains("CC0") && !copia.contains("Apache"),
            "{copia}"
        );
        assert!(copia.contains("Obra do projeto"), "{copia}");
    }

    /// I1: o extra traz só o texto da CC BY 4.0, e ele aparece (sem aba quebrada de CC0 ou Apache).
    #[test]
    fn textos_do_extra_sao_so_o_da_cc_by_e_nenhum_quebrado() {
        let pasta = PastaDeTeste::nova("i1-textos");
        let conjunto = tres_pacotes(&pasta);
        let textos = textos_de_licenca(&conjunto);
        let cc_by = textos
            .iter()
            .find(|t| t.caminho == "LICENCAS/CC-BY-4.0.txt")
            .expect("há a aba da CC BY 4.0");
        assert_eq!(cc_by.titulo, "CC-BY-4.0");
        assert!(cc_by.texto.contains("Attribution 4.0 International"));
        assert!(
            textos
                .iter()
                .all(|t| !t.texto.starts_with("Não foi possível")),
            "nenhuma aba pode dizer que não leu o arquivo"
        );
        let so_extra =
            Acervos::abrir_com_extra(None, None, Some(&pasta.caminho().join("acervo-extra")));
        let textos_so_extra = textos_de_licenca(&so_extra);
        assert_eq!(textos_so_extra.len(), 1, "{textos_so_extra:?}");
        assert!(
            textos_so_extra[0]
                .texto
                .contains("Attribution 4.0 International")
        );
    }

    /// I2: copiar leva só os créditos do projeto, sem repetição; projeto sem CC BY diz isso.
    #[test]
    fn copiar_creditos_leva_so_o_projeto_sem_repeticao_e_diz_quando_nao_ha() {
        let pasta = PastaDeTeste::nova("i2-copia");
        let conjunto = tres_pacotes(&pasta);
        let do_projeto = creditos_dos_objetos(
            [
                credito_do_projeto("Obra do projeto", Some("Copyright 2026 Maria de Teste.")),
                credito_do_projeto("Obra do projeto", Some("Copyright 2026 Maria de Teste.")),
            ]
            .iter(),
        );
        let estado = estado_dos_creditos(Some(&conjunto), None, do_projeto);
        let copia = texto_para_copiar(&estado);
        assert_eq!(copia.matches("Obra do projeto").count(), 1, "{copia}");
        assert!(
            !copia.contains("Cadeira original de teste"),
            "o pacote inteiro não entra na cópia: {copia}"
        );
        assert!(
            copia.contains("Aviso do licenciador: Copyright 2026 Maria de Teste."),
            "{copia}"
        );
        let sem_cc_by = estado_dos_creditos(Some(&conjunto), None, Vec::new());
        assert_eq!(
            texto_para_copiar(&sem_cc_by),
            "Este projeto não tem obras CC BY 4.0 com crédito para copiar."
        );
    }

    /// O aviso do licenciador do pacote vai para a linha da tela (e a cópia de quem o usa).
    #[test]
    fn aviso_do_licenciador_do_pacote_aparece_na_linha_da_tela() {
        let pasta = PastaDeTeste::nova("aviso-tela");
        let conjunto = tres_pacotes(&pasta);
        let linhas = creditos_cc_by_do_acervo(&conjunto);
        assert_eq!(linhas.len(), 1, "{linhas:?}");
        assert_eq!(
            linhas[0].aviso,
            "Copyright 2026 Maria de Teste. Sem garantias."
        );
        assert!(linhas[0].texto.contains("Cadeira original de teste"));
    }

    /// I6: o aviso dos créditos aparece quando o projeto tem obra CC BY; sem ela, nada muda na mensagem.
    #[test]
    fn exportacao_avisa_os_creditos_so_quando_ha_obra_cc_by() {
        use modelo::{Ambiente, ObjetoMalha, Projeto, Recurso, Transformacao};
        let projeto_com = |credito: Option<CreditoDoObjeto>| {
            let mut projeto = Projeto::novo("Aviso");
            projeto
                .transacao("Objeto", |tx| {
                    let ambiente = tx.inserir(Ambiente {
                        nome: "A".into(),
                        pe_direito: 2600.0,
                        ordem: 1,
                        etiquetas: vec![],
                        nivel: None,
                        codigo: 0,
                    });
                    let recurso = tx.inserir(Recurso {
                        hash: "c".repeat(64),
                        extensao: "glb".into(),
                        nome_original: "c.glb".into(),
                    });
                    tx.inserir(ObjetoMalha {
                        credito: credito.clone(),
                        parametrico: None,
                        ambiente,
                        recurso,
                        nome: "Cadeira".into(),
                        posicao: Transformacao::translacao(0.0, 0.0, 0.0),
                        dicas: None,
                        etiquetas: vec![],
                        partes_ocultas: vec![],
                        mm_por_unidade: None,
                        impressoes_das_partes: vec![],
                        quarentena: None,
                        partes_em_quarentena: vec![],
                        impressoes_das_partes_em_quarentena: vec![],
                        liberado_pela_pessoa: false,
                        recurso_original: None,
                        arquivo_original: None,
                        laudo: None,
                    });
                    Ok(())
                })
                .expect("projeto de teste");
            projeto
        };
        let sem_credito = projeto_com(None);
        assert_eq!(aviso_de_credito_na_exportacao(&sem_credito), None);
        let com_cc_by = projeto_com(Some(credito_do_projeto("Obra do projeto", None)));
        assert_eq!(
            aviso_de_credito_na_exportacao(&com_cc_by),
            Some(AVISO_DE_CREDITO_NA_EXPORTACAO)
        );
        assert!(AVISO_DE_CREDITO_NA_EXPORTACAO.contains("Copiar créditos"));
        // N3: a licença pode vir de fora escrita de outro jeito; o aviso vale do mesmo jeito.
        for licenca in ["CC BY 4.0", "cc by 4.0", "CC-BY-4.0"] {
            let credito = CreditoDoObjeto {
                licenca: licenca.into(),
                ..credito_do_projeto("Obra", None)
            };
            assert_eq!(
                aviso_de_credito_na_exportacao(&projeto_com(Some(credito))),
                Some(AVISO_DE_CREDITO_NA_EXPORTACAO),
                "licença escrita como {licenca:?}"
            );
        }
    }

    #[test]
    fn obra_cc_by_so_na_malha_da_remessa_nao_leva_o_aviso() {
        use modelo::{
            Ambiente, ArquivoRecebido, ObjetoMalha, Projeto, Recurso, Remessa, Transformacao,
            Vetor3D,
        };
        let malha_sem_remessa = |tx: &mut modelo::Tx<'_>, nome: &str, credito| {
            let ambiente = tx.inserir(Ambiente {
                nome: "A".into(),
                pe_direito: 2600.0,
                ordem: 1,
                etiquetas: vec![],
                nivel: None,
                codigo: 0,
            });
            let recurso = tx.inserir(Recurso {
                hash: "f".repeat(64),
                extensao: "glb".into(),
                nome_original: "f.glb".into(),
            });
            tx.inserir(ObjetoMalha {
                credito,
                parametrico: None,
                ambiente,
                recurso,
                nome: nome.into(),
                posicao: Transformacao::translacao(0.0, 0.0, 0.0),
                dicas: None,
                etiquetas: vec![],
                partes_ocultas: vec![],
                mm_por_unidade: None,
                impressoes_das_partes: vec![],
                quarentena: None,
                partes_em_quarentena: vec![],
                impressoes_das_partes_em_quarentena: vec![],
                liberado_pela_pessoa: false,
                recurso_original: None,
                arquivo_original: None,
                laudo: None,
            })
        };
        let mut projeto = Projeto::novo("Remessa com crédito");
        projeto
            .transacao("Remessa com obra CC BY", |tx| {
                let ambiente = tx.inserir(Ambiente {
                    nome: "A".into(),
                    pe_direito: 2600.0,
                    ordem: 1,
                    etiquetas: vec![],
                    nivel: None,
                    codigo: 0,
                });
                let recurso = tx.inserir(Recurso {
                    hash: "d".repeat(64),
                    extensao: "glb".into(),
                    nome_original: "d.glb".into(),
                });
                let indice = tx.inserir(Recurso {
                    hash: "e".repeat(64),
                    extensao: "json".into(),
                    nome_original: "indice-de-blocos.json".into(),
                });
                let malha = tx.inserir(ObjetoMalha {
                    credito: Some(credito_do_projeto("Obra do arquiteto", None)),
                    parametrico: None,
                    ambiente,
                    recurso,
                    nome: "Referência".into(),
                    posicao: Transformacao::translacao(0.0, 0.0, 0.0),
                    dicas: None,
                    etiquetas: vec![],
                    partes_ocultas: vec![],
                    mm_por_unidade: None,
                    impressoes_das_partes: vec![],
                    quarentena: None,
                    partes_em_quarentena: vec![],
                    impressoes_das_partes_em_quarentena: vec![],
                    liberado_pela_pessoa: false,
                    recurso_original: None,
                    arquivo_original: None,
                    laudo: None,
                });
                tx.inserir(Remessa {
                    arquivo: ArquivoRecebido {
                        nome: "arquiteto.obj".into(),
                        tamanho: 120,
                        sha256: "a".repeat(64),
                    },
                    data: "2026-12-30".into(),
                    de_quem: "Escritório".into(),
                    observacao: String::new(),
                    substitui: None,
                    malha: Some(malha),
                    deslocamento: Vetor3D {
                        x: 0.0,
                        y: 0.0,
                        z: 0.0,
                    },
                    encaixe: None,
                    travada: false,
                    indice,
                    quantidade_de_blocos: 1,
                    blocos_da_marcenaria: vec![0],
                });
                Ok(())
            })
            .expect("remessa de teste");
        assert_eq!(
            aviso_de_credito_na_exportacao(&projeto),
            None,
            "o crédito da malha da remessa não é do projeto"
        );
        // Controle: uma obra CC BY que não é remessa continua avisando.
        projeto
            .transacao("Obra CC BY do projeto", |tx| {
                malha_sem_remessa(
                    tx,
                    "Cadeira",
                    Some(credito_do_projeto("Obra do projeto", None)),
                );
                Ok(())
            })
            .expect("obra do projeto");
        assert_eq!(
            aviso_de_credito_na_exportacao(&projeto),
            Some(AVISO_DE_CREDITO_NA_EXPORTACAO),
            "a obra CC BY do projeto continua avisando"
        );
    }

    /// N1: o aviso vai à frente da mensagem (a faixa do rodapé corta o fim); sem aviso, a mensagem volta igual.
    #[test]
    fn aviso_de_credito_vai_antes_do_caminho_do_arquivo() {
        let mensagem = "Exportado em /tmp/obra: 1 arquivo (planta).".to_owned();
        assert_eq!(
            com_aviso_de_credito(mensagem.clone(), Some(AVISO_DE_CREDITO_NA_EXPORTACAO)),
            format!("{AVISO_DE_CREDITO_NA_EXPORTACAO} {mensagem}")
        );
        assert_eq!(com_aviso_de_credito(mensagem.clone(), None), mensagem);
    }
}
