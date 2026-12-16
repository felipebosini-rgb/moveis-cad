//! A prancha em PDF (etapa 6B, parte 2): vetorial, no tamanho exato da folha e com as penas da
//! tabela de penas aplicadas.
//!
//! ```
//! use cad2d::exibicao::{CorExibicao, Exibicao, FormaPrimitiva, Primitiva};
//! use cad2d::penas::{NOME_ABNT, resolver_tabela};
//! use cad2d::prancha::ExibicaoDaPrancha;
//! use cad2d::saida::pdf::{OpcoesDoPdf, PaginaDoPdf, gerar_pdf};
//! use modelo::Ponto2D;
//!
//! // Normalmente a prancha vem de `montar_prancha`; aqui, uma folha A4 com uma linha de 100 mm.
//! let mut exibicao = Exibicao::nova();
//! exibicao.primitivas.push(Primitiva {
//!     camada: "AX-PAREDE".into(),
//!     cor: CorExibicao::de_aci(7),
//!     espessura: 50,
//!     origem: None,
//!     recorte: None,
//!     forma: FormaPrimitiva::Segmento {
//!         a: Ponto2D::novo(10.0, 10.0),
//!         b: Ponto2D::novo(110.0, 10.0),
//!     },
//! });
//! let prancha = ExibicaoDaPrancha {
//!     exibicao,
//!     papel: (210.0, 297.0),
//!     avisos: Vec::new(),
//!     janelas: Vec::new(),
//!     vistas_geradas: 0,
//!     vistas_do_cache: 0,
//! };
//! let tabela = resolver_tabela(Some(NOME_ABNT), &[]).tabela;
//! let saida = gerar_pdf(
//!     &[PaginaDoPdf { prancha: &prancha, tabela: &tabela }],
//!     &OpcoesDoPdf::default(),
//! )
//! .unwrap();
//! assert!(saida.bytes.starts_with(b"%PDF-"));
//! assert!(saida.avisos.is_empty());
//! ```
//!
//! # O que entra e o que sai
//!
//! Entram uma ou mais pranchas **já montadas** ([`ExibicaoDaPrancha`], o que `montar_prancha`
//! devolve) e, para cada uma, a [`TabelaDePenas`] dela (quem chama a acha com
//! [`resolver_tabela`](crate::penas::resolver_tabela)). Saem os bytes do PDF e os avisos
//! ([`SaidaDoPdf`]). [`gerar_pdf`] faz **um PDF com uma página por prancha**;
//! [`gerar_pdfs_separados`] faz **um PDF por prancha** (cada um só com as camadas dela). Os avisos
//! da montagem (`ExibicaoDaPrancha::avisos`) continuam com quem montou; aqui só entram os do PDF.
//!
//! # Decisões
//!
//! - **Tamanho e escala.** A página (`MediaBox`) tem o tamanho da folha, `1 mm = 72/25,4 pt`
//!   ([`PONTOS_POR_MM`]); a origem é o canto inferior esquerdo do papel, como no desenho da
//!   prancha, e as coordenadas das primitivas (mm de papel) viram pontos direto, **sem `cm`**: o
//!   arquivo guarda o tamanho em pontos e a espessura em pontos, sem escala escondida. O catálogo
//!   leva `ViewerPreferences /PrintScaling /None`: o leitor não deve ajustar a escala ao
//!   imprimir (a folha sai em 1:1, e a escala das vistas vale no papel). Folha acima de
//!   [`MAXIMO_DA_FOLHA_MM`] (5 080 mm, o máximo do Acrobat) sai, com aviso.
//! - **Bytes estáveis.** A mesma entrada dá os mesmos bytes: ids de objeto fixos (catálogo 1,
//!   árvore de páginas 2, fonte 3, informação 4, depois os OCGs e, por fim, página e conteúdo de
//!   cada prancha), nenhuma ordem de `HashMap` chega ao arquivo, nenhuma data ou número aleatório
//!   (nem `/ID` no fim). Datas só entram se [`MetadadosDoPdf::data`] for dada.
//! - **Compressão.** O fluxo de conteúdo vai com `FlateDecode` (zlib da `miniz_oxide`, nível 6);
//!   [`OpcoesDoPdf::comprimir`] `false` deixa o conteúdo legível (conferência e arquivo de ouro).
//! - **Camadas** como grupos de conteúdo opcional: ver `camadas`. **Geometria e penas**: ver
//!   `pagina`. **Texto**: o que se vê é o contorno da letra, igual à tela, e uma camada de texto
//!   invisível (Helvetica, `WinAnsiEncoding`) por cima deixa o PDF buscável: ver `texto`. O
//!   contorno vai como **forma reaproveitada por caractere** (Form XObject, o contorno exato da
//!   fonte em Béziers; cada letra é uma chamada `Do`): ver `glifos`; isso reduziu a A0 de 500
//!   paredes e 5 000 móveis de 118 MB (35 MB comprimido, 7,3 s) para 16 MB (2,5 MB, 0,44 s). Caractere
//!   fora da `WinAnsiEncoding` vira `?` no texto de busca (o desenho não muda) e o PDF avisa uma vez.
//! - **Versão 1.7**, tabela de referência cruzada comum (a que todo leitor e validador aceita),
//!   objetos legíveis (o `pdf-writer` com a escrita "bonita", que custa pouco: o peso do arquivo
//!   está nos fluxos).
//! - **Imagens**: só as que a chamada dá (o logotipo do carimbo de arquitetura, [`ImagemDaPagina`]),
//!   como XObject RGB de 8 bits, comprimido com `FlateDecode`. Sem imagem, o PDF sai igual ao de
//!   antes. **Sem fontes embutidas, sem transparência, sem PDF/A.** [CONFERIR: se a gráfica
//!   ou a prefeitura pedir PDF/A, é outra etapa.]
//!
//! # Limites
//!
//! [`LIMITE_DE_COORDENADA_MM`] (±1 000 000 mm) por coordenada: o resto é descartado com aviso. O
//! número de primitivas já é limitado pela montagem (`TETO_DE_PRIMITIVAS`).

mod camadas;
mod curvas;
mod glifos;
mod pagina;
mod texto;

use std::fmt;

use miniz_oxide::deflate::compress_to_vec_zlib;
use pdf_writer::{Date, Filter, Name, Pdf, Rect, Ref, TextStr};

use crate::penas::TabelaDePenas;
use crate::prancha::ExibicaoDaPrancha;
use camadas::Camadas;
use glifos::Glifos;

/// Pontos do PDF por milímetro de papel (`72 / 25,4`).
pub const PONTOS_POR_MM: f64 = 72.0 / 25.4;

/// A maior folha que o Acrobat abre (200 polegadas = 5 080 mm). Acima disso o PDF sai, com aviso.
pub const MAXIMO_DA_FOLHA_MM: f64 = 5080.0;

/// A menor medida de folha aceita (1 mm, cerca de 3 pt: o mínimo que o Acrobat abre). Abaixo disso
/// a `MediaBox` sairia com 0 ou quase 0 e os leitores a recusam.
pub const MINIMO_DA_FOLHA_MM: f64 = 1.0;

/// O valor absoluto máximo de uma coordenada, em mm de papel; passando disso a primitiva é
/// descartada, com aviso.
pub const LIMITE_DE_COORDENADA_MM: f64 = 1_000_000.0;

/// O desvio máximo, em mm de papel, de um arco ou círculo em relação à curva verdadeira.
pub const ERRO_MAXIMO_DAS_CURVAS_MM: f64 = 0.01;

/// O nome do programa que vai no campo "Producer" do PDF.
pub const PRODUTOR: &str = "Axiordos (cad2d)";

/// O nome da fonte (Helvetica) nos recursos da página.
const NOME_DA_FONTE: &[u8] = b"F1";

const REF_CATALOGO: Ref = Ref::new(1);
const REF_PAGINAS: Ref = Ref::new(2);
const REF_FONTE: Ref = Ref::new(3);
const REF_INFORMACAO: Ref = Ref::new(4);
/// O primeiro id depois dos fixos (os OCGs vêm daqui).
const PRIMEIRO_ID_LIVRE: i32 = 5;

/// Uma data e hora em UTC para os metadados.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DataDoPdf {
    pub ano: u16,
    pub mes: u8,
    pub dia: u8,
    pub hora: u8,
    pub minuto: u8,
    pub segundo: u8,
}

impl DataDoPdf {
    fn valida(&self) -> bool {
        (1..=9999).contains(&self.ano)
            && (1..=12).contains(&self.mes)
            && (1..=dias_do_mes(self.ano, self.mes)).contains(&self.dia)
            && self.hora < 24
            && self.minuto < 60
            && self.segundo < 60
    }
}

/// Quantos dias tem o mês (`mes` de 1 a 12), com o ano bissexto do calendário gregoriano.
fn dias_do_mes(ano: u16, mes: u8) -> u8 {
    match mes {
        2 if (ano.is_multiple_of(4) && !ano.is_multiple_of(100)) || ano.is_multiple_of(400) => 29,
        2 => 28,
        4 | 6 | 9 | 11 => 30,
        _ => 31,
    }
}

/// O que se grava nos metadados (todos opcionais; sem nada, o PDF só diz quem o produziu).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct MetadadosDoPdf {
    pub titulo: Option<String>,
    pub autor: Option<String>,
    pub assunto: Option<String>,
    /// A data de criação e de modificação. `None`: nenhuma data no arquivo (os mesmos bytes a
    /// cada geração).
    pub data: Option<DataDoPdf>,
}

/// As opções do PDF.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OpcoesDoPdf {
    /// Comprime o fluxo de conteúdo (padrão: sim).
    pub comprimir: bool,
    pub metadados: MetadadosDoPdf,
}

impl Default for OpcoesDoPdf {
    fn default() -> Self {
        OpcoesDoPdf {
            comprimir: true,
            metadados: MetadadosDoPdf::default(),
        }
    }
}

/// Uma página do PDF: a prancha montada e a tabela de penas com que ela sai.
#[derive(Clone, Copy, Debug)]
pub struct PaginaDoPdf<'a> {
    pub prancha: &'a ExibicaoDaPrancha,
    pub tabela: &'a TabelaDePenas,
}

/// Uma imagem raster posta na página (o logotipo do carimbo de arquitetura, PR 9b item B). A caixa
/// é em mm de papel (`x0, y0, x1, y1`, a origem no canto inferior esquerdo, como a prancha); os
/// pixels vêm em RGB de 8 bits, sem alfa, por linha de cima para baixo, `largura_px * altura_px * 3`
/// bytes. A imagem é esticada na caixa: quem a monta põe a caixa com a proporção dela.
#[derive(Clone, Debug, PartialEq)]
pub struct ImagemDaPagina {
    pub caixa: [f64; 4],
    pub largura_px: u32,
    pub altura_px: u32,
    pub rgb: Vec<u8>,
}

/// Um aviso da geração do PDF.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AvisoDoPdf {
    /// A prancha (posição na lista dada, de 0) a que o aviso se refere; `None`: o documento.
    pub pagina: Option<usize>,
    pub mensagem: String,
}

/// O PDF e os avisos.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SaidaDoPdf {
    pub bytes: Vec<u8>,
    pub avisos: Vec<AvisoDoPdf>,
}

/// Por que o PDF não saiu.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum ErroDoPdf {
    /// Nenhuma prancha para pôr no PDF.
    SemPaginas,
    /// A folha da prancha (posição na lista, de 0) não tem tamanho útil: não finito, ou uma medida
    /// fora de [`MINIMO_DA_FOLHA_MM`] a [`LIMITE_DE_COORDENADA_MM`].
    FolhaInvalida {
        pagina: usize,
        largura: f64,
        altura: f64,
    },
}

impl fmt::Display for ErroDoPdf {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ErroDoPdf::SemPaginas => f.write_str("Nenhuma prancha para gerar o PDF."),
            ErroDoPdf::FolhaInvalida {
                pagina,
                largura,
                altura,
            } => write!(
                f,
                "A prancha {} tem folha de tamanho inválido ({largura} x {altura} mm): cada medida \
                 precisa estar entre {MINIMO_DA_FOLHA_MM} e {LIMITE_DE_COORDENADA_MM} mm.",
                pagina + 1
            ),
        }
    }
}

impl std::error::Error for ErroDoPdf {}

/// Um PDF com **uma página por prancha**, na ordem dada.
///
/// # Erros
///
/// [`ErroDoPdf::SemPaginas`] se a lista é vazia e [`ErroDoPdf::FolhaInvalida`] se o tamanho da
/// folha de alguma prancha tem medida não finita ou fora de [`MINIMO_DA_FOLHA_MM`] (1 mm) a
/// [`LIMITE_DE_COORDENADA_MM`] (1 000 000 mm): a `MediaBox` sairia com `inf` ou 0. O resto
/// (primitiva ruim, texto fora da `WinAnsiEncoding`, folha acima de [`MAXIMO_DA_FOLHA_MM`]) é
/// aviso.
pub fn gerar_pdf(
    paginas: &[PaginaDoPdf<'_>],
    opcoes: &OpcoesDoPdf,
) -> Result<SaidaDoPdf, ErroDoPdf> {
    gerar_pdf_com_imagens(paginas, &[], opcoes)
}

/// Como [`gerar_pdf`], com imagens por página: `imagens[i]` são as da página `i` (lista menor ou
/// vazia: a página sem imagem sai como sai sem elas). Sem imagem nenhuma, o PDF é igual ao de
/// [`gerar_pdf`].
///
/// # Erros
///
/// Os mesmos de [`gerar_pdf`].
pub fn gerar_pdf_com_imagens(
    paginas: &[PaginaDoPdf<'_>],
    imagens: &[Vec<ImagemDaPagina>],
    opcoes: &OpcoesDoPdf,
) -> Result<SaidaDoPdf, ErroDoPdf> {
    if paginas.is_empty() {
        return Err(ErroDoPdf::SemPaginas);
    }
    validar_folhas(paginas)?;
    let indexadas: Vec<(usize, PaginaDoPdf<'_>)> = paginas.iter().copied().enumerate().collect();
    let das_paginas: Vec<&[ImagemDaPagina]> = (0..paginas.len())
        .map(|i| imagens.get(i).map_or(&[][..], Vec::as_slice))
        .collect();
    Ok(montar(&indexadas, &das_paginas, opcoes))
}

/// Um PDF **por prancha** (na ordem dada), cada um só com as camadas dela. Nos avisos, `pagina`
/// continua sendo a posição na lista dada.
///
/// # Erros
///
/// Os mesmos de [`gerar_pdf`]; nenhum PDF sai se alguma folha for inválida.
pub fn gerar_pdfs_separados(
    paginas: &[PaginaDoPdf<'_>],
    opcoes: &OpcoesDoPdf,
) -> Result<Vec<SaidaDoPdf>, ErroDoPdf> {
    gerar_pdfs_separados_com_imagens(paginas, &[], opcoes)
}

/// Como [`gerar_pdfs_separados`], com as imagens de cada página (ver [`gerar_pdf_com_imagens`]).
///
/// # Erros
///
/// Os mesmos de [`gerar_pdfs_separados`].
pub fn gerar_pdfs_separados_com_imagens(
    paginas: &[PaginaDoPdf<'_>],
    imagens: &[Vec<ImagemDaPagina>],
    opcoes: &OpcoesDoPdf,
) -> Result<Vec<SaidaDoPdf>, ErroDoPdf> {
    if paginas.is_empty() {
        return Err(ErroDoPdf::SemPaginas);
    }
    validar_folhas(paginas)?;
    Ok(paginas
        .iter()
        .copied()
        .enumerate()
        .map(|(i, p)| {
            let das_paginas = [imagens.get(i).map_or(&[][..], Vec::as_slice)];
            montar(&[(i, p)], &das_paginas, opcoes)
        })
        .collect())
}

fn validar_folhas(paginas: &[PaginaDoPdf<'_>]) -> Result<(), ErroDoPdf> {
    for (pagina, p) in paginas.iter().enumerate() {
        let (largura, altura) = p.prancha.papel;
        let boa =
            |x: f64| x.is_finite() && (MINIMO_DA_FOLHA_MM..=LIMITE_DE_COORDENADA_MM).contains(&x);
        if !(boa(largura) && boa(altura)) {
            return Err(ErroDoPdf::FolhaInvalida {
                pagina,
                largura,
                altura,
            });
        }
    }
    Ok(())
}

/// Arredonda a medida da folha (pt) a 0,0001 pt.
fn quatro_casas(x: f64) -> f32 {
    ((x * 1e4).round() / 1e4) as f32
}

fn montar(
    paginas: &[(usize, PaginaDoPdf<'_>)],
    imagens: &[&[ImagemDaPagina]],
    opcoes: &OpcoesDoPdf,
) -> SaidaDoPdf {
    let mut avisos: Vec<AvisoDoPdf> = Vec::new();
    let mut camadas = Camadas::default();
    let mut glifos = Glifos::default();
    let mut geradas = Vec::with_capacity(paginas.len());
    let mut aviso_do_texto_dado = false;
    for &(i, p) in paginas {
        let g = pagina::gerar(p.prancha, p.tabela, &mut camadas, &mut glifos);
        for m in &g.avisos {
            avisos.push(AvisoDoPdf {
                pagina: Some(i),
                mensagem: m.clone(),
            });
        }
        if let Some(c) = g.caractere_trocado
            && !aviso_do_texto_dado
        {
            aviso_do_texto_dado = true;
            avisos.push(AvisoDoPdf {
                pagina: Some(i),
                mensagem: format!(
                    "Texto com caractere fora da codificação do PDF (por exemplo «{c}»): no \
                     texto de busca e de cópia ele virou «?»; o desenho das letras não muda."
                ),
            });
        }
        let (l, a) = p.prancha.papel;
        if l > MAXIMO_DA_FOLHA_MM || a > MAXIMO_DA_FOLHA_MM {
            avisos.push(AvisoDoPdf {
                pagina: Some(i),
                mensagem: format!(
                    "A folha ({l} x {a} mm) passa de {MAXIMO_DA_FOLHA_MM} mm, o máximo que o \
                     Acrobat abre; outros leitores podem recusar."
                ),
            });
        }
        geradas.push(g);
    }

    // Os ids.
    let n_ocgs = camadas.quantas();
    let ref_ocg = |k: usize| Ref::new(PRIMEIRO_ID_LIVRE + k as i32);
    let n_glifos = glifos.quantas();
    let ref_glifo = |k: usize| Ref::new(PRIMEIRO_ID_LIVRE + n_ocgs as i32 + k as i32);
    // As imagens (logotipos) vêm depois das formas das letras; a numeração global segue a ordem
    // das páginas. Sem imagem, nenhum id muda.
    let imagens_por_pagina: Vec<Vec<usize>> = {
        let mut proxima = 0usize;
        (0..paginas.len())
            .map(|k| {
                let quantas = imagens.get(k).map_or(0, |v| v.len());
                let ids = (proxima..proxima + quantas).collect();
                proxima += quantas;
                ids
            })
            .collect()
    };
    let n_imagens: usize = imagens_por_pagina.iter().map(Vec::len).sum();
    let ref_imagem = |k: usize| Ref::new(PRIMEIRO_ID_LIVRE + (n_ocgs + n_glifos + k) as i32);
    let primeira_pagina = PRIMEIRO_ID_LIVRE + (n_ocgs + n_glifos + n_imagens) as i32;
    let ref_pagina = |k: usize| Ref::new(primeira_pagina + 2 * k as i32);
    let ref_conteudo = |k: usize| Ref::new(primeira_pagina + 2 * k as i32 + 1);

    let mut pdf = Pdf::new();

    // Catálogo.
    {
        let mut c = pdf.catalog(REF_CATALOGO);
        c.pages(REF_PAGINAS);
        c.lang(TextStr("pt-BR"));
        c.viewer_preferences()
            .pair(Name(b"PrintScaling"), Name(b"None"));
        if n_ocgs > 0 {
            let mut oc = c.insert(Name(b"OCProperties")).dict();
            oc.insert(Name(b"OCGs"))
                .array()
                .items((0..n_ocgs).map(ref_ocg));
            let mut d = oc.insert(Name(b"D")).dict();
            d.pair(Name(b"Name"), TextStr("Camadas"));
            d.pair(Name(b"BaseState"), Name(b"ON"));
            d.insert(Name(b"Order"))
                .array()
                .items((0..n_ocgs).map(ref_ocg));
        }
    }
    pdf.pages(REF_PAGINAS)
        .kids((0..paginas.len()).map(ref_pagina))
        .count(paginas.len() as i32);

    // Fonte (Helvetica, uma das 14 padrão: não se embute).
    {
        let mut f = pdf.type1_font(REF_FONTE);
        f.base_font(Name(b"Helvetica"));
        f.encoding_predefined(Name(b"WinAnsiEncoding"));
    }

    // Informação do documento.
    {
        let m = &opcoes.metadados;
        let mut info = pdf.document_info(REF_INFORMACAO);
        let nao_vazio =
            |s: &Option<String>| s.as_deref().filter(|t| !t.is_empty()).map(str::to_owned);
        if let Some(t) = nao_vazio(&m.titulo) {
            info.title(TextStr(&t));
        }
        if let Some(t) = nao_vazio(&m.autor) {
            info.author(TextStr(&t));
        }
        if let Some(t) = nao_vazio(&m.assunto) {
            info.subject(TextStr(&t));
        }
        info.producer(TextStr(PRODUTOR));
        if let Some(d) = m.data {
            if d.valida() {
                let data = Date::new(d.ano)
                    .month(d.mes)
                    .day(d.dia)
                    .hour(d.hora)
                    .minute(d.minuto)
                    .second(d.segundo)
                    .utc_offset_hour(0);
                info.creation_date(data);
                info.modified_date(data);
            } else {
                avisos.push(AvisoDoPdf {
                    pagina: None,
                    mensagem: "A data dos metadados é inválida: o PDF saiu sem data.".to_owned(),
                });
            }
        }
    }

    // Os OCGs.
    for k in 0..n_ocgs {
        let mut d = pdf.indirect(ref_ocg(k)).dict();
        d.pair(Name(b"Type"), Name(b"OCG"));
        d.pair(Name(b"Name"), TextStr(camadas.nome(k)));
    }

    // As formas das letras.
    for k in 0..n_glifos {
        let g = glifos.forma(k);
        let dados;
        let bytes: &[u8] = if opcoes.comprimir {
            dados = compress_to_vec_zlib(&g.conteudo, 6);
            &dados
        } else {
            &g.conteudo
        };
        let mut forma = pdf.form_xobject(ref_glifo(k), bytes);
        if opcoes.comprimir {
            forma.filter(Filter::FlateDecode);
        }
        forma.bbox(Rect::new(g.caixa[0], g.caixa[1], g.caixa[2], g.caixa[3]));
        forma.matrix([0.001, 0.0, 0.0, 0.001, 0.0, 0.0]);
    }

    // As imagens (XObject RGB de 8 bits, comprimido se o PDF comprime).
    for (k, img) in imagens_por_pagina
        .iter()
        .flatten()
        .zip(imagens.iter().flat_map(|v| v.iter()))
    {
        let dados;
        let bytes: &[u8] = if opcoes.comprimir {
            dados = compress_to_vec_zlib(&img.rgb, 6);
            &dados
        } else {
            &img.rgb
        };
        let mut x = pdf.image_xobject(ref_imagem(*k), bytes);
        x.width(img.largura_px as i32);
        x.height(img.altura_px as i32);
        x.color_space().device_rgb();
        x.bits_per_component(8);
        if opcoes.comprimir {
            x.filter(Filter::FlateDecode);
        }
    }

    // As páginas.
    for (k, (&(_, p), g)) in paginas.iter().zip(&geradas).enumerate() {
        let (l, a) = p.prancha.papel;
        // O conteúdo da página, com as imagens dela no fim (`q ... cm ... Do Q`). Sem imagem, é o
        // mesmo conteúdo de antes, sem cópia.
        let com_imagens: Vec<u8>;
        let conteudo: &[u8] = if imagens_por_pagina[k].is_empty() {
            &g.conteudo
        } else {
            let mut c = g.conteudo.clone();
            for (&j, img) in imagens_por_pagina[k].iter().zip(imagens[k]) {
                let [x0, y0, x1, y1] = img.caixa;
                let (w, h) = (x1 - x0, y1 - y0);
                let ops = format!(
                    "q {} 0 0 {} {} {} cm /Im{} Do Q\n",
                    quatro_casas(w * PONTOS_POR_MM),
                    quatro_casas(h * PONTOS_POR_MM),
                    quatro_casas(x0 * PONTOS_POR_MM),
                    quatro_casas(y0 * PONTOS_POR_MM),
                    j
                );
                c.extend_from_slice(ops.as_bytes());
            }
            com_imagens = c;
            &com_imagens
        };
        {
            let mut pg = pdf.page(ref_pagina(k));
            pg.parent(REF_PAGINAS);
            pg.media_box(Rect::new(
                0.0,
                0.0,
                quatro_casas(l * PONTOS_POR_MM),
                quatro_casas(a * PONTOS_POR_MM),
            ));
            pg.contents(ref_conteudo(k));
            let mut recursos = pg.resources();
            recursos.fonts().pair(Name(NOME_DA_FONTE), REF_FONTE);
            if !g.glifos.is_empty() || !imagens_por_pagina[k].is_empty() {
                let mut formas = recursos.x_objects();
                for &i in &g.glifos {
                    let nome = format!("G{i}");
                    formas.pair(Name(nome.as_bytes()), ref_glifo(i));
                }
                for &j in &imagens_por_pagina[k] {
                    let nome = format!("Im{j}");
                    formas.pair(Name(nome.as_bytes()), ref_imagem(j));
                }
            }
            if !g.camadas.is_empty() {
                let mut props = recursos.insert(Name(b"Properties")).dict();
                for &i in &g.camadas {
                    let nome = format!("OC{i}");
                    props.pair(Name(nome.as_bytes()), ref_ocg(i));
                }
            }
        }
        if opcoes.comprimir {
            let z = compress_to_vec_zlib(conteudo, 6);
            pdf.stream(ref_conteudo(k), &z).filter(Filter::FlateDecode);
        } else {
            pdf.stream(ref_conteudo(k), conteudo);
        }
    }

    SaidaDoPdf {
        bytes: pdf.finish(),
        avisos,
    }
}
