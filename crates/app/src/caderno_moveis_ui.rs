//! O "Caderno dos móveis" pela janela (D8, M6b): a pessoa escolhe os móveis e o que cada um mostra (externa,
//! interna, corte e os dois quadros), vê a prévia das pranchas que saem, aplica e exporta o PDF. A conta mora
//! no `editor` (`Sessao::preparar_caderno_dos_moveis`, `TrabalhoDoCadernoDosMoveis::executar` e
//! `aplicar_caderno_dos_moveis_pronto`); aqui ficam a tela, as opções (`caderno-moveis.json`), a prévia em
//! segundo plano e as mensagens. A tela fica em `ui/caderno_moveis.slint`.
//!
//! A prévia roda numa thread com nome. Cada pedido tem número, e só a resposta do número da última mudança
//! vale; uma thread por vez (a [`Fila`]: o pedido que chega com uma rodando fica no lugar do que esperava).
//! Um pânico ou uma thread que não sobe vira "Prévia não calculada: …".
//!
//! Gancho de captura (só em compilação de teste, como o de `completar_ui.rs`): `AXIORDOS_TESTE_CADERNO_MOVEIS`
//! com `abrir` (abre a tela), `abrir-aplicar` (abre e aplica quando a prévia fica pronta),
//! `abrir-aplicar-exportar` (aplica e depois abre o diálogo de exportar o PDF, com as pranchas do caderno) e
//! `calculando` (abre a tela sem começar a conta, para ver "Calculando a prévia…" parado).

use std::collections::BTreeSet;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use cad2d::caderno::{
    self, ConfigDaVista, EscalaPedida, FolhaPedida, OpcoesDoCadernoDosMoveis, Pendencia,
    SelecaoDeMoveis,
};
use editor::{
    Aba, CadernoDosMoveisPronto, LinhaDaPrevia, MovelParaOCaderno, PreviaDoCadernoDosMoveis,
    TrabalhoDoCadernoDosMoveis,
};
use modelo::{Ambiente, ESCALAS_NORMALIZADAS, FormatoDaPrancha, Id, Movel};
use slint::{ComponentHandle, Model, ModelRc, SharedString, TimerMode, VecModel};

use crate::arquivo_ui::Ctx;
use crate::saidas_arquitetura_ui::{ATRASO_DA_PREVIA, Adiamento, FASES_SUGERIDAS};
use crate::{
    CadernoMoveisUi, Estado, Janela, LinhaCadernoMoveisUi, configuracao_disco, depois_da_edicao,
    redesenhar, trocar_de_aba,
};

/// As seis vistas dos móveis, na ordem das linhas da tela (0 a 5). Os dois quadros são 1:1; a ficha de cada
/// peça (D8, M7b) é a última, com escala própria.
pub const VISTAS_DA_TELA: [&str; 6] = [
    "Externa",
    "Interna",
    "Corte",
    "Quadro de peças",
    "Quadro de ferragens",
    "Ficha de cada peça",
];

/// A linha da ficha de cada peça (D8, M7b): a última de `VISTAS_DA_TELA`.
const VISTA_DA_FICHA: usize = 5;

/// As escalas do seletor da ficha de cada peça (D8, M7b), sem a faixa do caderno: 1:2, 1:5, 1:10 e 1:20.
const ESCALAS_DA_FICHA: [u32; 4] = [2, 5, 10, 20];

/// Se a vista tem seletor de escala: externa, interna, corte e ficha. Os quadros são 1:1 (e uma vista que não
/// existe não tem nada).
pub fn tem_escala(vista: usize) -> bool {
    vista < VISTAS_DA_TELA.len() && !matches!(vista, 3 | 4)
}

/// Quantas linhas cada lista da tela mostra (avisos e falta conferir); o resto vira "… e mais N".
pub const LINHAS_DA_LISTA: usize = 30;

/// Quantas pranchas a prévia mostra; o resto vira "… e mais N" (projeto grande, S3).
pub const LINHAS_DA_PREVIA: usize = 200;

/// A resposta da thread que chega com a janela ocupada tenta de novo nesse intervalo, até essas vezes (S1).
const ESPERA_DA_RESPOSTA: Duration = Duration::from_millis(50);
const TENTATIVAS_DA_RESPOSTA: u32 = 40;

/// O que a tela mostra no lugar da prévia.
#[derive(Debug)]
pub enum Situacao {
    /// Há uma conta para rodar ou rodando: a lista antiga some e Aplicar fica desligado.
    Calculando,
    /// A prévia da última mudança, com o pronto que Aplicar usa.
    Pronta { pronto: Box<CadernoDosMoveisPronto> },
    /// Não há conta a fazer (sem móvel, nenhum marcado) ou a conta falhou: o texto diz o motivo.
    Parada(String),
}

/// O que a thread da prévia deixa para a janela: o número do pedido e o resultado da conta.
type Resposta = Option<(u64, Result<CadernoDosMoveisPronto, String>)>;

/// O que o gancho de captura faz quando a prévia fica pronta.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Gancho {
    Aplicar,
    AplicarEExportar,
}

/// A tela aberta: as opções que ela edita, os móveis do caderno (na ordem dele), os marcados e a situação da
/// prévia. `numero_atual` é o número da última mudança: só a conta desse número vale.
pub struct TelaCadernoDosMoveis {
    opcoes: OpcoesDoCadernoDosMoveis,
    moveis: Vec<MovelParaOCaderno>,
    marcados: BTreeSet<Id<Movel>>,
    numero_atual: u64,
    situacao: Situacao,
    mensagem: String,
    /// Aplicar está rodando (o pronto já saiu para a gravação, que espera a janela desenhar).
    gravando: bool,
    /// O que não foi gravado no `caderno-moveis.json`: sai na mensagem depois de aplicar.
    aviso_de_gravacao: Option<String>,
    /// Mudou algo desde o último Aplicar (ou a tela acabou de abrir, com o caderno do projeto): o PDF sai com o que
    /// já foi aplicado.
    mudou: bool,
}

impl TelaCadernoDosMoveis {
    fn nova(opcoes: OpcoesDoCadernoDosMoveis, moveis: Vec<MovelParaOCaderno>) -> Self {
        let marcados = moveis.iter().map(|m| m.movel).collect();
        Self {
            opcoes,
            moveis,
            marcados,
            numero_atual: 0,
            situacao: Situacao::Calculando,
            mensagem: String::new(),
            gravando: false,
            aviso_de_gravacao: None,
            mudou: true,
        }
    }

    /// A situação antes de qualquer conta: sem móvel, ou sem móvel marcado, não há o que calcular.
    fn situacao_antes_da_conta(&self) -> Situacao {
        if self.moveis.is_empty() {
            Situacao::Parada("O projeto ainda não tem móvel.".to_owned())
        } else if self.marcados.is_empty() {
            Situacao::Parada("Marque pelo menos um móvel.".to_owned())
        } else {
            Situacao::Calculando
        }
    }

    /// Aplicar só com a prévia em dia, sem erro, sem gravação em curso e com móvel marcado.
    fn pode_aplicar(&self) -> bool {
        pode_aplicar_com(
            matches!(self.situacao, Situacao::Pronta { .. }),
            self.gravando,
            self.marcados.len(),
        )
    }

    /// As opções que a conta usa: a fase no formato que vai ao carimbo (a mesma que a gravação leva).
    fn opcoes_da_conta(&self) -> OpcoesDoCadernoDosMoveis {
        let mut opcoes = self.opcoes.clone();
        opcoes.fase = caderno::normalizar_fase(&opcoes.fase);
        opcoes
    }

    fn ids(&self) -> Vec<Id<Movel>> {
        self.moveis.iter().map(|m| m.movel).collect()
    }
}

// ---------------------------------------------------------------------------------------------
// Lógica pura (sem a tela)
// ---------------------------------------------------------------------------------------------

/// Um ambiente na tela: o nome e os móveis dele (índices em `TelaCadernoDosMoveis::moveis`).
#[derive(Clone, Debug, PartialEq)]
pub struct GrupoDeMoveis {
    pub ambiente: Option<Id<Ambiente>>,
    pub nome: String,
    pub moveis: Vec<usize>,
}

/// Agrupa os móveis por ambiente, na ordem da primeira aparição. Móvel sem ambiente vai ao grupo "Sem ambiente".
pub fn agrupar(moveis: &[MovelParaOCaderno]) -> Vec<GrupoDeMoveis> {
    let mut grupos: Vec<GrupoDeMoveis> = Vec::new();
    for (i, m) in moveis.iter().enumerate() {
        match grupos.iter_mut().find(|g| g.ambiente == m.ambiente) {
            Some(grupo) => grupo.moveis.push(i),
            None => grupos.push(GrupoDeMoveis {
                ambiente: m.ambiente,
                nome: if m.ambiente.is_some() {
                    m.nome_do_ambiente.clone()
                } else {
                    "Sem ambiente".to_owned()
                },
                moveis: vec![i],
            }),
        }
    }
    grupos
}

/// O texto da linha de um móvel: "A-01 Armário", e "(sem peças)" quando não tem chapa.
pub fn rotulo_do_movel(m: &MovelParaOCaderno) -> String {
    if m.sem_pecas {
        format!("{} {} (sem peças)", m.numero, m.nome)
    } else {
        format!("{} {}", m.numero, m.nome)
    }
}

/// Marca ou desmarca um móvel.
pub fn marcar_movel(marcados: &mut BTreeSet<Id<Movel>>, movel: Id<Movel>, marcado: bool) {
    if marcado {
        marcados.insert(movel);
    } else {
        marcados.remove(&movel);
    }
}

/// O clique na caixa de um ambiente: se todos os móveis dele já estão marcados, desmarca todos; senão, marca todos.
pub fn alternar_grupo(marcados: &mut BTreeSet<Id<Movel>>, ids: &[Id<Movel>]) {
    let todos = ids.iter().all(|id| marcados.contains(id));
    for id in ids {
        marcar_movel(marcados, *id, !todos);
    }
}

/// A seleção que a conta recebe: `Todos` quando todos os móveis do caderno estão marcados, senão `Alguns`.
pub fn selecao_de(moveis: &[Id<Movel>], marcados: &BTreeSet<Id<Movel>>) -> SelecaoDeMoveis {
    if !moveis.is_empty() && moveis.iter().all(|id| marcados.contains(id)) {
        SelecaoDeMoveis::Todos
    } else {
        SelecaoDeMoveis::Alguns(marcados.clone())
    }
}

/// Aplicar só com a prévia em dia, sem gravação em curso e com móvel marcado.
pub fn pode_aplicar_com(previa_em_dia: bool, gravando: bool, marcados: usize) -> bool {
    previa_em_dia && !gravando && marcados > 0
}

/// Só a resposta da última mudança vale; uma conta antiga (outra mudança veio depois) é jogada fora.
pub fn resposta_vale(numero_atual: u64, numero: u64) -> bool {
    numero == numero_atual
}

/// As linhas das vistas (`nomes-vistas`) nascem de novo quando uma das listas de escala (a das vistas de corpo e a
/// da ficha) ou de folha muda de conteúdo: a caixa de cada linha guarda o índice do seletor, e um seletor com outros
/// itens não pode herdar o índice velho (D1, e D8 M7b: a lista da ficha também entra aqui). Mudar só o índice
/// escolhido não recria as linhas.
pub fn recriar_as_linhas(
    escala_atual: &[String],
    escala_nova: &[String],
    escala_ficha_atual: &[String],
    escala_ficha_nova: &[String],
    folha_atual: &[String],
    folha_nova: &[String],
) -> bool {
    escala_atual != escala_nova
        || escala_ficha_atual != escala_ficha_nova
        || folha_atual != folha_nova
}

/// A caixa de cada vista (0 a 5) na ordem de [`VISTAS_DA_TELA`]; `None` se o índice não existe.
fn config_da_vista(opcoes: &OpcoesDoCadernoDosMoveis, vista: usize) -> Option<&ConfigDaVista> {
    let v = &opcoes.vistas;
    match vista {
        0 => Some(&v.externa),
        1 => Some(&v.interna),
        2 => Some(&v.corte),
        3 => Some(&v.quadro_de_pecas),
        4 => Some(&v.quadro_de_ferragens),
        5 => Some(&v.ficha_de_peca),
        _ => None,
    }
}

fn config_da_vista_mut(
    opcoes: &mut OpcoesDoCadernoDosMoveis,
    vista: usize,
) -> Option<&mut ConfigDaVista> {
    let v = &mut opcoes.vistas;
    match vista {
        0 => Some(&mut v.externa),
        1 => Some(&mut v.interna),
        2 => Some(&mut v.corte),
        3 => Some(&mut v.quadro_de_pecas),
        4 => Some(&mut v.quadro_de_ferragens),
        5 => Some(&mut v.ficha_de_peca),
        _ => None,
    }
}

/// Se a vista entra no caderno (a caixa de marcar da linha).
fn incluida(opcoes: &OpcoesDoCadernoDosMoveis, vista: usize) -> bool {
    match vista {
        0 => opcoes.incluir_externa,
        1 => opcoes.incluir_interna,
        2 => opcoes.incluir_corte,
        3 => opcoes.incluir_quadro_de_pecas,
        4 => opcoes.incluir_quadro_de_ferragens,
        5 => opcoes.incluir_ficha_de_peca,
        _ => false,
    }
}

fn incluida_mut(opcoes: &mut OpcoesDoCadernoDosMoveis, vista: usize) -> Option<&mut bool> {
    match vista {
        0 => Some(&mut opcoes.incluir_externa),
        1 => Some(&mut opcoes.incluir_interna),
        2 => Some(&mut opcoes.incluir_corte),
        3 => Some(&mut opcoes.incluir_quadro_de_pecas),
        4 => Some(&mut opcoes.incluir_quadro_de_ferragens),
        5 => Some(&mut opcoes.incluir_ficha_de_peca),
        _ => None,
    }
}

/// Os denominadores do seletor de escala da vista `vista`. Externa, interna e corte (e os quadros, que não têm
/// seletor): os normalizados dentro da faixa, mais as escalas fixas dessas três, em ordem, sem repetir. A ficha de
/// cada peça: [`ESCALAS_DA_FICHA`], sem a faixa, mais a fixa dela. As duas listas não se misturam.
pub fn denominadores_da_vista(opcoes: &OpcoesDoCadernoDosMoveis, vista: usize) -> Vec<u32> {
    let (mut lista, fixas): (Vec<u32>, &[usize]) = if vista == VISTA_DA_FICHA {
        (ESCALAS_DA_FICHA.to_vec(), &[VISTA_DA_FICHA])
    } else {
        (
            ESCALAS_NORMALIZADAS
                .iter()
                .copied()
                .filter(|d| opcoes.faixa.teto <= *d && *d <= opcoes.faixa.piso)
                .collect(),
            &[0, 1, 2],
        )
    };
    for v in fixas {
        if let Some(config) = config_da_vista(opcoes, *v)
            && let EscalaPedida::Fixa(d) = config.escala
        {
            lista.push(d);
        }
    }
    lista.sort_unstable();
    lista.dedup();
    lista
}

/// As folhas do seletor: as do escritório (`opcoes.folhas`) mais as fixas que as vistas usam, sem repetir.
pub fn folhas_da_tela(opcoes: &OpcoesDoCadernoDosMoveis) -> Vec<FormatoDaPrancha> {
    let mut lista = opcoes.folhas.clone();
    for vista in 0..VISTAS_DA_TELA.len() {
        if let Some(config) = config_da_vista(opcoes, vista)
            && let FolhaPedida::Fixa(f) = config.folha
            && !lista.contains(&f)
        {
            lista.push(f);
        }
    }
    lista
}

/// Os textos do seletor de escala das vistas externa, interna e corte: `Automática` e depois `1:10`...
pub fn opcoes_de_escala(opcoes: &OpcoesDoCadernoDosMoveis) -> Vec<String> {
    textos_de_escala(denominadores_da_vista(opcoes, 0))
}

/// Os textos do seletor de escala da ficha de cada peça: `Automática`, `1:2`, `1:5`, `1:10`, `1:20` e a fixa dela.
pub fn opcoes_de_escala_da_ficha(opcoes: &OpcoesDoCadernoDosMoveis) -> Vec<String> {
    textos_de_escala(denominadores_da_vista(opcoes, VISTA_DA_FICHA))
}

fn textos_de_escala(denominadores: Vec<u32>) -> Vec<String> {
    std::iter::once("Automática".to_owned())
        .chain(denominadores.into_iter().map(|d| format!("1:{d}")))
        .collect()
}

/// Os textos do seletor de folha: `Automática` e depois os formatos (`A3 paisagem`...).
pub fn opcoes_de_folha(opcoes: &OpcoesDoCadernoDosMoveis) -> Vec<String> {
    std::iter::once("Automática".to_owned())
        .chain(folhas_da_tela(opcoes).iter().map(FormatoDaPrancha::rotulo))
        .collect()
}

fn indice_da_escala(pedida: EscalaPedida, opcoes: &OpcoesDoCadernoDosMoveis, vista: usize) -> i32 {
    let i = match pedida {
        EscalaPedida::Automatica => 0,
        EscalaPedida::Fixa(d) => denominadores_da_vista(opcoes, vista)
            .iter()
            .position(|x| *x == d)
            .map_or(0, |p| p + 1),
    };
    i32::try_from(i).unwrap_or(0)
}

fn indice_da_folha(pedida: FolhaPedida, opcoes: &OpcoesDoCadernoDosMoveis) -> i32 {
    let i = match pedida {
        FolhaPedida::Automatica => 0,
        FolhaPedida::Fixa(f) => folhas_da_tela(opcoes)
            .iter()
            .position(|x| *x == f)
            .map_or(0, |p| p + 1),
    };
    i32::try_from(i).unwrap_or(0)
}

/// Troca a escala da vista `vista` pelo item `indice` do seletor. `false` (nada muda) se a vista não tem escala
/// escolhível (os quadros são 1:1) ou se o índice não existe.
pub fn escolher_escala(opcoes: &mut OpcoesDoCadernoDosMoveis, vista: usize, indice: usize) -> bool {
    if !tem_escala(vista) {
        return false;
    }
    let escolha = if indice == 0 {
        EscalaPedida::Automatica
    } else {
        match denominadores_da_vista(opcoes, vista).get(indice - 1) {
            Some(d) => EscalaPedida::Fixa(*d),
            None => return false,
        }
    };
    match config_da_vista_mut(opcoes, vista) {
        Some(config) => {
            config.escala = escolha;
            true
        }
        None => false,
    }
}

/// Troca a folha da vista `vista` pelo item `indice` do seletor. `false` (nada muda) se a vista não existe ou o
/// índice não existe.
pub fn escolher_folha(opcoes: &mut OpcoesDoCadernoDosMoveis, vista: usize, indice: usize) -> bool {
    let escolha = if indice == 0 {
        FolhaPedida::Automatica
    } else {
        match folhas_da_tela(opcoes).get(indice - 1) {
            Some(f) => FolhaPedida::Fixa(*f),
            None => return false,
        }
    };
    match config_da_vista_mut(opcoes, vista) {
        Some(config) => {
            config.folha = escolha;
            true
        }
        None => false,
    }
}

fn plural(n: usize, singular: &str, no_plural: &str) -> String {
    if n == 1 {
        format!("1 {singular}")
    } else {
        format!("{n} {no_plural}")
    }
}

/// O resumo da prévia: "11 pranchas de 4 móveis." e, só quando não são zero, o que sai, o que fica à mão e o
/// que muda de nome. Singular e plural certos.
pub fn resumo_da_previa(
    pranchas: usize,
    moveis: usize,
    saem: usize,
    editadas_que_ficam: usize,
    retituladas: usize,
) -> String {
    let mut texto = format!(
        "{} de {}.",
        plural(pranchas, "prancha", "pranchas"),
        plural(moveis, "móvel", "móveis")
    );
    if saem == 1 {
        texto.push_str(" 1 sai do projeto.");
    } else if saem > 1 {
        texto.push_str(&format!(" {saem} saem do projeto."));
    }
    if editadas_que_ficam == 1 {
        texto.push_str(" 1 editada à mão fica.");
    } else if editadas_que_ficam > 1 {
        texto.push_str(&format!(" {editadas_que_ficam} editadas à mão ficam."));
    }
    if retituladas == 1 {
        texto.push_str(" 1 editada recebe o nome novo do móvel.");
    } else if retituladas > 1 {
        texto.push_str(&format!(
            " {retituladas} editadas recebem o nome novo do móvel."
        ));
    }
    texto
}

/// Até [`LINHAS_DA_LISTA`] itens, e depois "… e mais N", em que N conta também os `omitidos` que a conta deixou
/// de fora (o teto dos avisos).
pub fn linhas_com_resto(itens: &[String], omitidos: usize) -> Vec<String> {
    linhas_com_resto_ate(itens, omitidos, LINHAS_DA_LISTA)
}

/// Como [`linhas_com_resto`], com o teto que a lista pede (as pranchas da prévia vão até [`LINHAS_DA_PREVIA`]).
pub fn linhas_com_resto_ate(itens: &[String], omitidos: usize, teto: usize) -> Vec<String> {
    let mut linhas: Vec<String> = itens.iter().take(teto).cloned().collect();
    let resto = itens.len().saturating_sub(teto) + omitidos;
    if resto > 0 {
        linhas.push(format!("… e mais {resto}"));
    }
    linhas
}

/// A linha de uma prancha na prévia: "A-01 Balcão (2) · A3 paisagem · 1:10 · interna, corte e peças". Sem escala (o
/// índice e os quadros) a escala some; a pendência e "NÃO CABE na folha" ficam no fim.
pub fn linha_da_previa_dos_moveis(linha: &LinhaDaPrevia, conteudo: &str) -> String {
    let mut partes = vec![linha.nome.as_str(), linha.folha.as_str()];
    if !linha.escala.is_empty() && linha.escala != "—" {
        partes.push(linha.escala.as_str());
    }
    if !conteudo.is_empty() {
        partes.push(conteudo);
    }
    let mut texto = partes.join(" · ");
    if linha.pendencias > 0 {
        texto.push_str(&format!(" · {} pendência(s)", linha.pendencias));
    }
    if linha.nao_cabe {
        texto.push_str(" · NÃO CABE na folha");
    }
    texto
}

/// A mensagem depois de aplicar: "Caderno dos móveis gerado: 11 pranchas, 2 editadas à mão preservadas." (sem a
/// parte das editadas quando é zero).
pub fn mensagem_da_gravacao(pranchas: usize, preservadas: usize) -> String {
    let mut texto = format!(
        "Caderno dos móveis gerado: {}",
        plural(pranchas, "prancha", "pranchas")
    );
    if preservadas == 1 {
        texto.push_str(", 1 editada à mão preservada");
    } else if preservadas > 1 {
        texto.push_str(&format!(", {preservadas} editadas à mão preservadas"));
    }
    texto.push('.');
    texto
}

/// O rótulo do ambiente na lista: o nome e, só com parte dos móveis marcada, "· 2 de 4".
pub fn rotulo_do_ambiente(nome: &str, marcados: usize, total: usize) -> String {
    if marcados > 0 && marcados < total {
        format!("{nome} · {marcados} de {total}")
    } else {
        nome.to_owned()
    }
}

/// Uma conta que pode dar pânico: o pânico vira o erro "a conta parou de forma inesperada", e a janela segue.
pub fn conta_com_guarda<R>(conta: impl FnOnce() -> Result<R, String>) -> Result<R, String> {
    catch_unwind(AssertUnwindSafe(conta))
        .unwrap_or_else(|_| Err("a conta parou de forma inesperada".to_owned()))
}

/// O que a chegada de uma resposta faz à tela, sem janela: a conta que vale (se a tela aberta a espera) e o pedido
/// que esperava na fila e começa agora.
pub struct Chegada<R, T> {
    pub resultado: Option<R>,
    pub proximo: Option<(u64, T)>,
}

/// A chegada de uma resposta: (tela + fila + resposta) -> (resultado que vale, próximo pedido a começar). A fila anda
/// sempre, mesmo quando a resposta é velha ou a tela já fechou.
pub fn chegada<R, T>(
    numero_atual: u64,
    tela_aberta: bool,
    fila: &mut Fila<T>,
    resposta: Option<(u64, R)>,
) -> Chegada<R, T> {
    let proximo = fila.terminou();
    let resultado = match resposta {
        Some((numero, resultado)) if tela_aberta && resposta_vale(numero_atual, numero) => {
            Some(resultado)
        }
        _ => None,
    };
    Chegada { resultado, proximo }
}

/// A fila das contas da prévia: uma por vez. O pedido que chega com uma rodando fica no lugar do que esperava,
/// e só o último começa quando a que roda termina.
pub struct Fila<T> {
    em_curso: bool,
    pendente: Option<(u64, T)>,
}

impl<T> Default for Fila<T> {
    fn default() -> Self {
        Self {
            em_curso: false,
            pendente: None,
        }
    }
}

impl<T> Fila<T> {
    /// Um pedido novo. Devolve o pedido se ele deve começar já; senão ele espera o lugar dele na fila.
    pub fn pedir(&mut self, numero: u64, trabalho: T) -> Option<(u64, T)> {
        if self.em_curso {
            self.pendente = Some((numero, trabalho));
            None
        } else {
            self.em_curso = true;
            Some((numero, trabalho))
        }
    }

    /// A conta que rodava terminou (ou não pôde começar). Devolve o pedido que esperava, se houver: ele começa agora.
    pub fn terminou(&mut self) -> Option<(u64, T)> {
        match self.pendente.take() {
            Some(pedido) => {
                self.em_curso = true;
                Some(pedido)
            }
            None => {
                self.em_curso = false;
                None
            }
        }
    }

    /// A tela fechou: o pedido que esperava não vale mais. A conta que roda termina sozinha.
    pub fn parar(&mut self) {
        self.pendente = None;
    }
}

/// Um vetor de textos para o modelo da tela.
fn textos(v: Vec<String>) -> ModelRc<SharedString> {
    ModelRc::new(VecModel::from(
        v.into_iter().map(SharedString::from).collect::<Vec<_>>(),
    ))
}

/// As linhas da lista da esquerda: cada ambiente com a caixa dele, e recuados os móveis (o índice do ambiente é a
/// posição do grupo em [`agrupar`]; o do móvel é a posição em `moveis`).
fn linhas_moveis(tela: &TelaCadernoDosMoveis) -> Vec<LinhaCadernoMoveisUi> {
    let mut linhas = Vec::new();
    for (gi, grupo) in agrupar(&tela.moveis).iter().enumerate() {
        let ids: Vec<Id<Movel>> = grupo.moveis.iter().map(|i| tela.moveis[*i].movel).collect();
        let marcados = ids.iter().filter(|id| tela.marcados.contains(id)).count();
        linhas.push(LinhaCadernoMoveisUi {
            rotulo: SharedString::from(
                rotulo_do_ambiente(&grupo.nome, marcados, ids.len()).as_str(),
            ),
            marcada: !ids.is_empty() && marcados == ids.len(),
            parcial: marcados > 0 && marcados < ids.len(),
            ambiente: true,
            indice: i32::try_from(gi).unwrap_or(i32::MAX),
        });
        for i in &grupo.moveis {
            let m = &tela.moveis[*i];
            linhas.push(LinhaCadernoMoveisUi {
                rotulo: SharedString::from(rotulo_do_movel(m).as_str()),
                marcada: tela.marcados.contains(&m.movel),
                parcial: false,
                ambiente: false,
                indice: i32::try_from(*i).unwrap_or(i32::MAX),
            });
        }
    }
    linhas
}

/// O índice do seletor de escala da vista (0 para os quadros, que não têm seletor).
fn indice_de_escala_da_vista(opcoes: &OpcoesDoCadernoDosMoveis, vista: usize) -> i32 {
    config_da_vista(opcoes, vista).map_or(0, |c| indice_da_escala(c.escala, opcoes, vista))
}

fn indice_de_folha_da_vista(opcoes: &OpcoesDoCadernoDosMoveis, vista: usize) -> i32 {
    config_da_vista(opcoes, vista).map_or(0, |c| indice_da_folha(c.folha, opcoes))
}

/// As opções do disco (o `caderno-moveis.json` da configuração) e a mensagem de quando não deu para ler.
fn opcoes_do_disco() -> (OpcoesDoCadernoDosMoveis, String) {
    let Some(caminho) = configuracao_disco::pasta_de_configuracao()
        .map(|dir| caderno::caminho_das_opcoes_dos_moveis(&dir))
    else {
        return (
            OpcoesDoCadernoDosMoveis::default(),
            "Sem pasta de configuração: o caderno sai com o padrão.".to_owned(),
        );
    };
    match caderno::carregar_opcoes_dos_moveis(&caminho) {
        Ok(opcoes) => {
            let aviso = opcoes.avisos_de_carga.join(" ");
            (opcoes, aviso)
        }
        Err(erro) => (
            OpcoesDoCadernoDosMoveis::default(),
            format!("O caderno-moveis.json não foi lido ({erro}): o caderno sai com o padrão."),
        ),
    }
}

// ---------------------------------------------------------------------------------------------
// Estado da janela
// ---------------------------------------------------------------------------------------------

/// O que a janela guarda do caderno dos móveis: a tela aberta, os relógios, a fila das contas e a resposta da
/// thread que a janela lê quando ela termina.
#[derive(Default)]
pub struct EstadoDoCadernoMoveis {
    tela: Option<TelaCadernoDosMoveis>,
    adiamento: Adiamento,
    /// Recalcula a prévia 500 ms depois da última mudança.
    previa_adiada: slint::Timer,
    /// Deixa a janela desenhar "Gravando as pranchas…" antes da gravação.
    gravacao_adiada: slint::Timer,
    fila: Fila<TrabalhoDoCadernoDosMoveis>,
    /// Onde a thread deixa o número do pedido e o resultado; a janela lê quando o aviso chega.
    resposta: Arc<Mutex<Resposta>>,
    gancho: Option<Gancho>,
    exportar_depois_do_gancho: bool,
    /// Só o gancho de captura `calculando`: a tela abre e a conta não começa, para mostrar "Calculando a prévia…".
    sem_conta: bool,
}

/// Abre a tela: as opções do disco e os móveis do projeto, todos marcados. A prévia sai 500 ms depois.
fn abrir(app: &Janela, e: &mut Estado, ctx: &Ctx) {
    let (opcoes, aviso) = opcoes_do_disco();
    let moveis = e.projeto.sessao.moveis_para_o_caderno();
    let mut tela = TelaCadernoDosMoveis::nova(opcoes, moveis);
    tela.mensagem = aviso;
    e.caderno_moveis.tela = Some(tela);
    // Uma conta de outra abertura que ainda espera não vale mais; a que roda termina sozinha e é descartada.
    e.caderno_moveis.fila.parar();
    espelhar_controles(app, e);
    agendar_previa(app, e, ctx);
}

/// Fecha a tela: nada é aplicado, e a conta que vier depois é descartada.
fn fechar(app: &Janela, e: &mut Estado) {
    pausar(e);
    espelhar(app, e);
}

/// Troca de projeto: a tela fecha, os relógios param e o pedido que esperava é limpo. A conta que roda termina sozinha
/// (ela é do projeto que sai) e a resposta dela é jogada fora, porque a tela não está mais aberta.
pub fn abandonar(app: &Janela, e: &mut Estado) {
    pausar(e);
    espelhar(app, e);
}

fn pausar(e: &mut Estado) {
    e.caderno_moveis.tela = None;
    e.caderno_moveis.previa_adiada.stop();
    e.caderno_moveis.gravacao_adiada.stop();
    e.caderno_moveis.fila.parar();
    e.caderno_moveis.gancho = None;
}

/// Manda o estado para a tela e redesenha. Entrada que muda controles e prévia termina aqui.
fn atualizar(app: &Janela, e: &mut Estado) {
    espelhar(app, e);
    redesenhar(app, e);
}

/// Manda a prévia para a tela e redesenha: o que a conta e a thread mudam, sem recriar os controles.
fn atualizar_previa(app: &Janela, e: &mut Estado) {
    espelhar_previa(app, e);
    redesenhar(app, e);
}

/// Uma mudança de opção ou de marcação: a prévia sai do ar (Calculando) e recalcula 500 ms depois da última.
/// `f` diz se mudou algo; se não mudou (índice fora da lista, por exemplo), nada recalcula. Com a gravação em curso,
/// a tela ignora a mudança (S2).
fn mudar(
    app: &Janela,
    e: &mut Estado,
    ctx: &Ctx,
    f: impl FnOnce(&mut TelaCadernoDosMoveis) -> bool,
) {
    let Some(tela) = e.caderno_moveis.tela.as_mut() else {
        return;
    };
    if tela.gravando || !f(tela) {
        return;
    }
    tela.mensagem.clear();
    tela.mudou = true;
    espelhar_controles(app, e);
    agendar_previa(app, e, ctx);
}

/// Uma mudança nova: ganha um número, a situação vira a de antes da conta, e a conta começa 500 ms depois.
fn agendar_previa(app: &Janela, e: &mut Estado, ctx: &Ctx) {
    let numero = e.caderno_moveis.adiamento.nova_troca();
    let Some(tela) = e.caderno_moveis.tela.as_mut() else {
        return;
    };
    tela.numero_atual = numero;
    tela.situacao = tela.situacao_antes_da_conta();
    let ctx = ctx.clone();
    e.caderno_moveis
        .previa_adiada
        .start(TimerMode::SingleShot, ATRASO_DA_PREVIA, move || {
            ctx.com_estado_e_janela(|app, e| previa_adiada(app, e, numero));
        });
    atualizar_previa(app, e);
}

/// O relógio da prévia: calcula só se a mudança dele ainda é a última.
fn previa_adiada(app: &Janela, e: &mut Estado, numero: u64) {
    if !e.caderno_moveis.adiamento.e_a_ultima(numero) {
        return;
    }
    pedir_previa(app, e, numero);
    atualizar_previa(app, e);
}

/// Prepara a conta (uma cópia do projeto, na janela) e a entrega à fila. Sem a situação de "Calculando", não faz nada.
fn pedir_previa(app: &Janela, e: &mut Estado, numero: u64) {
    if e.caderno_moveis.sem_conta {
        return;
    }
    let trabalho = {
        let Some(tela) = e.caderno_moveis.tela.as_ref() else {
            return;
        };
        if tela.numero_atual != numero || !matches!(tela.situacao, Situacao::Calculando) {
            return;
        }
        let selecao = selecao_de(&tela.ids(), &tela.marcados);
        e.projeto
            .sessao
            .preparar_caderno_dos_moveis(&tela.opcoes_da_conta(), &selecao)
    };
    let inicio = e.caderno_moveis.fila.pedir(numero, trabalho);
    comecar(app, e, inicio);
}

/// Começa a conta do pedido (se houver), e enquanto a thread não sobe, passa para o próximo que espera.
fn comecar(app: &Janela, e: &mut Estado, primeiro: Option<(u64, TrabalhoDoCadernoDosMoveis)>) {
    let mut proximo = primeiro;
    while let Some((numero, trabalho)) = proximo.take() {
        if lancar(app, e, numero, trabalho) {
            return;
        }
        proximo = e.caderno_moveis.fila.terminou();
    }
}

/// Sobe a thread da conta. Ela deixa a resposta na caixa e acorda a janela pelo laço de eventos. Um pânico vira
/// erro em português; uma thread que não sobe marca a prévia como não calculada, se o pedido ainda é o último.
fn lancar(app: &Janela, e: &mut Estado, numero: u64, trabalho: TrabalhoDoCadernoDosMoveis) -> bool {
    let resposta = Arc::clone(&e.caderno_moveis.resposta);
    let janela = app.as_weak();
    let lancada = std::thread::Builder::new()
        .name("caderno-dos-moveis-previa".into())
        .spawn(move || {
            let resultado = conta_com_guarda(|| trabalho.executar());
            let mut guardada = resposta.lock().unwrap_or_else(PoisonError::into_inner);
            *guardada = Some((numero, resultado));
            drop(guardada);
            let _ = janela.upgrade_in_event_loop(|app| {
                app.global::<CadernoMoveisUi>().invoke_previa_pronta()
            });
        });
    if lancada.is_ok() {
        return true;
    }
    if let Some(tela) = e.caderno_moveis.tela.as_mut()
        && resposta_vale(tela.numero_atual, numero)
    {
        tela.situacao =
            Situacao::Parada("Prévia não calculada: não deu para iniciar a conta.".to_owned());
    }
    false
}

/// A thread avisou que terminou. Se a janela está ocupada, tenta de novo em 50 ms, até 40 vezes (S1): a resposta
/// não pode ficar parada, senão a fila nunca anda.
fn chegou_a_resposta(ctx: Ctx, tentativas: u32) {
    let mut feito = false;
    ctx.com_estado_e_janela(|app, e| {
        previa_pronta(app, e, &ctx);
        feito = true;
    });
    if !feito && tentativas > 0 {
        slint::Timer::single_shot(ESPERA_DA_RESPOSTA, move || {
            chegou_a_resposta(ctx, tentativas - 1);
        });
    }
}

/// A thread terminou: pega a resposta, começa o pedido que esperava e mostra a prévia se ela ainda vale.
fn previa_pronta(app: &Janela, e: &mut Estado, ctx: &Ctx) {
    let resposta = e
        .caderno_moveis
        .resposta
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .take();
    let numero_atual = e.caderno_moveis.tela.as_ref().map_or(0, |t| t.numero_atual);
    let tela_aberta = e.caderno_moveis.tela.is_some();
    let chegada = chegada(
        numero_atual,
        tela_aberta,
        &mut e.caderno_moveis.fila,
        resposta,
    );
    comecar(app, e, chegada.proximo);
    if let Some(resultado) = chegada.resultado
        && let Some(tela) = e.caderno_moveis.tela.as_mut()
    {
        tela.situacao = match resultado {
            Ok(pronto) => Situacao::Pronta {
                pronto: Box::new(pronto),
            },
            Err(erro) => Situacao::Parada(format!("Prévia não calculada: {erro}")),
        };
    }
    atualizar_previa(app, e);
    gancho_depois_da_previa(app, e, ctx);
}

/// Aplicar: grava o `caderno-moveis.json` (se falhar, aplica assim mesmo e avisa), mostra "Gravando as pranchas…"
/// e deixa a janela desenhar (30 ms) antes da gravação das pranchas.
fn aplicar(app: &Janela, e: &mut Estado, ctx: &Ctx) {
    let Some(tela) = e.caderno_moveis.tela.as_mut() else {
        return;
    };
    if !tela.pode_aplicar() {
        return;
    }
    let opcoes = tela.opcoes_da_conta();
    tela.aviso_de_gravacao = match configuracao_disco::pasta_de_configuracao()
        .map(|dir| caderno::caminho_das_opcoes_dos_moveis(&dir))
    {
        Some(caminho) => caderno::salvar_opcoes_dos_moveis(&caminho, &opcoes)
            .err()
            .map(|erro| format!(" Não gravado no caderno-moveis.json: {erro}.")),
        None => Some(" Sem pasta de configuração: a escolha não foi gravada.".to_owned()),
    };
    tela.opcoes = opcoes;
    tela.gravando = true;
    tela.mensagem = "Gravando as pranchas…".to_owned();
    espelhar_controles(app, e);
    atualizar_previa(app, e);
    let ctx = ctx.clone();
    e.caderno_moveis.gravacao_adiada.start(
        TimerMode::SingleShot,
        Duration::from_millis(30),
        move || gravar_quando_livre(ctx.clone(), TENTATIVAS_DA_RESPOSTA),
    );
}

/// Grava quando a janela está livre. O relógio pode achar o estado ocupado (o `com_estado_e_janela` não roda então):
/// tenta de novo como a resposta da prévia, até `tentativas` vezes (S1). Esgotadas, desliga a gravação com a
/// mensagem, para Aplicar voltar a ficar disponível.
fn gravar_quando_livre(ctx: Ctx, tentativas: u32) {
    let mut feito = false;
    ctx.com_estado_e_janela(|app, e| {
        gravar_pronto(app, e, &ctx);
        feito = true;
    });
    if feito {
        return;
    }
    if tentativas > 0 {
        slint::Timer::single_shot(ESPERA_DA_RESPOSTA, move || {
            gravar_quando_livre(ctx, tentativas - 1);
        });
    } else {
        ctx.com_estado_e_janela(desistir_da_gravacao);
    }
}

/// A gravação não começou: a tela volta ao que era, com a mensagem, e Aplicar fica de novo disponível, porque nada
/// foi gravado.
fn desistir_da_gravacao(app: &Janela, e: &mut Estado) {
    let Some(tela) = e.caderno_moveis.tela.as_mut() else {
        return;
    };
    if !tela.gravando {
        return;
    }
    tela.gravando = false;
    tela.aviso_de_gravacao = None;
    tela.mensagem = "Não gravei as pranchas: tente de novo.".to_owned();
    atualizar(app, e);
}

/// Grava as pranchas com o pronto da prévia. A tela continua aberta, com a mensagem da sessão, e a prévia recalcula.
fn gravar_pronto(app: &Janela, e: &mut Estado, ctx: &Ctx) {
    let Some(tela) = e.caderno_moveis.tela.as_mut() else {
        return;
    };
    tela.gravando = false;
    let aviso = tela.aviso_de_gravacao.take().unwrap_or_default();
    let Situacao::Pronta { pronto, .. } = &tela.situacao else {
        return;
    };
    let contagem = (
        pronto.previa.pranchas.len(),
        pronto.previa.editadas_que_ficam,
    );
    let resultado = e.projeto.sessao.aplicar_caderno_dos_moveis_pronto(pronto);
    let ok = resultado.is_ok();
    let mensagem = match &resultado {
        Ok(_) => mensagem_da_gravacao(contagem.0, contagem.1),
        Err(erro) => format!("Caderno não aplicado: {erro}"),
    };
    let moveis = e.projeto.sessao.moveis_para_o_caderno();
    let Some(tela) = e.caderno_moveis.tela.as_mut() else {
        return;
    };
    tela.mensagem = format!("{mensagem}{aviso}");
    tela.moveis = moveis;
    if ok {
        tela.mudou = false;
    }
    espelhar_controles(app, e);
    agendar_previa(app, e, ctx);
    if ok && std::mem::take(&mut e.caderno_moveis.exportar_depois_do_gancho) {
        exportar_pdf(app, e);
    }
}

/// Exportar PDF: fecha esta tela, vai para a aba Prancha e abre o diálogo de exportar com só as pranchas do caderno
/// dos móveis marcadas. Não aplica nada: sai o que está gravado. Com a gravação em curso, não faz nada (S2).
fn exportar_pdf(app: &Janela, e: &mut Estado) {
    if e.caderno_moveis.tela.as_ref().is_some_and(|t| t.gravando) {
        return;
    }
    let pranchas = e.projeto.sessao.pranchas_do_caderno_dos_moveis();
    if pranchas.is_empty() {
        return;
    }
    fechar(app, e);
    // Em edição de móvel a área da prancha tem largura 0: a edição se conclui como no botão Concluir.
    e.elevacao.sair(&mut e.projeto.sessao);
    depois_da_edicao(app, e);
    trocar_de_aba(app, e, Aba::Prancha);
    e.prancha.abrir_exportar_com(&e.projeto.sessao, &pranchas);
    atualizar(app, e);
}

/// Os textos da tela como `SharedString`, para comparar com o modelo que ela já tem.
fn sstr(v: Vec<String>) -> Vec<SharedString> {
    v.into_iter().map(SharedString::from).collect()
}

/// Troca um modelo da tela só se o conteúdo mudou: uma caixa aberta (a escala, a folha) não fecha à toa.
fn se_mudou<T: Clone + PartialEq + 'static>(
    atual: ModelRc<T>,
    novo: Vec<T>,
    aplicar: impl FnOnce(ModelRc<T>),
) {
    let igual = atual.row_count() == novo.len()
        && novo
            .iter()
            .enumerate()
            .all(|(i, v)| atual.row_data(i).as_ref() == Some(v));
    if !igual {
        aplicar(ModelRc::new(VecModel::from(novo)));
    }
}

/// Manda para a tela o que só muda com a abertura, as opções ou a marcação: as vistas, as escalas, as folhas, a fase
/// e os móveis. Não toca na prévia (ver [`espelhar_previa`]), e cada modelo só é trocado se mudou.
fn espelhar_controles(app: &Janela, e: &Estado) {
    let ui = app.global::<CadernoMoveisUi>();
    let Some(tela) = e.caderno_moveis.tela.as_ref() else {
        ui.set_aberta(false);
        return;
    };
    ui.set_aberta(true);
    let o = &tela.opcoes;
    ui.set_incluir_indice(o.incluir_indice);
    // Antes de trocar as listas: compara com o que a tela mostra agora.
    let recriar = recriar_as_linhas(
        &ui.get_opcoes_escala()
            .iter()
            .map(|s| s.to_string())
            .collect::<Vec<String>>(),
        &opcoes_de_escala(o),
        &ui.get_opcoes_escala_ficha()
            .iter()
            .map(|s| s.to_string())
            .collect::<Vec<String>>(),
        &opcoes_de_escala_da_ficha(o),
        &ui.get_opcoes_folha()
            .iter()
            .map(|s| s.to_string())
            .collect::<Vec<String>>(),
        &opcoes_de_folha(o),
    );
    let nomes = sstr(VISTAS_DA_TELA.iter().map(|s| (*s).to_owned()).collect());
    if recriar {
        ui.set_nomes_vistas(ModelRc::new(VecModel::from(nomes)));
    } else {
        se_mudou(ui.get_nomes_vistas(), nomes, |m| ui.set_nomes_vistas(m));
    }
    se_mudou(
        ui.get_incluidas(),
        (0..VISTAS_DA_TELA.len()).map(|v| incluida(o, v)).collect(),
        |m| ui.set_incluidas(m),
    );
    se_mudou(
        ui.get_quadros(),
        (0..VISTAS_DA_TELA.len()).map(|v| !tem_escala(v)).collect(),
        |m| ui.set_quadros(m),
    );
    se_mudou(ui.get_opcoes_escala(), sstr(opcoes_de_escala(o)), |m| {
        ui.set_opcoes_escala(m)
    });
    se_mudou(
        ui.get_opcoes_escala_ficha(),
        sstr(opcoes_de_escala_da_ficha(o)),
        |m| ui.set_opcoes_escala_ficha(m),
    );
    se_mudou(
        ui.get_indices_escala(),
        (0..VISTAS_DA_TELA.len())
            .map(|v| indice_de_escala_da_vista(o, v))
            .collect(),
        |m| ui.set_indices_escala(m),
    );
    se_mudou(ui.get_opcoes_folha(), sstr(opcoes_de_folha(o)), |m| {
        ui.set_opcoes_folha(m)
    });
    se_mudou(
        ui.get_indices_folha(),
        (0..VISTAS_DA_TELA.len())
            .map(|v| indice_de_folha_da_vista(o, v))
            .collect(),
        |m| ui.set_indices_folha(m),
    );
    if ui.get_fase().as_str() != o.fase.as_str() {
        ui.set_fase(SharedString::from(o.fase.as_str()));
    }
    se_mudou(
        ui.get_fases_sugeridas(),
        sstr(FASES_SUGERIDAS.iter().map(|f| (*f).to_owned()).collect()),
        |m| ui.set_fases_sugeridas(m),
    );
    se_mudou(ui.get_linhas_moveis(), linhas_moveis(tela), |m| {
        ui.set_linhas_moveis(m)
    });
}

/// Manda para a tela a prévia: a mensagem, o resumo, as listas e os botões. É o que a conta muda; não recria os
/// controles, então a caixa aberta de uma escala não fecha a cada prévia.
fn espelhar_previa(app: &Janela, e: &Estado) {
    let ui = app.global::<CadernoMoveisUi>();
    let Some(tela) = e.caderno_moveis.tela.as_ref() else {
        return;
    };
    let caderno = e.projeto.sessao.pranchas_do_caderno_dos_moveis();
    ui.set_mensagem(SharedString::from(tela.mensagem.as_str()));
    ui.set_pode_aplicar(tela.pode_aplicar());
    ui.set_pode_exportar(!caderno.is_empty());
    let dica = if caderno.is_empty() {
        "Aplique para poder exportar."
    } else if tela.mudou {
        "O PDF sai com o que já foi aplicado."
    } else {
        ""
    };
    ui.set_dica(SharedString::from(dica));

    let (resumo, previa, avisos, pendencias) = match &tela.situacao {
        Situacao::Calculando => (
            "Calculando a prévia…".to_owned(),
            Vec::new(),
            Vec::new(),
            Vec::new(),
        ),
        Situacao::Parada(texto) => (texto.clone(), Vec::new(), Vec::new(), Vec::new()),
        Situacao::Pronta { pronto, .. } => resumo_e_listas(&pronto.previa),
    };
    ui.set_resumo(SharedString::from(resumo.as_str()));
    ui.set_tem_previa(matches!(tela.situacao, Situacao::Pronta { .. }));
    ui.set_previa(textos(previa));
    ui.set_avisos(textos(avisos));
    ui.set_pendencias(textos(pendencias));
}

/// Tudo o que a tela mostra (ao abrir, ao fechar, depois de exportar): controles e prévia.
fn espelhar(app: &Janela, e: &Estado) {
    espelhar_controles(app, e);
    espelhar_previa(app, e);
}

/// O resumo e as três listas da prévia pronta: as pranchas, os avisos (até 30 e o resto) e as descrições do que
/// falta conferir (até 30 e o resto).
fn resumo_e_listas(
    previa: &PreviaDoCadernoDosMoveis,
) -> (String, Vec<String>, Vec<String>, Vec<String>) {
    let resumo = resumo_da_previa(
        previa.pranchas.len(),
        previa.moveis.len(),
        previa.saem,
        previa.editadas_que_ficam,
        previa.retituladas,
    );
    let pranchas: Vec<String> = previa
        .pranchas
        .iter()
        .enumerate()
        .map(|(i, l)| {
            let conteudo = previa.conteudos.get(i).map_or("", String::as_str);
            linha_da_previa_dos_moveis(l, conteudo)
        })
        .collect();
    let pranchas = linhas_com_resto_ate(&pranchas, 0, LINHAS_DA_PREVIA);
    let avisos = linhas_com_resto(&previa.avisos, previa.avisos_omitidos);
    let descricoes: Vec<String> = previa
        .pendencias
        .iter()
        .map(|p: &Pendencia| p.descricao.clone())
        .collect();
    let pendencias = linhas_com_resto(&descricoes, 0);
    (resumo, pranchas, avisos, pendencias)
}

// ---------------------------------------------------------------------------------------------
// Ligação com a janela
// ---------------------------------------------------------------------------------------------

/// Liga os callbacks da global `CadernoMoveisUi` e, em compilação de teste, o gancho de captura.
pub fn ligar(ctx: &Ctx) {
    let Some(app) = ctx.app.upgrade() else {
        return;
    };
    let g = app.global::<CadernoMoveisUi>();

    {
        let ctx = ctx.clone();
        g.on_abrir(move || {
            ctx.com_estado_e_janela(|app, e| abrir(app, e, &ctx));
        });
    }
    {
        let ctx = ctx.clone();
        g.on_alternar_movel(move |indice| {
            let indice = usize::try_from(indice).unwrap_or(usize::MAX);
            ctx.com_estado_e_janela(|app, e| {
                mudar(app, e, &ctx, |tela| {
                    let Some(movel) = tela.moveis.get(indice).map(|m| m.movel) else {
                        return false;
                    };
                    let marcado = !tela.marcados.contains(&movel);
                    marcar_movel(&mut tela.marcados, movel, marcado);
                    true
                });
            });
        });
    }
    {
        let ctx = ctx.clone();
        g.on_alternar_ambiente(move |indice| {
            let indice = usize::try_from(indice).unwrap_or(usize::MAX);
            ctx.com_estado_e_janela(|app, e| {
                mudar(app, e, &ctx, |tela| {
                    let grupos = agrupar(&tela.moveis);
                    let Some(grupo) = grupos.get(indice) else {
                        return false;
                    };
                    let ids: Vec<Id<Movel>> =
                        grupo.moveis.iter().map(|i| tela.moveis[*i].movel).collect();
                    alternar_grupo(&mut tela.marcados, &ids);
                    true
                });
            });
        });
    }
    {
        let ctx = ctx.clone();
        g.on_marcar_todos(move |marcado| {
            ctx.com_estado_e_janela(|app, e| {
                mudar(app, e, &ctx, |tela| {
                    for id in tela.ids() {
                        marcar_movel(&mut tela.marcados, id, marcado);
                    }
                    true
                });
            });
        });
    }
    {
        let ctx = ctx.clone();
        g.on_marcar_vista(move |vista, marcado| {
            let vista = usize::try_from(vista).unwrap_or(usize::MAX);
            ctx.com_estado_e_janela(|app, e| {
                mudar(app, e, &ctx, |tela| {
                    match incluida_mut(&mut tela.opcoes, vista) {
                        Some(flag) => {
                            *flag = marcado;
                            true
                        }
                        None => false,
                    }
                });
            });
        });
    }
    {
        let ctx = ctx.clone();
        g.on_marcar_indice(move |marcado| {
            ctx.com_estado_e_janela(|app, e| {
                mudar(app, e, &ctx, |tela| {
                    tela.opcoes.incluir_indice = marcado;
                    true
                });
            });
        });
    }
    {
        let ctx = ctx.clone();
        g.on_escolher_escala(move |vista, indice| {
            let vista = usize::try_from(vista).unwrap_or(usize::MAX);
            let indice = usize::try_from(indice).unwrap_or(usize::MAX);
            ctx.com_estado_e_janela(|app, e| {
                mudar(app, e, &ctx, |tela| {
                    escolher_escala(&mut tela.opcoes, vista, indice)
                });
            });
        });
    }
    {
        let ctx = ctx.clone();
        g.on_escolher_folha(move |vista, indice| {
            let vista = usize::try_from(vista).unwrap_or(usize::MAX);
            let indice = usize::try_from(indice).unwrap_or(usize::MAX);
            ctx.com_estado_e_janela(|app, e| {
                mudar(app, e, &ctx, |tela| {
                    escolher_folha(&mut tela.opcoes, vista, indice)
                });
            });
        });
    }
    {
        let ctx = ctx.clone();
        g.on_editar_fase(move |texto| {
            let texto = texto.to_string();
            ctx.com_estado_e_janela(|app, e| {
                mudar(app, e, &ctx, |tela| {
                    tela.opcoes.fase = texto;
                    true
                });
            });
        });
    }
    {
        let ctx = ctx.clone();
        g.on_aplicar(move || {
            ctx.com_estado_e_janela(|app, e| aplicar(app, e, &ctx));
        });
    }
    {
        let ctx = ctx.clone();
        g.on_exportar_pdf(move || {
            ctx.com_estado_e_janela(exportar_pdf);
        });
    }
    {
        let ctx = ctx.clone();
        g.on_fechar(move || {
            ctx.com_estado_e_janela(|app, e| {
                if !e.caderno_moveis.tela.as_ref().is_some_and(|t| t.gravando) {
                    fechar(app, e);
                }
            });
        });
    }
    {
        let ctx = ctx.clone();
        g.on_previa_pronta(move || chegou_a_resposta(ctx.clone(), TENTATIVAS_DA_RESPOSTA));
    }

    // Só em compilações de teste (capturas de tela sob Xvfb, onde ninguém clica). Espera o projeto da linha de
    // comando abrir, como o gancho do `completar_ui.rs`.
    if cfg!(debug_assertions)
        && let Some(modo) = std::env::var("AXIORDOS_TESTE_CADERNO_MOVEIS")
            .ok()
            .filter(|m| !m.is_empty())
    {
        agendar_gancho(ctx.clone(), modo, Duration::from_millis(1500), 40);
    }
}

/// Roda o gancho quando não há abertura de projeto em curso; tenta de novo a cada 250 ms, até `tentativas` vezes.
fn agendar_gancho(ctx: Ctx, modo: String, atraso: Duration, tentativas: u32) {
    slint::Timer::single_shot(atraso, move || {
        let mut feito = false;
        ctx.com_estado_e_janela(|app, e| {
            if e.abertura_em_curso.is_none() {
                gancho_de_teste(app, e, &ctx, &modo);
                feito = true;
            }
        });
        if !feito && tentativas > 0 {
            agendar_gancho(ctx, modo, Duration::from_millis(250), tentativas - 1);
        }
    });
}

/// O gancho de `AXIORDOS_TESTE_CADERNO_MOVEIS`: abre a tela e, nos modos de aplicar, aplica quando a prévia fica pronta.
/// O modo `fichas` abre a tela com a ficha de cada peça ligada (captura de tela da D8, M7b).
fn gancho_de_teste(app: &Janela, e: &mut Estado, ctx: &Ctx, modo: &str) {
    e.caderno_moveis.gancho = match modo {
        "abrir-aplicar" => Some(Gancho::Aplicar),
        "abrir-aplicar-exportar" => Some(Gancho::AplicarEExportar),
        "abrir" | "fichas" => None,
        "calculando" => {
            e.caderno_moveis.sem_conta = true;
            None
        }
        _ => return,
    };
    abrir(app, e, ctx);
    if modo == "fichas" {
        mudar(app, e, ctx, |tela| {
            tela.opcoes.incluir_ficha_de_peca = true;
            true
        });
    }
}

/// Depois de uma prévia pronta, o gancho aplica (uma vez) e, no modo de exportar, abre o PDF depois da gravação.
fn gancho_depois_da_previa(app: &Janela, e: &mut Estado, ctx: &Ctx) {
    let Some(gancho) = e.caderno_moveis.gancho else {
        return;
    };
    let pronta = e
        .caderno_moveis
        .tela
        .as_ref()
        .is_some_and(TelaCadernoDosMoveis::pode_aplicar);
    if !pronta {
        return;
    }
    e.caderno_moveis.gancho = None;
    e.caderno_moveis.exportar_depois_do_gancho = gancho == Gancho::AplicarEExportar;
    aplicar(app, e, ctx);
}

#[cfg(test)]
mod testes {
    use super::*;

    fn movel(
        numero: &str,
        nome: &str,
        ambiente: Option<Id<Ambiente>>,
        nome_do_ambiente: &str,
        sem_pecas: bool,
    ) -> MovelParaOCaderno {
        MovelParaOCaderno {
            movel: Id::novo(),
            numero: numero.to_owned(),
            nome: nome.to_owned(),
            ambiente,
            nome_do_ambiente: nome_do_ambiente.to_owned(),
            sem_pecas,
        }
    }

    #[test]
    fn agrupa_por_ambiente_na_ordem_da_primeira_aparicao() {
        let sala = Id::novo();
        let cozinha = Id::novo();
        let moveis = vec![
            movel("A-01", "Armário", Some(sala), "Sala", false),
            movel("B-01", "Balcão", Some(cozinha), "Cozinha", false),
            movel("A-02", "Estante", Some(sala), "Sala", false),
            movel("A DEFINIR", "Solto", None, "", false),
        ];
        let grupos = agrupar(&moveis);
        assert_eq!(grupos.len(), 3);
        assert_eq!(grupos[0].nome, "Sala");
        assert_eq!(grupos[0].moveis, vec![0, 2]);
        assert_eq!(grupos[1].nome, "Cozinha");
        assert_eq!(grupos[1].moveis, vec![1]);
        assert_eq!(grupos[2].nome, "Sem ambiente");
        assert_eq!(grupos[2].moveis, vec![3]);
    }

    #[test]
    fn rotulo_do_movel_diz_quando_nao_tem_peca() {
        let m = movel("A-03", "Prateleira", None, "", true);
        assert_eq!(rotulo_do_movel(&m), "A-03 Prateleira (sem peças)");
        let m = movel("A-01", "Armário", None, "", false);
        assert_eq!(rotulo_do_movel(&m), "A-01 Armário");
    }

    #[test]
    fn marcar_um_um_ambiente_e_todos() {
        let a = Id::novo();
        let b = Id::novo();
        let mut marcados = BTreeSet::new();
        marcar_movel(&mut marcados, a, true);
        assert!(marcados.contains(&a) && !marcados.contains(&b));
        marcar_movel(&mut marcados, a, false);
        assert!(marcados.is_empty());

        // Um ambiente com um marcado: o clique marca os dois; o próximo clique desmarca os dois.
        marcar_movel(&mut marcados, a, true);
        alternar_grupo(&mut marcados, &[a, b]);
        assert_eq!(marcados.len(), 2);
        alternar_grupo(&mut marcados, &[a, b]);
        assert!(marcados.is_empty());
    }

    #[test]
    fn selecao_e_todos_so_com_todos_marcados() {
        let a = Id::novo();
        let b = Id::novo();
        let ids = [a, b];
        let mut marcados: BTreeSet<Id<Movel>> = ids.iter().copied().collect();
        assert_eq!(selecao_de(&ids, &marcados), SelecaoDeMoveis::Todos);
        marcados.remove(&b);
        assert_eq!(
            selecao_de(&ids, &marcados),
            SelecaoDeMoveis::Alguns(marcados.clone())
        );
    }

    #[test]
    fn seletor_fora_da_lista_nao_muda_nada() {
        let antes = OpcoesDoCadernoDosMoveis::default();
        let mut opcoes = antes.clone();
        assert!(!escolher_escala(&mut opcoes, 0, 999));
        assert!(!escolher_escala(&mut opcoes, 9, 1));
        assert!(!escolher_escala(&mut opcoes, 3, 1), "quadro não tem escala");
        assert!(!escolher_folha(&mut opcoes, 0, 999));
        assert!(!escolher_folha(&mut opcoes, 9, 0));
        assert_eq!(opcoes, antes);
    }

    #[test]
    fn escala_e_folha_automaticas_e_fixas_pelo_seletor() {
        let mut opcoes = OpcoesDoCadernoDosMoveis::default();
        // Faixa padrão de 1:10 a 1:25: as normalizadas dentro dela.
        assert_eq!(
            opcoes_de_escala(&opcoes),
            vec!["Automática", "1:10", "1:20", "1:25"]
        );
        assert_eq!(opcoes_de_folha(&opcoes)[0], "Automática");
        assert!(escolher_escala(&mut opcoes, 0, 2));
        assert_eq!(opcoes.vistas.externa.escala, EscalaPedida::Fixa(20));
        assert_eq!(indice_da_escala(EscalaPedida::Fixa(20), &opcoes, 0), 2);
        assert!(escolher_escala(&mut opcoes, 0, 0));
        assert_eq!(opcoes.vistas.externa.escala, EscalaPedida::Automatica);
        assert_eq!(
            opcoes.vistas.interna.escala,
            EscalaPedida::Automatica,
            "só a vista escolhida muda"
        );
        assert!(escolher_folha(&mut opcoes, 4, 1));
        let primeira = folhas_da_tela(&OpcoesDoCadernoDosMoveis::default())[0];
        assert_eq!(
            opcoes.vistas.quadro_de_ferragens.folha,
            FolhaPedida::Fixa(primeira)
        );
    }

    #[test]
    fn escala_fixa_do_arquivo_aparece_no_seletor_mesmo_fora_da_faixa() {
        let mut opcoes = OpcoesDoCadernoDosMoveis::default();
        opcoes.vistas.corte.escala = EscalaPedida::Fixa(100);
        // 1:100 não está na faixa de 1:10 a 1:25, mas tem de aparecer para o seletor mostrar o uso.
        assert!(opcoes_de_escala(&opcoes).contains(&"1:100".to_owned()));
        assert_eq!(indice_da_escala(EscalaPedida::Fixa(100), &opcoes, 0), 4);
    }

    #[test]
    fn resumo_com_singular_plural_e_zeros() {
        assert_eq!(resumo_da_previa(11, 4, 0, 0, 0), "11 pranchas de 4 móveis.");
        assert_eq!(resumo_da_previa(1, 1, 0, 0, 0), "1 prancha de 1 móvel.");
        assert_eq!(resumo_da_previa(0, 0, 0, 0, 0), "0 pranchas de 0 móveis.");
        assert_eq!(
            resumo_da_previa(5, 2, 1, 2, 1),
            "5 pranchas de 2 móveis. 1 sai do projeto. 2 editadas à mão ficam. 1 editada recebe o nome novo do móvel."
        );
        assert_eq!(
            resumo_da_previa(5, 2, 3, 1, 2),
            "5 pranchas de 2 móveis. 3 saem do projeto. 1 editada à mão fica. 2 editadas recebem o nome novo do móvel."
        );
    }

    fn textos_de(n: usize) -> Vec<String> {
        (0..n).map(|i| format!("aviso {i}")).collect()
    }

    #[test]
    fn avisos_com_zero_trinta_trinta_e_um_e_omitidos() {
        assert!(linhas_com_resto(&textos_de(0), 0).is_empty());
        let trinta = linhas_com_resto(&textos_de(30), 0);
        assert_eq!(trinta.len(), 30, "30 avisos cabem sem resto");
        let trinta_e_um = linhas_com_resto(&textos_de(31), 0);
        assert_eq!(trinta_e_um.len(), 31);
        assert_eq!(trinta_e_um[30], "… e mais 1");
        // Os omitidos da conta entram no resto, mesmo com 30 na lista.
        let com_omitidos = linhas_com_resto(&textos_de(30), 5);
        assert_eq!(com_omitidos[30], "… e mais 5");
        let mais = linhas_com_resto(&textos_de(31), 2);
        assert_eq!(mais[30], "… e mais 3");
    }

    #[test]
    fn resposta_de_pedido_velho_nao_vale() {
        assert!(resposta_vale(7, 7));
        assert!(
            !resposta_vale(8, 7),
            "uma mudança depois torna a conta velha"
        );
    }

    #[test]
    fn pedido_novo_com_um_rodando_guarda_so_o_ultimo() {
        let mut fila: Fila<&str> = Fila::default();
        assert_eq!(fila.pedir(1, "um"), Some((1, "um")), "o primeiro começa já");
        assert_eq!(fila.pedir(2, "dois"), None, "com um rodando, espera");
        assert_eq!(
            fila.pedir(3, "tres"),
            None,
            "o terceiro troca o que esperava"
        );
        assert_eq!(fila.terminou(), Some((3, "tres")), "só o último começa");
        assert_eq!(fila.terminou(), None, "nada mais espera");
        assert_eq!(
            fila.pedir(4, "quatro"),
            Some((4, "quatro")),
            "a fila está livre"
        );
    }

    #[test]
    fn fechar_a_tela_descarta_o_pedido_que_esperava() {
        let mut fila: Fila<&str> = Fila::default();
        assert!(fila.pedir(1, "um").is_some());
        assert!(fila.pedir(2, "dois").is_none());
        fila.parar();
        assert_eq!(fila.terminou(), None);
    }

    #[test]
    fn aplicar_so_com_previa_em_dia_sem_gravacao_e_com_movel_marcado() {
        assert!(pode_aplicar_com(true, false, 1));
        assert!(!pode_aplicar_com(false, false, 1), "calculando ou com erro");
        assert!(!pode_aplicar_com(true, true, 1), "gravação em curso");
        assert!(!pode_aplicar_com(true, false, 0), "nenhum móvel marcado");
    }

    #[test]
    fn sem_movel_ou_sem_marcado_nao_ha_conta() {
        let sem_moveis =
            TelaCadernoDosMoveis::nova(OpcoesDoCadernoDosMoveis::default(), Vec::new());
        match sem_moveis.situacao_antes_da_conta() {
            Situacao::Parada(texto) => assert_eq!(texto, "O projeto ainda não tem móvel."),
            outra => panic!("situação inesperada: {outra:?}"),
        }
        let mut tela = TelaCadernoDosMoveis::nova(
            OpcoesDoCadernoDosMoveis::default(),
            vec![movel("A-01", "Armário", None, "", false)],
        );
        assert!(matches!(
            tela.situacao_antes_da_conta(),
            Situacao::Calculando
        ));
        tela.marcados.clear();
        match tela.situacao_antes_da_conta() {
            Situacao::Parada(texto) => assert_eq!(texto, "Marque pelo menos um móvel."),
            outra => panic!("situação inesperada: {outra:?}"),
        }
    }

    /// Exportar PDF do caderno dos móveis: só as pranchas pedidas saem marcadas, mesmo com outra prancha (de
    /// arquitetura, ou feita à mão) no projeto.
    #[test]
    fn exportar_marca_so_as_pranchas_pedidas() {
        use modelo::Prancha;
        let mut banco = crate::prancha_teste::Banco::novo(editor::Sessao::nova());
        banco
            .ui
            .nova_prancha(&mut banco.sessao, "Arquitetura: planta", 0);
        banco
            .ui
            .nova_prancha(&mut banco.sessao, "Caderno dos móveis: A-01", 0);
        let ids: Vec<Id<Prancha>> = banco
            .sessao
            .projeto()
            .pranchas()
            .iter()
            .map(|(id, _)| id)
            .collect();
        assert_eq!(ids.len(), 2);
        let do_caderno = vec![ids[1]];
        banco.ui.abrir_exportar_com(&banco.sessao, &do_caderno);
        assert_eq!(banco.ui.marcadas_para_teste(), do_caderno);
    }
    fn tela_com_movel_um() -> TelaCadernoDosMoveis {
        TelaCadernoDosMoveis::nova(
            OpcoesDoCadernoDosMoveis::default(),
            vec![movel("A-01", "Armário", None, "", false)],
        )
    }

    /// Resposta em dia: a tela aberta espera o número, a conta vale e a fila fica livre.
    #[test]
    fn chegada_em_dia_vale_e_libera_a_fila() {
        let mut fila: Fila<&str> = Fila::default();
        assert!(fila.pedir(1, "a").is_some());
        let c = chegada(1, true, &mut fila, Some((1, Ok::<u8, String>(7))));
        assert_eq!(c.resultado, Some(Ok(7)));
        assert!(c.proximo.is_none());
        assert!(fila.pedir(2, "b").is_some(), "a fila ficou livre");
    }

    /// Resposta velha (de um número que já mudou) é jogada fora, e a fila anda.
    #[test]
    fn chegada_velha_e_jogada_fora() {
        let mut fila: Fila<&str> = Fila::default();
        assert!(fila.pedir(1, "a").is_some());
        let c = chegada(2, true, &mut fila, Some((1, Ok::<u8, String>(7))));
        assert!(c.resultado.is_none());
        assert!(c.proximo.is_none());
    }

    /// A tela fechou no meio da conta: a resposta não vale, e o pedido que esperava também não.
    #[test]
    fn chegada_com_tela_fechada_no_meio_nao_mostra_nada() {
        let mut fila: Fila<&str> = Fila::default();
        assert!(fila.pedir(1, "a").is_some());
        assert!(fila.pedir(2, "b").is_none(), "espera na fila");
        fila.parar();
        let c = chegada(2, false, &mut fila, Some((1, Ok::<u8, String>(7))));
        assert!(c.resultado.is_none());
        assert!(c.proximo.is_none(), "o pedido que esperava foi descartado");
        assert!(fila.pedir(3, "c").is_some(), "a fila ficou livre");
    }

    /// Reaberta com a thread antiga ainda rodando: a resposta velha não vale, e o pedido da reabertura começa quando
    /// a thread antiga termina.
    #[test]
    fn chegada_reaberta_com_a_thread_antiga_rodando() {
        let mut fila: Fila<&str> = Fila::default();
        assert!(fila.pedir(1, "antiga").is_some());
        fila.parar();
        assert!(fila.pedir(2, "nova").is_none(), "espera a thread antiga");
        let c = chegada(2, true, &mut fila, Some((1, Ok::<u8, String>(7))));
        assert!(
            c.resultado.is_none(),
            "a resposta da thread antiga não vale"
        );
        assert_eq!(c.proximo, Some((2, "nova")));
    }

    /// Erro da conta chega como erro, na tela aberta e no número certo.
    #[test]
    fn chegada_de_erro_vale_como_erro() {
        let mut fila: Fila<&str> = Fila::default();
        assert!(fila.pedir(4, "a").is_some());
        let c = chegada(
            4,
            true,
            &mut fila,
            Some((4, Err::<u8, String>("sem móvel".into()))),
        );
        assert_eq!(c.resultado, Some(Err("sem móvel".to_owned())));
    }

    /// Pânico dentro da conta vira erro, e a janela segue.
    #[test]
    fn conta_que_entra_em_panico_vira_erro() {
        let r: Result<u8, String> = conta_com_guarda(|| panic!("de propósito"));
        assert_eq!(r, Err("a conta parou de forma inesperada".to_owned()));
        let ok: Result<u8, String> = conta_com_guarda(|| Ok(3));
        assert_eq!(ok, Ok(3));
    }

    /// Pedido guardado com a conta rodando: começa em seguida, e só o último.
    #[test]
    fn pedido_guardado_comeca_em_seguida_e_so_o_ultimo() {
        let mut fila: Fila<&str> = Fila::default();
        assert!(fila.pedir(1, "a").is_some());
        assert!(fila.pedir(2, "b").is_none());
        assert!(fila.pedir(3, "c").is_none(), "o c troca o b");
        let c = chegada(3, true, &mut fila, Some((1, Ok::<u8, String>(0))));
        assert!(c.resultado.is_none(), "a de 1 é velha");
        assert_eq!(c.proximo, Some((3, "c")));
        let c = chegada(3, true, &mut fila, Some((3, Ok::<u8, String>(9))));
        assert_eq!(c.resultado, Some(Ok(9)));
        assert!(c.proximo.is_none());
    }

    #[test]
    fn rotulo_do_ambiente_mostra_a_parte_marcada() {
        assert_eq!(rotulo_do_ambiente("Sala", 0, 4), "Sala");
        assert_eq!(rotulo_do_ambiente("Sala", 4, 4), "Sala");
        assert_eq!(rotulo_do_ambiente("Sala", 2, 4), "Sala · 2 de 4");
    }

    #[test]
    fn mensagem_da_gravacao_com_singular_plural_e_zero() {
        assert_eq!(
            mensagem_da_gravacao(11, 2),
            "Caderno dos móveis gerado: 11 pranchas, 2 editadas à mão preservadas."
        );
        assert_eq!(
            mensagem_da_gravacao(11, 0),
            "Caderno dos móveis gerado: 11 pranchas."
        );
        assert_eq!(
            mensagem_da_gravacao(1, 1),
            "Caderno dos móveis gerado: 1 prancha, 1 editada à mão preservada."
        );
    }

    #[test]
    fn linha_da_previa_tira_a_escala_quando_nao_ha() {
        let mut l = LinhaDaPrevia {
            nome: "A-01 Balcão (2)".into(),
            folha: "A3 paisagem".into(),
            escala: "1:10".into(),
            vistas: 3,
            pendencias: 0,
            nao_cabe: false,
        };
        assert_eq!(
            linha_da_previa_dos_moveis(&l, "interna, corte e peças"),
            "A-01 Balcão (2) · A3 paisagem · 1:10 · interna, corte e peças"
        );
        l.escala = String::new();
        assert_eq!(
            linha_da_previa_dos_moveis(&l, "índice"),
            "A-01 Balcão (2) · A3 paisagem · índice"
        );
        l.escala = "1:10".into();
        l.pendencias = 2;
        l.nao_cabe = true;
        assert_eq!(
            linha_da_previa_dos_moveis(&l, "peças 2"),
            "A-01 Balcão (2) · A3 paisagem · 1:10 · peças 2 · 2 pendência(s) · NÃO CABE na folha"
        );
    }

    #[test]
    fn linhas_da_previa_param_em_duzentas_com_o_resto() {
        let itens: Vec<String> = (0..201).map(|i| format!("p{i}")).collect();
        let linhas = linhas_com_resto_ate(&itens, 0, LINHAS_DA_PREVIA);
        assert_eq!(linhas.len(), 201);
        assert_eq!(linhas.last().map(String::as_str), Some("… e mais 1"));
        let linhas = linhas_com_resto_ate(&itens, 5, LINHAS_DA_PREVIA);
        assert_eq!(linhas.last().map(String::as_str), Some("… e mais 6"));
    }

    /// Um modelo só é trocado quando o conteúdo mudou: a caixa aberta não fecha à toa.
    #[test]
    fn modelo_so_troca_quando_o_conteudo_muda() {
        let atual = ModelRc::new(VecModel::from(vec![1, 2, 3]));
        let mut trocas = 0;
        se_mudou(atual.clone(), vec![1, 2, 3], |_| trocas += 1);
        assert_eq!(trocas, 0, "igual: não troca");
        se_mudou(atual.clone(), vec![1, 2], |_| trocas += 1);
        assert_eq!(trocas, 1, "tamanho diferente: troca");
        se_mudou(atual, vec![1, 9, 3], |_| trocas += 1);
        assert_eq!(trocas, 2, "valor diferente: troca");
    }

    /// Tela recém-aberta com caderno no projeto: a dica "O PDF sai com o que já foi aplicado." aparece.
    #[test]
    fn tela_nova_ja_diz_que_o_pdf_sai_com_o_aplicado() {
        assert!(tela_com_movel_um().mudou);
    }

    /// Externa 1:12 e Interna 1:20; a Externa vira 1:10: o seletor muda de itens, então as linhas nascem de novo.
    #[test]
    fn escala_que_muda_de_itens_recria_as_linhas() {
        let mut antes = OpcoesDoCadernoDosMoveis::default();
        antes.vistas.externa.escala = EscalaPedida::Fixa(12);
        antes.vistas.interna.escala = EscalaPedida::Fixa(20);
        let mut depois = antes.clone();
        depois.vistas.externa.escala = EscalaPedida::Fixa(10);
        assert!(recriar_as_linhas(
            &opcoes_de_escala(&antes),
            &opcoes_de_escala(&depois),
            &opcoes_de_escala_da_ficha(&antes),
            &opcoes_de_escala_da_ficha(&depois),
            &opcoes_de_folha(&antes),
            &opcoes_de_folha(&depois),
        ));
    }

    /// Só o índice escolhido muda (a Externa passa de Automática para uma escala que já está na lista): a lista é a
    /// mesma, e as linhas não nascem de novo.
    #[test]
    fn mudar_so_o_indice_nao_recria_as_linhas() {
        let antes = OpcoesDoCadernoDosMoveis::default();
        let d = denominadores_da_vista(&antes, 0)[0];
        let mut depois = antes.clone();
        depois.vistas.externa.escala = EscalaPedida::Fixa(d);
        assert_ne!(
            indice_de_escala_da_vista(&antes, 0),
            indice_de_escala_da_vista(&depois, 0),
            "o índice mudou de fato"
        );
        assert!(!recriar_as_linhas(
            &opcoes_de_escala(&antes),
            &opcoes_de_escala(&depois),
            &opcoes_de_escala_da_ficha(&antes),
            &opcoes_de_escala_da_ficha(&depois),
            &opcoes_de_folha(&antes),
            &opcoes_de_folha(&depois),
        ));
    }

    /// D8, M7b: a ficha tem a própria lista de escala (1:2, 1:5, 1:10 e 1:20, sem a faixa), e a fixa dela não
    /// entra nas outras três, nem as fixas delas na ficha.
    #[test]
    fn ficha_tem_lista_propria_de_escala_e_nao_se_mistura() {
        assert_eq!(VISTAS_DA_TELA.len(), 6);
        assert_eq!(VISTAS_DA_TELA[5], "Ficha de cada peça");
        assert!(tem_escala(0) && tem_escala(1) && tem_escala(2) && tem_escala(5));
        assert!(!tem_escala(3) && !tem_escala(4) && !tem_escala(9));

        let padrao = OpcoesDoCadernoDosMoveis::default();
        assert_eq!(denominadores_da_vista(&padrao, 5), vec![2, 5, 10, 20]);
        assert_eq!(opcoes_de_escala_da_ficha(&padrao)[0], "Automática");
        assert_eq!(opcoes_de_escala_da_ficha(&padrao)[1], "1:2");

        let mut o = padrao.clone();
        o.vistas.ficha_de_peca.escala = EscalaPedida::Fixa(50);
        o.vistas.interna.escala = EscalaPedida::Fixa(40);
        assert!(denominadores_da_vista(&o, 5).contains(&50));
        assert!(!denominadores_da_vista(&o, 5).contains(&40));
        assert!(denominadores_da_vista(&o, 0).contains(&40));
        assert!(!denominadores_da_vista(&o, 0).contains(&50));
        assert_eq!(indice_da_escala(EscalaPedida::Fixa(50), &o, 5), 5);
    }

    /// D8, M7b: o seletor da ficha escolhe a escala só dela, e a lista da ficha que muda recria as linhas.
    #[test]
    fn escolher_escala_da_ficha_muda_so_a_ficha() {
        let mut o = OpcoesDoCadernoDosMoveis::default();
        assert!(escolher_escala(&mut o, 5, 3));
        assert_eq!(o.vistas.ficha_de_peca.escala, EscalaPedida::Fixa(10));
        assert_eq!(o.vistas.externa.escala, EscalaPedida::Automatica);
        assert!(escolher_escala(&mut o, 5, 0));
        assert_eq!(o.vistas.ficha_de_peca.escala, EscalaPedida::Automatica);
        assert!(!escolher_escala(&mut o, 5, 99), "índice fora da lista");
        assert!(!escolher_escala(&mut o, 4, 1), "quadro não tem escala");

        let antes = OpcoesDoCadernoDosMoveis::default();
        let mut depois = antes.clone();
        depois.vistas.ficha_de_peca.escala = EscalaPedida::Fixa(50);
        assert!(recriar_as_linhas(
            &opcoes_de_escala(&antes),
            &opcoes_de_escala(&depois),
            &opcoes_de_escala_da_ficha(&antes),
            &opcoes_de_escala_da_ficha(&depois),
            &opcoes_de_folha(&antes),
            &opcoes_de_folha(&depois),
        ));
    }
}
