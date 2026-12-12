//! A lógica da tela do acervo e dos créditos, sem janela: as abas por categoria, a busca (sem
//! diferenciar caixa nem acento), a ordem, a lista de créditos (todos os itens do manifesto), as
//! fontes que aparecem no manifesto, os textos de licença e de aviso lidos da pasta, e as
//! miniaturas (a do arquivo Miniatura, ou a reduzida da cor, sempre com 256 px no maior lado).
//!
//! Nada aqui fala com o Slint: `acervo_ui.rs` só leva o que este módulo decide para a tela.

use std::fs;
use std::io::Read;
use std::path::Path;

use acervo::{Acervo, Categoria, Item, Papel};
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

/// Os textos de licença que a pasta sempre tem.
const TEXTOS_DE_LICENCA: [(&str, &str); 2] = [
    ("CC0-1.0", "LICENCAS/CC0-1.0.txt"),
    ("Apache-2.0", "LICENCAS/Apache-2.0.txt"),
];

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

/// Os itens de uma aba que a busca aceita, na ordem da tela (pelo nome normalizado, depois pelo id).
/// A busca procura no nome e no id, sem diferenciar caixa nem acento; busca vazia aceita tudo.
pub fn itens_da_aba<'a>(acervo: &'a Acervo, aba: Aba, busca: &str) -> Vec<&'a Item> {
    let termo = normalizar_busca(busca);
    let mut itens: Vec<&Item> = acervo
        .manifesto()
        .itens
        .iter()
        .filter(|item| aba.contem(item.categoria))
        .filter(|item| {
            termo.is_empty()
                || normalizar_busca(&item.nome).contains(&termo)
                || normalizar_busca(&item.id).contains(&termo)
        })
        .collect();
    itens.sort_by(|a, b| {
        normalizar_busca(&a.nome)
            .cmp(&normalizar_busca(&b.nome))
            .then_with(|| a.id.cmp(&b.id))
    });
    itens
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

/// Os créditos de **todos** os itens do manifesto, na ordem da tela.
pub fn creditos(acervo: &Acervo) -> Vec<LinhaDeCredito> {
    let mut itens: Vec<&Item> = acervo.manifesto().itens.iter().collect();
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

/// A linha geral dos créditos: as fontes que de fato aparecem no manifesto, na ordem de
/// [`FONTES_CONHECIDAS`] e depois as outras em ordem alfabética, com a licença de cada uma.
pub fn frase_das_fontes(acervo: &Acervo) -> String {
    let presentes: Vec<String> = acervo
        .manifesto()
        .itens
        .iter()
        .map(|item| item.fonte.clone())
        .collect();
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
    if nomes.is_empty() {
        return "Nenhuma fonte no acervo.".to_owned();
    }
    let ultima = nomes.pop().unwrap_or_default();
    let lista = if nomes.is_empty() {
        ultima
    } else {
        format!("{} e {ultima}", nomes.join(", "))
    };
    format!("Materiais, céus e objetos do acervo: {lista} (CC0 ou Apache-2.0).")
}

/// Um texto de licença ou de aviso, lido da pasta, com o título que a tela mostra.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TextoDeLicenca {
    pub titulo: String,
    /// O caminho relativo à pasta do acervo (`LICENCAS/...`).
    pub caminho: String,
    pub texto: String,
}

/// Os textos integrais: `CC0-1.0`, `Apache-2.0` e cada aviso citado por um item (sem repetir).
pub fn textos_de_licenca(acervo: &Acervo) -> Vec<TextoDeLicenca> {
    let mut caminhos: Vec<(String, String)> = TEXTOS_DE_LICENCA
        .iter()
        .map(|(titulo, caminho)| ((*titulo).to_owned(), (*caminho).to_owned()))
        .collect();
    let mut avisos: Vec<String> = acervo
        .manifesto()
        .itens
        .iter()
        .filter_map(|item| item.aviso.clone())
        .collect();
    avisos.sort();
    avisos.dedup();
    for aviso in avisos {
        if !caminhos.iter().any(|(_, c)| *c == aviso) {
            let titulo = aviso
                .strip_prefix("LICENCAS/")
                .unwrap_or(&aviso)
                .trim_end_matches(".txt")
                .to_owned();
            caminhos.push((titulo, aviso));
        }
    }
    caminhos
        .into_iter()
        .map(|(titulo, caminho)| TextoDeLicenca {
            texto: ler_texto(acervo.pasta(), &caminho),
            titulo,
            caminho,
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
/// resumo e os itens da aba escolhida que a busca aceita. Função pura: a janela só leva o resultado.
pub struct EstadoDaTela<'a> {
    pub instalado: bool,
    /// O título do quadro de "sem acervo" ([`SEM_ACERVO`]), ou vazio quando o acervo está instalado.
    pub titulo: String,
    /// Por que o acervo não abriu (vazio quando não há o que dizer).
    pub motivo: String,
    pub resumo: String,
    pub itens: Vec<&'a Item>,
}

/// O estado da tela a partir do acervo instalado (`None` = não instalado, com o `motivo`).
pub fn estado_da_tela<'a>(
    acervo: Option<&'a Acervo>,
    motivo: Option<&str>,
    aba: Aba,
    busca: &str,
) -> EstadoDaTela<'a> {
    match acervo {
        None => EstadoDaTela {
            instalado: false,
            titulo: SEM_ACERVO.to_owned(),
            motivo: motivo.unwrap_or_default().to_owned(),
            resumo: String::new(),
            itens: Vec::new(),
        },
        Some(acervo) => EstadoDaTela {
            instalado: true,
            titulo: String::new(),
            motivo: String::new(),
            resumo: format!("{} itens no acervo", acervo.manifesto().itens.len()),
            itens: itens_da_aba(acervo, aba, busca),
        },
    }
}

/// O que a tela dos créditos mostra: a lista, os textos e a frase das fontes (vazios sem acervo), e
/// se o acervo está instalado (com o motivo quando não está).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct EstadoDosCreditos {
    pub instalado: bool,
    pub motivo: String,
    pub linhas: Vec<LinhaDeCredito>,
    pub textos: Vec<TextoDeLicenca>,
    pub fontes: String,
}

/// Os créditos a partir do acervo instalado (`None` = não instalado, com o `motivo`).
pub fn estado_dos_creditos(acervo: Option<&Acervo>, motivo: Option<&str>) -> EstadoDosCreditos {
    match acervo {
        None => EstadoDosCreditos {
            instalado: false,
            motivo: motivo.unwrap_or_default().to_owned(),
            ..EstadoDosCreditos::default()
        },
        Some(acervo) => EstadoDosCreditos {
            instalado: true,
            motivo: String::new(),
            linhas: creditos(acervo),
            textos: textos_de_licenca(acervo),
            fontes: frase_das_fontes(acervo),
        },
    }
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
pub fn miniatura_ou_nada(acervo: &Acervo, id: &str) -> Option<Miniatura> {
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

/// O detalhe de um item para a tela: a categoria e a fonte, e o tamanho físico quando há.
pub fn detalhe_do_item(item: &Item) -> String {
    let categoria = Aba::TODAS
        .iter()
        .find(|aba| aba.contem(item.categoria))
        .map_or("", |aba| aba.rotulo());
    format!("{categoria} · {}", item.fonte)
}

/// O tamanho físico de um item, em milímetros, para a tela (`None` se o item não tem).
pub fn tamanho_do_item(item: &Item) -> Option<String> {
    item.tamanho_mm
        .map(|[largura, altura]| format!("{:.0} × {:.0} mm", largura, altura))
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
        );
        assert!(!e.instalado);
        assert_eq!(e.titulo, "O acervo não está instalado.");
        assert_eq!(e.motivo, "a pasta do acervo não foi encontrada");
        assert!(e.itens.is_empty());
        assert!(e.resumo.is_empty());
        let sem_motivo = estado_da_tela(None, None, Aba::Objetos, "céu");
        assert!(!sem_motivo.instalado);
        assert_eq!(sem_motivo.motivo, "");
    }

    /// Sem acervo, os créditos também não listam nada e levam o motivo.
    #[test]
    fn sem_acervo_os_creditos_levam_o_motivo_e_nao_listam_nada() {
        let c = estado_dos_creditos(None, Some("o manifesto está estragado"));
        assert!(!c.instalado);
        assert_eq!(c.motivo, "o manifesto está estragado");
        assert!(c.linhas.is_empty() && c.textos.is_empty());
        assert!(c.fontes.is_empty());
    }

    /// A nota da troca diz o que sai com a aparência antiga (padrão e reflexo), como a tela mostra.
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
            vec!["quaternius/Cadeira01"]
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
    fn itens_saem_na_ordem_do_nome_e_os_creditos_listam_todos() {
        let pasta = PastaDeTeste::nova("ordem");
        let acervo = montar_acervo_de_teste(&pasta.caminho().join("acervo"));
        let nomes: Vec<String> = creditos(&acervo).into_iter().map(|c| c.nome).collect();
        let mut ordenados = nomes.clone();
        ordenados.sort_by_key(|n| normalizar_busca(n));
        assert_eq!(nomes, ordenados, "os créditos saem pelo nome");
        // Todos os itens do manifesto, sem exceção (inclusive céu, objeto e o de Apache-2.0).
        let creditos = creditos(&acervo);
        assert_eq!(creditos.len(), acervo.manifesto().itens.len());
        for item in &acervo.manifesto().itens {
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
        assert_eq!(tamanho_do_item(madeira).as_deref(), Some("2750 × 1850 mm"));
        let cadeira = acervo.item("quaternius/Cadeira01").unwrap();
        assert_eq!(tamanho_do_item(cadeira), None);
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
