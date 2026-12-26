//! Conteúdo de marcenaria: quadro de peças (D8, M4a). Uma linha por chapa do móvel, com o número e o
//! nome vindos do `modelo`, a medida final, o material, a fita por borda e o veio. Dado que falta sai
//! como "A DEFINIR". A ordem é a da lista de corte para as peças numeradas; a peça sem número, que na
//! lista sai primeiro, aqui sai por último.
//!
//! A fita pode ocupar duas linhas (D8, M5b): a linha fica com duas unidades de altura, e a paginação
//! conta unidades. As linhas de todas as chapas são montadas antes, para a página e o total saírem da
//! mesma conta.

use modelo::{
    Borda, Chapa, Id, IdQualquer, Material, Movel, Projeto, Veio, medida_exata,
    nome_da_peca_no_movel, numero_da_peca, peca_numerada,
};

use super::super::CodigoDeAviso;
use super::super::Vista;
use super::super::construtor::Construtor;
use super::tabela::{
    Coluna, Linha, Quadro, Titulo, avisar_dado_a_definir, desenhar, folhas, paginar,
    sufixo_de_folha, unidades_da_linha,
};
use super::{A_DEFINIR, numero_do_movel_ou_a_definir};

/// As colunas do quadro de peças, em mm de papel (soma 320, a área útil de uma A3 deitada). Só a fita
/// quebra o texto em duas linhas (decisão 27).
const COLUNAS: &[Coluna] = &[
    Coluna {
        titulo: "Nº",
        largura: 24.0,
        cortavel: false,
        quebravel: false,
    },
    Coluna {
        titulo: "Peça",
        largura: 62.0,
        cortavel: true,
        quebravel: false,
    },
    Coluna {
        titulo: "Comprimento",
        largura: 26.0,
        cortavel: false,
        quebravel: false,
    },
    Coluna {
        titulo: "Largura",
        largura: 24.0,
        cortavel: false,
        quebravel: false,
    },
    Coluna {
        titulo: "Espessura",
        largura: 22.0,
        cortavel: false,
        quebravel: false,
    },
    Coluna {
        titulo: "Material",
        largura: 74.0,
        cortavel: true,
        quebravel: false,
    },
    Coluna {
        titulo: "Fita",
        largura: 60.0,
        cortavel: true,
        quebravel: true,
    },
    Coluna {
        titulo: "Veio",
        largura: 28.0,
        cortavel: false,
        quebravel: false,
    },
];

/// Índices das colunas de material e de fita em `COLUNAS`: se uma delas sai cortada, o aviso
/// `TextoCortado` lista a peça.
const COLUNA_MATERIAL: usize = 5;
const COLUNA_FITA: usize = 6;

/// Uma peça do quadro: a linha da tabela, o rótulo que o aviso de corte usa e se a peça tem dado a
/// definir (número, material ou fita).
struct PecaDoQuadro {
    linha: Linha,
    rotulo: String,
    pendente: bool,
}

/// Peças numeradas na ordem da lista de corte; as sem número, por último.
fn chapas_na_ordem(projeto: &Projeto, movel: Id<Movel>) -> Vec<(Id<Chapa>, &Chapa)> {
    let mut chapas: Vec<(Id<Chapa>, &Chapa)> = projeto.chapas_do_movel(movel).collect();
    chapas.sort_by(|(ia, a), (ib, b)| {
        (a.numero == 0, a.numero, a.chave().is_none(), a.chave(), *ia).cmp(&(
            b.numero == 0,
            b.numero,
            b.chave().is_none(),
            b.chave(),
            *ib,
        ))
    });
    chapas
}

/// As linhas de todas as chapas do móvel, na ordem do quadro. Um móvel que não existe não tem linha.
fn pecas_do_quadro(projeto: &Projeto, movel: Id<Movel>) -> Vec<PecaDoQuadro> {
    let Some(m) = projeto.moveis().obter(movel) else {
        return Vec::new();
    };
    let codigo = projeto
        .ambientes()
        .obter(m.ambiente)
        .map_or(0, |a| a.codigo);
    let varios_trechos = m.receita.as_ref().is_some_and(|r| r.trechos.len() > 1);
    chapas_na_ordem(projeto, movel)
        .into_iter()
        .map(|(id, chapa)| {
            let numerada = peca_numerada(codigo, m.numero, chapa.numero);
            let numero = if numerada {
                numero_da_peca(codigo, m.numero, chapa.numero)
            } else {
                A_DEFINIR.to_owned()
            };
            let nome = nome_da_peca_no_movel(chapa, varios_trechos);
            // O rótulo de cada linha, para o aviso de corte: o número, ou "A DEFINIR (nome)" sem número.
            let rotulo = if numerada {
                numero.clone()
            } else {
                format!("{A_DEFINIR} ({nome})")
            };
            let (material, material_falta) = nome_do_material(projeto, chapa.material);
            let (fita, fita_falta) = fitas_da_peca(projeto, chapa);
            PecaDoQuadro {
                linha: Linha {
                    base: id.uuid(),
                    papel: "quadro-celula".to_owned(),
                    celulas: vec![
                        numero,
                        nome,
                        medida_exata(chapa.comprimento),
                        medida_exata(chapa.largura),
                        medida_exata(chapa.espessura),
                        material,
                        fita,
                        texto_do_veio(chapa.veio).to_owned(),
                    ],
                },
                rotulo,
                pendente: !numerada || material_falta || fita_falta,
            }
        })
        .collect()
}

/// As unidades de cada linha do quadro (uma, ou duas se a fita quebra): a conta que a paginação usa.
fn unidades_do_quadro(pecas: &[PecaDoQuadro]) -> Vec<usize> {
    pecas
        .iter()
        .map(|p| unidades_da_linha(&p.linha, COLUNAS))
        .collect()
}

/// Quantas folhas tem o quadro de peças do móvel (uma, mesmo sem chapa).
pub fn paginas_do_quadro_de_pecas(projeto: &Projeto, movel: Id<Movel>) -> u16 {
    folhas(&unidades_do_quadro(&pecas_do_quadro(projeto, movel)))
}

/// As chapas do móvel que têm ficha de peça (D8, M7b), na ordem do quadro: as que têm usinagem e as três
/// medidas maiores que zero. A chapa sem usinagem está inteira no quadro de peças, sem ficha. Chapa de
/// medida zero não tem ficha: a ficha não tem o que cotar.
pub fn chapas_com_ficha(projeto: &Projeto, movel: Id<Movel>) -> Vec<Id<Chapa>> {
    chapas_na_ordem(projeto, movel)
        .into_iter()
        .filter(|(_, c)| {
            !c.usinagens.is_empty()
                && c.comprimento.um() > 0
                && c.largura.um() > 0
                && c.espessura.um() > 0
        })
        .map(|(id, _)| id)
        .collect()
}

/// O desenho deste conteúdo: as linhas da folha pedida, com a grade e o título.
pub(super) fn gerar(
    mut c: Construtor<'_>,
    projeto: &Projeto,
    movel: Id<Movel>,
    pagina: u16,
) -> Vista {
    let Some(m) = projeto.moveis().obter(movel) else {
        return super::super::planta::vista_vazia(c);
    };
    let pecas = pecas_do_quadro(projeto, movel);
    let unidades = unidades_do_quadro(&pecas);
    let paginas = paginar(&unidades);
    let total_de_folhas = folhas(&unidades);
    if pagina >= total_de_folhas {
        c.aviso(
            CodigoDeAviso::VistaInvalida,
            Some(IdQualquer::de(movel)),
            format!("O quadro tem {total_de_folhas} folha(s)."),
        );
        return super::super::planta::vista_vazia(c);
    }
    if pecas.is_empty() {
        c.aviso(
            CodigoDeAviso::MovelSemChapas,
            Some(IdQualquer::de(movel)),
            "O móvel não tem chapa: o quadro de peças sai sem linhas.",
        );
    }

    let codigo = projeto
        .ambientes()
        .obter(m.ambiente)
        .map_or(0, |a| a.codigo);
    let numero_movel = numero_do_movel_ou_a_definir(codigo, m.numero);
    let intervalo = paginas.get(usize::from(pagina)).cloned().unwrap_or(0..0);
    let da_folha: Vec<PecaDoQuadro> = pecas
        .into_iter()
        .enumerate()
        .filter(|(i, _)| intervalo.contains(i))
        .map(|(_, p)| p)
        .collect();
    let pendentes = da_folha.iter().filter(|p| p.pendente).count();
    let rotulos: Vec<String> = da_folha.iter().map(|p| p.rotulo.clone()).collect();
    let linhas: Vec<Linha> = da_folha.into_iter().map(|p| p.linha).collect();

    avisar_dado_a_definir(&mut c, movel, "peças", &numero_movel, pendentes, "peça(s)");

    let sufixo = sufixo_de_folha(pagina, total_de_folhas);
    let quadro = Quadro {
        base: movel.uuid(),
        titulo: Titulo {
            antes: format!("PEÇAS DO MÓVEL {} ", numero_movel.0),
            nome: m.nome.clone(),
            depois: format!(" (medida final, em mm){sufixo}"),
        },
        colunas: COLUNAS,
        linhas,
    };
    let cortadas = desenhar(&mut c, &quadro);

    // Material ou fita cortado: um aviso por folha, com as peças na ordem das linhas, sem repetir.
    let mut com_corte: Vec<usize> = cortadas
        .iter()
        .filter(|(_, coluna)| *coluna == COLUNA_MATERIAL || *coluna == COLUNA_FITA)
        .map(|(linha, _)| *linha)
        .collect();
    com_corte.sort_unstable();
    com_corte.dedup();
    if !com_corte.is_empty() {
        let pecas: Vec<&str> = com_corte
            .iter()
            .filter_map(|i| rotulos.get(*i).map(String::as_str))
            .collect();
        c.aviso(
            CodigoDeAviso::TextoCortado,
            Some(IdQualquer::de(movel)),
            format!(
                "Material ou fita não coube na coluna e saiu cortado nesta folha: {}.",
                pecas.join(", ")
            ),
        );
    }
    super::super::planta::vista_vazia(c)
}

/// O nome do material, e se ele não existe no projeto (sai "A DEFINIR"). O ramo `None` é defensivo: o
/// `modelo` recusa projeto com chapa de material inexistente; existe para nunca dar pânico nem inventar
/// nome.
pub(super) fn nome_do_material(projeto: &Projeto, id: Id<Material>) -> (String, bool) {
    match projeto.materiais().obter(id) {
        Some(m) => (m.nome.clone(), false),
        None => (A_DEFINIR.to_owned(), true),
    }
}

/// A fita de cada borda com fita, agrupada por material na ordem C1, C2, L1, L2 ("C1, L1, L2: Fita
/// branca"), e depois a borda de recorte com fita ("recorte: Fita branca"). Sem fita, "sem fita".
/// Devolve o texto e se algum material de fita não existe.
pub(super) fn fitas_da_peca(projeto: &Projeto, chapa: &Chapa) -> (String, bool) {
    let mut grupos: Vec<(Id<Material>, Vec<&'static str>)> = Vec::new();
    for borda in Borda::TODAS {
        if let Some(material) = chapa.fitas.obter(borda) {
            match grupos.iter_mut().find(|(m, _)| *m == material) {
                Some((_, bordas)) => bordas.push(nome_da_borda(borda)),
                None => grupos.push((material, vec![nome_da_borda(borda)])),
            }
        }
    }
    let mut pendente = false;
    let mut partes: Vec<String> = Vec::new();
    for (material, bordas) in &grupos {
        let (nome, falta) = nome_do_material(projeto, *material);
        pendente |= falta;
        partes.push(format!("{}: {nome}", bordas.join(", ")));
    }
    let mut recortes: Vec<Id<Material>> = Vec::new();
    for (_, _, fita) in chapa.arestas_de_recorte() {
        if let Some(material) = fita.filter(|m| !recortes.contains(m)) {
            recortes.push(material);
        }
    }
    for material in recortes {
        let (nome, falta) = nome_do_material(projeto, material);
        pendente |= falta;
        partes.push(format!("recorte: {nome}"));
    }
    let texto = if partes.is_empty() {
        "sem fita".to_owned()
    } else {
        partes.join("; ")
    };
    (texto, pendente)
}

pub(super) fn nome_da_borda(borda: Borda) -> &'static str {
    match borda {
        Borda::C1 => "C1",
        Borda::C2 => "C2",
        Borda::L1 => "L1",
        Borda::L2 => "L2",
    }
}

pub(super) fn texto_do_veio(veio: Veio) -> &'static str {
    match veio {
        Veio::Comprimento => "comprimento",
        Veio::Largura => "largura",
        Veio::Indiferente => "indiferente",
    }
}
