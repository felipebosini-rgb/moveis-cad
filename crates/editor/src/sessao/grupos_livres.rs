//! Agrupar, desagrupar e escolher o grupo todo na sessão do modelo livre (etapa 2E, PR 6b). Os botões e as teclas são
//! do 6c. As contas (de que P é cada alvo, o que P tem dentro) são puras, sobre `AlvosLivres`; a gravação passa por
//! `gravar_acao_livre`, como o apagar, e cada operação que muda vira um passo de histórico.
//!
//! - **Tudo do grupo (P)**: as faces, instâncias e linhas soltas de P que estão nos alvos visíveis. Linha macia não se
//!   escolhe, então não entra.
//! - **Recusa**: o que não muda nada avisa e não cria passo.

use std::collections::{BTreeMap, BTreeSet};

use modelo::Transformacao;
use modelo_livre::agrupar::{ErroDesagrupar, agrupar, desagrupar, tirar_do_grupo};
use modelo_livre::grupos::{Bloqueio, FiltroDeGrupo, bloqueio_do_grupo, expandir_grupo};
use modelo_livre::{AlvoRef, AlvosLivres, DVec3, ModeloLivre};
use vista3d::Linha3d;

use crate::escolha::RegraDeGrupo;
use crate::inferencia::AlvoDaCaptura;

use super::desenho_livre::PRAZO_DA_ACAO;
use super::edicao_livre::cantos_no_mundo;
use super::{Ferramenta, Sessao};

/// A frase de quem clica num grupo fechado sem a regra de grupo aberta (Puxar, Contorno, borracha).
pub(crate) const FRASE_GRUPO_FECHADO: &str =
    "Grupo fechado: com Selecionar, duplo clique abre o grupo.";

/// A frase de quem mexe em algo que não é do grupo aberto.
pub(crate) const FRASE_FORA_DO_GRUPO: &str =
    "Isso está fora do grupo aberto. Para sair dele, feche o grupo.";

/// A frase da recusa de Puxar, Contorno e borracha: com grupo aberto, a de fora dele; senão, a do grupo fechado.
pub(crate) fn frase_de_recusa(regra: RegraDeGrupo) -> &'static str {
    match regra {
        RegraDeGrupo::Aberto(_) => FRASE_FORA_DO_GRUPO,
        RegraDeGrupo::Desligada | RegraDeGrupo::Fechados => FRASE_GRUPO_FECHADO,
    }
}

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

/// Troca cada `Grupo(p)` pelo que `expandir_grupo` dá (com o oculto e as linhas macias), para as operações que só
/// aceitam peça. Devolve a lista e os `p` trocados, sem repetir. Sem `Grupo`, a lista volta igual e vazio, sem custo.
pub(crate) fn expandir_para_operar(m: &ModeloLivre, alvos: &[AlvoRef]) -> (Vec<AlvoRef>, Vec<u32>) {
    if !alvos.iter().any(|a| matches!(a, AlvoRef::Grupo(_))) {
        return (alvos.to_vec(), Vec::new());
    }
    let mut saida: Vec<AlvoRef> = Vec::new();
    let mut vistos: BTreeSet<AlvoRef> = BTreeSet::new();
    let mut grupos: Vec<u32> = Vec::new();
    for alvo in alvos {
        let trocados = match alvo {
            AlvoRef::Grupo(p) => {
                if !grupos.contains(p) {
                    grupos.push(*p);
                }
                expandir_grupo(m.modelo(), *p)
            }
            outro => vec![*outro],
        };
        for a in trocados {
            if vistos.insert(a) {
                saida.push(a);
            }
        }
    }
    (saida, grupos)
}

/// Algum `p` de `grupos` tem peça bloqueada dentro. Grupo bloqueado por si (`Bloqueio::Grupo`) fica para a recusa
/// que a operação já faz.
pub(crate) fn peca_bloqueada_dentro(m: &ModeloLivre, grupos: &[u32]) -> bool {
    grupos
        .iter()
        .any(|p| bloqueio_do_grupo(m.modelo(), *p) == Some(Bloqueio::PecaDentro))
}

/// Alguma face de `todos` (a lista expandida dos grupos) não está em `AlvosLivres`, que é o que a tela escolhe: é peça
/// oculta (grupo, um de cima ou etiqueta ocultos). Componente fica de fora: não entra no Juntar e continua no grupo,
/// oculto ou não. Linha também: a macia não se escolhe, e a solta tem recusa própria do Juntar.
pub(crate) fn peca_oculta_dentro(m: &ModeloLivre, todos: &[AlvoRef]) -> bool {
    let visiveis = AlvosLivres::de_modelo(m);
    todos
        .iter()
        .any(|a| matches!(a, AlvoRef::Face(_)) && !visiveis.contem(*a))
}

/// Os grupos de `a` e depois os de `b`, sem repetir, na ordem.
pub(crate) fn sem_repetir(a: &[u32], b: &[u32]) -> Vec<u32> {
    let mut saida: Vec<u32> = Vec::new();
    for g in a.iter().chain(b) {
        if !saida.contains(g) {
            saida.push(*g);
        }
    }
    saida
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

/// O fim da frase das peças que encostam em outra e continuam separadas (`separadas`). Vazio se nenhuma.
fn fim_das_separadas(separadas: usize) -> String {
    match separadas {
        0 => String::new(),
        1 => " 1 peça encosta em outra e continua separada. Para unir, use o Juntar.".to_owned(),
        n => {
            format!(" {n} peças encostam em outras e continuam separadas. Para unir, use o Juntar.")
        }
    }
}

/// A frase do Desagrupar: quantos grupos saíram e quantas peças continuam grupo porque encostam em outra.
fn frase_do_desagrupar(grupos: usize, separadas: usize) -> String {
    let base = if grupos == 1 {
        "Grupo desfeito.".to_owned()
    } else {
        format!("{grupos} grupos desfeitos.")
    };
    format!("{base}{}", fim_das_separadas(separadas))
}

/// A frase do Desagrupar com grupo aberto: quantas peças saíram de P.
fn frase_do_tirar(pecas: usize, separadas: usize) -> String {
    let base = if pecas == 1 {
        "1 peça saiu do grupo.".to_owned()
    } else {
        format!("{pecas} peças saíram do grupo.")
    };
    format!("{base}{}", fim_das_separadas(separadas))
}

/// Frase para quando nenhuma peça escolhida é de P, com o grupo aberto.
const FRASE_ESCOLHA_PARA_TIRAR: &str =
    "Escolha as peças para tirar do grupo, ou feche o grupo para desagrupar tudo.";

/// A frase da recusa de tirar peças de P: sem peça de P escolhida, a que pede a escolha.
fn mensagem_de_tirar(erro: &ErroDesagrupar) -> String {
    match erro {
        ErroDesagrupar::NadaEscolhido => FRASE_ESCOLHA_PARA_TIRAR.to_owned(),
        outro => outro.to_string(),
    }
}

impl Sessao {
    /// Agrupa o que está escolhido num grupo do usuário novo, num passo ("Agrupar"). Depois, a escolha é o grupo
    /// inteiro. Escolha vazia avisa. Com uma operação em andamento, não faz nada.
    pub fn agrupar_escolhidos_livres(&mut self) {
        // Operação no meio (Puxar, Mover...) manda: G não diz nada e não solta a peça (item 3 do G4).
        if self.operacao_em_andamento() {
            return;
        }
        // Com grupo aberto, não há grupo dentro de grupo: nada muda e a frase diz para fechar (G4a).
        if self.grupo_em_edicao().is_some() {
            self.mensagem = "Feche o grupo para agrupar. Não há grupo dentro de grupo.".to_owned();
            self.guardar_aviso_do_comando();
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
                // Com a chave, a escolha vira o grupo novo (`Grupo(novo)`); sem ela, as faces do grupo, como antes.
                let nova = if self.clique_em_grupo {
                    BTreeSet::from([AlvoRef::Grupo(feito.grupo)])
                } else {
                    juntos
                };
                if let Some(e) = self.edicao_livre.as_mut() {
                    e.escolhidos = nova;
                }
                self.mensagem = frase_do_agrupar(feito.pecas, feito.linhas);
                self.guardar_aviso_do_comando();
            }
        }
    }

    /// Desfaz os grupos do usuário da escolha, num passo ("Desagrupar"). A escolha fica vazia. Sem grupo na escolha,
    /// avisa. Com uma operação em andamento, não faz nada.
    pub fn desagrupar_escolhidos_livres(&mut self) {
        // Operação no meio (Puxar, Mover...) manda: nada muda e a mensagem fica como está (item 3 do G4).
        if self.operacao_em_andamento() {
            return;
        }
        // Com grupo aberto, tira de P só as peças escolhidas (G6b); o resto de P fica como está.
        if let Some(p) = self.grupo_em_edicao() {
            self.tirar_escolhidas_do_grupo_aberto(p);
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

    /// Com grupo aberto P, tira de P as peças escolhidas, num passo "Desagrupar" (G6b). Sem peça de P escolhida, avisa e
    /// não muda nada. O resto de P fica como está; a escolha fica vazia.
    fn tirar_escolhidas_do_grupo_aberto(&mut self, p: u32) {
        let Some(objeto) = self.editando_livre() else {
            return;
        };
        let alvos = self.escolhidos_livres();
        let resultado = self.gravar_acao_livre(objeto, "Desagrupar", |m| {
            tirar_do_grupo(m, p, &alvos, Some(PRAZO_DA_ACAO))
                .map(|t| (t, true))
                .map_err(|erro| mensagem_de_tirar(&erro))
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
                self.mensagem = frase_do_tirar(feito.pecas, feito.separadas);
                self.guardar_aviso_do_comando();
            }
        }
    }

    /// Soma à escolha tudo o que há nos grupos do usuário que ela toca. Não cria passo. Sem grupo, não faz nada.
    pub fn escolher_o_grupo_todo(&mut self) {
        // Com a chave, o clique e a caixa já escolhem o grupo inteiro (`Grupo(P)`): este comando não faz nada.
        if self.clique_em_grupo || self.operacao_em_andamento() {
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

impl Sessao {
    /// Liga ou desliga a chave do grupo fechado (G3b). Mudar a chave esquece a captura guardada e a conta das
    /// superfícies, para a marca e a escolha se refazerem. Desligar tira os `Grupo` da escolha: sem a chave, o grupo
    /// não é alvo.
    pub fn definir_clique_em_grupo(&mut self, ligado: bool) {
        // Sem a chave não há grupo aberto: desligar fecha o que estiver aberto.
        if !ligado {
            self.fechar_grupo();
        }
        self.clique_em_grupo = ligado;
        self.esquecer_contas_do_grupo(!ligado);
        self.sincronizar_edicao_livre();
    }

    /// A chave do grupo fechado está ligada: o clique e a caixa escolhem o grupo do usuário inteiro.
    pub fn clique_em_grupo(&self) -> bool {
        self.clique_em_grupo
    }

    /// A regra de grupo do clique e da caixa: sem a chave, `Desligada`; com a chave, `Aberto(P)` se há grupo aberto e
    /// `Fechados` se não há.
    pub(crate) fn regra_de_grupo(&self) -> RegraDeGrupo {
        if !self.clique_em_grupo {
            return RegraDeGrupo::Desligada;
        }
        match self.grupo_em_edicao() {
            Some(p) => RegraDeGrupo::Aberto(p),
            None => RegraDeGrupo::Fechados,
        }
    }

    /// O filtro de grupo do desenho e da cópia (G5a): sem a chave, `Tudo` (o de sempre); com a chave, `NenhumAberto`
    /// se não há grupo aberto e `Aberto(P)` se há.
    pub(crate) fn filtro_de_grupo(&self) -> FiltroDeGrupo {
        match self.regra_de_grupo() {
            RegraDeGrupo::Desligada => FiltroDeGrupo::Tudo,
            RegraDeGrupo::Fechados => FiltroDeGrupo::NenhumAberto,
            RegraDeGrupo::Aberto(p) => FiltroDeGrupo::Aberto(p),
        }
    }
}

/// A caixa com a chave do grupo fechado (G3b). Um achado de um grupo do usuário P sai, e entra `Grupo(P)`. Da direita
/// para a esquerda (`janela` falso), `Grupo(P)` entra sempre que P tem achado. Da esquerda para a direita, só entra
/// se P não tem parte visível de fora da caixa (`fora`). O achado comum fica como está.
pub(crate) fn trocar_por_grupos(
    alvos: &AlvosLivres,
    achados: Vec<AlvoRef>,
    fora: &BTreeSet<u32>,
    janela: bool,
) -> Vec<AlvoRef> {
    let mut saida = Vec::new();
    let mut tocados: BTreeSet<u32> = BTreeSet::new();
    for a in achados {
        match alvos.grupo_de_cima(a) {
            Some(p) => {
                tocados.insert(p);
            }
            None => saida.push(a),
        }
    }
    for p in tocados {
        if !janela || !fora.contains(&p) {
            saida.push(AlvoRef::Grupo(p));
        }
    }
    saida
}

/// Cor da caixa do grupo escolhido (ou pego pelo Mover), e a do grupo só sob o cursor (G3d).
const COR_DO_GRUPO_ESCOLHIDO: [u8; 4] = [30, 100, 255, 255];
const COR_DO_GRUPO_SOB_CURSOR: [u8; 4] = [130, 170, 255, 255];

/// As 12 arestas da caixa de `p` no mundo, 1 mm maior para cada lado (a linha não cai dentro da face). Vazia se P não
/// tem caixa. A caixa do grupo está em metros, no sistema do objeto.
fn caixa_do_grupo(alvos: &AlvosLivres, t: &Transformacao, p: u32, cor: [u8; 4]) -> Vec<Linha3d> {
    let Some((lo, hi)) = alvos.grupos.grupo(p).and_then(|g| g.caixa) else {
        return Vec::new();
    };
    let folga = DVec3::splat(0.001);
    let cantos = cantos_no_mundo(t, lo - folga, hi + folga);
    let mut linhas = Vec::with_capacity(12);
    for i in 0..8 {
        for bit in [1usize, 2, 4] {
            if i & bit == 0 {
                linhas.push(Linha3d {
                    a: cantos[i],
                    b: cantos[i | bit],
                    cor,
                });
            }
        }
    }
    linhas
}

impl Sessao {
    /// As caixas dos grupos fechados (G3d, passo 2), só com a chave. Cheia nos `Grupo` escolhidos e na pegada
    /// temporária do Mover. Clara no grupo sob o cursor que não está escolhido: com o Selecionar, o alvo da captura;
    /// com Mover, Girar ou Escala sem escolha, o que eles pegariam. Vazia sem objeto em edição.
    pub fn linhas_dos_grupos(&self) -> Vec<Linha3d> {
        if !self.clique_em_grupo {
            return Vec::new();
        }
        let Some(objeto) = self.editando_livre() else {
            return Vec::new();
        };
        let (Some(malha), Some(o), Some(e)) = (
            self.malhas_livres.get(&objeto),
            self.projeto.modelos_livres().obter(objeto),
            self.edicao_livre.as_ref(),
        ) else {
            return Vec::new();
        };
        let t = vista3d::cena::posicao_do_modelo_livre(&self.projeto, o);
        let pegada: Vec<AlvoRef> = e
            .transformar
            .pegada
            .as_deref()
            .filter(|p| p.temporaria)
            .map(|p| p.alvos.clone())
            .unwrap_or_default();
        let cheios: BTreeSet<u32> = e
            .escolhidos
            .iter()
            .chain(pegada.iter())
            .filter_map(|a| match a {
                AlvoRef::Grupo(p) => Some(*p),
                _ => None,
            })
            .collect();
        let sob: BTreeSet<AlvoRef> = if self.ferramenta == Ferramenta::Selecionar {
            self.captura_livre()
                .and_then(|c| match &c.alvo {
                    AlvoDaCaptura::DoObjeto(a) => Some(*a),
                    _ => None,
                })
                .into_iter()
                .collect()
        } else if e.escolhidos.is_empty() {
            e.transformar.sob_o_cursor.clone()
        } else {
            BTreeSet::new()
        };
        let mut linhas = Vec::new();
        for p in &cheios {
            linhas.extend(caixa_do_grupo(&malha.alvos, &t, *p, COR_DO_GRUPO_ESCOLHIDO));
        }
        for a in &sob {
            if let AlvoRef::Grupo(p) = a
                && !cheios.contains(p)
            {
                linhas.extend(caixa_do_grupo(
                    &malha.alvos,
                    &t,
                    *p,
                    COR_DO_GRUPO_SOB_CURSOR,
                ));
            }
        }
        linhas
    }
}

impl Sessao {
    /// O grupo do usuário aberto (G4a), se há. Sem modo, ou com a chave desligada, não há.
    pub fn grupo_em_edicao(&self) -> Option<u32> {
        self.edicao_livre.as_ref().and_then(|e| e.grupo_em_edicao)
    }

    /// Zera o que está no meio (inferência, desenho, puxar, offset, Mover, Girar e Escala, caixa de medidas e a captura),
    /// sem gravar nem criar passo. Abrir e fechar o grupo trocam a escolha: o que estava pendente não vale mais.
    pub(crate) fn largar_operacoes(&mut self) {
        let Some(e) = self.edicao_livre.as_mut() else {
            return;
        };
        e.inferencia = Default::default();
        e.desenho = Default::default();
        e.puxar = Default::default();
        e.offset = Default::default();
        e.transformar = Default::default();
        e.caixa.limpar();
        self.esquecer_contas_do_grupo(false);
    }

    /// Abre o grupo `p` (G4a): só com a chave, e com `p` na tabela. Grupo bloqueado não abre: a escolha vira `{Grupo(p)}`
    /// e a frase diz por quê. Abrir zera a escolha e a base da sequência.
    pub fn abrir_grupo(&mut self, p: u32) {
        if !self.clique_em_grupo {
            return;
        }
        let Some(objeto) = self.editando_livre() else {
            return;
        };
        // Depois de um desfazer, a malha só se refaz no próximo desenho: aqui ela tem de ser a de agora.
        self.atualizar_malhas_livres();
        let Some(malha) = self.malhas_livres.get(&objeto) else {
            return;
        };
        if !malha.alvos.contem(AlvoRef::Grupo(p)) {
            return;
        }
        let bloqueado = self
            .modelo_da_edicao()
            .and_then(|m| bloqueio_do_grupo(m.modelo(), p));
        if bloqueado == Some(Bloqueio::Grupo) {
            if let Some(e) = self.edicao_livre.as_mut() {
                e.escolhidos = BTreeSet::from([AlvoRef::Grupo(p)]);
            }
            self.mensagem = "Grupo bloqueado.".to_owned();
            return;
        }
        self.largar_operacoes();
        if let Some(e) = self.edicao_livre.as_mut() {
            e.escolhidos.clear();
            e.base_da_sequencia.clear();
            e.grupo_em_edicao = Some(p);
        }
        self.mensagem.clear();
    }

    /// Fecha o grupo aberto (G4a): a escolha fica `{Grupo(p)}`. Sem grupo aberto, não faz nada.
    pub fn fechar_grupo(&mut self) {
        let Some(p) = self.grupo_em_edicao() else {
            return;
        };
        // A frase de quem estava com o grupo aberto não vale depois de fechar (item 2 do G4).
        self.mensagem.clear();
        self.largar_operacoes();
        if let Some(e) = self.edicao_livre.as_mut() {
            e.grupo_em_edicao = None;
            e.escolhidos = BTreeSet::from([AlvoRef::Grupo(p)]);
            e.base_da_sequencia = e.escolhidos.clone();
        }
    }

    /// Abre o grupo quando a escolha é um grupo só (`Grupo(p)`). Senão, não faz nada.
    pub fn abrir_grupo_escolhido(&mut self) {
        if let [AlvoRef::Grupo(p)] = self.escolhidos_livres().as_slice() {
            let p = *p;
            self.abrir_grupo(p);
        }
    }
}
