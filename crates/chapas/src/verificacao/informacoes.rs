//! Informações: revisão antiga em relação ao catálogo (CH018) e móvel gerado por versão
//! anterior do motor (CH019).
//!
//! # Leituras escolhidas
//!
//! - **CH018** precisa do [`RevisoesDoCatalogo`](super::RevisoesDoCatalogo) no contexto; sem
//!   ele não avalia. O item está antigo quando o catálogo tem revisão **maior** que a gravada
//!   no projeto; item que o catálogo não conhece não é achado.
//! - Por móvel: um achado com os materiais e as ferragens **que o móvel usa** (chapas, fitas,
//!   receita, ajustes, ferragens aplicadas) e que estão antigos. Itens do projeto que nenhum
//!   móvel usa saem num achado do projeto (sem móvel), só em `verificar_com`.
//! - **CH019**: `receita.motor != versao_motor`, menor (móvel de versão anterior) ou maior
//!   (arquivo gravado por um programa mais novo, com mensagem própria). Móvel livre não tem
//!   versão de motor. Nada é recalculado: a mensagem só informa.

use std::collections::BTreeSet;

use modelo::{Id, ItemFerragem, Material, RefObjeto};

use super::achado::Codigo;
use super::saida::{Ocorrencias, Saida};
use super::uso::{itens_usados, materiais_usados};
use super::vista::{Conferencia, Vista};

pub(super) fn conferir(conf: &Conferencia<'_>, vista: &Vista<'_>, saida: &mut Saida<'_>) {
    motor_antigo(conf, vista, saida);
    revisoes_do_movel(conf, vista, saida);
}

fn motor_antigo(conf: &Conferencia<'_>, vista: &Vista<'_>, saida: &mut Saida<'_>) {
    let Some(receita) = vista.receita else {
        return;
    };
    let (texto, acao) = match receita.motor.cmp(&conf.versao_motor) {
        std::cmp::Ordering::Equal => return,
        std::cmp::Ordering::Less => (
            format!(
                "O móvel «{}» foi gerado pela versão {} do motor e a versão atual é a {}. Nada \
                 foi recalculado",
                vista.movel.nome, receita.motor, conf.versao_motor
            ),
            "Veja a diferença e decida se quer gerar o móvel de novo com o motor atual.",
        ),
        std::cmp::Ordering::Greater => (
            format!(
                "O móvel «{}» foi gerado pela versão {} do motor, mais nova que a deste programa \
                 (versão {}): o arquivo foi gravado por um programa mais novo. Nada foi \
                 recalculado",
                vista.movel.nome, receita.motor, conf.versao_motor
            ),
            "Abra o projeto no programa mais novo; recalcular aqui geraria o móvel com o motor \
             antigo.",
        ),
    };
    let mut ocorrencias = Ocorrencias::default();
    ocorrencias.adicionar(vec![RefObjeto::Movel(vista.id)], texto);
    ocorrencias.emitir(saida, Codigo::MovelDeMotorAntigo, vista.id, acao);
}

fn material_antigo(conf: &Conferencia<'_>, id: Id<Material>) -> Option<String> {
    let catalogo = conf.catalogo?;
    let m = conf.projeto.materiais().obter(id)?;
    let atual = catalogo.revisao_do_material(&m.codigo)?;
    (atual > m.revisao).then(|| {
        format!(
            "o material «{}» ({}) está na revisão {} no projeto e o catálogo tem a {atual}",
            m.nome, m.codigo, m.revisao
        )
    })
}

fn ferragem_antiga(conf: &Conferencia<'_>, id: Id<ItemFerragem>) -> Option<String> {
    let catalogo = conf.catalogo?;
    let i = conf.projeto.itens_ferragem().obter(id)?;
    let atual = catalogo.revisao_da_ferragem(&i.codigo)?;
    (atual > i.revisao).then(|| {
        format!(
            "a ferragem «{}» ({}) está na revisão {} no projeto e o catálogo tem a {atual}",
            i.nome, i.codigo, i.revisao
        )
    })
}

fn revisoes_do_movel(conf: &Conferencia<'_>, vista: &Vista<'_>, saida: &mut Saida<'_>) {
    if conf.catalogo.is_none() {
        return;
    }
    let mut ocorrencias = Ocorrencias::default();
    let objetos = vec![RefObjeto::Movel(vista.id)];
    for id in materiais_usados(conf.projeto, vista.id, vista.movel) {
        if let Some(texto) = material_antigo(conf, id) {
            ocorrencias.adicionar(objetos.clone(), format!("Neste móvel, {texto}"));
        }
    }
    for id in itens_usados(conf.projeto, vista.id, vista.movel) {
        if let Some(texto) = ferragem_antiga(conf, id) {
            ocorrencias.adicionar(objetos.clone(), format!("Neste móvel, {texto}"));
        }
    }
    ocorrencias.emitir(
        saida,
        Codigo::RevisaoAntigaNoCatalogo,
        vista.id,
        "Atualize o item do projeto a partir do catálogo se quiser as medidas novas; nada muda sozinho.",
    );
}

/// Materiais e ferragens do projeto que nenhum móvel usa e estão com revisão antiga.
pub(super) fn conferir_projeto(conf: &Conferencia<'_>, saida: &mut Saida<'_>) {
    if conf.catalogo.is_none() {
        return;
    }
    let mut materiais: BTreeSet<Id<Material>> = BTreeSet::new();
    let mut itens: BTreeSet<Id<ItemFerragem>> = BTreeSet::new();
    for (id, movel) in conf.projeto.moveis().iter() {
        materiais.extend(materiais_usados(conf.projeto, id, movel));
        itens.extend(itens_usados(conf.projeto, id, movel));
    }
    let mut textos: Vec<String> = Vec::new();
    for id in conf.projeto.materiais().ids() {
        if !materiais.contains(&id)
            && let Some(texto) = material_antigo(conf, id)
        {
            textos.push(texto);
        }
    }
    for id in conf.projeto.itens_ferragem().ids() {
        if !itens.contains(&id)
            && let Some(texto) = ferragem_antiga(conf, id)
        {
            textos.push(texto);
        }
    }
    if textos.is_empty() {
        return;
    }
    let mensagem = format!(
        "No projeto, {} (nenhum móvel usa). Atualize o item a partir do catálogo se for usá-lo.",
        textos.join("; ")
    );
    saida.emitir(Codigo::RevisaoAntigaNoCatalogo, None, Vec::new(), mensagem);
}
