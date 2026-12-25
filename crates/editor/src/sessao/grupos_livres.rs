//! Agrupar, desagrupar e escolher o grupo todo na sessão do modelo livre (etapa 2E, PR 6b). Os botões e as teclas são
//! do 6c. As contas (de que P é cada alvo, o que P tem dentro) são puras, sobre `AlvosLivres`; a gravação passa por
//! `gravar_acao_livre`, como o apagar, e cada operação que muda vira um passo de histórico.
//!
//! - **Tudo do grupo (P)**: as faces, instâncias e linhas soltas de P que estão nos alvos visíveis. Linha macia não se
//!   escolhe, então não entra.
//! - **Recusa**: o que não muda nada avisa e não cria passo.

use std::collections::{BTreeMap, BTreeSet};

use modelo_livre::agrupar::{agrupar, desagrupar};
use modelo_livre::{AlvoRef, AlvosLivres};

use super::Sessao;
use super::desenho_livre::PRAZO_DA_ACAO;

/// O grupo do usuário de cima (P) de cada alvo escolhido. Alvo sem grupo do usuário não entra.
pub(crate) fn grupos_da_escolha(
    alvos: &AlvosLivres,
    escolhidos: &BTreeSet<AlvoRef>,
) -> BTreeSet<u32> {
    escolhidos
        .iter()
        .filter_map(|a| alvos.grupo_de_cima(*a))
        .collect()
}

/// Tudo o que cada P de `ps` tem nos alvos visíveis, numa passada só pelos alvos. P sem nada visível fica com conjunto
/// vazio. Se `ps` é vazio, não percorre nada.
pub(crate) fn tudo_dos_grupos(
    alvos: &AlvosLivres,
    ps: &BTreeSet<u32>,
) -> BTreeMap<u32, BTreeSet<AlvoRef>> {
    let mut mapa: BTreeMap<u32, BTreeSet<AlvoRef>> =
        ps.iter().map(|p| (*p, BTreeSet::new())).collect();
    if ps.is_empty() {
        return mapa;
    }
    for f in &alvos.faces {
        guardar(&mut mapa, alvos, f.grupo, AlvoRef::Face(f.id));
    }
    for i in &alvos.instancias {
        guardar(&mut mapa, alvos, i.grupo, AlvoRef::Instancia(i.id));
    }
    // Só as linhas soltas que se escolhem (a macia não).
    for id in &alvos.soltas {
        if let Some(a) = alvos.aresta(*id).filter(|a| !a.soft) {
            guardar(&mut mapa, alvos, a.grupo, AlvoRef::Aresta(a.id));
        }
    }
    mapa
}

/// Põe `alvo` no conjunto do P de `grupo`, se esse P está no mapa.
fn guardar(
    mapa: &mut BTreeMap<u32, BTreeSet<AlvoRef>>,
    alvos: &AlvosLivres,
    grupo: Option<u32>,
    alvo: AlvoRef,
) {
    if let Some(conjunto) = alvos.grupos.de_cima(grupo).and_then(|p| mapa.get_mut(&p)) {
        conjunto.insert(alvo);
    }
}

/// Tudo o que P tem nos alvos visíveis (ver `tudo_dos_grupos`).
pub(crate) fn tudo_do_grupo(alvos: &AlvosLivres, p: u32) -> BTreeSet<AlvoRef> {
    tudo_dos_grupos(alvos, &BTreeSet::from([p]))
        .remove(&p)
        .unwrap_or_default()
}

/// Os P da escolha que estão inteiros nela: tudo o que P tem está escolhido. Vazio se a escolha não toca P.
pub(crate) fn inteiros_na_escolha(alvos: &AlvosLivres, escolhidos: &BTreeSet<AlvoRef>) -> Vec<u32> {
    let tocados = grupos_da_escolha(alvos, escolhidos);
    if tocados.is_empty() {
        return Vec::new();
    }
    tudo_dos_grupos(alvos, &tocados)
        .into_iter()
        .filter(|(_, tudo)| !tudo.is_empty() && tudo.is_subset(escolhidos))
        .map(|(p, _)| p)
        .collect()
}

/// A frase do Agrupar: o que virou peça inteira e as linhas que foram junto.
fn frase_do_agrupar(pecas: usize, linhas: usize) -> String {
    let base = if pecas == 1 {
        "Grupo criado com 1 peça inteira".to_owned()
    } else {
        format!("Grupo criado com {pecas} peças inteiras")
    };
    match linhas {
        0 => format!("{base}."),
        1 => format!("{base}, com 1 linha ligada."),
        n => format!("{base}, com {n} linhas ligadas."),
    }
}

/// A frase do Desagrupar: quantos grupos saíram e quantas peças continuam grupo porque encostam em outra.
fn frase_do_desagrupar(grupos: usize, separadas: usize) -> String {
    let base = if grupos == 1 {
        "Grupo desfeito.".to_owned()
    } else {
        format!("{grupos} grupos desfeitos.")
    };
    match separadas {
        0 => base,
        1 => {
            format!("{base} 1 peça encosta em outra e continua separada. Para unir, use o Juntar.")
        }
        n => format!(
            "{base} {n} peças encostam em outras e continuam separadas. Para unir, use o Juntar."
        ),
    }
}

impl Sessao {
    /// Agrupa o que está escolhido num grupo do usuário novo, num passo ("Agrupar"). Depois, a escolha é o grupo
    /// inteiro. Escolha vazia avisa. Com uma operação em andamento, não faz nada.
    pub fn agrupar_escolhidos_livres(&mut self) {
        if self.operacao_em_andamento() {
            return;
        }
        let Some(objeto) = self.editando_livre() else {
            return;
        };
        let escolhidos = self.escolhidos_livres();
        if escolhidos.is_empty() {
            self.mensagem = "Escolha uma peça para agrupar.".to_owned();
            self.guardar_aviso_do_comando();
            return;
        }
        let resultado = self.gravar_acao_livre(objeto, "Agrupar", |m| {
            agrupar(m, &escolhidos, Some(PRAZO_DA_ACAO)).map(|a| (a, true))
        });
        match resultado {
            Err(erro) => {
                self.mensagem = erro.to_string();
                self.guardar_aviso_do_comando();
            }
            Ok(None) => {}
            Ok(Some(feito)) => {
                let juntos = self
                    .malhas_livres
                    .get(&objeto)
                    .map(|m| tudo_do_grupo(&m.alvos, feito.grupo))
                    .unwrap_or_default();
                if let Some(e) = self.edicao_livre.as_mut() {
                    e.escolhidos = juntos;
                }
                self.mensagem = frase_do_agrupar(feito.pecas, feito.linhas);
                self.guardar_aviso_do_comando();
            }
        }
    }

    /// Desfaz os grupos do usuário da escolha, num passo ("Desagrupar"). A escolha fica vazia. Sem grupo na escolha,
    /// avisa. Com uma operação em andamento, não faz nada.
    pub fn desagrupar_escolhidos_livres(&mut self) {
        if self.operacao_em_andamento() {
            return;
        }
        let Some(objeto) = self.editando_livre() else {
            return;
        };
        let Some(escolhidos) = self.edicao_livre.as_ref().map(|e| e.escolhidos.clone()) else {
            return;
        };
        let grupos: Vec<u32> = match self.malhas_livres.get(&objeto) {
            Some(m) => grupos_da_escolha(&m.alvos, &escolhidos)
                .into_iter()
                .collect(),
            None => return,
        };
        if grupos.is_empty() {
            self.mensagem = "Escolha um grupo para desagrupar.".to_owned();
            self.guardar_aviso_do_comando();
            return;
        }
        let resultado = self.gravar_acao_livre(objeto, "Desagrupar", |m| {
            desagrupar(m, &grupos, Some(PRAZO_DA_ACAO)).map(|d| (d, true))
        });
        match resultado {
            Err(erro) => {
                self.mensagem = erro.to_string();
                self.guardar_aviso_do_comando();
            }
            Ok(None) => {}
            Ok(Some(feito)) => {
                if let Some(e) = self.edicao_livre.as_mut() {
                    e.escolhidos.clear();
                }
                self.mensagem = frase_do_desagrupar(feito.grupos, feito.separadas);
                self.guardar_aviso_do_comando();
            }
        }
    }

    /// Soma à escolha tudo o que há nos grupos do usuário que ela toca. Não cria passo. Sem grupo, não faz nada.
    pub fn escolher_o_grupo_todo(&mut self) {
        if self.operacao_em_andamento() {
            return;
        }
        let Some(objeto) = self.editando_livre() else {
            return;
        };
        let Some(escolhidos) = self.edicao_livre.as_ref().map(|e| e.escolhidos.clone()) else {
            return;
        };
        let Some(malha) = self.malhas_livres.get(&objeto) else {
            return;
        };
        let grupos = grupos_da_escolha(&malha.alvos, &escolhidos);
        let juntos: BTreeSet<AlvoRef> = tudo_dos_grupos(&malha.alvos, &grupos)
            .into_values()
            .flatten()
            .collect();
        if let Some(e) = self.edicao_livre.as_mut() {
            e.escolhidos.extend(juntos);
        }
    }

    /// Há uma operação no meio. É a mesma lista que o Juntar espera (`pode_juntar_livres`), num lugar só: pegada do
    /// Mover, do Girar, da Escala, do Puxar ou do Contorno, primeiro ponto de desenho ou de medida, borracha arrastando.
    /// Agrupar, desagrupar e escolher o grupo não mexem nela: fazem nada.
    fn operacao_em_andamento(&self) -> bool {
        self.edicao_livre.is_some() && !self.pode_juntar_livres()
    }
}
