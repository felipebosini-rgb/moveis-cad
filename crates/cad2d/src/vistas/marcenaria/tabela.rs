//! Quadro desenhado pelo `Construtor` (D8, M4a), comum aos quadros de peças e de ferragens: o
//! título, o cabeçalho e as linhas de uma página, com a grade. Cada quadro só monta o texto de cada
//! célula; a grade, a altura do texto, o corte com "…" e o aviso de dado que falta ficam aqui.
//!
//! O visor desenha o texto simples literal (`\` e `{}` contam), então o corte mede o texto como ele
//! sai no visor (`exibicao::mtexto::trecho_do_texto_simples`), e não como `cotas::largura_do_texto`,
//! que lê os códigos de MTEXT. O visual é o de `caderno::desenhar_tabela_quadro` (linhas de 6 mm,
//! texto de 2,2 mm, em mm de papel vezes a escala), mas feito aqui: o caderno não é mexido. A origem
//! é o canto superior esquerdo, em (0, 0), e o quadro desce (y negativo). Todo `Id` sai de
//! `Construtor::id`, nunca de sequência solta.

use modelo::{Id, IdQualquer, Movel, Texto, Uuid};

use super::super::CodigoDeAviso;
use super::super::construtor::{Construtor, camadas};

/// Altura de uma linha da grade, em mm de papel.
const ALTURA_DA_LINHA_MM: f64 = 6.0;
/// Altura do texto das células, em mm de papel.
const ALTURA_DO_TEXTO_MM: f64 = 2.2;
/// Folga do texto até a borda da coluna, em mm de papel (de cada lado).
const MARGEM_MM: f64 = 1.5;
/// Reticências que marcam o texto cortado.
const RETICENCIAS: char = '\u{2026}';

/// Linhas por página, nos dois quadros (a página a partir de 0).
pub const LINHAS_POR_PAGINA_DO_QUADRO: usize = 28;

/// Uma coluna: título, largura em mm de papel e se o texto dela pode ser cortado com reticências. O
/// número da peça e as medidas não são cortáveis: a largura delas é a que cabe.
pub(super) struct Coluna {
    pub titulo: &'static str,
    pub largura: f64,
    pub cortavel: bool,
}

/// Uma linha de dados. `base` e `papel` dão o `Id` das células: `base` é a chapa, na peça, e o móvel,
/// na ferragem; `papel` distingue as linhas com a mesma base e não muda quando outra linha entra ou
/// sai (um número de linha mudaria o `Id` de todas as de baixo).
pub(super) struct Linha {
    pub base: Uuid,
    pub papel: String,
    pub celulas: Vec<String>,
}

/// O título de um quadro: o texto que sempre aparece (`antes`, `depois`) e o nome do móvel (`nome`),
/// que é o único que pode ser cortado com reticências.
pub(super) struct Titulo {
    pub antes: String,
    pub nome: String,
    pub depois: String,
}

/// Um quadro de uma página: `base` dá o `Id` do título e da grade (o móvel).
pub(super) struct Quadro<'a> {
    pub base: Uuid,
    pub titulo: Titulo,
    pub colunas: &'a [Coluna],
    pub linhas: Vec<Linha>,
}

/// O aviso único de dado que falta no quadro: o móvel sem número e as linhas com "A DEFINIR" da folha.
/// Chamado uma vez por vista, com `numero` de `numero_do_movel_ou_a_definir`. Com o móvel numerado e
/// sem linha pendente não há aviso; sem número, o aviso sai sempre, mesmo sem linha pendente.
pub(super) fn avisar_dado_a_definir(
    c: &mut Construtor<'_>,
    movel: Id<Movel>,
    quadro: &str,
    numero: &(String, bool),
    pendentes: usize,
    unidade: &str,
) {
    let (_, numerado) = numero;
    let mensagem = if *numerado {
        if pendentes == 0 {
            return;
        }
        format!(
            "O quadro de {quadro} do móvel {} tem {pendentes} {unidade} com A DEFINIR nesta folha.",
            numero.0
        )
    } else {
        let base = format!(
            "O móvel está sem número (falta o código do ambiente ou o número do móvel): o quadro de {quadro} sai com A DEFINIR."
        );
        if pendentes > 0 {
            format!("{base} Nesta folha, {pendentes} {unidade} com A DEFINIR.")
        } else {
            base
        }
    };
    c.aviso(
        CodigoDeAviso::DadoADefinir,
        Some(IdQualquer::de(movel)),
        mensagem,
    );
}

/// A largura do texto como o visor o desenha: o texto simples é literal, então `\` e `{}` contam.
fn largura_no_visor(texto: &str, altura: f64) -> f64 {
    let t = Texto {
        altura,
        valor: texto.to_owned(),
        ..Texto::default()
    };
    crate::exibicao::mtexto::trecho_do_texto_simples(&t).largura
}

/// `antes + meio + depois` cortando só o `meio`, com reticências, para caber na largura. Devolve o
/// texto e se cortou; vazio se nem sem o meio cabe.
fn cortar_no_meio(
    antes: &str,
    meio: &str,
    depois: &str,
    altura: f64,
    largura_max: f64,
) -> (String, bool) {
    let cabe = |t: &str| largura_no_visor(t, altura) <= largura_max;
    let inteiro = format!("{antes}{meio}{depois}");
    if cabe(&inteiro) {
        return (inteiro, false);
    }
    let letras: Vec<char> = meio.chars().collect();
    let com = |n: usize| {
        let inicio: String = letras.iter().take(n).collect();
        format!("{antes}{}{RETICENCIAS}{depois}", inicio.trim_end())
    };
    // Busca binária: `serve` cabe (ou é 0), `passa` não cabe. Um corte letra a letra mediria o texto
    // inteiro a cada passo.
    let (mut serve, mut passa) = (0usize, letras.len());
    while passa.saturating_sub(serve) > 1 {
        let n = serve + (passa - serve) / 2;
        if cabe(&com(n)) { serve = n } else { passa = n }
    }
    let cortado = com(serve);
    if cabe(&cortado) {
        (cortado, true)
    } else {
        (String::new(), true)
    }
}

/// O texto cortado com reticências para caber na largura, e se cortou; vazio se nem a reticência
/// cabe. Nunca passa da largura dada, para não invadir a coluna vizinha.
pub(super) fn cortar(texto: &str, altura: f64, largura_max: f64) -> (String, bool) {
    cortar_no_meio("", texto, "", altura, largura_max)
}

/// Desenha o quadro na camada `AX-QUADRO`. Devolve as células de dados que saíram cortadas, como
/// `(linha, coluna)` na ordem de desenho (título e cabeçalho não entram); a linha é a de dados, a
/// partir de 0.
pub(super) fn desenhar(c: &mut Construtor<'_>, q: &Quadro<'_>) -> Vec<(usize, usize)> {
    let esc = c.p.escala_valida();
    let alt_linha = ALTURA_DA_LINHA_MM * esc;
    let alt_txt = ALTURA_DO_TEXTO_MM * esc;
    let margem = MARGEM_MM * esc;
    let larg_total: f64 = q.colunas.iter().map(|col| col.largura * esc).sum();
    let num_linhas = 2 + q.linhas.len(); // título, cabeçalho e dados
    let alt_total = num_linhas as f64 * alt_linha;

    let contorno = [
        (0.0, 0.0),
        (larg_total, 0.0),
        (larg_total, -alt_total),
        (0.0, -alt_total),
    ];
    let id = c.id(q.base, "quadro-contorno", 0);
    c.polilinha(id, camadas::QUADRO, &contorno, true);

    for r in 1..num_linhas {
        let y = -(r as f64) * alt_linha;
        let id = c.id(q.base, "quadro-horizontal", r as u32);
        c.linha(id, camadas::QUADRO, (0.0, y), (larg_total, y));
    }

    let mut x = 0.0;
    for (k, col) in q
        .colunas
        .iter()
        .enumerate()
        .take(q.colunas.len().saturating_sub(1))
    {
        x += col.largura * esc;
        let id = c.id(q.base, "quadro-vertical", k as u32);
        c.linha(id, camadas::QUADRO, (x, -alt_linha), (x, -alt_total));
    }

    let altura_titulo = alt_txt * 1.15;
    let (titulo, _) = cortar_no_meio(
        &q.titulo.antes,
        &q.titulo.nome,
        &q.titulo.depois,
        altura_titulo,
        larg_total - 2.0 * margem,
    );
    let id = c.id(q.base, "quadro-titulo", 0);
    c.texto_na_camada(
        id,
        camadas::QUADRO,
        (larg_total * 0.5, -alt_linha * 0.5),
        altura_titulo,
        &titulo,
        (1, 2),
    );

    let mut xc = 0.0;
    let y_cab = -alt_linha * 1.5;
    for (k, col) in q.colunas.iter().enumerate() {
        let (texto, _) = cortar(col.titulo, alt_txt, col.largura * esc - 2.0 * margem);
        let id = c.id(q.base, "quadro-cabecalho", k as u32);
        c.texto_na_camada(
            id,
            camadas::QUADRO,
            (xc + margem, y_cab),
            alt_txt,
            &texto,
            (0, 2),
        );
        xc += col.largura * esc;
    }

    let mut cortadas = Vec::new();
    for (ri, linha) in q.linhas.iter().enumerate() {
        let y = -((ri + 2) as f64 + 0.5) * alt_linha;
        let mut xc = 0.0;
        for (ci, col) in q.colunas.iter().enumerate() {
            let bruto = linha.celulas.get(ci).map_or("", String::as_str);
            let largura_util = col.largura * esc - 2.0 * margem;
            let (texto, saiu_cortado) = if col.cortavel {
                cortar(bruto, alt_txt, largura_util)
            } else {
                (bruto.to_owned(), false)
            };
            if saiu_cortado {
                cortadas.push((ri, ci));
            }
            if !texto.is_empty() {
                let id = c.id(linha.base, &linha.papel, ci as u32);
                c.texto_na_camada(
                    id,
                    camadas::QUADRO,
                    (xc + margem, y),
                    alt_txt,
                    &texto,
                    (0, 2),
                );
            }
            xc += col.largura * esc;
        }
    }
    cortadas
}

/// Quantas folhas tem um quadro de `linhas` linhas (uma folha mesmo sem linha).
pub(super) fn folhas(linhas: usize) -> u16 {
    u16::try_from(linhas.div_ceil(LINHAS_POR_PAGINA_DO_QUADRO).max(1)).unwrap_or(u16::MAX)
}

/// O sufixo do título com a folha, quando o quadro tem mais de uma.
pub(super) fn sufixo_de_folha(pagina: u16, folhas: u16) -> String {
    if folhas > 1 {
        format!(", folha {} de {}", pagina + 1, folhas)
    } else {
        String::new()
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    /// O corte letra a letra, escrito de propósito: o maior começo que cabe, com reticências.
    fn corte_por_letras(texto: &str, altura: f64, largura_max: f64) -> String {
        if largura_no_visor(texto, altura) <= largura_max {
            return texto.to_owned();
        }
        let letras: Vec<char> = texto.chars().collect();
        for n in (0..letras.len()).rev() {
            let inicio: String = letras[..n].iter().collect();
            let candidato = format!("{}{RETICENCIAS}", inicio.trim_end());
            if largura_no_visor(&candidato, altura) <= largura_max {
                return candidato;
            }
        }
        String::new()
    }

    #[test]
    fn cortar_da_o_mesmo_que_o_corte_por_letras_nos_textos_da_tabela() {
        let textos = [
            "Porta {ripada} \\Dupla {com friso} \\Direita e puxador embutido no topo",
            "Prateleira regulável de uma descrição muito, muito comprida que não cabe na coluna",
            "C2, L1, L2: Fita branca; recorte: Fita branca",
            "C1, L1: Fita branca; recorte: Fita branca",
            "Porta {ripada} \\Dupla",
            "A DEFINIR (Porta)",
        ];
        for texto in textos {
            for passo in 1..=160 {
                let largura = f64::from(passo) * 0.5;
                let (cortado, _) = cortar(texto, 2.2, largura);
                assert_eq!(
                    cortado,
                    corte_por_letras(texto, 2.2, largura),
                    "{texto:?} em {largura} mm"
                );
            }
        }
    }

    #[test]
    fn cortar_sem_nem_a_reticencia_devolve_vazio() {
        assert_eq!(cortar("abc", 2.2, 0.5), (String::new(), true));
    }

    #[test]
    fn cortar_texto_que_cabe_sai_igual_e_sem_corte() {
        assert_eq!(cortar("abc", 2.2, 50.0), ("abc".to_owned(), false));
    }
}
