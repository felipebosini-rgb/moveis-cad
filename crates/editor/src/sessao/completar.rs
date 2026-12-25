//! Completar com o catálogo: o móvel desenhado no iPad chega ao Windows com chapas provisórias
//! ("A definir") e sem ferragem de montagem. Aqui a sessão põe no que falta as escolhas do catálogo
//! da empresa, num passo só de desfazer.
//!
//! "Falta" não é "vazio". [`Sessao::falta_no_movel`] é o que o móvel precisa para sair: chapa
//! provisória, a ferragem que a junção da caixa pede (minifix e cavilha, ou parafuso) e o suporte
//! que as prateleiras reguláveis pedem. [`Sessao::campos_de_completar`] é o que o diálogo mostra:
//! o campo vazio, mesmo que não faça falta agora. O "Inserir móvel" deixa o parafuso vazio de
//! propósito (a junção padrão é minifix e cavilha): ele aparece vazio, mas não falta.
//!
//! Uma conta só ([`Sessao::completar_com_o_catalogo`]): preenche o que está vazio nos móveis do
//! pedido, copia do catálogo o que o projeto ainda não tem (numa transação), recalcula cada móvel
//! e recusa tudo se algum não puder ser completado. Falhou, o projeto, o histórico e a seleção
//! ficam como estavam.

use std::collections::{BTreeMap, BTreeSet};

use acervo::Acervos;
use catalogo::CatalogoDaEmpresa;
use chapas::{CodigoPendencia, Geracao, IdsAleatorios, Pendencia};
use modelo::{
    Alvo, Conteudo, Id, Item, ItemFerragem, JuncaoCaixa, Material, Movel, Projeto, Receita,
    Registro, RegraFuracao, Trecho, Tx, Vao,
};

use super::Sessao;
use super::atualizar_ferragens::manuais_com_furo;
use super::conferencia::copia_no_projeto;
use super::movel::ajuste_manual_que_nao_cabe_mais;
use crate::limites::LimitesDaCaixa;
use crate::materiais_do_acervo::{ImagensLidas, ImagensPendentes, copia_existente, materializar};
use crate::movel::{ErroEdicao, altura_dos_pes};
use crate::peca::nome_da_peca;

/// Um campo que o diálogo "Completar com o catálogo" mostra, na ordem da tela.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum CampoDeCompletar {
    Caixa,
    Fundo,
    Frente,
    FitaCaixa,
    FitaFrente,
    Minifix,
    Cavilha,
    Parafuso,
    Suporte,
}

impl CampoDeCompletar {
    /// Na ordem da tela.
    pub const TODOS: [CampoDeCompletar; 9] = [
        CampoDeCompletar::Caixa,
        CampoDeCompletar::Fundo,
        CampoDeCompletar::Frente,
        CampoDeCompletar::FitaCaixa,
        CampoDeCompletar::FitaFrente,
        CampoDeCompletar::Minifix,
        CampoDeCompletar::Cavilha,
        CampoDeCompletar::Parafuso,
        CampoDeCompletar::Suporte,
    ];

    /// O nome que o diálogo mostra.
    pub fn nome(self) -> &'static str {
        match self {
            CampoDeCompletar::Caixa => "chapa da caixa",
            CampoDeCompletar::Fundo => "chapa do fundo",
            CampoDeCompletar::Frente => "chapa da frente",
            CampoDeCompletar::FitaCaixa => "fita da caixa",
            CampoDeCompletar::FitaFrente => "fita da frente",
            CampoDeCompletar::Minifix => "minifix",
            CampoDeCompletar::Cavilha => "cavilha",
            CampoDeCompletar::Parafuso => "parafuso de montagem",
            CampoDeCompletar::Suporte => "suporte de prateleira",
        }
    }

    /// Como o pedido ao catálogo é citado nas recusas (as mesmas frases da inserção).
    fn para(self) -> &'static str {
        match self {
            CampoDeCompletar::Caixa => "material da caixa",
            CampoDeCompletar::Fundo => "material do fundo",
            CampoDeCompletar::Frente => "material da frente",
            CampoDeCompletar::FitaCaixa => "fita da caixa",
            CampoDeCompletar::FitaFrente => "fita da frente",
            CampoDeCompletar::Minifix => "minifix",
            CampoDeCompletar::Cavilha => "cavilha",
            CampoDeCompletar::Parafuso => "parafuso de montagem",
            CampoDeCompletar::Suporte => "suporte de prateleira",
        }
    }

    /// Os campos de chapa (caixa, fundo e frente): a escolha deles é obrigatória quando vazios.
    fn e_chapa(self) -> bool {
        matches!(
            self,
            CampoDeCompletar::Caixa | CampoDeCompletar::Fundo | CampoDeCompletar::Frente
        )
    }
}

/// O que o campo tem hoje no móvel.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SituacaoDoCampo {
    /// Já escolhido: aparece travado. Código e nome da cópia do projeto.
    Tem { codigo: String, nome: String },
    /// Vazio. `chapa_provisoria`: nas chapas é sempre `true`; na fita, diz se a chapa que ela acompanha é provisória; na ferragem, sempre `false`.
    Vazio { chapa_provisoria: bool },
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PedidoDeCompletar {
    pub movel: Id<Movel>,
    /// Código do catálogo por campo. Campo sem entrada = "nenhum".
    pub escolhas: BTreeMap<CampoDeCompletar, String>,
    /// Leva junto os outros móveis em que falta algo.
    pub outros: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ResultadoDeCompletar {
    /// Os móveis que mudaram, o do pedido primeiro.
    pub moveis: Vec<Id<Movel>>,
    /// Do móvel do pedido, todas as pendências do motor; dos outros, só as novas, com "Nome (A-03): " na frente.
    pub pendencias: Vec<String>,
    /// Avisos do acervo e de peça que continua "A definir".
    pub avisos: Vec<String>,
}

/// O que um campo recebe. Antes da transação, a cópia que o projeto já usa (id) ou o item do
/// catálogo; dentro dela, o id no projeto (a cópia nova já inserida).
#[derive(Clone, Debug)]
enum Valor {
    Material(Id<Material>),
    Item(Id<ItemFerragem>),
    MaterialDoCatalogo(Material),
    ItemDoCatalogo(ItemFerragem),
}

/// Um material do projeto é provisório quando é o "A definir".
fn provisorio(projeto: &Projeto, id: Id<Material>) -> bool {
    projeto.obter(id).is_some_and(Material::a_definir)
}

/// Se tem prateleira regulável em algum vão, inclusive nos vãos divididos.
fn tem_prateleira_regulavel(vao: &Vao) -> bool {
    match &vao.conteudo {
        Conteudo::Livre(itens) => itens
            .iter()
            .any(|i| matches!(i, Item::PrateleirasRegulaveis { .. })),
        Conteudo::Dividido { partes, .. } => {
            partes.iter().any(|p| tem_prateleira_regulavel(&p.vao))
        }
    }
}

/// O que o móvel precisa para sair (ver a regra no `//!` do arquivo).
fn falta_de(projeto: &Projeto, m: &Movel) -> Vec<CampoDeCompletar> {
    let Some(r) = m.receita.as_ref() else {
        return Vec::new();
    };
    let itens = r.padrao.itens;
    let juncao = r.padrao.juncao;
    CampoDeCompletar::TODOS
        .into_iter()
        .filter(|campo| match campo {
            CampoDeCompletar::Caixa => r
                .trechos
                .iter()
                .any(|t| provisorio(projeto, t.caixa.material_caixa)),
            CampoDeCompletar::Fundo => r
                .trechos
                .iter()
                .any(|t| provisorio(projeto, t.caixa.material_fundo)),
            CampoDeCompletar::Frente => r
                .trechos
                .iter()
                .any(|t| provisorio(projeto, t.caixa.material_frente)),
            CampoDeCompletar::FitaCaixa | CampoDeCompletar::FitaFrente => false,
            CampoDeCompletar::Minifix => {
                itens.minifix.is_none() && juncao == JuncaoCaixa::MinifixCavilha
            }
            CampoDeCompletar::Cavilha => {
                itens.cavilha.is_none()
                    && matches!(juncao, JuncaoCaixa::MinifixCavilha | JuncaoCaixa::Cavilha)
            }
            CampoDeCompletar::Parafuso => {
                itens.parafuso.is_none() && juncao == JuncaoCaixa::Parafuso
            }
            CampoDeCompletar::Suporte => {
                itens.suporte_prateleira.is_none()
                    && r.trechos
                        .iter()
                        .any(|t| tem_prateleira_regulavel(&t.interior))
            }
        })
        .collect()
}

fn situacao_da_chapa(
    projeto: &Projeto,
    r: &Receita,
    pega: fn(&Trecho) -> Id<Material>,
) -> SituacaoDoCampo {
    if r.trechos.iter().any(|t| provisorio(projeto, pega(t))) {
        return SituacaoDoCampo::Vazio {
            chapa_provisoria: true,
        };
    }
    match r.trechos.first().and_then(|t| projeto.obter(pega(t))) {
        Some(m) => SituacaoDoCampo::Tem {
            codigo: m.codigo.clone(),
            nome: m.nome.clone(),
        },
        None => SituacaoDoCampo::Vazio {
            chapa_provisoria: true,
        },
    }
}

fn situacao_da_fita(
    projeto: &Projeto,
    r: &Receita,
    fita: fn(&Trecho) -> Option<Id<Material>>,
    chapa: fn(&Trecho) -> Id<Material>,
) -> SituacaoDoCampo {
    let chapa_provisoria = r.trechos.iter().any(|t| provisorio(projeto, chapa(t)));
    let sem_fita = r.trechos.iter().any(|t| fita(t).is_none());
    let copia = r
        .trechos
        .first()
        .and_then(fita)
        .and_then(|id| projeto.obter(id));
    match copia {
        Some(m) if !sem_fita => SituacaoDoCampo::Tem {
            codigo: m.codigo.clone(),
            nome: m.nome.clone(),
        },
        _ => SituacaoDoCampo::Vazio { chapa_provisoria },
    }
}

fn situacao_da_ferragem(projeto: &Projeto, item: Option<Id<ItemFerragem>>) -> SituacaoDoCampo {
    match item.and_then(|id| projeto.obter(id)) {
        Some(i) => SituacaoDoCampo::Tem {
            codigo: i.codigo.clone(),
            nome: i.nome.clone(),
        },
        None => SituacaoDoCampo::Vazio {
            chapa_provisoria: false,
        },
    }
}

/// A situação dos nove campos, na ordem da tela.
fn campos_de(projeto: &Projeto, m: &Movel) -> Vec<(CampoDeCompletar, SituacaoDoCampo)> {
    let Some(r) = m.receita.as_ref() else {
        return Vec::new();
    };
    let itens = r.padrao.itens;
    vec![
        (
            CampoDeCompletar::Caixa,
            situacao_da_chapa(projeto, r, |t| t.caixa.material_caixa),
        ),
        (
            CampoDeCompletar::Fundo,
            situacao_da_chapa(projeto, r, |t| t.caixa.material_fundo),
        ),
        (
            CampoDeCompletar::Frente,
            situacao_da_chapa(projeto, r, |t| t.caixa.material_frente),
        ),
        (
            CampoDeCompletar::FitaCaixa,
            situacao_da_fita(
                projeto,
                r,
                |t| t.caixa.material_fita_caixa,
                |t| t.caixa.material_caixa,
            ),
        ),
        (
            CampoDeCompletar::FitaFrente,
            situacao_da_fita(
                projeto,
                r,
                |t| t.caixa.material_fita_frente,
                |t| t.caixa.material_frente,
            ),
        ),
        (
            CampoDeCompletar::Minifix,
            situacao_da_ferragem(projeto, itens.minifix),
        ),
        (
            CampoDeCompletar::Cavilha,
            situacao_da_ferragem(projeto, itens.cavilha),
        ),
        (
            CampoDeCompletar::Parafuso,
            situacao_da_ferragem(projeto, itens.parafuso),
        ),
        (
            CampoDeCompletar::Suporte,
            situacao_da_ferragem(projeto, itens.suporte_prateleira),
        ),
    ]
}

/// O valor que um campo já tem no móvel (a cópia que ele usa, no trecho da frente).
fn valor_do_projeto(r: &Receita, campo: CampoDeCompletar) -> Option<Valor> {
    let caixa = &r.trechos.first()?.caixa;
    match campo {
        CampoDeCompletar::Caixa => Some(Valor::Material(caixa.material_caixa)),
        CampoDeCompletar::Fundo => Some(Valor::Material(caixa.material_fundo)),
        CampoDeCompletar::Frente => Some(Valor::Material(caixa.material_frente)),
        CampoDeCompletar::FitaCaixa => caixa.material_fita_caixa.map(Valor::Material),
        CampoDeCompletar::FitaFrente => caixa.material_fita_frente.map(Valor::Material),
        CampoDeCompletar::Minifix => r.padrao.itens.minifix.map(Valor::Item),
        CampoDeCompletar::Cavilha => r.padrao.itens.cavilha.map(Valor::Item),
        CampoDeCompletar::Parafuso => r.padrao.itens.parafuso.map(Valor::Item),
        CampoDeCompletar::Suporte => r.padrao.itens.suporte_prateleira.map(Valor::Item),
    }
}

/// O item de ferragem que a regra de um campo aceita (a mesma conferência da inserção).
fn serve(campo: CampoDeCompletar, regra: &RegraFuracao) -> bool {
    match campo {
        CampoDeCompletar::Minifix => matches!(regra, RegraFuracao::Minifix(_)),
        CampoDeCompletar::Cavilha => matches!(regra, RegraFuracao::Cavilha(_)),
        CampoDeCompletar::Parafuso => matches!(regra, RegraFuracao::ParafusoMontagem(_)),
        CampoDeCompletar::Suporte => matches!(regra, RegraFuracao::SuportePrateleira(_)),
        _ => false,
    }
}

/// Confere a escolha do pedido no catálogo, com as frases da inserção.
fn conferir_escolha(
    campo: CampoDeCompletar,
    codigo: &str,
    catalogo: &CatalogoDaEmpresa,
) -> Result<Valor, ErroEdicao> {
    let para = campo.para();
    let nao_esta =
        || ErroEdicao::Catalogo(format!("{para}: o código {codigo:?} não está no catálogo"));
    match campo {
        CampoDeCompletar::FitaCaixa | CampoDeCompletar::FitaFrente => {
            let m = catalogo.material(codigo).ok_or_else(nao_esta)?;
            if !m.e_fita() {
                return Err(ErroEdicao::Catalogo(format!(
                    "{para}: {codigo:?} não é uma fita"
                )));
            }
            Ok(Valor::MaterialDoCatalogo(m.clone()))
        }
        _ if campo.e_chapa() => {
            let m = catalogo.material(codigo).ok_or_else(nao_esta)?;
            if !m.e_chapa() {
                return Err(ErroEdicao::Catalogo(format!(
                    "{para}: {codigo:?} não é uma chapa"
                )));
            }
            Ok(Valor::MaterialDoCatalogo(m.clone()))
        }
        _ => {
            let i = catalogo.item(codigo).ok_or_else(nao_esta)?;
            if !serve(campo, &i.regra) {
                return Err(ErroEdicao::Catalogo(format!(
                    "{para}: {codigo:?} tem regra de furação de outro modelo"
                )));
            }
            Ok(Valor::ItemDoCatalogo(i.clone()))
        }
    }
}

/// Dentro da transação: copia do catálogo o que o projeto ainda não tem (um material ou item por
/// código, mesmo que o código sirva a dois campos) e devolve o id de cada valor.
fn resolver(
    tx: &mut Tx<'_>,
    valores: &BTreeMap<CampoDeCompletar, Valor>,
    acervo: Option<&Acervos>,
    lidas: &mut ImagensLidas,
    pendentes: &mut ImagensPendentes,
    avisos: &mut Vec<String>,
) -> BTreeMap<CampoDeCompletar, Valor> {
    let mut materiais: BTreeMap<String, Id<Material>> = BTreeMap::new();
    let mut itens: BTreeMap<String, Id<ItemFerragem>> = BTreeMap::new();
    let mut resolvidos = BTreeMap::new();
    for (campo, valor) in valores {
        let novo = match valor {
            Valor::Material(id) => Valor::Material(*id),
            Valor::Item(id) => Valor::Item(*id),
            Valor::MaterialDoCatalogo(m) => {
                let id = match materiais.get(&m.codigo) {
                    Some(&id) => id,
                    None => {
                        // A cópia que o projeto já tem é reaproveitada; só a nova é materializada.
                        let id = match copia_existente(tx.projeto().materiais(), m) {
                            Some(id) => id,
                            None => {
                                let copia =
                                    materializar(tx, m.clone(), acervo, lidas, pendentes, avisos);
                                tx.inserir(copia)
                            }
                        };
                        materiais.insert(m.codigo.clone(), id);
                        id
                    }
                };
                Valor::Material(id)
            }
            Valor::ItemDoCatalogo(i) => {
                let id = match itens.get(&i.codigo) {
                    Some(&id) => id,
                    None => {
                        let id = copia_no_projeto(tx.projeto().itens_ferragem(), i)
                            .unwrap_or_else(|| tx.inserir(i.clone()));
                        itens.insert(i.codigo.clone(), id);
                        id
                    }
                };
                Valor::Item(id)
            }
        };
        resolvidos.insert(*campo, novo);
    }
    resolvidos
}

/// Preenche, numa cópia do móvel, o que está vazio nele. Chapa: só onde ela era provisória. Fita:
/// onde não tem, e no móvel de fora só onde a chapa dela era provisória. Ferragem: só se o item é
/// `None`; o minifix do móvel de fora só entra se a junção dele é a do minifix (nas outras, o motor
/// usa a regra do minifix para a quantidade e a distância da furação). Devolve se algo entrou.
fn preencher(
    m: &mut Movel,
    do_pedido: bool,
    provisorias: &BTreeSet<Id<Material>>,
    valores: &BTreeMap<CampoDeCompletar, Valor>,
) -> bool {
    let Some(r) = m.receita.as_mut() else {
        return false;
    };
    let material = |campo: CampoDeCompletar| match valores.get(&campo) {
        Some(Valor::Material(id)) => Some(*id),
        _ => None,
    };
    let item = |campo: CampoDeCompletar| match valores.get(&campo) {
        Some(Valor::Item(id)) => Some(*id),
        _ => None,
    };
    // As chapas de antes: a fita só entra nos trechos cuja chapa era provisória.
    let era_caixa: Vec<bool> = r
        .trechos
        .iter()
        .map(|t| provisorias.contains(&t.caixa.material_caixa))
        .collect();
    let era_frente: Vec<bool> = r
        .trechos
        .iter()
        .map(|t| provisorias.contains(&t.caixa.material_frente))
        .collect();
    let minifix_serve = do_pedido || r.padrao.juncao == JuncaoCaixa::MinifixCavilha;
    let mut mudou = false;
    if let Some(id) = material(CampoDeCompletar::Caixa) {
        for (t, era) in r.trechos.iter_mut().zip(&era_caixa) {
            if *era {
                t.caixa.material_caixa = id;
                mudou = true;
            }
        }
    }
    if let Some(id) = material(CampoDeCompletar::Fundo) {
        for t in r.trechos.iter_mut() {
            if provisorias.contains(&t.caixa.material_fundo) {
                t.caixa.material_fundo = id;
                mudou = true;
            }
        }
    }
    if let Some(id) = material(CampoDeCompletar::Frente) {
        for (t, era) in r.trechos.iter_mut().zip(&era_frente) {
            if *era {
                t.caixa.material_frente = id;
                mudou = true;
            }
        }
    }
    if let Some(id) = material(CampoDeCompletar::FitaCaixa) {
        for (t, era) in r.trechos.iter_mut().zip(&era_caixa) {
            if t.caixa.material_fita_caixa.is_none() && (do_pedido || *era) {
                t.caixa.material_fita_caixa = Some(id);
                mudou = true;
            }
        }
    }
    if let Some(id) = material(CampoDeCompletar::FitaFrente) {
        for (t, era) in r.trechos.iter_mut().zip(&era_frente) {
            if t.caixa.material_fita_frente.is_none() && (do_pedido || *era) {
                t.caixa.material_fita_frente = Some(id);
                mudou = true;
            }
        }
    }
    let ferragens = [
        (CampoDeCompletar::Minifix, &mut r.padrao.itens.minifix),
        (CampoDeCompletar::Cavilha, &mut r.padrao.itens.cavilha),
        (CampoDeCompletar::Parafuso, &mut r.padrao.itens.parafuso),
        (
            CampoDeCompletar::Suporte,
            &mut r.padrao.itens.suporte_prateleira,
        ),
    ];
    for (campo, alvo) in ferragens {
        if campo == CampoDeCompletar::Minifix && !minifix_serve {
            continue;
        }
        if let (None, Some(id)) = (*alvo, item(campo)) {
            *alvo = Some(id);
            mudou = true;
        }
    }
    mudou
}

/// A pendência que o motor traz e que mata a troca quando é nova.
fn e_impedimento_novo(codigo: &CodigoPendencia) -> bool {
    matches!(
        codigo,
        CodigoPendencia::MedidaImpossivel
            | CodigoPendencia::MaiorQueAChapa
            | CodigoPendencia::CorredicaNaoCabe
    )
}

/// A frase da ferragem posta à mão que ficou sem furo, nos móveis do pedido e nos outros.
const FRASE_FERRAGEM_SEM_FURO: &str = "uma ferragem posta à mão ficou sem furo";

/// A ferragem posta à mão que ficou sem furo: o motor a relata sem alvo, com um identificador
/// interno na mensagem (`chapas/src/aplicacao.rs`). Quem compara o "antes" de `simular` não a tem,
/// então ela aparece como nova. Nos outros móveis ela sai daqui: quem perdeu o furo é avisado pela
/// conferência de `completar_sem_mensagem` (uma linha por ferragem); quem já não tinha furo não é
/// novidade.
fn e_ferragem_manual_sem_furo(p: &Pendencia) -> bool {
    p.codigo == CodigoPendencia::RegraNaoServe
        && p.alvo.is_none()
        && p.mensagem.starts_with("a ferragem manual")
}

/// A frase de uma pendência como o painel a mostra (com o alvo). A ferragem posta à mão sem furo
/// traz um identificador interno (`atualizar_ferragens.rs`): essa vira uma frase só.
fn frase_da_pendencia(p: &Pendencia) -> String {
    if e_ferragem_manual_sem_furo(p) {
        return FRASE_FERRAGEM_SEM_FURO.to_owned();
    }
    p.to_string()
}

/// A frase quando o catálogo não tem item que sirva a uma ferragem que falta no móvel do pedido.
/// Recebe só ferragens; lista vazia devolve `None` (fica a frase de hoje). A parte da junção só
/// entra com minifix, cavilha ou parafuso na lista.
fn frase_sem_opcao(sem_opcao: &[CampoDeCompletar]) -> Option<String> {
    if sem_opcao.is_empty() {
        return None;
    }
    let lista: Vec<&str> = sem_opcao.iter().map(|c| c.nome()).collect();
    let juncao = sem_opcao.iter().any(|c| {
        matches!(
            c,
            CampoDeCompletar::Minifix | CampoDeCompletar::Cavilha | CampoDeCompletar::Parafuso
        )
    });
    let fim = if juncao {
        "Cadastre em Móveis > Catálogo da empresa ou mude a junção da caixa no painel."
    } else {
        "Cadastre em Móveis > Catálogo da empresa."
    };
    Some(format!("O catálogo não tem {}. {fim}", lista.join(" nem ")))
}

/// A frase que impede a troca. Com alvo numa chapa, ela começa com o nome da peça.
fn frase_do_impedimento(p: &Pendencia, trechos: usize) -> String {
    match &p.alvo {
        Some(Alvo::Chapa(chave)) => format!("{}: {}", nome_da_peca(chave, trechos), p.mensagem),
        _ => frase_da_pendencia(p),
    }
}

/// O que identifica uma pendência para saber se ela é nova: o código, o alvo inteiro e a frase sem
/// dígitos, vírgulas e pontos (a frase muda com as medidas e não conta; como a `identidade` de
/// `sessao/correr.rs`, mas com o alvo inteiro).
type Identidade = (CodigoPendencia, Option<Alvo>, String);

fn identidade_da_pendencia(p: &Pendencia) -> Identidade {
    let frase: String = p
        .mensagem
        .chars()
        .filter(|c| !c.is_ascii_digit() && !matches!(c, ',' | '.'))
        .collect();
    (p.codigo, p.alvo.clone(), frase)
}

/// As pendências de `agora` que `antes` não tinha, contando as repetidas: cada uma de `antes`
/// cobre uma igual de `agora`, e a quantidade nova de uma identidade é o que passou da de antes.
fn pendencias_novas<'a>(agora: &'a [Pendencia], antes: &[Pendencia]) -> Vec<&'a Pendencia> {
    let mut sobram: Vec<Identidade> = antes.iter().map(identidade_da_pendencia).collect();
    let mut novas = Vec::new();
    for p in agora {
        let id = identidade_da_pendencia(p);
        match sobram.iter().position(|q| *q == id) {
            Some(i) => {
                sobram.swap_remove(i);
            }
            None => novas.push(p),
        }
    }
    novas
}

impl Sessao {
    /// O que falta no móvel para sair: chapa provisória e a ferragem que a junção ou as prateleiras
    /// pedem. Vazio se o móvel não existe, é livre, ou não falta nada. Nunca devolve fita.
    pub fn falta_no_movel(&self, movel: Id<Movel>) -> Vec<CampoDeCompletar> {
        self.projeto
            .obter(movel)
            .map(|m| falta_de(&self.projeto, m))
            .unwrap_or_default()
    }

    /// Os nove campos do diálogo, com o que cada um tem hoje. Vazio se o móvel não existe ou é livre.
    pub fn campos_de_completar(
        &self,
        movel: Id<Movel>,
    ) -> Vec<(CampoDeCompletar, SituacaoDoCampo)> {
        self.projeto
            .obter(movel)
            .map(|m| campos_de(&self.projeto, m))
            .unwrap_or_default()
    }

    /// Os outros móveis (sem `movel`) em que falta algo, na ordem da tabela.
    pub fn outros_moveis_a_completar(&self, movel: Id<Movel>) -> Vec<Id<Movel>> {
        self.projeto
            .moveis()
            .iter()
            .filter(|(id, _)| *id != movel)
            .filter(|(id, _)| !self.falta_no_movel(*id).is_empty())
            .map(|(id, _)| id)
            .collect()
    }

    /// O nome do móvel com o número, como as mensagens o citam ("Balcão (A-01)"). Sem número de
    /// verdade (código do ambiente ou número 0), só o nome.
    pub fn nome_com_numero(&self, movel: Id<Movel>) -> String {
        let Some(m) = self.projeto.obter(movel) else {
            return String::new();
        };
        let codigo = self.projeto.obter(m.ambiente).map_or(0, |a| a.codigo);
        if codigo == 0 || m.numero == 0 {
            return m.nome.clone();
        }
        format!("{} ({})", m.nome, modelo::numero_do_movel(codigo, m.numero))
    }

    /// Completa o móvel do pedido (e, com `outros`, os outros em que falta algo) com as escolhas do
    /// catálogo, num passo só de desfazer. Tudo ou nada: se algum móvel não puder ser completado,
    /// nada muda e a mensagem diz quais e por quê.
    pub fn completar_com_o_catalogo(
        &mut self,
        pedido: &PedidoDeCompletar,
        catalogo: &CatalogoDaEmpresa,
    ) -> Result<ResultadoDeCompletar, ErroEdicao> {
        match self.completar_sem_mensagem(pedido, catalogo) {
            Ok((resultado, mensagem)) => {
                self.mensagem = mensagem;
                Ok(resultado)
            }
            Err(e) => {
                self.mensagem = "Nada foi completado com o catálogo".to_string();
                Err(e)
            }
        }
    }

    fn completar_sem_mensagem(
        &mut self,
        pedido: &PedidoDeCompletar,
        catalogo: &CatalogoDaEmpresa,
    ) -> Result<(ResultadoDeCompletar, String), ErroEdicao> {
        // 1. Somente leitura, móvel inexistente e móvel livre.
        if self.somente_leitura {
            return Err(ErroEdicao::SomenteLeitura);
        }
        let atual = self
            .projeto
            .obter(pedido.movel)
            .ok_or(ErroEdicao::MovelInexistente)?
            .clone();
        let Some(receita) = atual.receita.as_ref() else {
            return Err(ErroEdicao::MovelLivre);
        };

        // 2. O valor de cada campo: o que o móvel do pedido já usa, ou a escolha conferida.
        let mut valores: BTreeMap<CampoDeCompletar, Valor> = BTreeMap::new();
        for (campo, situacao) in campos_de(&self.projeto, &atual) {
            match situacao {
                SituacaoDoCampo::Tem { .. } => {
                    if let Some(valor) = valor_do_projeto(receita, campo) {
                        valores.insert(campo, valor);
                    }
                }
                SituacaoDoCampo::Vazio { .. } => match pedido.escolhas.get(&campo) {
                    Some(codigo) => {
                        let valor = conferir_escolha(campo, codigo, catalogo)?;
                        valores.insert(campo, valor);
                    }
                    None if campo.e_chapa() => {
                        return Err(ErroEdicao::Catalogo(format!("escolha a {}", campo.nome())));
                    }
                    None => {}
                },
            }
        }

        // As ferragens que faltam no móvel do pedido e que o catálogo não tem (para a frase de
        // "não há o que completar", se nada mudar).
        let sem_opcao: Vec<CampoDeCompletar> = falta_de(&self.projeto, &atual)
            .into_iter()
            .filter(|c| {
                matches!(
                    c,
                    CampoDeCompletar::Minifix
                        | CampoDeCompletar::Cavilha
                        | CampoDeCompletar::Parafuso
                        | CampoDeCompletar::Suporte
                )
            })
            .filter(|c| !catalogo.itens.iter().any(|i| serve(*c, &i.regra)))
            .collect();

        // 3. Os móveis e o que é de antes (a transação é só uma: cópias e trocas juntas).
        let mut candidatos = vec![pedido.movel];
        if pedido.outros {
            candidatos.extend(self.outros_moveis_a_completar(pedido.movel));
        }
        let antes: Vec<(Id<Movel>, Movel)> = candidatos
            .iter()
            .filter_map(|id| self.projeto.obter(*id).map(|m| (*id, m.clone())))
            .collect();
        // O que o motor gera hoje em cada um, calculado antes da transação.
        let geracoes: Vec<Option<Geracao>> =
            antes.iter().map(|(id, m)| self.simular(*id, m)).collect();
        let provisorias: BTreeSet<Id<Material>> = self
            .projeto
            .materiais()
            .iter()
            .filter(|(_, m)| m.a_definir())
            .map(|(id, _)| id)
            .collect();
        // As ferragens postas à mão com furo hoje, nos móveis que podem mudar: se a troca tirar o
        // furo de alguma, a conferência depois da troca avisa (a troca não recusa por isso).
        let moveis_do_passo: BTreeSet<Id<Movel>> = candidatos.iter().copied().collect();
        let manuais = manuais_com_furo(&self.projeto, &moveis_do_passo);

        // 4. A transação: copia o que falta do catálogo e troca os móveis que mudam. Um móvel que não
        // muda sai da lista; sem nenhum, desfaz a cópia.
        let acervo = self.acervo.clone();
        let mut lidas = ImagensLidas::new();
        let mut pendentes = ImagensPendentes::new();
        let mut avisos: Vec<String> = Vec::new();
        let (mudados, mut registro) = self
            .projeto
            .transacao("Completar com o catálogo", |tx| {
                let resolvidos = resolver(
                    tx,
                    &valores,
                    acervo.as_deref(),
                    &mut lidas,
                    &mut pendentes,
                    &mut avisos,
                );
                let mut mudados = Vec::new();
                for (id, original) in &antes {
                    let mut novo = original.clone();
                    let do_pedido = *id == pedido.movel;
                    if preencher(&mut novo, do_pedido, &provisorias, &resolvidos)
                        && novo != *original
                    {
                        tx.substituir(*id, novo)?;
                        mudados.push(*id);
                    }
                }
                Ok(mudados)
            })
            .map_err(ErroEdicao::Projeto)?;
        if mudados.is_empty() {
            self.desfazer_registro(&registro);
            let frase = frase_sem_opcao(&sem_opcao)
                .unwrap_or_else(|| "não há o que completar com essa escolha".into());
            return Err(ErroEdicao::Completar(frase));
        }
        let nome = match mudados.as_slice() {
            [unico] => {
                let nome_do_movel = self
                    .projeto
                    .obter(*unico)
                    .map(|m| m.nome.clone())
                    .unwrap_or_default();
                format!("Completar {nome_do_movel} com o catálogo")
            }
            _ => format!("Completar {} móveis com o catálogo", mudados.len()),
        };
        registro.nome = nome.clone();

        // 5. Cada móvel que mudou: a primeira frase que valer, sem parar no primeiro que impedir.
        let mut impedidos: Vec<String> = Vec::new();
        let mut pendencias: Vec<String> = Vec::new();
        let mut n_do_pedido = 0;
        for id in &mudados {
            let Some(i) = antes.iter().position(|(a, _)| a == id) else {
                continue;
            };
            let original = &antes[i].1;
            let geracao = geracoes[i].as_ref();
            let rotulo = self.nome_com_numero(*id);
            match self.completar_um_movel(*id, original, geracao, &mut registro) {
                Ok(resumo) => {
                    let antes_pend: &[Pendencia] =
                        geracao.map(|g| g.pendencias.as_slice()).unwrap_or(&[]);
                    if *id == pedido.movel {
                        n_do_pedido = resumo.len();
                        pendencias.extend(resumo.iter().map(frase_da_pendencia));
                    } else {
                        pendencias.extend(
                            pendencias_novas(&resumo, antes_pend)
                                .into_iter()
                                .filter(|p| !e_ferragem_manual_sem_furo(p))
                                .map(|p| format!("{rotulo}: {}", frase_da_pendencia(p))),
                        );
                    }
                }
                Err(frase) => impedidos.push(format!("• {rotulo}: {frase}")),
            }
        }
        if !impedidos.is_empty() {
            self.desfazer_registro(&registro);
            return Err(ErroEdicao::Completar(format!(
                "Nada foi mudado. Com essa escolha, não dá para completar:\n{}",
                impedidos.join("\n")
            )));
        }
        // 5f. A ferragem posta à mão que tinha furo e perdeu: se é de outro móvel, ganha uma linha
        // (a do móvel do pedido já sai pelo motor, no passo 5). Não recusa a troca.
        for (id, _) in &manuais {
            let Some(f) = self.projeto.obter(*id) else {
                continue;
            };
            if f.movel == pedido.movel {
                continue;
            }
            if chapas::usinagens_da_ferragem(self.projeto.vista(), *id, f).is_err() {
                pendencias.push(format!(
                    "{}: {FRASE_FERRAGEM_SEM_FURO}",
                    self.nome_com_numero(f.movel)
                ));
            }
        }

        // 7. Tira do projeto os provisórios que nenhum móvel usa mais (nunca outro material).
        let referenciados = self.projeto.vista().materiais_referenciados();
        let orfaos: Vec<Id<Material>> = self
            .projeto
            .materiais()
            .iter()
            .filter(|(id, m)| m.a_definir() && !referenciados.contains(id))
            .map(|(id, _)| id)
            .collect();
        if !orfaos.is_empty() {
            match self.projeto.transacao(&nome, |tx| {
                for id in &orfaos {
                    tx.remover(*id)?;
                }
                Ok(())
            }) {
                Ok(((), seguinte)) => {
                    // Se o registro não funde, a cópia seguinte sai antes do passo (a ordem do desfazer).
                    let copia = seguinte.clone();
                    if let Err(e) = registro.fundir(seguinte) {
                        let _ = self.projeto.aplicar(&copia.inverso());
                        self.desfazer_registro(&registro);
                        return Err(ErroEdicao::Projeto(e));
                    }
                }
                Err(e) => {
                    self.desfazer_registro(&registro);
                    return Err(ErroEdicao::Projeto(e));
                }
            }
        }

        // 9. Avisos: as peças que continuam com material a definir nos móveis completados.
        for id in &mudados {
            let n = self
                .projeto
                .chapas_do_movel(*id)
                .filter(|(_, c)| provisorio(&self.projeto, c.material))
                .count();
            if n == 0 {
                continue;
            }
            let rotulo = self.nome_com_numero(*id);
            avisos.push(if n == 1 {
                format!(
                    "{rotulo}: 1 peça ainda está com o material a definir; escolha no painel da peça."
                )
            } else {
                format!(
                    "{rotulo}: {n} peças ainda estão com o material a definir; escolha no painel da peça."
                )
            });
        }

        // 8. Aplica as imagens, registra o passo (um só) e refaz o que depende dos móveis.
        self.aplicar_imagens_pendentes(pendentes);
        self.registrar_passo(registro);
        self.depois_de_mudar_moveis();

        let mensagem = if n_do_pedido == 0 {
            nome
        } else {
            format!(
                "{nome}: {n_do_pedido} {} do motor, veja no painel",
                if n_do_pedido == 1 {
                    "pendência"
                } else {
                    "pendências"
                }
            )
        };
        Ok((
            ResultadoDeCompletar {
                moveis: mudados,
                pendencias,
                avisos,
            },
            mensagem,
        ))
    }

    /// Os passos 5a a 5e para um móvel já trocado (`antes` é o móvel de antes da transação, e
    /// `geracao` o que o motor gerava nele). Devolve as pendências do recálculo, ou a frase que
    /// impede; quem chama desfaz tudo quando alguma frase impede.
    fn completar_um_movel(
        &mut self,
        id: Id<Movel>,
        antes: &Movel,
        geracao: Option<&Geracao>,
        registro: &mut Registro,
    ) -> Result<Vec<Pendencia>, String> {
        let Some(depois) = self.projeto.obter(id).cloned() else {
            return Err("o móvel não existe mais".into());
        };
        let Some(receita) = depois.receita.as_ref() else {
            return Ok(Vec::new());
        };
        let receita_de_antes = antes.receita.as_ref();
        // 5a. A medida da caixa dos trechos que trocaram a chapa da caixa ou do fundo. Só impede a
        // medida que cabia com as chapas de antes: a que já não cabia segue.
        for (i, trecho) in receita.trechos.iter().enumerate() {
            let Some(t_antes) = receita_de_antes.and_then(|r| r.trechos.get(i)) else {
                continue;
            };
            let trocou = t_antes.caixa.material_caixa != trecho.caixa.material_caixa
                || t_antes.caixa.material_fundo != trecho.caixa.material_fundo;
            if !trocou {
                continue;
            }
            let Some(limites) = self.limites_da_caixa(receita, i) else {
                continue;
            };
            let pes = altura_dos_pes(&trecho.caixa.base);
            let conferir = |l: &LimitesDaCaixa| {
                l.conferir_medidas(
                    Some(trecho.caixa.largura),
                    Some(trecho.caixa.altura + pes),
                    Some(trecho.caixa.profundidade),
                    pes,
                )
            };
            if let Err(frase) = conferir(&limites) {
                let cabia_antes = receita_de_antes
                    .and_then(|r| self.limites_da_caixa(r, i))
                    .is_some_and(|l| conferir(&l).is_ok());
                if cabia_antes {
                    return Err(frase);
                }
            }
        }
        // 5b. A frente de correr não pode ganhar pendência nova.
        self.conferir_pendencia_nova_do_correr(id, antes, &depois)
            .map_err(|e| e.to_string())?;
        // 5c. O recálculo das chapas e das ferragens.
        let (resumo, seguinte) =
            chapas::recalcular_movel(&mut self.projeto, id, &mut IdsAleatorios)
                .map_err(|e| e.to_string())?;
        // Se o registro não funde, o recálculo (já aplicado) sai do projeto antes da frase.
        let copia = seguinte.clone();
        if let Err(e) = registro.fundir(seguinte) {
            let _ = self.projeto.aplicar(&copia.inverso());
            return Err(ErroEdicao::Projeto(e).to_string());
        }
        // 5d. O ajuste manual da peça que não cabe mais na medida nova.
        if let Some(frase) =
            ajuste_manual_que_nao_cabe_mais(&self.projeto, id, antes, &resumo.pendencias, geracao)
        {
            return Err(frase);
        }
        // 5e. Pendência nova que impede (medida impossível, maior que a chapa, corrediça que não cabe).
        let antes_pend: &[Pendencia] = geracao.map(|g| g.pendencias.as_slice()).unwrap_or(&[]);
        let novas = pendencias_novas(&resumo.pendencias, antes_pend);
        if let Some(p) = novas.iter().find(|p| e_impedimento_novo(&p.codigo)) {
            return Err(frase_do_impedimento(p, receita.trechos.len()));
        }
        Ok(resumo.pendencias)
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    fn pendencia(codigo: CodigoPendencia, alvo: Option<Alvo>, mensagem: &str) -> Pendencia {
        Pendencia::nova(codigo, alvo, mensagem)
    }

    #[test]
    fn pendencia_que_ja_estava_nao_e_nova() {
        let antes = [pendencia(
            CodigoPendencia::MedidaImpossivel,
            None,
            "a folha X",
        )];
        let agora = [pendencia(
            CodigoPendencia::MedidaImpossivel,
            None,
            "a folha X",
        )];
        assert!(pendencias_novas(&agora, &antes).is_empty());
    }

    #[test]
    fn repetida_conta_de_novo_quando_a_quantidade_passa_da_de_antes() {
        let antes = [pendencia(
            CodigoPendencia::RegraNaoServe,
            None,
            "falta cavilha",
        )];
        let agora = [
            pendencia(CodigoPendencia::RegraNaoServe, None, "falta cavilha"),
            pendencia(CodigoPendencia::RegraNaoServe, None, "falta cavilha"),
        ];
        assert_eq!(pendencias_novas(&agora, &antes).len(), 1);
        assert_eq!(pendencias_novas(&agora, &[]).len(), 2);
    }

    #[test]
    fn digitos_e_pontuacao_da_frase_nao_contam() {
        let antes = [pendencia(
            CodigoPendencia::RegraNaoServe,
            None,
            "furos: 2, a 32.5",
        )];
        let agora = [pendencia(
            CodigoPendencia::RegraNaoServe,
            None,
            "furos: 3, a 64.5",
        )];
        assert!(pendencias_novas(&agora, &antes).is_empty());
    }

    #[test]
    fn alvo_diferente_e_pendencia_nova() {
        let chave = modelo::Chave::no_trecho(0, 1, modelo::Papel::LateralEsquerda, 0);
        let antes = [pendencia(
            CodigoPendencia::MaiorQueAChapa,
            None,
            "peça grande",
        )];
        let agora = [pendencia(
            CodigoPendencia::MaiorQueAChapa,
            Some(Alvo::Chapa(chave)),
            "peça grande",
        )];
        assert_eq!(pendencias_novas(&agora, &antes).len(), 1);
    }

    #[test]
    fn ferragem_posta_a_mao_sem_furo_vira_frase_sem_identificador() {
        let p = pendencia(
            CodigoPendencia::RegraNaoServe,
            None,
            "a ferragem manual f42 ficou sem usinagens: x",
        );
        assert_eq!(
            frase_da_pendencia(&p),
            "uma ferragem posta à mão ficou sem furo"
        );
    }

    #[test]
    fn regra_nao_serve_sem_alvo_com_outra_mensagem_sai_com_a_dela() {
        let p = pendencia(
            CodigoPendencia::RegraNaoServe,
            None,
            "falta cavilha na junção",
        );
        assert!(!e_ferragem_manual_sem_furo(&p));
        assert_eq!(frase_da_pendencia(&p), "falta cavilha na junção");
    }

    #[test]
    fn frase_sem_opcao_com_os_exemplos_exatos() {
        use CampoDeCompletar::{Cavilha, Minifix, Parafuso, Suporte};
        assert_eq!(
            frase_sem_opcao(&[Minifix, Cavilha]).as_deref(),
            Some(
                "O catálogo não tem minifix nem cavilha. Cadastre em Móveis > Catálogo da empresa ou mude a junção da caixa no painel."
            )
        );
        assert_eq!(
            frase_sem_opcao(&[Parafuso]).as_deref(),
            Some(
                "O catálogo não tem parafuso de montagem. Cadastre em Móveis > Catálogo da empresa ou mude a junção da caixa no painel."
            )
        );
        assert_eq!(
            frase_sem_opcao(&[Suporte]).as_deref(),
            Some(
                "O catálogo não tem suporte de prateleira. Cadastre em Móveis > Catálogo da empresa."
            )
        );
        assert_eq!(
            frase_sem_opcao(&[Minifix, Cavilha, Suporte]).as_deref(),
            Some(
                "O catálogo não tem minifix nem cavilha nem suporte de prateleira. Cadastre em Móveis > Catálogo da empresa ou mude a junção da caixa no painel."
            )
        );
    }

    #[test]
    fn frase_sem_opcao_com_lista_vazia_e_none() {
        assert_eq!(frase_sem_opcao(&[]), None);
    }
}
