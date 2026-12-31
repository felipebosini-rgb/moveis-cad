//! A aparência do acervo nas peças e nos revestimentos (PR 3): troca a aparência do material do
//! projeto que as peças selecionadas usam, e põe material do acervo no piso e no forro de um cômodo.
//!
//! O acervo só muda a **aparência** (ver [`crate::materiais_do_acervo`]): medida, código, preço, fita
//! e fabricação não mudam. Cada pedido é **um passo de desfazer** (uma transação): os recursos de
//! imagem novos entram na mesma transação, e os recursos de imagem que a troca soltou (nenhum material
//! nem malha os cita mais) saem nela também; desfazer os recoloca com os mesmos ids. O material continua
//! com o mesmo id, código e revisão; a cópia do catálogo continua sendo reaproveitada depois disso
//! (ver `mesma_copia_do_catalogo`).

use std::collections::BTreeSet;

use acervo::Acervos;
use modelo::{
    BancadaVisual, Comodo, FaceParede, Forro, Id, Material, Movel, Objeto, Parede, Piso, Recurso,
    Tabela, Tx,
};

use super::Sessao;
use crate::materiais_do_acervo::{
    self, ImagensDoItem, ImagensPendentes, aplicar_imagens, copia_existente, ler_imagens,
};
use crate::movel::ErroEdicao;
use crate::selecao::{Contexto, Item};

/// Um material que as peças selecionadas usam: o nome e quantas peças do projeto o usam (a troca de
/// aparência vale para todas elas, não só para as selecionadas).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MaterialDaSelecao {
    pub material: Id<Material>,
    pub nome: String,
    pub pecas: usize,
}

/// O que um pedido de aparência do acervo mudou.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct AplicacaoDoAcervo {
    /// Quantos materiais do projeto trocaram de aparência.
    pub materiais: usize,
    /// Quantas peças do projeto usam esses materiais.
    pub pecas: usize,
}

/// Indica se um material do acervo pode ser aplicado no piso e/ou no forro de um cômodo.
///
/// Regras de elegibilidade por categoria:
/// - **Piso**: `piso`, `pedra` e `madeira`.
/// - **Forro**: `parede` e `pedra`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ElegibilidadeRevestimento {
    pub piso: bool,
    pub forro: bool,
}

impl ElegibilidadeRevestimento {
    /// Elegibilidade a partir da categoria do item no acervo.
    pub fn da_categoria(categoria: acervo::Categoria) -> Self {
        Self {
            piso: categoria.serve_para_piso(),
            forro: categoria.serve_para_forro(),
        }
    }

    /// Elegibilidade a partir de um item do acervo.
    pub fn do_item(item: &acervo::Item) -> Self {
        Self::da_categoria(item.categoria)
    }

    /// Verdadeiro se o material serve para pelo menos um revestimento (piso ou forro).
    pub fn algum(self) -> bool {
        self.piso || self.forro
    }
}

/// Um cômodo do projeto disponível para receber material do acervo no piso e/ou no forro.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ComodoParaRevestimento {
    pub comodo: Id<Comodo>,
    pub nome: String,
    pub pisos: usize,
    pub forros: usize,
}

/// Um item do acervo que vai virar aparência: tem de existir e ser material (com imagem de cor).
pub(super) fn material_do_acervo_escolhido<'a>(
    acervo: &'a Acervos,
    id: &str,
) -> Result<&'a acervo::Item, ErroEdicao> {
    let item = acervo
        .item(id)
        .ok_or_else(|| ErroEdicao::Acervo(format!("não há o item {id:?} no acervo instalado")))?;
    if !item.categoria.e_material() {
        return Err(ErroEdicao::Acervo(format!(
            "o item {id:?} não é material (é de {})",
            item.categoria.nome()
        )));
    }
    Ok(item)
}

/// Como a cópia do item entra num passo de transação: a que o projeto já tem (igual a menos da
/// aparência; nada é lido do acervo) ou a cópia nova, com as imagens lidas agora.
enum CopiaDoItem {
    Existente(Id<Material>),
    Nova {
        copia: Box<Material>,
        imagens: Box<ImagensDoItem>,
    },
}

fn copia_para_o_passo(
    acervo: &Acervos,
    id: &str,
    item: &acervo::Item,
    materiais: &Tabela<Material>,
) -> Result<CopiaDoItem, ErroEdicao> {
    let copia = materiais_do_acervo::copia_do_item(id, item);
    if let Some(existente) = copia_existente(materiais, &copia) {
        return Ok(CopiaDoItem::Existente(existente));
    }
    let imagens = ler_imagens(acervo, id)?;
    Ok(CopiaDoItem::Nova {
        copia: Box::new(copia),
        imagens: Box::new(imagens),
    })
}

fn inserir_copia(
    tx: &mut Tx<'_>,
    copia: CopiaDoItem,
    id: &str,
    pendentes: &mut ImagensPendentes,
) -> Id<Material> {
    match copia {
        CopiaDoItem::Existente(material) => material,
        CopiaDoItem::Nova { copia, imagens } => {
            let materializado = aplicar_imagens(tx, *copia, &imagens, id, pendentes);
            tx.inserir(materializado)
        }
    }
}

/// Os recursos de imagem que um material cita (a cor e os mapas de relevo e rugosidade).
fn recursos_de_imagem(material: &Material) -> Vec<Id<Recurso>> {
    let mut citados: Vec<Id<Recurso>> = material.textura.into_iter().collect();
    if let Some(mapas) = material.aparencia.as_ref().and_then(|a| a.mapas.as_ref()) {
        citados.extend(mapas.relevo);
        citados.extend(mapas.rugosidade);
    }
    citados
}

/// Tira da transação os recursos de `candidatos` que nada mais cita (nenhum material por cor ou mapa,
/// nenhuma malha). Os que ainda são usados ficam; um candidato repetido sai uma vez só.
fn remover_recursos_sem_uso(
    tx: &mut Tx<'_>,
    candidatos: &[Id<Recurso>],
) -> Result<(), modelo::Erro> {
    let citados: BTreeSet<Id<Recurso>> = {
        let projeto = tx.projeto();
        projeto
            .materiais()
            .iter()
            .flat_map(|(_, m)| recursos_de_imagem(m))
            .chain(
                projeto
                    .malhas()
                    .iter()
                    .flat_map(|(_, m)| std::iter::once(m.recurso).chain(m.recurso_original)),
            )
            .collect()
    };
    for recurso in candidatos {
        if !citados.contains(recurso)
            && !super::arquiteto::indice_citado(&tx.projeto(), *recurso)
            && tx.projeto().recursos().contem(*recurso)
        {
            tx.remover(*recurso)?;
        }
    }
    Ok(())
}

/// Troca a aparência do material `material` pela do item, dentro da transação: a origem, o tamanho e
/// os valores do item, com a textura e os mapas como recursos do projeto. Substitui a aparência atual
/// do material (padrão e reflexo incluídos): o padrão gerado e o reflexo saem, e desfazer os devolve.
/// Devolve os recursos de imagem que o material citava antes (quem chama vê se sobraram sem uso).
fn trocar_aparencia(
    tx: &mut Tx<'_>,
    material: Id<Material>,
    id: &str,
    item: &acervo::Item,
    imagens: &ImagensDoItem,
    pendentes: &mut ImagensPendentes,
) -> Result<Vec<Id<Recurso>>, modelo::Erro> {
    let atual = tx
        .obter(material)
        .cloned()
        .ok_or(modelo::Erro::ObjetoInexistente {
            objeto: modelo::IdQualquer::de(material),
        })?;
    let antigos = recursos_de_imagem(&atual);
    let nova = Material {
        textura: None,
        aparencia: Some(materiais_do_acervo::aparencia_do_item(id, item)),
        ..atual
    };
    let novo = aplicar_imagens(tx, nova, imagens, id, pendentes);
    tx.substituir(material, novo)?;
    Ok(antigos)
}

impl Sessao {
    /// Os materiais que as peças selecionadas usam, sem repetir, por nome. Com cada um, quantas peças
    /// do projeto o usam. Vazio se a seleção não tem peça.
    pub fn materiais_das_pecas_selecionadas(&self) -> Vec<MaterialDaSelecao> {
        let materiais: BTreeSet<Id<Material>> = self
            .selecao
            .itens()
            .filter_map(|item| match item {
                Item::Chapa(id) => self.projeto.obter(id).map(|chapa| chapa.material),
                _ => None,
            })
            .collect();
        let mut lista: Vec<MaterialDaSelecao> = materiais
            .into_iter()
            .filter_map(|material| {
                let nome = self.projeto.obter(material)?.nome.clone();
                let pecas = self
                    .projeto
                    .chapas()
                    .iter()
                    .filter(|(_, chapa)| chapa.material == material)
                    .count();
                Some(MaterialDaSelecao {
                    material,
                    nome,
                    pecas,
                })
            })
            .collect();
        lista.sort_by(|a, b| a.nome.cmp(&b.nome).then(a.material.cmp(&b.material)));
        lista
    }

    /// Aplica a aparência do item `id` do acervo aos materiais que as peças selecionadas usam, num passo
    /// só de desfazer. Substitui a aparência atual desses materiais (padrão e reflexo incluídos); os
    /// recursos de imagem que a troca soltou saem na mesma transação, e desfazer os devolve com os mesmos
    /// ids. Recusa (sem mudar nada) se nenhuma peça está selecionada, se o item não existe ou não é
    /// material, e se as imagens não conferem com o manifesto.
    pub fn aplicar_acervo_nas_selecionadas(
        &mut self,
        acervo: &Acervos,
        id: &str,
    ) -> Result<AplicacaoDoAcervo, ErroEdicao> {
        if self.somente_leitura {
            return Err(ErroEdicao::SomenteLeitura);
        }
        let item = material_do_acervo_escolhido(acervo, id)?;
        let selecionados = self.materiais_das_pecas_selecionadas();
        if selecionados.is_empty() {
            return Err(ErroEdicao::DaPeca(
                "selecione as peças cujo material vai mudar de aparência".into(),
            ));
        }
        let imagens = ler_imagens(acervo, id)?;
        let mut pendentes = ImagensPendentes::new();
        let ((), registro) = self
            .projeto
            .transacao(
                &format!("Aplicar aparência de {} às peças", item.nome),
                |tx| {
                    let mut soltos = Vec::new();
                    for m in &selecionados {
                        soltos.extend(trocar_aparencia(
                            tx,
                            m.material,
                            id,
                            item,
                            &imagens,
                            &mut pendentes,
                        )?);
                    }
                    remover_recursos_sem_uso(tx, &soltos)
                },
            )
            .map_err(ErroEdicao::Projeto)?;
        self.registrar_passo(registro);
        self.aplicar_imagens_pendentes(pendentes);
        self.invalidar_cena();
        let pecas: usize = selecionados.iter().map(|m| m.pecas).sum();
        self.mensagem = format!(
            "Aparência de {} aplicada: {} {} em {} {}.",
            item.nome,
            pecas,
            if pecas == 1 { "peça" } else { "peças" },
            selecionados.len(),
            if selecionados.len() == 1 {
                "material"
            } else {
                "materiais"
            }
        );
        Ok(AplicacaoDoAcervo {
            materiais: selecionados.len(),
            pecas,
        })
    }

    /// Lista os cômodos do projeto em ordem de nome (e id como desempate), com a contagem de pisos
    /// e forros de cada um.
    pub fn comodos_para_revestimento(&self) -> Vec<ComodoParaRevestimento> {
        let mut lista: Vec<ComodoParaRevestimento> = self
            .projeto
            .comodos()
            .iter()
            .map(|(comodo, dados)| {
                let pisos = self
                    .projeto
                    .pisos()
                    .iter()
                    .filter(|(_, p)| p.comodo == comodo)
                    .count();
                let forros = self
                    .projeto
                    .forros()
                    .iter()
                    .filter(|(_, f)| f.comodo == comodo)
                    .count();
                ComodoParaRevestimento {
                    comodo,
                    nome: dados.nome.clone(),
                    pisos,
                    forros,
                }
            })
            .collect();
        lista.sort_by(|a, b| a.nome.cmp(&b.nome).then(a.comodo.cmp(&b.comodo)));
        lista
    }

    /// O cômodo selecionado atualmente na sessão, se ainda existir no projeto.
    pub fn comodo_selecionado(&self) -> Option<Id<Comodo>> {
        self.comodo_selecionado
            .filter(|id| self.projeto.comodos().contem(*id))
    }

    /// Define o cômodo selecionado na sessão (`None` limpa a seleção; ids inexistentes são ignorados).
    pub fn selecionar_comodo(&mut self, comodo: Option<Id<Comodo>>) {
        self.comodo_selecionado = comodo.filter(|id| self.projeto.comodos().contem(*id));
    }

    /// Aplica o material do acervo ao piso do cômodo selecionado, validando a elegibilidade da
    /// categoria (`piso`, `pedra`, `madeira`) em um único passo de desfazer.
    pub fn aplicar_acervo_no_piso_selecionado(
        &mut self,
        acervo: &Acervos,
        id: &str,
    ) -> Result<usize, ErroEdicao> {
        let comodo = self.comodo_selecionado().ok_or_else(|| {
            ErroEdicao::DaPeca("selecione um cômodo para aplicar o material no piso".into())
        })?;
        let item = material_do_acervo_escolhido(acervo, id)?;
        if !ElegibilidadeRevestimento::do_item(item).piso {
            return Err(ErroEdicao::Acervo(format!(
                "materiais de {} não são aplicáveis ao piso",
                item.categoria.nome()
            )));
        }
        self.aplicar_acervo_no_piso(acervo, comodo, id)
    }

    /// Aplica o material do acervo ao forro do cômodo selecionado, validando a elegibilidade da
    /// categoria (`parede`, `pedra`) em um único passo de desfazer.
    pub fn aplicar_acervo_no_forro_selecionado(
        &mut self,
        acervo: &Acervos,
        id: &str,
    ) -> Result<usize, ErroEdicao> {
        let comodo = self.comodo_selecionado().ok_or_else(|| {
            ErroEdicao::DaPeca("selecione um cômodo para aplicar o material no forro".into())
        })?;
        let item = material_do_acervo_escolhido(acervo, id)?;
        if !ElegibilidadeRevestimento::do_item(item).forro {
            return Err(ErroEdicao::Acervo(format!(
                "materiais de {} não são aplicáveis ao forro",
                item.categoria.nome()
            )));
        }
        self.aplicar_acervo_no_forro(acervo, comodo, id)
    }

    /// Põe o material do acervo no piso do cômodo (todos os pisos dele, num passo só de desfazer). O
    /// material é o do acervo (tipo `Outro`, como em `material_do_acervo`): criado ou reaproveitado no
    /// mesmo passo. Devolve quantos pisos mudaram.
    pub fn aplicar_acervo_no_piso(
        &mut self,
        acervo: &Acervos,
        comodo: Id<Comodo>,
        id: &str,
    ) -> Result<usize, ErroEdicao> {
        let pisos: Vec<Id<Piso>> = self.revestimentos_do_comodo(
            comodo,
            self.projeto.pisos().iter().map(|(i, p)| (i, p.comodo)),
        )?;
        self.revestir(acervo, id, &pisos, |piso: &mut Piso, material| {
            piso.material = Some(material)
        })
    }

    /// O mesmo para o forro do cômodo (ver [`Sessao::aplicar_acervo_no_piso`]).
    pub fn aplicar_acervo_no_forro(
        &mut self,
        acervo: &Acervos,
        comodo: Id<Comodo>,
        id: &str,
    ) -> Result<usize, ErroEdicao> {
        let forros: Vec<Id<Forro>> = self.revestimentos_do_comodo(
            comodo,
            self.projeto.forros().iter().map(|(i, f)| (i, f.comodo)),
        )?;
        self.revestir(acervo, id, &forros, |forro: &mut Forro, material| {
            forro.material = Some(material)
        })
    }

    /// Os revestimentos (pisos ou forros) de um cômodo, pelo id do cômodo. Recusa se o cômodo não
    /// existe ou se não tem nenhum desses revestimentos.
    fn revestimentos_do_comodo<T>(
        &self,
        comodo: Id<Comodo>,
        todos: impl Iterator<Item = (Id<T>, Id<Comodo>)>,
    ) -> Result<Vec<Id<T>>, ErroEdicao> {
        let nome = self
            .projeto
            .obter(comodo)
            .map(|c| c.nome.clone())
            .ok_or_else(|| ErroEdicao::DaPeca("o cômodo não existe no projeto".into()))?;
        let achados: Vec<Id<T>> = todos
            .filter(|(_, c)| *c == comodo)
            .map(|(id, _)| id)
            .collect();
        if achados.is_empty() {
            return Err(ErroEdicao::DaPeca(format!(
                "o cômodo {nome} não tem esse revestimento"
            )));
        }
        Ok(achados)
    }

    /// Põe o material do item do acervo em cada revestimento de `revestimentos`, num passo só. `definir`
    /// põe o material no revestimento (piso ou forro).
    fn revestir<T: Objeto>(
        &mut self,
        acervo: &Acervos,
        id: &str,
        revestimentos: &[Id<T>],
        definir: fn(&mut T, Id<Material>),
    ) -> Result<usize, ErroEdicao> {
        if self.somente_leitura {
            return Err(ErroEdicao::SomenteLeitura);
        }
        let item = material_do_acervo_escolhido(acervo, id)?;
        let copia = copia_para_o_passo(acervo, id, item, self.projeto.materiais())?;
        let mut pendentes = ImagensPendentes::new();
        let (feitos, registro) = self
            .projeto
            .transacao(&format!("Aplicar {} ao revestimento", item.nome), |tx| {
                let material = inserir_copia(tx, copia, id, &mut pendentes);
                for r in revestimentos {
                    tx.alterar(*r, |valor| definir(valor, material))?;
                }
                Ok(revestimentos.len())
            })
            .map_err(ErroEdicao::Projeto)?;
        self.registrar_passo(registro);
        self.aplicar_imagens_pendentes(pendentes);
        self.invalidar_cena();
        self.mensagem = format!("Revestimento: {} aplicado.", item.nome);
        Ok(feitos)
    }

    /// A única parede selecionada agora, se a seleção atual contém exclusivamente uma parede.
    pub fn parede_selecionada(&self) -> Option<Id<Parede>> {
        if self.selecao.len() != 1 {
            return None;
        }
        match self.selecao.itens().next()? {
            Item::Parede(id) if self.projeto.paredes().contem(id) => Some(id),
            _ => None,
        }
    }

    /// O único móvel selecionado (ou aberto em contexto) para receber uma bancada visual.
    pub fn movel_selecionado_para_bancada(&self) -> Option<Id<Movel>> {
        if let Contexto::Movel(id) = self.selecao.contexto()
            && self.projeto.moveis().contem(id)
        {
            return Some(id);
        }
        let mut moveis = BTreeSet::new();
        for item in self.selecao.itens() {
            match item {
                Item::Movel(id) => {
                    if self.projeto.moveis().contem(id) {
                        moveis.insert(id);
                    }
                }
                Item::Chapa(chapa) => {
                    if let Some(c) = self.projeto.obter(chapa)
                        && self.projeto.moveis().contem(c.movel)
                    {
                        moveis.insert(c.movel);
                    }
                }
                Item::Decoracao(_)
                | Item::ModeloLivre(_)
                | Item::Luminaria(_)
                | Item::Pilar(_)
                | Item::Viga(_)
                | Item::Laje(_)
                | Item::Parede(_)
                | Item::Abertura(_)
                | Item::Escada(_)
                | Item::Ponto(_)
                | Item::Eletroduto(_)
                | Item::Cobertura(_) => return None,
            }
        }
        if moveis.len() == 1 {
            moveis.into_iter().next()
        } else {
            None
        }
    }

    /// Põe o material do acervo na `face` da `parede`, num passo só de desfazer. O material é o
    /// do acervo (tipo `Outro`, como em `aplicar_acervo_no_piso`): criado ou reaproveitado no
    /// mesmo passo, com as imagens copiadas para dentro do `.axarq`.
    pub fn aplicar_acervo_na_parede(
        &mut self,
        acervo: &Acervos,
        parede: Id<Parede>,
        face: FaceParede,
        id: &str,
    ) -> Result<(), ErroEdicao> {
        if self.somente_leitura {
            return Err(ErroEdicao::SomenteLeitura);
        }
        if !self.projeto.paredes().contem(parede) {
            return Err(ErroEdicao::DaPeca("a parede não existe no projeto".into()));
        }
        let item = material_do_acervo_escolhido(acervo, id)?;
        let copia = copia_para_o_passo(acervo, id, item, self.projeto.materiais())?;
        let mut pendentes = ImagensPendentes::new();
        let ((), registro) = self
            .projeto
            .transacao(
                &format!("Aplicar {} na {} da parede", item.nome, face.nome()),
                |tx| {
                    let material = inserir_copia(tx, copia, id, &mut pendentes);
                    tx.alterar(parede, |p| {
                        p.definir_material_da_face(face, Some(material));
                    })
                },
            )
            .map_err(ErroEdicao::Projeto)?;
        self.registrar_passo(registro);
        self.aplicar_imagens_pendentes(pendentes);
        self.invalidar_cena();
        self.mensagem = format!("Parede ({}): {} aplicado.", face.nome(), item.nome);
        Ok(())
    }

    /// Limpa o material visual da `face` da `parede`, voltando ao padrão, num passo só de desfazer.
    pub fn limpar_material_da_parede(
        &mut self,
        parede: Id<Parede>,
        face: FaceParede,
    ) -> Result<(), ErroEdicao> {
        if self.somente_leitura {
            return Err(ErroEdicao::SomenteLeitura);
        }
        let atual = self
            .projeto
            .obter(parede)
            .ok_or_else(|| ErroEdicao::DaPeca("a parede não existe no projeto".into()))?;
        if atual.material_da_face(face).is_none() {
            return Ok(());
        }
        let ((), registro) = self
            .projeto
            .transacao(
                &format!("Limpar material da {} da parede", face.nome()),
                |tx| tx.alterar(parede, |p| p.definir_material_da_face(face, None)),
            )
            .map_err(ErroEdicao::Projeto)?;
        self.registrar_passo(registro);
        self.invalidar_cena();
        self.mensagem = format!("Parede ({}): material removido.", face.nome());
        Ok(())
    }

    /// Aplica o material do acervo como bancada visual sobre o `movel`, num passo só de desfazer.
    /// Estritamente visual: não gera chapa, não entra em fabricação nem em quantitativos. Se o
    /// móvel já tinha bancada visual, preserva espessura e avanço frontal e troca o material.
    pub fn aplicar_acervo_na_bancada(
        &mut self,
        acervo: &Acervos,
        movel: Id<Movel>,
        id: &str,
    ) -> Result<(), ErroEdicao> {
        if self.somente_leitura {
            return Err(ErroEdicao::SomenteLeitura);
        }
        let nome_movel = self
            .projeto
            .obter(movel)
            .map(|m| m.nome.clone())
            .ok_or_else(|| ErroEdicao::DaPeca("o móvel não existe no projeto".into()))?;
        let item = material_do_acervo_escolhido(acervo, id)?;
        let copia = copia_para_o_passo(acervo, id, item, self.projeto.materiais())?;
        let mut pendentes = ImagensPendentes::new();
        let ((), registro) = self
            .projeto
            .transacao(
                &format!("Aplicar {} na bancada de {nome_movel}", item.nome),
                |tx| {
                    let material = inserir_copia(tx, copia, id, &mut pendentes);
                    tx.alterar(movel, |m| match &mut m.bancada {
                        Some(b) => b.material = material,
                        None => m.bancada = Some(BancadaVisual::com_material(material)),
                    })
                },
            )
            .map_err(ErroEdicao::Projeto)?;
        self.registrar_passo(registro);
        self.aplicar_imagens_pendentes(pendentes);
        self.invalidar_cena();
        self.mensagem = format!("Bancada de {nome_movel}: {} aplicado.", item.nome);
        Ok(())
    }

    /// Remove a bancada visual do `movel`, num passo só de desfazer.
    pub fn limpar_material_da_bancada(&mut self, movel: Id<Movel>) -> Result<(), ErroEdicao> {
        if self.somente_leitura {
            return Err(ErroEdicao::SomenteLeitura);
        }
        let atual = self
            .projeto
            .obter(movel)
            .ok_or_else(|| ErroEdicao::DaPeca("o móvel não existe no projeto".into()))?;
        let nome_movel = atual.nome.clone();
        if atual.bancada.is_none() {
            return Ok(());
        }
        let ((), registro) = self
            .projeto
            .transacao(&format!("Remover bancada de {nome_movel}"), |tx| {
                tx.alterar(movel, |m| m.bancada = None)
            })
            .map_err(ErroEdicao::Projeto)?;
        self.registrar_passo(registro);
        self.invalidar_cena();
        self.mensagem = format!("Bancada de {nome_movel} removida.");
        Ok(())
    }
}
