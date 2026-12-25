//! Conteúdo de marcenaria: quadro de ferragens (D8, M4a). Uma linha por (item, comprimento nominal)
//! das ferragens aplicadas neste móvel; a quantidade conta as peças aplicadas (não o kit de compra,
//! que é da lista de compras). Item que não está no catálogo do projeto sai como "A DEFINIR".

use std::collections::BTreeMap;

use modelo::{Id, IdQualquer, ItemFerragem, Medida, Movel, Projeto, nome_da_ferragem};

use super::super::CodigoDeAviso;
use super::super::Vista;
use super::super::construtor::Construtor;
use super::tabela::{
    Coluna, Linha, Quadro, Titulo, avisar_dado_a_definir, desenhar, folhas, paginar,
    sufixo_de_folha,
};
use super::{A_DEFINIR, numero_do_movel_ou_a_definir};

/// As colunas do quadro de ferragens, em mm de papel (soma 320).
const COLUNAS: &[Coluna] = &[
    Coluna {
        titulo: "Código",
        largura: 60.0,
        cortavel: true,
        quebravel: false,
    },
    Coluna {
        titulo: "Ferragem",
        largura: 160.0,
        cortavel: true,
        quebravel: false,
    },
    Coluna {
        titulo: "Tipo",
        largura: 60.0,
        cortavel: true,
        quebravel: false,
    },
    Coluna {
        titulo: "Quantidade",
        largura: 40.0,
        cortavel: false,
        quebravel: false,
    },
];

/// O texto da única linha de um móvel sem ferragem.
const SEM_FERRAGEM: &str = "Sem ferragem aplicada.";

/// Uma linha do quadro: as ferragens aplicadas de um mesmo item e comprimento neste móvel.
struct Agregada {
    item: Id<ItemFerragem>,
    comprimento: Option<Medida>,
    quantidade: u32,
    nome: String,
    codigo: String,
    tipo: String,
    pendente: bool,
}

/// As ferragens do móvel agrupadas por item e comprimento, em ordem de nome, comprimento, código e
/// `Id`. Uma passada só pelas ferragens do móvel.
fn agregadas(projeto: &Projeto, movel: Id<Movel>) -> Vec<Agregada> {
    let mut contagem: BTreeMap<(Id<ItemFerragem>, Option<Medida>), u32> = BTreeMap::new();
    for (_, ferragem) in projeto.ferragens_do_movel(movel) {
        *contagem
            .entry((ferragem.item, ferragem.comprimento_nominal))
            .or_default() += 1;
    }
    let mut saida: Vec<Agregada> = contagem
        .into_iter()
        .map(
            |((item, comprimento), quantidade)| match projeto.itens_ferragem().obter(item) {
                Some(i) => Agregada {
                    item,
                    comprimento,
                    quantidade,
                    nome: nome_da_ferragem(i, comprimento),
                    codigo: i.codigo.clone(),
                    tipo: i.tipo.clone(),
                    pendente: false,
                },
                // Ramo defensivo: o `modelo` recusa projeto com ferragem de item inexistente; existe
                // para nunca dar pânico nem inventar nome.
                None => Agregada {
                    item,
                    comprimento,
                    quantidade,
                    nome: A_DEFINIR.to_owned(),
                    codigo: A_DEFINIR.to_owned(),
                    tipo: A_DEFINIR.to_owned(),
                    pendente: true,
                },
            },
        )
        .collect();
    saida.sort_by(|a, b| {
        (&a.nome, a.comprimento, &a.codigo, a.item).cmp(&(
            &b.nome,
            b.comprimento,
            &b.codigo,
            b.item,
        ))
    });
    saida
}

/// O `papel` da linha de uma ferragem: o item e o comprimento, não a posição na folha. Assim, uma
/// ferragem nova não muda o `Id` das que estão abaixo dela.
fn papel_da_ferragem(a: &Agregada) -> String {
    let comprimento = a
        .comprimento
        .map_or_else(|| "-".to_owned(), |m| m.um().to_string());
    format!("quadro-ferragem:{}:{comprimento}", a.item.uuid())
}

/// Quantas folhas tem o quadro de ferragens do móvel (uma, mesmo sem ferragem).
pub fn paginas_do_quadro_de_ferragens(projeto: &Projeto, movel: Id<Movel>) -> u16 {
    // Cada linha de ferragem ocupa uma unidade: a mesma paginação de 28 linhas de sempre.
    folhas(&vec![1; agregadas(projeto, movel).len()])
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
    let todas = agregadas(projeto, movel);
    let total_de_folhas = folhas(&vec![1; todas.len()]);
    if pagina >= total_de_folhas {
        c.aviso(
            CodigoDeAviso::VistaInvalida,
            Some(IdQualquer::de(movel)),
            format!("O quadro tem {total_de_folhas} folha(s)."),
        );
        return super::super::planta::vista_vazia(c);
    }
    let codigo = projeto
        .ambientes()
        .obter(m.ambiente)
        .map_or(0, |a| a.codigo);
    let numero_movel = numero_do_movel_ou_a_definir(codigo, m.numero);
    let (linhas, pendentes) = if todas.is_empty() {
        let linha = Linha {
            base: movel.uuid(),
            papel: "quadro-sem-ferragem".to_owned(),
            celulas: vec![
                SEM_FERRAGEM.to_owned(),
                String::new(),
                String::new(),
                String::new(),
            ],
        };
        (vec![linha], 0)
    } else {
        let intervalo = paginar(&vec![1; todas.len()])
            .get(usize::from(pagina))
            .cloned()
            .unwrap_or(0..0);
        let fatia = todas.get(intervalo).unwrap_or(&[]);
        let pendentes = fatia.iter().filter(|a| a.pendente).count();
        let linhas = fatia
            .iter()
            .map(|a| Linha {
                base: movel.uuid(),
                papel: papel_da_ferragem(a),
                celulas: vec![
                    a.codigo.clone(),
                    a.nome.clone(),
                    a.tipo.clone(),
                    a.quantidade.to_string(),
                ],
            })
            .collect();
        (linhas, pendentes)
    };
    avisar_dado_a_definir(
        &mut c,
        movel,
        "ferragens",
        &numero_movel,
        pendentes,
        "ferragem(ns)",
    );

    let sufixo = sufixo_de_folha(pagina, total_de_folhas);
    let quadro = Quadro {
        base: movel.uuid(),
        titulo: Titulo {
            antes: format!("FERRAGENS DO MÓVEL {} ", numero_movel.0),
            nome: m.nome.clone(),
            depois: format!(" (peças aplicadas neste móvel){sufixo}"),
        },
        colunas: COLUNAS,
        linhas,
    };
    // O corte de texto da ferragem não avisa: só o quadro de peças lista o corte de material e fita.
    let _ = desenhar(&mut c, &quadro);
    super::super::planta::vista_vazia(c)
}
