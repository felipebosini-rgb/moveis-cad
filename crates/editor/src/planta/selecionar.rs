//! A seleção à moda do AutoCAD: a **seleção prévia** (sem comando, os objetos ficam selecionados e
//! o comando que vem os usa) e o **"Selecione objetos"** de dentro de um comando, com as palavras
//! `W`, `C`, `ALL`, `L`, `P`, `R`, `A`, `U` (e `F`, `WP`, `CP`, ainda não feitas).
//!
//! Só o **desenho livre** se seleciona: a vista gerada é de leitura (ver [`super::vista`]).

use std::sync::Arc;

use cad2d::exibicao::Exibicao;
use cad2d::indice::IndiceEntidades;
use cad2d::selecao::{Cenario, e_cruzada};
use modelo::{
    Abertura, Desenho2D, Documento2D, Entidade2D, Id, LadoReferencia, Parede, Ponto2D, Projeto,
};

use super::maquina::Evento;
use super::verbos::normalizar;
use super::vista::{QueMostrar, item_do_modelo};
use super::{Mundo, Planta};
use crate::selecao::{Item, ModoSelecao};

/// Os dados que o `Cenario` empresta (o `Cenario` guarda referências a eles).
pub(super) struct DadosDoCenario {
    pub exibicao: Arc<Exibicao>,
    pub indice: Arc<IndiceEntidades>,
    pub desenho: Option<Id<Desenho2D>>,
    /// O desenho livre religado às posições atuais do projeto, se o cache tem um: é o que se vê.
    pub religado: Option<Arc<Documento2D>>,
}

impl DadosDoCenario {
    pub fn cenario<'a>(&'a self, mundo: &'a Mundo<'_>) -> Cenario<'a> {
        if let Some(religado) = &self.religado {
            return Cenario::com_indice(religado, &self.indice, &self.exibicao);
        }
        match self
            .desenho
            .and_then(|id| mundo.projeto.desenhos().obter(id))
        {
            Some(d) => Cenario::com_indice(&d.documento, &self.indice, &self.exibicao),
            None => Cenario::sem_camadas(&self.exibicao),
        }
    }
}

/// O que se espera depois de `W` ou `C`: os dois cantos da janela.
#[derive(Clone, Copy, Debug)]
pub(super) struct JanelaAguardada {
    pub cruzada: bool,
    pub primeiro: Option<Ponto2D>,
}

/// A seleção que o "Selecione objetos" de um comando vai juntando até o Enter.
#[derive(Clone, Debug, Default)]
pub(super) struct Pendente {
    pub ids: Vec<Id<Entidade2D>>,
    /// Os cantos da última janela de cruzamento (o `STRETCH` usa).
    pub janela: Option<(Ponto2D, Ponto2D)>,
    /// Modo `R`: o que se escolhe sai da seleção.
    pub removendo: bool,
    /// Cada escolha, para o `U` desfazer a última.
    pub passos: Vec<Vec<Id<Entidade2D>>>,
    pub aguardando: Option<JanelaAguardada>,
}

impl Pendente {
    pub fn limpar(&mut self) {
        *self = Pendente::default();
    }

    /// Soma os `ids` que ainda não estão; devolve os que entraram.
    pub fn somar(&mut self, ids: &[Id<Entidade2D>]) -> Vec<Id<Entidade2D>> {
        let mut novos = Vec::new();
        for &id in ids {
            if !self.ids.contains(&id) {
                self.ids.push(id);
                novos.push(id);
            }
        }
        if !novos.is_empty() {
            self.passos.push(novos.clone());
        }
        novos
    }

    /// Tira os `ids`; devolve quantos saíram.
    pub fn tirar(&mut self, ids: &[Id<Entidade2D>]) -> usize {
        let antes = self.ids.len();
        self.ids.retain(|i| !ids.contains(i));
        antes - self.ids.len()
    }

    /// O `U`: desfaz a última escolha.
    pub fn desfazer_ultima(&mut self) -> bool {
        match self.passos.pop() {
            Some(ids) => {
                self.ids.retain(|i| !ids.contains(i));
                true
            }
            None => false,
        }
    }
}

/// Prioridade de seleção na planta (R3): menor é mais forte. Abertura 0; ponto, pilar, móvel, escada e
/// decoração 1; eletroduto 2 (E6a: no lugar onde o arco encosta no símbolo, o ponto ganha); parede e
/// viga 3 (S3: a viga é estrutura acima, na classe da parede; empatadas, vale a de cima, que é a viga,
/// desenhada depois da parede); laje 4. `item_do_modelo` só devolve laje nessa classe: forro, piso,
/// cômodo e cota não viram `Item`.
fn classe_de_selecao(item: &Item) -> u8 {
    match item {
        Item::Abertura(_) => 0,
        Item::Ponto(_) | Item::Pilar(_) | Item::Movel(_) | Item::Escada(_) | Item::Decoracao(_) => {
            1
        }
        Item::Eletroduto(_) => 2,
        Item::Parede(_) | Item::Viga(_) => 3,
        _ => 4,
    }
}

/// R5: a abertura de `parede_id` cujo vão (de `posicao` a `posicao + largura`, ao longo do eixo da
/// parede) contém `p`, se houver.
fn abertura_no_vao(
    projeto: &Projeto,
    parede_id: Id<Parede>,
    parede: &Parede,
    p: Ponto2D,
) -> Option<Id<Abertura>> {
    let (dx, dy) = (
        parede.fim.x - parede.inicio.x,
        parede.fim.y - parede.inicio.y,
    );
    let comprimento = dx.hypot(dy);
    if !comprimento.is_finite() || comprimento <= 1e-9 {
        return None;
    }
    let ao_longo = ((p.x - parede.inicio.x) * dx + (p.y - parede.inicio.y) * dy) / comprimento;
    projeto
        .aberturas()
        .iter()
        .find(|(_, a)| {
            a.parede == parede_id && ao_longo >= a.posicao && ao_longo <= a.posicao + a.largura
        })
        .map(|(id, _)| id)
}

/// Se `p` cai no corpo da parede: entre as pontas do eixo e entre as duas faces (conforme o lado de
/// referência), com a folga `tol` (a meia caixa da mira). É a mesma regra de faces de `encaixe::eixo`.
fn corpo_da_parede_cobre(parede: &Parede, p: Ponto2D, tol: f64) -> bool {
    let (dx, dy) = (
        parede.fim.x - parede.inicio.x,
        parede.fim.y - parede.inicio.y,
    );
    let comprimento = dx.hypot(dy);
    if !comprimento.is_finite() || comprimento <= 1e-9 {
        return false;
    }
    let (ux, uy) = (dx / comprimento, dy / comprimento);
    let (rx, ry) = (p.x - parede.inicio.x, p.y - parede.inicio.y);
    let ao_longo = rx * ux + ry * uy;
    // Normal à direção da parede: (-uy, ux).
    let ao_lado = -rx * uy + ry * ux;
    let e = parede.espessura;
    let (face_a, face_b) = match parede.lado_referencia {
        LadoReferencia::Centro => (-e / 2.0, e / 2.0),
        LadoReferencia::Esquerdo => (-e, 0.0),
        LadoReferencia::Direito => (0.0, e),
    };
    ao_longo >= -tol
        && ao_longo <= comprimento + tol
        && ao_lado >= face_a - tol
        && ao_lado <= face_b + tol
}

impl Planta {
    pub(super) fn dados_do_cenario(&mut self, mundo: &Mundo<'_>) -> DadosDoCenario {
        self.garantir_caches(mundo);
        let desenho = self.desenho_livre(mundo.projeto);
        let (_, c) = self.cache_livre.as_ref().expect("cache feito acima");
        DadosDoCenario {
            exibicao: Arc::clone(&c.exibicao),
            indice: Arc::clone(&c.indice),
            desenho,
            religado: c.religado.clone(),
        }
    }

    /// O meio lado da caixa de mira, em unidades do desenho.
    pub(super) fn meio_lado(&self) -> f64 {
        self.visao.em_unidades(self.modos.mira_em_pixels())
    }

    /// A entidade de cima sob a mira em `p`.
    pub(super) fn entidade_em(&mut self, mundo: &Mundo<'_>, p: Ponto2D) -> Option<Id<Entidade2D>> {
        let d = self.dados_do_cenario(mundo);
        let c = d.cenario(mundo);
        c.candidatas_na_mira(p, self.meio_lado()).first().copied()
    }

    /// Os objetos sob a mira em `p`, de cima para baixo (a lista do ciclo de seleção).
    pub(super) fn entidades_na_mira(
        &mut self,
        mundo: &Mundo<'_>,
        p: Ponto2D,
    ) -> Vec<Id<Entidade2D>> {
        let d = self.dados_do_cenario(mundo);
        d.cenario(mundo).candidatas_na_mira(p, self.meio_lado())
    }

    // ------------------------------------------------------------------ seleção prévia

    /// O objeto do modelo que a vista gerada (só a planta) mostra sob a mira em `p`. Abertura, depois
    /// ponto/pilar/móvel/escada, depois parede e viga ganham da laje e do cômodo: o contorno da laje ou do
    /// cômodo costuma cair no eixo da parede externa e, sem isso, o clique selecionaria o contorno inteiro
    /// (R3, por classe). Um clique no corpo de uma parede (entre as linhas da hachura) seleciona essa
    /// parede, se nenhum objeto de classe mais forte estiver sob a mira.
    ///
    /// Limitação (R4): a laje que fica toda sob as paredes (o contorno no eixo delas) não se seleciona
    /// pelo clique, porque a parede sempre ganha. A seleção por janela ou cruzamento ainda a pega. Um
    /// segundo clique passando ao próximo candidato ficou para depois.
    pub(super) fn objeto_do_modelo_em(&mut self, mundo: &Mundo<'_>, p: Ponto2D) -> Option<Item> {
        self.garantir_caches(mundo);
        let (_, v) = self
            .cache_gerada
            .as_ref()
            .filter(|_| self.e_planta_gerada())?;
        let cenario = Cenario::sem_camadas(&v.exibicao);
        let itens: Vec<Item> = cenario
            .candidatas_na_mira(p, self.meio_lado())
            .into_iter()
            .filter_map(|id| v.objetos.por_entidade.get(&id).copied())
            .filter_map(|uuid| item_do_modelo(mundo.projeto, uuid))
            .collect();
        // R3: a classe mais forte ganha (`classe_de_selecao`; empatados, o de cima, pelo `min_by_key`
        // estável). Se só sobra laje ou superfície (classe 4), vale o corpo da parede e, por fim, o
        // primeiro item da lista.
        if let Some(item) = itens
            .iter()
            .copied()
            .min_by_key(classe_de_selecao)
            .filter(|item| classe_de_selecao(item) < 4)
        {
            return Some(item);
        }
        let tol = self.meio_lado();
        let no_corpo = mundo.projeto.paredes().iter().find(|(id, parede)| {
            v.objetos.entidades.contains_key(&id.uuid()) && corpo_da_parede_cobre(parede, p, tol)
        });
        if let Some((id, parede)) = no_corpo {
            // R5: no vão de uma abertura desta parede, o clique devolve a abertura (no vão não há traço
            // dela sob a mira, só o corpo da parede).
            if let Some(abertura) = abertura_no_vao(mundo.projeto, id, parede, p) {
                return Some(Item::Abertura(abertura));
            }
            return Some(Item::Parede(id));
        }
        itens.first().copied()
    }

    /// Os objetos do modelo que a janela (ou o cruzamento) de `a` a `b` pega na vista gerada.
    /// Janela (da esquerda para a direita) pega o objeto inteiro dentro; cruzamento pega o que toca.
    fn objetos_do_modelo_na_janela(
        &mut self,
        mundo: &Mundo<'_>,
        a: Ponto2D,
        b: Ponto2D,
    ) -> Vec<Item> {
        self.uuids_do_modelo_na_janela(mundo, a, b)
            .into_iter()
            .filter_map(|u| item_do_modelo(mundo.projeto, u))
            .collect()
    }

    /// As entidades geradas (todas, de cada objeto) dos objetos do modelo que a janela pega.
    fn entidades_do_modelo_na_janela(
        &mut self,
        mundo: &Mundo<'_>,
        a: Ponto2D,
        b: Ponto2D,
    ) -> Vec<Id<Entidade2D>> {
        let uuids = self.uuids_do_modelo_na_janela(mundo, a, b);
        let Some((_, v)) = self
            .cache_gerada
            .as_ref()
            .filter(|_| self.e_planta_gerada())
        else {
            return Vec::new();
        };
        uuids
            .iter()
            // Só entram os itens do modelo (o eletroduto entra, E6a); os objetos sem `ObjetoDoModelo` não.
            .filter(|u| item_do_modelo(mundo.projeto, **u).is_some())
            .filter_map(|u| v.objetos.entidades.get(u))
            .flat_map(|es| es.iter().copied())
            .collect()
    }

    /// Os `uuid` dos objetos do modelo que a janela pega na vista gerada.
    fn uuids_do_modelo_na_janela(
        &mut self,
        mundo: &Mundo<'_>,
        a: Ponto2D,
        b: Ponto2D,
    ) -> Vec<modelo::Uuid> {
        self.garantir_caches(mundo);
        let Some((_, v)) = self
            .cache_gerada
            .as_ref()
            .filter(|_| self.e_planta_gerada())
        else {
            return Vec::new();
        };
        let cenario = Cenario::sem_camadas(&v.exibicao);
        let pegadas: std::collections::BTreeSet<Id<Entidade2D>> =
            cenario.entidades_no_arrasto(a, b).into_iter().collect();
        let cruzada = e_cruzada(a, b);
        v.objetos
            .entidades
            .iter()
            .filter(|(_, entidades)| {
                if cruzada {
                    entidades.iter().any(|e| pegadas.contains(e))
                } else {
                    entidades.iter().all(|e| pegadas.contains(e))
                }
            })
            .map(|(uuid, _)| *uuid)
            .collect()
    }

    /// As entidades da vista gerada (só da planta) cujo objeto do modelo está na seleção da sessão.
    pub(super) fn destacadas_do_modelo(&self, mundo: &Mundo<'_>) -> Vec<Id<Entidade2D>> {
        let Some(selecao) = mundo.selecao_do_modelo.as_deref() else {
            return Vec::new();
        };
        let uuids: std::collections::BTreeSet<modelo::Uuid> =
            selecao.itens().filter_map(|i| i.uuid_do_modelo()).collect();
        if uuids.is_empty() {
            return Vec::new();
        }
        let Some((_, v)) = self
            .cache_gerada
            .as_ref()
            .filter(|_| self.e_planta_gerada())
        else {
            return Vec::new();
        };
        v.objetos
            .entidades
            .iter()
            .filter(|(u, _)| uuids.contains(u))
            .flat_map(|(_, es)| es.iter().copied())
            .collect()
    }

    /// Só a planta (o seletor em "Planta") gera objetos do modelo para selecionar.
    pub(super) fn e_planta_gerada(&self) -> bool {
        matches!(self.que_mostrar, QueMostrar::Planta(_))
    }

    /// Limpa a seleção do modelo da sessão (a seleção da planta e a do modelo são uma só: quem
    /// seleciona numa delas tira da outra).
    pub(super) fn limpar_selecao_do_modelo(mundo: &mut Mundo<'_>) {
        if let Some(s) = mundo.selecao_do_modelo.as_deref_mut() {
            s.limpar();
        }
    }

    /// Clique sem comando: soma (ou, com Shift, tira) a entidade sob a mira; clique no vazio limpa.
    /// Na vista gerada da planta, o clique seleciona o **objeto do modelo** (parede, abertura,
    /// móvel...) que a entidade gerada mostra; a seleção dele é a da sessão (a mesma da vista 3D).
    pub(super) fn selecionar_clicando(&mut self, mundo: &mut Mundo<'_>, p: Ponto2D, shift: bool) {
        let achou = {
            let d = self.dados_do_cenario(mundo);
            let c = d.cenario(mundo);
            self.selecao.clicar_na_mira(&c, p, self.meio_lado(), shift)
        };
        if achou.is_some() {
            if !shift {
                Self::limpar_selecao_do_modelo(mundo);
            }
            return;
        }
        match self.objeto_do_modelo_em(mundo, p) {
            Some(item) => {
                self.selecao.limpar();
                let modo = if shift {
                    ModoSelecao::Tirar
                } else {
                    ModoSelecao::Somar
                };
                if let Some(s) = mundo.selecao_do_modelo.as_deref_mut() {
                    s.clicar_objeto_do_modelo(item, modo);
                }
            }
            None if !shift => {
                self.selecao.limpar();
                Self::limpar_selecao_do_modelo(mundo);
            }
            None => {}
        }
    }

    /// Arrasto sem comando: janela (para a direita) ou cruzamento (para a esquerda). Shift tira.
    /// Na vista gerada da planta, pega também os objetos do modelo (ver
    /// [`objetos_do_modelo_na_janela`](Self::objetos_do_modelo_na_janela)).
    pub(super) fn selecionar_arrastando(
        &mut self,
        mundo: &mut Mundo<'_>,
        a: Ponto2D,
        b: Ponto2D,
        shift: bool,
    ) {
        let itens = if shift {
            Vec::new()
        } else {
            self.objetos_do_modelo_na_janela(mundo, a, b)
        };
        let pegou_livre = {
            let d = self.dados_do_cenario(mundo);
            let c = d.cenario(mundo);
            self.selecao.zerar_ciclo();
            if shift {
                let ids = c.entidades_no_arrasto(a, b);
                self.selecao.tirar_varias(&ids);
                false
            } else {
                self.selecao.somar_arrasto(&c, a, b) > 0
            }
        };
        if pegou_livre {
            Self::limpar_selecao_do_modelo(mundo);
        } else if !itens.is_empty() {
            self.selecao.limpar();
            if let Some(s) = mundo.selecao_do_modelo.as_deref_mut() {
                for item in itens {
                    s.clicar_objeto_do_modelo(item, ModoSelecao::Somar);
                }
            }
        }
    }

    // ------------------------------------------------------------------ "Selecione objetos"

    /// Clique num "Selecione objetos": soma ou tira (Shift ou modo `R`) a entidade sob a mira.
    /// Com `W`/`C` pendente, o clique é um canto da janela.
    pub(super) fn pendente_clicar(&mut self, mundo: &Mundo<'_>, p: Ponto2D, shift: bool) -> String {
        if let Some(mut a) = self.pendente.aguardando {
            match a.primeiro {
                None => {
                    a.primeiro = Some(p);
                    self.pendente.aguardando = Some(a);
                    return "Canto oposto da janela:".to_owned();
                }
                Some(primeiro) => {
                    self.pendente.aguardando = None;
                    return self.pendente_janela(mundo, primeiro, p, a.cruzada, shift);
                }
            }
        }
        let remover = shift || self.pendente.removendo;
        let Some(id) = self.entidade_em(mundo, p) else {
            return String::new();
        };
        if remover {
            let n = self.pendente.tirar(&[id]);
            format!(
                "{n} objeto(s) tirado(s), {} no total.",
                self.pendente.ids.len()
            )
        } else {
            let novos = self.pendente.somar(&[id]);
            format!(
                "{} encontrado(s), {} no total.",
                novos.len(),
                self.pendente.ids.len()
            )
        }
    }

    /// Arrasto num "Selecione objetos": o sentido decide janela ou cruzamento.
    pub(super) fn pendente_arrastar(
        &mut self,
        mundo: &Mundo<'_>,
        a: Ponto2D,
        b: Ponto2D,
        shift: bool,
    ) -> String {
        self.pendente_janela(mundo, a, b, e_cruzada(a, b), shift)
    }

    fn pendente_janela(
        &mut self,
        mundo: &Mundo<'_>,
        a: Ponto2D,
        b: Ponto2D,
        cruzada: bool,
        shift: bool,
    ) -> String {
        let d = self.dados_do_cenario(mundo);
        let mut ids = d.cenario(mundo).entidades_na_janela(a, b, cruzada);
        // Sem desenho livre na janela, pega os objetos do modelo que ela pega (a vista gerada):
        // é assim que o `S` e o `M` escolhem uma parede ou uma abertura.
        if ids.is_empty() && !shift && !self.pendente.removendo {
            ids = self.entidades_do_modelo_na_janela(mundo, a, b);
        }
        if cruzada {
            self.pendente.janela = Some((a, b));
        }
        if shift || self.pendente.removendo {
            let n = self.pendente.tirar(&ids);
            format!(
                "{n} objeto(s) tirado(s), {} no total.",
                self.pendente.ids.len()
            )
        } else {
            let novos = self.pendente.somar(&ids);
            format!(
                "{} encontrado(s), {} no total.",
                novos.len(),
                self.pendente.ids.len()
            )
        }
    }

    /// O Enter do "Selecione objetos": entrega a seleção juntada (e a limpa).
    pub(super) fn pendente_terminar(&mut self) -> Evento {
        let ids = std::mem::take(&mut self.pendente.ids);
        let janela = self.pendente.janela.take();
        self.pendente.limpar();
        Evento::Selecionados { ids, janela }
    }

    /// As palavras do "Selecione objetos". `Some(mensagem)` se o texto era uma delas.
    pub(super) fn palavra_de_selecao(&mut self, mundo: &Mundo<'_>, texto: &str) -> Option<String> {
        self.garantir_caches(mundo);
        let n = normalizar(texto);
        match n.as_str() {
            "W" | "WINDOW" | "JANELA" => {
                self.pendente.aguardando = Some(JanelaAguardada {
                    cruzada: false,
                    primeiro: None,
                });
                Some("Primeiro canto da janela:".to_owned())
            }
            "C" | "CROSSING" | "CRUZAMENTO" => {
                self.pendente.aguardando = Some(JanelaAguardada {
                    cruzada: true,
                    primeiro: None,
                });
                Some("Primeiro canto do cruzamento:".to_owned())
            }
            "ALL" | "TUDO" => {
                let d = self.dados_do_cenario(mundo);
                let ids = d.cenario(mundo).selecionar_tudo();
                let novos = self.pendente.somar(&ids);
                Some(format!(
                    "{} encontrado(s), {} no total.",
                    novos.len(),
                    self.pendente.ids.len()
                ))
            }
            "L" | "LAST" | "ULTIMO" => {
                let alvo = self.ultimo_criado.last().copied();
                let existe = alvo.filter(|id| self.entidade_existe(mundo, *id));
                match existe {
                    Some(id) => {
                        self.pendente.somar(&[id]);
                        Some(format!("1 encontrado(s), {} no total.", self.pendente.ids.len()))
                    }
                    None => Some("Não há último objeto.".to_owned()),
                }
            }
            "P" | "PREVIOUS" | "ANTERIOR" => {
                let ids: Vec<_> = self
                    .anterior
                    .iter()
                    .copied()
                    .filter(|id| self.entidade_existe(mundo, *id))
                    .collect();
                if ids.is_empty() {
                    return Some("Não há seleção anterior.".to_owned());
                }
                let novos = self.pendente.somar(&ids);
                Some(format!(
                    "{} encontrado(s), {} no total.",
                    novos.len(),
                    self.pendente.ids.len()
                ))
            }
            "R" | "REMOVE" | "REMOVER" => {
                self.pendente.removendo = true;
                Some("Tire objetos:".to_owned())
            }
            "A" | "ADD" | "ADICIONAR" => {
                self.pendente.removendo = false;
                Some("Selecione objetos:".to_owned())
            }
            "U" | "UNDO" | "DESFAZER" => Some(if self.pendente.desfazer_ultima() {
                format!("{} no total.", self.pendente.ids.len())
            } else {
                "Nada a desfazer na seleção.".to_owned()
            }),
            "F" | "FENCE" | "CERCA" | "WP" | "WPOLYGON" | "CP" | "CPOLYGON" => Some(
                "A seleção por cerca e por polígono ainda não existe; use W (janela) ou C (cruzamento)."
                    .to_owned(),
            ),
            _ => None,
        }
    }

    fn entidade_existe(&self, mundo: &Mundo<'_>, id: Id<Entidade2D>) -> bool {
        let Some(doc) = self.documento_livre(mundo.projeto) else {
            return false;
        };
        self.cache_livre
            .as_ref()
            .is_some_and(|(_, c)| c.indice.entidade(doc, id).is_some())
    }
}
