//! Legenda da planta do caderno: uma linha por item, à direita das paredes do nível. A planta
//! (`planta.rs`) a chama no fim do desenho.
//!
//! Pontos e demolir e construir levam a legenda simples: uma linha por item, com um trecho na camada
//! do item. Luz, força, dados e TV e hidráulica levam a legenda de instalações (E2b): o símbolo de
//! cada tipo com a quantidade, os eletrodutos desenhados e a frase fixa.

use std::collections::HashSet;

use modelo::{ConteudoDaPlanta, Id, Nivel, Projeto, TipoDePonto, Uuid};

use super::construtor::{Construtor, TRACEJADO, camadas};
use super::planta::{nivel_de_planta_da_parede, pontos_do_nivel};
use super::pontos::desenhar_forma_do_ponto;
use super::rotulos::ALTURA_MINIMA_ETIQUETA_PAPEL_MM;

/// Frase fixa das folhas de luz, força, dados e TV (E2b): a planta é orientativa.
pub const FRASE_DA_PLANTA_DE_INSTALACOES: &str =
    "Planta orientativa de pontos. Não substitui o projeto elétrico.";

/// Passo entre as linhas da legenda de instalações, em mm de papel.
const PASSO_DA_LEGENDA_DE_INSTALACOES_MM: f64 = 8.0;

/// Semente dos Ids da legenda: deixa a base dela longe da base de qualquer ponto (que é o uuid do
/// próprio ponto), para que clicar na legenda não selecione um ponto.
const SEMENTE_DA_LEGENDA: u128 = 0x4c45_4745_4e44_415f_0000_0000_0000_0000;

/// Desenha a legenda da planta do caderno (D7, itens 4 e 5), conforme o conteúdo.
pub(super) fn desenhar_legenda_da_planta(
    c: &mut Construtor<'_>,
    projeto: &Projeto,
    nivel: Option<Id<Nivel>>,
    conteudo: ConteudoDaPlanta,
) {
    let itens: Vec<(&str, String)> = match conteudo {
        ConteudoDaPlanta::SemMoveis => return,
        ConteudoDaPlanta::DemolirEConstruir => vec![
            (camadas::PAREDE, "Existente".to_owned()),
            (camadas::PAREDE_DEMOLIR, "Demolir".to_owned()),
            (camadas::PAREDE_CONSTRUIR, "Construir".to_owned()),
        ],
        ConteudoDaPlanta::Pontos => {
            let dados_em_folha = projeto.meta().dados_e_tv_em_folha_propria;
            let mut tipos: Vec<(&str, &str)> = pontos_do_nivel(projeto, nivel)
                .iter()
                .filter(|pt| conteudo.mostra_ponto(pt.tipo, dados_em_folha))
                .map(|pt| (pt.tipo.sigla(), pt.tipo.nome()))
                .collect();
            // Ordem fixa (a da sigla): a tabela de pontos não tem ordem estável entre execuções.
            tipos.sort_unstable();
            tipos.dedup();
            tipos
                .into_iter()
                .map(|(sigla, nome)| (camadas::PONTOS, format!("{sigla} - {nome}")))
                .collect()
        }
        _ => return desenhar_legenda_de_instalacoes(c, projeto, nivel, conteudo),
    };
    if itens.is_empty() {
        return;
    }
    let esc = c.p.escala_valida();
    let altura = ALTURA_MINIMA_ETIQUETA_PAPEL_MM * esc;
    let passo = altura * 2.0;
    let comprimento = altura * 6.0;
    let (x_max, y_max) = canto_da_legenda(projeto, nivel);
    let x0 = x_max + 30.0 * esc;
    let base = nivel.map_or_else(Uuid::nil, |n| n.uuid());
    for (k, (camada, texto)) in itens.iter().enumerate() {
        let y = y_max - (k as f64) * passo;
        let amostra = c.id(base, "legenda.amostra", k as u32);
        c.linha(amostra, camada, (x0, y), (x0 + comprimento, y));
        let rotulo = c.id(base, "legenda.texto", k as u32);
        c.texto(
            rotulo,
            (x0 + comprimento + altura, y),
            altura,
            texto,
            0.0,
            (0, 2),
        );
    }
}

/// A legenda de instalações (E2b): um item por tipo que aparece, na ordem do enum, com o símbolo de
/// verdade e a quantidade de pontos do nível. Depois um trecho por percurso de eletroduto que a planta
/// desenhou, e a frase fixa (só em luz, força e dados e TV). Sem ponto, não sai nada.
fn desenhar_legenda_de_instalacoes(
    c: &mut Construtor<'_>,
    projeto: &Projeto,
    nivel: Option<Id<Nivel>>,
    conteudo: ConteudoDaPlanta,
) {
    let dados_em_folha = projeto.meta().dados_e_tv_em_folha_propria;
    // Só os pontos que a planta desenhou (cada um tem entidade com a origem nele): o de parede de outro
    // ambiente, ou de parede sem corpo, não entra na legenda.
    let desenhados: HashSet<Uuid> = c.origens.values().copied().collect();
    let mut tipos: Vec<TipoDePonto> = projeto
        .pontos()
        .iter()
        .filter(|(id, pt)| {
            desenhados.contains(&id.uuid()) && conteudo.mostra_ponto(pt.tipo, dados_em_folha)
        })
        .map(|(_, pt)| pt.tipo)
        .collect();
    if tipos.is_empty() {
        return;
    }
    tipos.sort_unstable();
    let mut grupos: Vec<(TipoDePonto, usize)> = Vec::new();
    for tipo in tipos {
        match grupos.last_mut() {
            Some((ultimo, n)) if *ultimo == tipo => *n += 1,
            _ => grupos.push((tipo, 1)),
        }
    }
    // Só o eletroduto que a planta desenhou (E2a) entra na legenda, pelo traço dele.
    let tem_teto = c
        .doc
        .modelo
        .iter()
        .any(|e| e.comuns.camada == camadas::ELETRODUTO && e.comuns.tipo_linha != TRACEJADO);
    let tem_piso = c
        .doc
        .modelo
        .iter()
        .any(|e| e.comuns.camada == camadas::ELETRODUTO && e.comuns.tipo_linha == TRACEJADO);
    let esc = c.p.escala_valida();
    let altura = ALTURA_MINIMA_ETIQUETA_PAPEL_MM * esc;
    let passo = PASSO_DA_LEGENDA_DE_INSTALACOES_MM * esc;
    let (x_max, y_max) = canto_da_legenda(projeto, nivel);
    let x0 = x_max + 30.0 * esc;
    let linha_y = |k: usize| y_max - (k as f64) * passo;
    for (k, (tipo, quantidade)) in grupos.iter().enumerate() {
        let y = linha_y(k);
        let base = base_da_legenda(nivel, (*tipo as u128) + 1);
        // Nos de centro (luz de teto e ralo), o símbolo fica centrado na linha; nos outros, sobe um pouco.
        let centro = if matches!(*tipo, TipoDePonto::LuzDeTeto | TipoDePonto::Ralo) {
            (x0 + 8.0 * esc, y)
        } else {
            (x0 + 8.0 * esc, y - 2.0 * esc)
        };
        desenhar_forma_do_ponto(c, base, *tipo, centro, (0.0, 1.0));
        let texto = format!("{} - {} ({quantidade})", tipo.sigla(), tipo.nome());
        let id = c.id(base, "legenda.texto", 0);
        c.texto(id, (x0 + 18.0 * esc, y), altura, &texto, 0.0, (0, 2));
    }
    let mut k = grupos.len();
    let eletrodutos = [
        (tem_teto, 100, false, "Eletroduto no teto ou na parede"),
        (tem_piso, 101, true, "Eletroduto no piso"),
    ];
    for (presente, marca, tracejado, texto) in eletrodutos {
        if !presente {
            continue;
        }
        let y = linha_y(k);
        k += 1;
        let base = base_da_legenda(nivel, marca);
        let id = c.id(base, "legenda.eletroduto", 0);
        if c.linha(id, camadas::ELETRODUTO, (x0, y), (x0 + 15.0 * esc, y)) && tracejado {
            c.tracejar(id);
        }
        let id = c.id(base, "legenda.eletroduto.texto", 0);
        c.texto(id, (x0 + 18.0 * esc, y), altura, texto, 0.0, (0, 2));
    }
    if matches!(
        conteudo,
        ConteudoDaPlanta::Luz | ConteudoDaPlanta::Forca | ConteudoDaPlanta::DadosETv
    ) {
        // A frase em duas linhas, uma por período, no mesmo passo.
        let base = base_da_legenda(nivel, 102);
        for (i, parte) in FRASE_DA_PLANTA_DE_INSTALACOES
            .split_inclusive('.')
            .map(str::trim)
            .filter(|parte| !parte.is_empty())
            .enumerate()
        {
            let y = linha_y(k + i);
            let id = c.id(base, "legenda.frase", i as u32);
            c.texto(id, (x0, y), altura, parte, 0.0, (0, 2));
        }
    }
}

/// A base dos Ids de um item da legenda de instalações: o nível, uma marca do item e a semente da
/// legenda. Assim o Id não é o de um ponto nem o de outro item, e sai igual em duas gerações.
fn base_da_legenda(nivel: Option<Id<Nivel>>, marca: u128) -> Uuid {
    let do_nivel = nivel.map_or(0, |n| n.uuid().as_u128());
    Uuid::from_u128(SEMENTE_DA_LEGENDA ^ do_nivel ^ (marca << 96))
}

/// O canto de cima e à direita das paredes do nível, em mm; `(0, 0)` quando o nível não tem parede.
fn canto_da_legenda(projeto: &Projeto, nivel: Option<Id<Nivel>>) -> (f64, f64) {
    let mut x_max = f64::NEG_INFINITY;
    let mut y_max = f64::NEG_INFINITY;
    for (_, p) in projeto.paredes().iter() {
        if nivel_de_planta_da_parede(projeto, p) != nivel {
            continue;
        }
        for q in [p.inicio, p.fim] {
            x_max = x_max.max(q.x);
            y_max = y_max.max(q.y);
        }
    }
    if !x_max.is_finite() || !y_max.is_finite() {
        (0.0, 0.0)
    } else {
        (x_max, y_max)
    }
}
