//! Pintura de faces do modelo livre com um material do projeto (etapa 2E, P7a): a face passa a citar a entrada da
//! tabela `materials` do núcleo, que leva o nome `mat-projeto:<uuid>` (ver `modelo::nome_do_material_do_projeto`).
//! Só o modelo; a tela ainda não usa isto.
//!
//! - `pintar`: muda o material das faces pedidas, pela porta `ModeloLivre::operar`. Nada a mudar: o modelo fica igual.
//! - `tirar_sem_uso`: tira da tabela da raiz as entradas do projeto que nenhuma face cita (a porta chama depois de
//!   cada operação, então nenhuma operação deixa entrada sem uso, e o desfazer a devolve).

use std::collections::{BTreeMap, BTreeSet};
use std::time::Duration;

use modelo::{
    Id, Material as MaterialDoProjeto, PREFIXO_DO_MATERIAL_DO_PROJETO, nome_do_material_do_projeto,
};
use sketchcraft::model::{Face, Material, Model};

use crate::seguro::{ErroLivre, ModeloLivre};

/// A tinta: a entrada da tabela de materiais que a face passa a citar.
#[derive(Clone, Debug, PartialEq)]
pub struct Tinta {
    nome: String,
    cor: [f32; 3],
}

impl Tinta {
    /// A tinta do material `material` do projeto, com a cor `cor_de_reserva` (cada canal de 0 a 255).
    pub fn do_projeto(material: Id<MaterialDoProjeto>, cor_de_reserva: [u8; 3]) -> Self {
        Tinta {
            nome: nome_do_material_do_projeto(material),
            cor: cor_de_reserva.map(|c| f32::from(c) / 255.0),
        }
    }
}

/// O que a pintura fez.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Pintado {
    /// Faces que mudaram de material.
    pub mudaram: usize,
    /// Faces que não mudaram porque o grupo delas está bloqueado.
    pub bloqueadas: usize,
}

/// Quais faces entram: todas as pedidas, ou só as que ainda não têm material.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Quais {
    Todas,
    SoSemMaterial,
}

/// Pinta as faces `faces` com a tinta (`None` tira a pintura). Ids repetidos contam uma vez; id que não é face é
/// ignorado. Mudando o material, saem a colocação da imagem, as coordenadas e as cores
/// por vértice (`tex`, `uv`, `uv2` e `vcol`), porque eram do material antigo.
pub fn pintar(
    m: &mut ModeloLivre,
    faces: &[u32],
    tinta: Option<&Tinta>,
    quais: Quais,
    prazo: Option<Duration>,
) -> Result<Pintado, ErroLivre> {
    let (escolhidas, mut pintado) = decidir(m.modelo(), faces, tinta, quais);
    if escolhidas.is_empty() {
        return Ok(pintado);
    }
    m.operar(prazo, |md| {
        if let Some(t) = tinta {
            match md.materials.get_mut(&t.nome) {
                Some(entrada) => {
                    if entrada.color != t.cor {
                        entrada.color = t.cor;
                    }
                }
                None => {
                    md.materials.insert(
                        t.nome.clone(),
                        Material {
                            color: t.cor,
                            opacity: 1.0,
                            ..Default::default()
                        },
                    );
                }
            }
        }
        for id in &escolhidas {
            let face = md
                .faces
                .get_mut(id)
                .ok_or_else(|| anyhow::anyhow!("a face {id} sumiu antes de pintar"))?;
            face.material = tinta.map(|t| t.nome.clone());
            // imagem, coordenadas e cor por vértice eram do material antigo: saem com ele (como em `copiar_com`)
            face.tex = None;
            face.uv = None;
            face.uv2 = None;
            face.vcol = None;
        }
        Ok(())
    })?;
    pintado.mudaram = escolhidas.len();
    Ok(pintado)
}

/// Decide, só lendo o modelo, quais faces mudam e quantas o bloqueio segurou. O bloqueio é consultado uma vez por grupo.
fn decidir(md: &Model, faces: &[u32], tinta: Option<&Tinta>, quais: Quais) -> (Vec<u32>, Pintado) {
    let mut pintado = Pintado::default();
    let mut escolhidas = Vec::new();
    let mut vistas = BTreeSet::new();
    let mut bloqueio: BTreeMap<Option<u32>, bool> = BTreeMap::new();
    for &id in faces {
        if !vistas.insert(id) {
            continue;
        }
        let Some(face) = md.faces.get(&id) else {
            continue;
        };
        let bloqueado = *bloqueio
            .entry(face.group)
            .or_insert_with(|| md.locked_by(face.group).is_some());
        if bloqueado {
            pintado.bloqueadas += 1;
            continue;
        }
        if quais == Quais::SoSemMaterial && face.material.is_some() {
            continue;
        }
        if muda(face, tinta) {
            escolhidas.push(id);
        }
    }
    (escolhidas, pintado)
}

/// A face muda se o material dela não é o pedido (com `None`, se tem algum).
fn muda(face: &Face, tinta: Option<&Tinta>) -> bool {
    match tinta {
        None => face.material.is_some(),
        Some(t) => face.material.as_deref() != Some(t.nome.as_str()),
    }
}

/// Tira da tabela `materials` da raiz as entradas do projeto (com o prefixo) que nenhuma face cita: as faces da raiz e
/// as das definições, em qualquer profundidade. Entrada sem o prefixo nunca sai.
pub(crate) fn tirar_sem_uso(m: &mut Model) {
    if !m
        .materials
        .keys()
        .any(|nome| nome.starts_with(PREFIXO_DO_MATERIAL_DO_PROJETO))
    {
        return;
    }
    // String e não &str: a tabela é alterada logo depois, e a conta não pode segurar o empréstimo dela.
    // As `cages` (subdivisão) não entram na conta: o programa não as usa.
    let mut citados = BTreeSet::new();
    recolher_citados(m, &mut citados);
    m.materials.retain(|nome, _| {
        !nome.starts_with(PREFIXO_DO_MATERIAL_DO_PROJETO) || citados.contains(nome)
    });
}

/// Põe em `citados` o material de cada face do modelo e, recursivamente, o das definições. Só o do projeto
/// (com o prefixo) interessa à faxina, e cada nome entra uma vez.
fn recolher_citados(md: &Model, citados: &mut BTreeSet<String>) {
    for face in md.faces.values() {
        if let Some(nome) = &face.material
            && nome.starts_with(PREFIXO_DO_MATERIAL_DO_PROJETO)
            && !citados.contains(nome)
        {
            citados.insert(nome.clone());
        }
    }
    for definicao in md.definitions.values() {
        recolher_citados(&definicao.model, citados);
    }
}
