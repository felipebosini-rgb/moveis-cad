//! Marcar e desmarcar blocos do modelo do arquiteto como marcenaria. Cada marca é um passo de
//! desfazer. Quem confere é o `modelo` e o índice da remessa; a tela só mostra o erro.

use modelo::{ConflitoDeMarca, Id, IndiceDeBlocos, ObjetoMalha, Remessa};
use vista3d::{ObjetoVista, PlanoDeCorte, Raio, ReferenciaObjeto};

use super::{Ferramenta, Sessao};
use crate::blocos_do_arquiteto::{
    ArvoreDeBlocos, GeometriaDosBlocos, bloco_do_no, nivel_inicial, no_nivel,
};
use crate::fita::{raio_caixa, raio_triangulo, retirado};
use crate::indice_da_malha::{IndiceDaMalha, entrada_do_raio, faixas_de, indice_do_objeto};
use crate::mouse::Modificadores;
use crate::selecao::{Contexto, ModoSelecao, Selecao};

/// Por que um bloco não foi marcado ou desmarcado.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ErroDeMarcar {
    /// O projeto está aberto só para leitura.
    SomenteLeitura,
    /// A remessa não está mais no projeto.
    RemessaInexistente,
    /// O índice de blocos da remessa não está lido ou não confere com ela.
    SemIndice,
    /// O bloco não existe no índice da remessa.
    BlocoInexistente,
    /// Um bloco que contém este, ou que está dentro dele, já está marcado. O nome dele.
    Conflito(String),
    /// A gravação do passo falhou. A mensagem vem do projeto.
    Falhou(String),
}

impl std::fmt::Display for ErroDeMarcar {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            ErroDeMarcar::SomenteLeitura => write!(f, "o projeto está aberto só para leitura"),
            ErroDeMarcar::RemessaInexistente => {
                write!(f, "o modelo do arquiteto não está mais no projeto")
            }
            ErroDeMarcar::SemIndice => {
                write!(f, "a lista de blocos deste modelo não está disponível")
            }
            ErroDeMarcar::BlocoInexistente => {
                write!(f, "este bloco não existe no modelo do arquiteto")
            }
            ErroDeMarcar::Conflito(nome) => {
                write!(f, "Já está marcado: {nome}. Desmarque antes.")
            }
            ErroDeMarcar::Falhou(motivo) => write!(f, "{motivo}"),
        }
    }
}

/// O nome do bloco para as mensagens e o desfazer: "bloco sem nome" se o nome está vazio.
fn nome_do_bloco(nome: &str) -> String {
    if nome.trim().is_empty() {
        "bloco sem nome".to_owned()
    } else {
        nome.to_owned()
    }
}

impl Sessao {
    /// Marca (`marcar = true`) ou desmarca o bloco como marcenaria, num passo de desfazer
    /// "Marcar <nome>" ou "Desmarcar <nome>". Repetir o que já está não faz nada. Marcar recusa com
    /// [`ErroDeMarcar::Conflito`] se um bloco que contém este, ou que está dentro dele, já está marcado.
    pub fn marcar_bloco(
        &mut self,
        remessa: Id<Remessa>,
        bloco: u32,
        marcar: bool,
    ) -> Result<(), ErroDeMarcar> {
        self.cancelar_arrasto_decoracao();
        if self.somente_leitura {
            return Err(ErroDeMarcar::SomenteLeitura);
        }
        let (nome, ja_marcado) = {
            let r = self
                .projeto
                .remessas()
                .obter(remessa)
                .ok_or(ErroDeMarcar::RemessaInexistente)?;
            let indice = self
                .indice_da_remessa(remessa)
                .ok_or(ErroDeMarcar::SemIndice)?;
            let dado = indice
                .blocos
                .get(bloco as usize)
                .ok_or(ErroDeMarcar::BlocoInexistente)?;
            if marcar && let Err(motivo) = indice.pode_marcar(&r.blocos_da_marcenaria, bloco) {
                let no_conflito = match motivo {
                    ConflitoDeMarca::NaoExiste => return Err(ErroDeMarcar::BlocoInexistente),
                    ConflitoDeMarca::AncestralMarcado(p)
                    | ConflitoDeMarca::DescendenteMarcado(p) => p,
                };
                let nome_do_conflito = indice
                    .blocos
                    .get(no_conflito as usize)
                    .map_or("", |b| b.nome.as_str());
                return Err(ErroDeMarcar::Conflito(nome_do_bloco(nome_do_conflito)));
            }
            (nome_do_bloco(&dado.nome), r.e_da_marcenaria(bloco))
        };
        if ja_marcado == marcar {
            return Ok(());
        }
        let texto = format!("{} {nome}", if marcar { "Marcar" } else { "Desmarcar" });
        self.aplicar_no_projeto(|projeto| {
            projeto.transacao(&texto, |tx| {
                if marcar {
                    tx.alterar(remessa, |r| {
                        if let Err(posicao) = r.blocos_da_marcenaria.binary_search(&bloco) {
                            r.blocos_da_marcenaria.insert(posicao, bloco);
                        }
                    })
                } else {
                    tx.desmarcar_bloco(remessa, bloco)
                }
            })
        })
        .map_err(ErroDeMarcar::Falhou)
    }
}

/// Até quanto (mm) um outro objeto atrás da referência ainda conta como empate, e ganha.
const EMPATE_DO_CLIQUE_MM: f64 = 2.0;
/// Folga para o arredondamento: 1 µm. O GLB guarda float de 32 bits, e a 800 mm isso já são cerca de 1e-5 mm.
const FOLGA_DE_ARREDONDAMENTO_MM: f64 = 1e-3;

/// Distância, ao longo de `raio`, da primeira face que ele acerta na malha do objeto e que o corte não
/// retirou, com o índice do triângulo. Frente e avesso contam os dois. Com empate exato de distância,
/// fica o menor índice de triângulo. Poda pelas faixas do índice da malha, como `atinge_objeto`.
fn primeira_face(
    corte: &Option<PlanoDeCorte>,
    raio: &Raio,
    o: &ObjetoVista,
    indice: Option<&IndiceDaMalha>,
) -> Option<(f64, usize)> {
    raio_caixa(raio, o.caixa.min, o.caixa.max)?;
    let faixas = faixas_de(
        indice.map(IndiceDaMalha::triangulos),
        o.malha.triangulos.len(),
        |c| entrada_do_raio(raio, c, 0.0).is_some(),
    );
    let mut melhor: Option<(f64, usize)> = None;
    for i in faixas.flatten() {
        let v = o.malha.vertices_do_triangulo(i);
        if v.iter().all(|q| retirado(corte, *q)) {
            continue;
        }
        let Some(t) = raio_triangulo(raio, &v) else {
            continue;
        };
        let ponto = [
            raio.origem[0] + raio.direcao[0] * t,
            raio.origem[1] + raio.direcao[1] * t,
            raio.origem[2] + raio.direcao[2] * t,
        ];
        if retirado(corte, ponto) {
            continue;
        }
        let ja_ha_melhor = match melhor {
            None => false,
            Some((bt, bi)) => bt < t || (bt == t && bi <= i),
        };
        if !ja_ha_melhor {
            melhor = Some((t, i));
        }
    }
    melhor
}

/// O bloco da peça que tem o triângulo `triangulo`: as peças cobrem a malha em ordem. Sem peça, ou com
/// um nó que não é bloco do índice, `None`.
fn bloco_da_face(o: &ObjetoVista, indice: &IndiceDeBlocos, triangulo: usize) -> Option<u32> {
    let k = o
        .pecas
        .partition_point(|p| (p.triangulos.end as usize) <= triangulo);
    let peca = o.pecas.get(k)?;
    bloco_do_no(indice, peca.no)
}

impl Sessao {
    /// O bloco do modelo do arquiteto que está na frente do pixel `(x, y)`. `None` se nada de remessa
    /// é acertado, se a referência não tem bloco nesse ponto, ou se outro objeto da cena está na frente
    /// (ou a até 2 mm atrás da referência: empate ganha o outro).
    pub fn bloco_sob_o_cursor(&mut self, x: f64, y: f64) -> Option<(Id<Remessa>, u32)> {
        let (largura, altura) = self.viewport;
        let raio = self.camera_vista().raio_do_pixel(x, y, largura, altura)?;
        let cena = self.cena();
        let indices = self.indices_da_cena(&cena);
        let corte = self.corte_3d();
        // A referência (malha de remessa) mais perto, com o bloco da face; e o mais perto dos outros.
        let mut referencia: Option<(f64, Id<Remessa>, Option<u32>)> = None;
        let mut outro: Option<f64> = None;
        for o in &cena.objetos {
            let indice = indice_do_objeto(&indices, o.id);
            let Some((t, triangulo)) = primeira_face(&corte, &raio, o, indice) else {
                continue;
            };
            match self.remessa_do_objeto(o) {
                Some(remessa) => {
                    let mais_perto = match referencia {
                        Some((bt, _, _)) => t < bt,
                        None => true,
                    };
                    if mais_perto {
                        let bloco = self
                            .indice_da_remessa(remessa)
                            .and_then(|ix| bloco_da_face(o, ix, triangulo));
                        referencia = Some((t, remessa, bloco));
                    }
                }
                None => outro = Some(outro.map_or(t, |m: f64| m.min(t))),
            }
        }
        let (t_ref, remessa, bloco) = referencia?;
        if outro.is_some_and(|t| t <= t_ref + EMPATE_DO_CLIQUE_MM + FOLGA_DE_ARREDONDAMENTO_MM) {
            return None;
        }
        bloco.map(|b| (remessa, b))
    }

    /// O bloco que está na frente do pixel `(x, y)` na malha `malha`, só dela: a primeira face que o raio
    /// acerta nessa malha, sem olhar os outros objetos nem o empate. `None` se o raio não acerta a malha,
    /// ou se a face não é de um bloco do índice da remessa.
    fn bloco_da_malha_no_pixel(
        &mut self,
        malha: Id<ObjetoMalha>,
        x: f64,
        y: f64,
    ) -> Option<(Id<Remessa>, u32)> {
        let (largura, altura) = self.viewport;
        let raio = self.camera_vista().raio_do_pixel(x, y, largura, altura)?;
        let cena = self.cena();
        let indices = self.indices_da_cena(&cena);
        let corte = self.corte_3d();
        let o = cena.objetos.iter().find(
            |o| matches!(o.referencia, ReferenciaObjeto::Decoracao { malha: m } if m == malha),
        )?;
        let indice = indice_do_objeto(&indices, o.id);
        let (_, triangulo) = primeira_face(&corte, &raio, o, indice)?;
        let (remessa, _) = self.projeto.remessa_da_malha(malha)?;
        let ix = self.indice_da_remessa(remessa)?;
        Some((remessa, bloco_da_face(o, ix, triangulo)?))
    }

    /// A remessa cuja malha é este objeto, se ele é a malha de uma remessa.
    fn remessa_do_objeto(&self, o: &ObjetoVista) -> Option<Id<Remessa>> {
        match o.referencia {
            ReferenciaObjeto::Decoracao { malha } => {
                self.projeto.remessa_da_malha(malha).map(|(id, _)| id)
            }
            _ => None,
        }
    }
}

/// O painel "Modelo do arquiteto" aberto. `nivel` é o pai cujos filhos estão na lista (`None` são as
/// raízes do arquivo); `escolhido` é um filho do nível, o bloco que a pessoa pegou. Estado da sessão:
/// não vai ao arquivo nem ao desfazer.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct BlocosAbertos {
    pub(super) remessa: Id<Remessa>,
    pub(super) nivel: Option<u32>,
    pub(super) escolhido: Option<u32>,
    /// O nível inicial do índice, calculado ao abrir: o Esc e a situação não refazem a árvore.
    pub(super) inicial: Option<u32>,
    /// A geometria dos blocos do índice, calculada ao abrir.
    pub(super) geometria: GeometriaDosBlocos,
}

/// Como está o painel aberto, para a tela e para os testes.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SituacaoDosBlocos {
    /// A remessa que o painel mostra.
    pub remessa: Id<Remessa>,
    /// O pai cujos filhos estão na lista; `None` são as raízes.
    pub nivel: Option<u32>,
    /// O bloco escolhido, filho do nível.
    pub escolhido: Option<u32>,
    /// Se o nível não é o inicial: dá para subir.
    pub pode_subir: bool,
}

/// O texto da recusa de clique com o painel fechado sobre a malha travada.
const TEXTO_DO_PAINEL_FECHADO: &str = "Este é o modelo do arquiteto. No menu Exibir, abra Modelo do arquiteto para escolher um bloco.";

impl Sessao {
    /// Abre o painel na remessa, no nível inicial e sem bloco escolhido. Falso, e nada muda, se a
    /// remessa não existe. Já aberto na mesma remessa: nada muda, verdadeiro.
    pub fn abrir_blocos(&mut self, remessa: Id<Remessa>) -> bool {
        if self.projeto.remessas().obter(remessa).is_none() {
            return false;
        }
        if self
            .blocos_abertos
            .as_deref()
            .is_some_and(|a| a.remessa == remessa)
        {
            return true;
        }
        // A malha de remessa que está na seleção comum sai dela ao abrir o painel: uma coisa por vez.
        let malha_selecionada = self.projeto.remessas().iter().any(|(_, rem)| {
            rem.malha
                .is_some_and(|m| self.selecao.contem(crate::selecao::Item::Decoracao(m)))
        });
        if malha_selecionada {
            self.selecao = Selecao::default();
        }
        let (inicial, geometria) = match self.indice_da_remessa(remessa) {
            Some(indice) => (
                nivel_inicial(&ArvoreDeBlocos::nova(indice)),
                GeometriaDosBlocos::nova(indice),
            ),
            None => (None, GeometriaDosBlocos::default()),
        };
        self.blocos_abertos = Some(Box::new(BlocosAbertos {
            remessa,
            nivel: inicial,
            escolhido: None,
            inicial,
            geometria,
        }));
        if self.mensagem == TEXTO_DO_PAINEL_FECHADO {
            self.mensagem.clear();
        }
        true
    }

    /// Fecha o painel.
    pub fn fechar_blocos(&mut self) {
        self.blocos_abertos = None;
        self.destaques_do_bloco = None;
    }

    /// Como está o painel aberto; `None` se está fechado.
    pub fn blocos_abertos(&self) -> Option<SituacaoDosBlocos> {
        let aberto = self.blocos_abertos.as_deref()?;
        Some(SituacaoDosBlocos {
            remessa: aberto.remessa,
            nivel: aberto.nivel,
            escolhido: self.escolhido_em_vigor(),
            pode_subir: aberto.nivel != aberto.inicial,
        })
    }

    /// Escolhe o bloco pela lista: o nível vai para o pai dele, e ele vira o escolhido. Falso, e nada
    /// muda, se o bloco não está abaixo do nível inicial (a raiz e o grupo que embrulha tudo). Limpa a
    /// seleção comum.
    pub fn escolher_bloco(&mut self, bloco: u32) -> bool {
        let Some(remessa) = self.blocos_abertos.as_deref().map(|a| a.remessa) else {
            return false;
        };
        let Some(indice) = self.indice_da_remessa(remessa).cloned() else {
            return false;
        };
        let arvore = ArvoreDeBlocos::nova(&indice);
        if no_nivel(&arvore, bloco, nivel_inicial(&arvore)).is_none() {
            return false;
        }
        let Some(pai) = indice.blocos.get(bloco as usize).map(|b| b.pai) else {
            return false;
        };
        self.por_no_painel(pai, Some(bloco));
        self.selecao = Selecao::default();
        true
    }

    /// Sobe um nível: o nível de agora vira o escolhido, e o nível passa a ser o pai dele. No nível
    /// inicial, falso e nada muda.
    pub fn subir_de_nivel(&mut self) -> bool {
        let Some((remessa, nivel, inicial)) = self
            .blocos_abertos
            .as_deref()
            .map(|a| (a.remessa, a.nivel, a.inicial))
        else {
            return false;
        };
        let Some(nivel) = nivel else {
            return false;
        };
        if Some(nivel) == inicial {
            return false;
        }
        let Some(pai) = self
            .indice_da_remessa(remessa)
            .and_then(|i| i.blocos.get(nivel as usize))
            .map(|b| b.pai)
        else {
            return false;
        };
        self.por_no_painel(pai, Some(nivel));
        self.selecao = Selecao::default();
        true
    }

    /// Fecha o painel se a remessa aberta não existe mais no projeto.
    pub(crate) fn fechar_blocos_sem_remessa(&mut self) {
        let sumiu = self
            .blocos_abertos
            .as_deref()
            .is_some_and(|a| self.projeto.remessas().obter(a.remessa).is_none());
        if sumiu {
            self.blocos_abertos = None;
            self.destaques_do_bloco = None;
        }
    }

    /// Põe o nível e o escolhido do painel aberto. Fechado, não faz nada.
    fn por_no_painel(&mut self, nivel: Option<u32>, escolhido: Option<u32>) {
        if let Some(aberto) = self.blocos_abertos.as_deref_mut() {
            aberto.nivel = nivel;
            aberto.escolhido = escolhido;
        }
    }

    /// Tira o bloco escolhido do painel, e fica no mesmo nível.
    pub(super) fn sair_do_escolhido(&mut self) {
        if let Some(aberto) = self.blocos_abertos.as_deref_mut() {
            aberto.escolhido = None;
        }
    }

    /// Se a seleção comum tem algo: itens selecionados, ou um contexto que não é a raiz. A conta que o Esc
    /// de sempre usa.
    fn seleciona_algo(&self) -> bool {
        !self.selecao.e_vazia() || self.selecao.contexto() != Contexto::Raiz
    }

    /// O bloco escolhido que vale agora: o do painel, se a seleção comum não tem nada; senão `None`. Uma coisa
    /// por vez: com outra coisa selecionada, o bloco fica guardado, mas não aparece, não tem realce e o Esc
    /// não o trata. `None` com o painel fechado.
    pub(super) fn escolhido_em_vigor(&self) -> Option<u32> {
        let escolhido = self.blocos_abertos.as_deref()?.escolhido;
        if self.seleciona_algo() {
            None
        } else {
            escolhido
        }
    }

    /// A regra das ações de painel vale na ferramenta de seleção, sem edição livre e sem edição do móvel.
    fn painel_atende(&self) -> bool {
        self.ferramenta == Ferramenta::Selecionar
            && self.edicao_livre.is_none()
            && self.edicao_movel.is_none()
    }

    /// A malha do objeto sob o id da imagem, se ele é uma decoração (malha de remessa, no caso).
    fn malha_do_id(&mut self, id: u32) -> Option<Id<ObjetoMalha>> {
        match self.objeto_do_id(id)? {
            ReferenciaObjeto::Decoracao { malha } => Some(malha),
            _ => None,
        }
    }

    /// Regra 3: com o painel fechado, a malha de remessa travada conta como fundo e a barra explica
    /// como abrir o modelo do arquiteto. `false` se o id não é travada.
    fn travada_com_painel_fechado(&mut self, id: u32) -> bool {
        let Some(malha) = self.malha_do_id(id) else {
            return false;
        };
        if !self.referencia_travada(malha) {
            return false;
        }
        self.mensagem = TEXTO_DO_PAINEL_FECHADO.to_owned();
        true
    }

    /// A malha de remessa (travada ou não) sob o id da imagem. `None` se o id é outra coisa, ou 0.
    fn malha_de_remessa_do_id(&mut self, id: u32) -> Option<Id<ObjetoMalha>> {
        let malha = self.malha_do_id(id)?;
        self.e_do_arquiteto(malha).then_some(malha)
    }

    /// Com o painel aberto, a malha de remessa sob o id conta como fundo. `false` se o id não é remessa.
    fn fundo_se_do_arquiteto(&mut self, id: u32, mods: Modificadores) -> bool {
        let Some(malha) = self.malha_do_id(id) else {
            return false;
        };
        if !self.e_do_arquiteto(malha) {
            return false;
        }
        self.selecao
            .clicar(None, ModoSelecao::dos_modificadores(mods));
        true
    }

    /// Regra 2: clique com o painel aberto sobre um bloco. Abre a remessa se é outra; o escolhido vira o
    /// filho do nível sob o cursor, ou, se não há, o nível volta ao inicial. Limpa a seleção comum.
    fn escolher_sob_o_cursor(&mut self, remessa: Id<Remessa>, bloco: u32) {
        if !self.abrir_blocos(remessa) {
            return;
        }
        let Some(indice) = self.indice_da_remessa(remessa).cloned() else {
            return;
        };
        let arvore = ArvoreDeBlocos::nova(&indice);
        let Some(agora) = self.blocos_abertos.as_deref().map(|a| a.nivel) else {
            return;
        };
        let (nivel, escolhido) = match no_nivel(&arvore, bloco, agora) {
            Some(filho) => (agora, Some(filho)),
            None => {
                let inicial = nivel_inicial(&arvore);
                (inicial, no_nivel(&arvore, bloco, inicial))
            }
        };
        self.por_no_painel(nivel, escolhido);
        self.selecao = Selecao::default();
    }

    /// Regra 4: duplo clique sobre o bloco que é filho do escolhido (com o nível no escolhido). O nível
    /// vai para o escolhido, e o escolhido para esse filho. Sem filho, nada muda. `true` se a regra
    /// valeu; `false` se o clique é outro caso.
    fn descer_ate_o_escolhido(&mut self, remessa: Id<Remessa>, bloco: u32) -> bool {
        let Some((aberta, nivel)) = self.blocos_abertos.as_deref().map(|a| (a.remessa, a.nivel))
        else {
            return false;
        };
        let Some(escolhido) = self.escolhido_em_vigor() else {
            return false;
        };
        if aberta != remessa {
            return false;
        }
        let Some(indice) = self.indice_da_remessa(remessa).cloned() else {
            return false;
        };
        let arvore = ArvoreDeBlocos::nova(&indice);
        if no_nivel(&arvore, bloco, nivel) != Some(escolhido) {
            return false;
        }
        if let Some(filho) = no_nivel(&arvore, bloco, Some(escolhido)) {
            self.por_no_painel(Some(escolhido), Some(filho));
            self.selecao = Selecao::default();
        }
        true
    }

    /// Clique com a ferramenta de seleção no pixel `(x, y)`, sobre o objeto `id` (`Sessao::clicar_em`).
    /// `true` se as regras do painel resolveram o clique; `false` para seguir o clique de sempre. Com o
    /// painel aberto, o id decide: malha de remessa escolhe pelo bloco da primeira face que o raio acerta
    /// nela; outro id, ou 0, solta o escolhido e segue o clique de sempre.
    pub(crate) fn clicar_nos_blocos(
        &mut self,
        id: u32,
        x: f64,
        y: f64,
        mods: Modificadores,
    ) -> bool {
        if !self.painel_atende() {
            return false;
        }
        if self.linha_livre_na_frente((x, y)).is_some() {
            self.sair_do_escolhido();
            return false;
        }
        if self.blocos_abertos.is_none() {
            if !self.travada_com_painel_fechado(id) {
                return false;
            }
            self.selecao
                .clicar(None, ModoSelecao::dos_modificadores(mods));
            return true;
        }
        let Some(malha) = self.malha_de_remessa_do_id(id) else {
            self.sair_do_escolhido();
            return false;
        };
        match self.bloco_da_malha_no_pixel(malha, x, y) {
            Some((remessa, bloco)) => {
                self.escolher_sob_o_cursor(remessa, bloco);
                true
            }
            None => {
                self.sair_do_escolhido();
                self.fundo_se_do_arquiteto(id, mods)
            }
        }
    }

    /// Duplo clique no pixel `(x, y)` (`Sessao::duplo_clique_em`): regra 4 com o painel aberto, e a
    /// regra 3 com ele fechado. O id decide, como no clique. `false` para seguir o duplo clique de sempre.
    pub(crate) fn duplo_nos_blocos(&mut self, id: u32, x: f64, y: f64) -> bool {
        if !self.painel_atende() {
            return false;
        }
        if self.linha_livre_na_frente((x, y)).is_some() {
            self.sair_do_escolhido();
            return false;
        }
        if self.blocos_abertos.is_none() {
            if !self.travada_com_painel_fechado(id) {
                return false;
            }
            self.selecao.duplo_clique(None);
            return true;
        }
        let Some(malha) = self.malha_de_remessa_do_id(id) else {
            self.sair_do_escolhido();
            return false;
        };
        match self.bloco_da_malha_no_pixel(malha, x, y) {
            Some((remessa, bloco)) => {
                if !self.descer_ate_o_escolhido(remessa, bloco) {
                    self.escolher_sob_o_cursor(remessa, bloco);
                }
                true
            }
            None => {
                self.sair_do_escolhido();
                self.fundo_se_do_arquiteto(id, Modificadores::default())
            }
        }
    }

    /// Duplo clique sem pixel (`Sessao::duplo_clique`): só a regra 3, com o painel fechado.
    pub(crate) fn duplo_sem_pixel_com_painel_fechado(&mut self, id: u32) -> bool {
        if self.blocos_abertos.is_some()
            || !self.painel_atende()
            || !self.travada_com_painel_fechado(id)
        {
            return false;
        }
        self.selecao.duplo_clique(None);
        true
    }

    /// Esc com a ferramenta de seleção (`Sessao::tecla_esc`). Sem bloco escolhido, com itens selecionados
    /// ou fora da raiz, é o Esc de sempre: solta a seleção, e o próximo sobe. Fora do nível inicial, sobe
    /// um nível; no nível inicial, solta o bloco escolhido. `false` se nada disso vale.
    pub(crate) fn esc_nos_blocos(&mut self) -> bool {
        if !self.painel_atende() {
            return false;
        }
        let Some((nivel, inicial)) = self.blocos_abertos.as_deref().map(|a| (a.nivel, a.inicial))
        else {
            return false;
        };
        let escolhido = self.escolhido_em_vigor();
        if escolhido.is_none() && self.seleciona_algo() {
            return false;
        }
        if nivel != inicial {
            return self.subir_de_nivel();
        }
        if escolhido.is_none() {
            return false;
        }
        self.por_no_painel(nivel, None);
        true
    }

    /// A caixa de seleção pega a malha do modelo do arquiteto só se ela está destravada e o painel
    /// está fechado. Outra malha, sempre.
    pub(crate) fn caixa_alcanca_decoracao(&self, malha: Id<ObjetoMalha>) -> bool {
        !self.e_do_arquiteto(malha)
            || (self.blocos_abertos.is_none() && !self.referencia_travada(malha))
    }
}
