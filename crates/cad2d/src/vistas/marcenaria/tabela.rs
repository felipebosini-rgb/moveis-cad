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

use std::ops::Range;

use modelo::{Id, IdQualquer, Movel, Texto, Uuid};

use super::super::CodigoDeAviso;
use super::super::construtor::{Construtor, camadas};

/// Altura de uma linha da grade, em mm de papel. A linha de dados que tem texto em duas linhas
/// tem o dobro (uma unidade são 6 mm).
const ALTURA_DA_LINHA_MM: f64 = 6.0;
/// Altura do texto das células, em mm de papel.
const ALTURA_DO_TEXTO_MM: f64 = 2.2;
/// Folga do texto até a borda da coluna, em mm de papel (de cada lado).
const MARGEM_MM: f64 = 1.5;
/// Reticências que marcam o texto cortado.
const RETICENCIAS: char = '\u{2026}';

/// Unidades (de 6 mm) por página, nos dois quadros (a página a partir de 0). Uma linha de dados
/// com texto em duas linhas conta duas unidades.
pub const LINHAS_POR_PAGINA_DO_QUADRO: usize = 28;

/// Uma coluna: título, largura em mm de papel e se o texto dela pode ser cortado com reticências. O
/// número da peça e as medidas não são cortáveis: a largura delas é a que cabe. `quebravel` (só a
/// fita) quebra o texto em duas linhas antes de cortar (D8, decisão 27).
pub(super) struct Coluna {
    pub titulo: &'static str,
    pub largura: f64,
    pub cortavel: bool,
    pub quebravel: bool,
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
pub(super) fn cortar_no_meio(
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
pub(crate) fn cortar(texto: &str, altura: f64, largura_max: f64) -> (String, bool) {
    cortar_no_meio("", texto, "", altura, largura_max)
}

/// Quebra `texto` em até duas linhas para uma coluna de `largura` mm de papel, com texto de `altura`
/// mm de papel (D8, decisão 27). Mede em mm de papel, então a escala não muda a quebra. Na ordem:
/// 1. cabe inteiro: uma linha;
/// 2. quebra depois de "; " (a 1ª linha fica com o ";"), no último corte em que as duas linhas
///    cabem inteiras;
/// 3. senão, quebra no último espaço em que a 1ª linha cabe; o resto vai para a 2ª, cortado com
///    reticências se não couber (então `true`);
/// 4. nenhum espaço serve (a 1ª palavra não cabe): uma linha, cortada (`true`).
///
/// As linhas saem sem espaço nas pontas. Devolve as linhas e se alguma saiu cortada.
pub(super) fn quebrar_em_duas(texto: &str, altura: f64, largura: f64) -> (Vec<String>, bool) {
    let cabe = |t: &str| largura_no_visor(t, altura) <= largura;
    if cabe(texto) {
        return (vec![texto.to_owned()], false);
    }
    // Os espaços, do fim para o começo: o último corte que serve é o primeiro que passa.
    let espacos: Vec<usize> = texto.match_indices(' ').map(|(i, _)| i).rev().collect();
    let partes = |i: usize| -> Option<(String, String)> {
        let primeira = texto[..i].trim_end();
        let resto = texto[i + 1..].trim();
        (!primeira.is_empty() && !resto.is_empty()).then(|| (primeira.to_owned(), resto.to_owned()))
    };
    // 2. depois de "; ": as duas partes têm de caber inteiras.
    let depois_de_ponto_e_virgula = espacos
        .iter()
        .copied()
        .filter(|&i| texto[..i].ends_with(';'))
        .find_map(|i| partes(i).filter(|(primeira, resto)| cabe(primeira) && cabe(resto)));
    if let Some((primeira, resto)) = depois_de_ponto_e_virgula {
        return (vec![primeira, resto], false);
    }
    // 3. em espaço: a 1ª linha cabe; o resto pode ser cortado.
    let em_espaco = espacos
        .iter()
        .copied()
        .find_map(|i| partes(i).filter(|(primeira, _)| cabe(primeira)));
    if let Some((primeira, resto)) = em_espaco {
        let cortou = !cabe(&resto);
        let segunda = if cortou {
            cortar(&resto, altura, largura).0
        } else {
            resto
        };
        // Um resto que não deixa nem a reticência vira uma linha só, sem linha vazia.
        return if segunda.is_empty() {
            (vec![primeira], true)
        } else {
            (vec![primeira, segunda], cortou)
        };
    }
    // 4. nenhum espaço serve: a primeira palavra é maior que a coluna.
    (vec![cortar(texto, altura, largura).0], true)
}

/// Quantas unidades a linha de dados ocupa: duas se alguma célula quebrável sai em duas linhas, senão
/// uma. Conta em mm de papel, como o desenho, e é a mesma conta que a paginação usa.
pub(super) fn unidades_da_linha(linha: &Linha, colunas: &[Coluna]) -> usize {
    colunas
        .iter()
        .enumerate()
        .filter(|(_, col)| col.quebravel)
        .map(|(ci, col)| {
            let bruto = linha.celulas.get(ci).map_or("", String::as_str);
            quebrar_em_duas(bruto, ALTURA_DO_TEXTO_MM, col.largura - 2.0 * MARGEM_MM)
                .0
                .len()
        })
        .max()
        .unwrap_or(1)
        .clamp(1, 2)
}

/// Divide as linhas em páginas: `unidades[i]` é quanto a linha i ocupa. Enche a página na ordem; a
/// linha que não cabe vai inteira para a próxima. Sem linha, uma página vazia. Devolve os intervalos
/// de linhas de cada página.
pub(super) fn paginar(unidades: &[usize]) -> Vec<Range<usize>> {
    let mut paginas = Vec::new();
    let (mut inicio, mut usadas) = (0usize, 0usize);
    for (i, &unidade) in unidades.iter().enumerate() {
        if usadas + unidade > LINHAS_POR_PAGINA_DO_QUADRO && i > inicio {
            paginas.push(inicio..i);
            inicio = i;
            usadas = 0;
        }
        usadas += unidade;
    }
    paginas.push(inicio..unidades.len());
    paginas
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
    // Alturas em unidades inteiras (o título e o cabeçalho ocupam uma cada); a posição sai da soma
    // inteira vezes a altura, para que uma linha de unidade só saia igual ao que sempre saiu.
    let unidades: Vec<usize> = q
        .linhas
        .iter()
        .map(|l| unidades_da_linha(l, q.colunas))
        .collect();
    let total_unidades = 2 + unidades.iter().sum::<usize>();
    let alt_total = total_unidades as f64 * alt_linha;

    let contorno = [
        (0.0, 0.0),
        (larg_total, 0.0),
        (larg_total, -alt_total),
        (0.0, -alt_total),
    ];
    let id = c.id(q.base, "quadro-contorno", 0);
    c.polilinha(id, camadas::QUADRO, &contorno, true);

    // A grade horizontal: uma linha em cada fronteira entre duas linhas (sem a de baixo, que é o
    // contorno). A fronteira é a soma das unidades até ela.
    let mut fronteiras: Vec<usize> = Vec::new();
    let mut acumulado = 0usize;
    for unidade in [1usize, 1].into_iter().chain(unidades.iter().copied()) {
        acumulado += unidade;
        fronteiras.push(acumulado);
    }
    fronteiras.pop();
    for (r, unidades_ate_aqui) in fronteiras.iter().enumerate() {
        let y = -(*unidades_ate_aqui as f64) * alt_linha;
        let id = c.id(q.base, "quadro-horizontal", (r + 1) as u32);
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
    // Primeira unidade da linha de dados, a partir da fronteira do cabeçalho.
    let mut topo = 2usize;
    for (ri, linha) in q.linhas.iter().enumerate() {
        let ocupa = unidades[ri];
        // O centro da linha, no meio da sua altura (uma unidade ou duas).
        let centro = -(topo as f64 + ocupa as f64 * 0.5) * alt_linha;
        let mut xc = 0.0;
        for (ci, col) in q.colunas.iter().enumerate() {
            let bruto = linha.celulas.get(ci).map_or("", String::as_str);
            if col.quebravel {
                let (partes, saiu_cortado) =
                    quebrar_em_duas(bruto, ALTURA_DO_TEXTO_MM, col.largura - 2.0 * MARGEM_MM);
                if saiu_cortado {
                    cortadas.push((ri, ci));
                }
                // Duas linhas: uma 2 mm de papel acima do centro e a outra 2 mm abaixo. A 2ª tem
                // outro `Id`, o da 1ª com o sufixo "-2".
                let duas = partes.len() == 2;
                for (k, texto) in partes.iter().enumerate() {
                    if texto.is_empty() {
                        continue;
                    }
                    let y = match (duas, k) {
                        (false, _) => centro,
                        (true, 0) => centro + 2.0 * esc,
                        (true, _) => centro - 2.0 * esc,
                    };
                    let papel = if k == 0 {
                        linha.papel.clone()
                    } else {
                        format!("{}-2", linha.papel)
                    };
                    let id = c.id(linha.base, &papel, ci as u32);
                    c.texto_na_camada(
                        id,
                        camadas::QUADRO,
                        (xc + margem, y),
                        alt_txt,
                        texto,
                        (0, 2),
                    );
                }
            } else {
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
                        (xc + margem, centro),
                        alt_txt,
                        &texto,
                        (0, 2),
                    );
                }
            }
            xc += col.largura * esc;
        }
        topo += ocupa;
    }
    cortadas
}

/// Quantas folhas tem um quadro com estas linhas (uma folha mesmo sem linha): a paginação de
/// [`paginar`] sobre as unidades de cada linha.
pub(super) fn folhas(unidades: &[usize]) -> u16 {
    u16::try_from(paginar(unidades).len()).unwrap_or(u16::MAX)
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
    /// A fita do exemplo da decisão 27, na coluna de 57 mm de papel (60 mm menos as margens).
    const FITA_DO_EXEMPLO: &str = "C2, L1, L2: Fita branca; recorte: Fita branca";

    #[test]
    fn quebra_depois_do_ponto_e_virgula_no_exemplo_da_decisao_27() {
        assert!(largura_no_visor(FITA_DO_EXEMPLO, 2.2) > 57.0);
        assert_eq!(
            quebrar_em_duas(FITA_DO_EXEMPLO, 2.2, 57.0),
            (
                vec![
                    "C2, L1, L2: Fita branca;".to_owned(),
                    "recorte: Fita branca".to_owned()
                ],
                false
            )
        );
    }

    #[test]
    fn texto_que_cabe_inteiro_fica_em_uma_linha() {
        assert_eq!(
            quebrar_em_duas("C1, L1: Fita branca", 2.2, 57.0),
            (vec!["C1, L1: Fita branca".to_owned()], false)
        );
        assert_eq!(quebrar_em_duas("", 2.2, 57.0), (vec![String::new()], false));
    }

    #[test]
    fn sem_ponto_e_virgula_quebra_no_ultimo_espaco_que_cabe() {
        let texto = "Fita de borda muito, muito comprida que não cabe na coluna";
        let (linhas, cortou) = quebrar_em_duas(texto, 2.2, 57.0);
        assert!(!cortou, "{linhas:?}");
        let [primeira, segunda] = linhas.as_slice() else {
            panic!("duas linhas: {linhas:?}");
        };
        assert_eq!(format!("{primeira} {segunda}"), texto);
        assert!(largura_no_visor(primeira, 2.2) <= 57.0);
        assert!(largura_no_visor(segunda, 2.2) <= 57.0);
        // A 1ª linha é a maior possível: a palavra seguinte não entra.
        let proxima = format!("{primeira} {}", segunda.split(' ').next().unwrap_or(""));
        assert!(largura_no_visor(&proxima, 2.2) > 57.0, "{proxima:?}");
    }

    #[test]
    fn resto_que_nao_cabe_na_segunda_linha_sai_cortado_e_avisa() {
        let texto = "Fita de borda muito, muito comprida que não cabe na coluna nem em duas linhas, porque o nome continua até o fim";
        let (linhas, cortou) = quebrar_em_duas(texto, 2.2, 57.0);
        assert!(cortou);
        assert_eq!(linhas.len(), 2, "{linhas:?}");
        assert!(linhas[1].ends_with(RETICENCIAS), "{linhas:?}");
        assert!(largura_no_visor(&linhas[1], 2.2) <= 57.0);
    }

    #[test]
    fn primeira_palavra_maior_que_a_coluna_sai_em_uma_linha_cortada() {
        let (linhas, cortou) = quebrar_em_duas("Prateleiraregulavelcomprida muito", 2.2, 5.0);
        assert!(cortou);
        assert_eq!(linhas.len(), 1, "{linhas:?}");
        assert_eq!(
            linhas[0],
            cortar("Prateleiraregulavelcomprida muito", 2.2, 5.0).0
        );
    }

    #[test]
    fn unidades_da_linha_contam_duas_so_com_fita_que_quebra() {
        let colunas = [
            Coluna {
                titulo: "Peça",
                largura: 62.0,
                cortavel: true,
                quebravel: false,
            },
            Coluna {
                titulo: "Fita",
                largura: 60.0,
                cortavel: true,
                quebravel: true,
            },
        ];
        let linha = |fita: &str| Linha {
            base: Uuid::nil(),
            papel: "teste".to_owned(),
            celulas: vec![
                "Porta que não cabe numa linha sozinha, de jeito nenhum, por ser comprida"
                    .to_owned(),
                fita.to_owned(),
            ],
        };
        assert_eq!(unidades_da_linha(&linha("sem fita"), &colunas), 1);
        assert_eq!(unidades_da_linha(&linha(FITA_DO_EXEMPLO), &colunas), 2);
        // Sem coluna que quebra, o texto longo ocupa uma unidade só (ele é cortado, não quebrado).
        let sem_quebra = [Coluna {
            titulo: "Fita",
            largura: 60.0,
            cortavel: true,
            quebravel: false,
        }];
        let longa = Linha {
            base: Uuid::nil(),
            papel: "teste".to_owned(),
            celulas: vec![FITA_DO_EXEMPLO.repeat(4)],
        };
        assert_eq!(unidades_da_linha(&longa, &sem_quebra), 1);
    }

    #[test]
    fn paginar_enche_na_ordem_e_leva_a_linha_que_nao_cabe() {
        let um = |n: usize| vec![1usize; n];
        assert_eq!(paginar(&[]), vec![0..0]);
        assert_eq!(paginar(&um(28)), vec![0..28]);
        assert_eq!(paginar(&um(29)), vec![0..28, 28..29]);
        // 27 de uma e uma de duas: a de duas (que começaria na unidade 28) vai para a página 2.
        let mut vinte_sete_e_duas = um(27);
        vinte_sete_e_duas.push(2);
        assert_eq!(paginar(&vinte_sete_e_duas), vec![0..27, 27..28]);
        // 14 de duas cabem numa página; 15 não.
        assert_eq!(paginar(&[2; 14]), vec![0..14]);
        assert_eq!(paginar(&[2; 15]), vec![0..14, 14..15]);
    }

    #[test]
    fn folhas_com_uma_unidade_por_linha_sao_as_de_antes() {
        for linhas in 0..=60usize {
            let esperado = linhas.div_ceil(LINHAS_POR_PAGINA_DO_QUADRO).max(1);
            assert_eq!(
                usize::from(folhas(&vec![1; linhas])),
                esperado,
                "{linhas} linhas"
            );
        }
    }
}
