//! Reimportação de um IFC sobre um projeto que já o tem: a comparação por GlobalId (prévia) e os
//! campos que são do projeto e não voltam do arquivo (ver `docs/leitor-ifc-conversao.md`,
//! "Reimportação").
//!
//! O Id de cada objeto é o UUID do GlobalId, então a chave da comparação é o próprio Id. Para cada
//! objeto que a conversão produz: se o projeto não tem o Id, ele **entra**; se tem, os campos do
//! projeto são copiados para o objeto novo (`preservar_*`) e, se o resultado é igual ao que está no
//! projeto, ele **fica como está**; se é diferente, ele **muda** (é trocado no lugar na aplicação). A malha de
//! referência que agora vem nativa muda: o nativo entra no lugar dela. O contrário é conflito: fica o nativo.
//!
//! A prévia é um ensaio da aplicação numa cópia do projeto: não há uma segunda conta que possa divergir.
//!
//! Não há "saiu": o que estava no projeto e não está no arquivo novo continua lá. Não dá para
//! distinguir um objeto que veio do IFC de um desenhado pela pessoa sem guardar a origem no
//! arquivo, e essa mudança de formato ainda não foi aprovada.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::convert::Infallible;

use modelo::{
    Abertura, Ambiente, Cobertura, Comodo, DetalheDaEsquadria, ETIQUETA_VEIO_DO_REVIT, Escada,
    Etiqueta, Forro, Id, Laje, Material, Nivel, Objeto, ObjetoMalha, Parede, Pilar, Piso, Projeto,
    Recurso, TipoDeFolha, Uuid, Viga, VistaProjeto,
};
use sha2::{Digest, Sha256};

use super::espacos::prender_forro;
use super::geom::proximo;
use super::marcas::tem_etiqueta;
use super::tipos::{
    AgregadorNativo, AvisoIfc, Conversao, ErroAplicacao, PE_DIREITO_DO_ULTIMO_NIVEL_MM,
    ResumoAplicacao,
};

/// Um objeto que a conversão traz: o tipo dele na prévia e as etiquetas.
pub(super) trait DoArquivo: Objeto + PartialEq {
    const TIPO: TipoObjeto;
    fn etiquetas(&self) -> &[Id<Etiqueta>];
    fn etiquetas_mut(&mut self) -> &mut Vec<Id<Etiqueta>>;
}

macro_rules! do_arquivo {
    ($($objeto:ident => $tipo:ident),* $(,)?) => {$(
        impl DoArquivo for $objeto {
            const TIPO: TipoObjeto = TipoObjeto::$tipo;
            fn etiquetas(&self) -> &[Id<Etiqueta>] {
                &self.etiquetas
            }
            fn etiquetas_mut(&mut self) -> &mut Vec<Id<Etiqueta>> {
                &mut self.etiquetas
            }
        }
    )*};
}

do_arquivo!(
    Nivel => Nivel,
    Ambiente => Ambiente,
    Comodo => Comodo,
    Parede => Parede,
    Abertura => Abertura,
    Piso => Piso,
    Forro => Forro,
    Pilar => Pilar,
    Viga => Viga,
    Laje => Laje,
    ObjetoMalha => Referencia,
);

/// Os tipos de objeto que a conversão produz ou que mudam com ela, na ordem de dependência.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum TipoObjeto {
    Nivel,
    Ambiente,
    Comodo,
    Parede,
    Abertura,
    Piso,
    Forro,
    Pilar,
    Viga,
    Laje,
    /// Ponto de instalação da pessoa (tomada, interruptor...): o arquivo não traz nenhum, mas o lado dele segue o lado
    /// de referência da parede.
    Ponto,
    /// Malha de referência (laje, pilar, móvel de outro programa...).
    Referencia,
}

impl TipoObjeto {
    /// O nome do tipo no plural, em português, para a tela.
    pub fn nome_plural(self) -> &'static str {
        match self {
            TipoObjeto::Nivel => "níveis",
            TipoObjeto::Ambiente => "ambientes",
            TipoObjeto::Comodo => "cômodos",
            TipoObjeto::Parede => "paredes",
            TipoObjeto::Abertura => "portas, janelas e vãos",
            TipoObjeto::Piso => "pisos",
            TipoObjeto::Forro => "forros",
            TipoObjeto::Pilar => "pilares",
            TipoObjeto::Viga => "vigas",
            TipoObjeto::Laje => "lajes",
            TipoObjeto::Ponto => "pontos de instalação",
            TipoObjeto::Referencia => "objetos de referência",
        }
    }
}

/// O resultado da comparação de uma conversão com um projeto: quantos objetos entram, quantos
/// mudam, por tipo, quantos ficam iguais e o que a aplicação avisa. Do projeto, só os nomes e as medidas citados nos
/// avisos.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Comparacao {
    /// Objetos que não existem no projeto (Id novo no arquivo), por tipo.
    pub entram: BTreeMap<TipoObjeto, usize>,
    /// Objetos que existem no projeto e mudaram, por tipo.
    pub mudam: BTreeMap<TipoObjeto, usize>,
    /// Objetos que existem no projeto e não mudaram (de todos os tipos).
    pub mantidos: usize,
    /// Conflitos: o arquivo traz como malha de referência o que o projeto tem como nativo. O projeto
    /// fica como está (a malha não entra e a geometria do arquivo não é aplicada), então isto não conta
    /// como algo a aplicar: não entra em `nada_a_aplicar`.
    ///
    /// Só no arquivo do Revit, e só da primeira vez, o nativo ganha a marca de que o Revit agora traz só a forma:
    /// isso é uma mudança, e conta também em `mudam`, no tipo do nativo.
    pub conflitos: BTreeMap<TipoObjeto, usize>,
    /// Dos que mudam, quantos vieram de um IFC comum e agora são atualizados pelo arquivo do Revit: os que ele traz e
    /// não têm a etiqueta "Veio do Revit", que passam a ter. O que é da pessoa e muda junto (a porta e a tomada dela)
    /// não conta. Sempre zero se a conversão não é de um `.rvt` (`OpcoesDoRevit::marcar`).
    pub vieram_de_ifc: usize,
    /// Por que o projeto recusaria a importação inteira, se a pessoa aplicasse: por exemplo, a parede encurtou no
    /// arquivo e a tomada dela ficou para fora. `None` é que o modelo aceita, e não que ela entra: a sessão do
    /// programa ainda recusa o projeto aberto só para leitura e as malhas que passam do limite de tamanho. Com a
    /// recusa, a conta dos objetos e os avisos podem parar no meio.
    pub recusa: Option<String>,
    /// Os avisos que a aplicação dá (do IR025 ao IR028, o IR038 e o IR039, sobre o que está no projeto, e o IR012), os mesmos de
    /// `ResumoAplicacao::avisos`. Os da conversão estão em `Conversao::avisos`.
    pub avisos: Vec<AvisoIfc>,
}

impl Comparacao {
    /// Quantos objetos entram, somando os tipos.
    pub fn total_entram(&self) -> usize {
        self.entram.values().sum()
    }

    /// Quantos objetos mudam, somando os tipos.
    pub fn total_mudam(&self) -> usize {
        self.mudam.values().sum()
    }

    /// Quantos conflitos (malha no arquivo onde o projeto tem nativo), somando os tipos.
    pub fn total_conflitos(&self) -> usize {
        self.conflitos.values().sum()
    }

    /// Não há nada a aplicar: nenhum objeto entra nem muda.
    pub fn nada_a_aplicar(&self) -> bool {
        self.total_entram() == 0 && self.total_mudam() == 0
    }

    pub(super) fn registrar_entrada(&mut self, tipo: TipoObjeto) {
        *self.entram.entry(tipo).or_default() += 1;
    }

    pub(super) fn registrar_mudanca(&mut self, tipo: TipoObjeto) {
        *self.mudam.entry(tipo).or_default() += 1;
    }

    pub(super) fn registrar_conflito(&mut self, tipo: TipoObjeto) {
        *self.conflitos.entry(tipo).or_default() += 1;
    }
}

/// Campos do projeto que a reimportação não troca: a etiqueta é da pessoa, e o código e a ordem
/// são numeração do projeto. Para os que o arquivo traz (nome, geometria, nível), vale o arquivo. O pé-direito tem
/// a sua regra no arquivo do Revit: ver [`PeDireito`].
pub(crate) fn preservar_nivel(novo: &mut Nivel, atual: &Nivel) {
    novo.etiquetas = atual.etiquetas.clone();
    novo.ordem = atual.ordem;
}

/// O nome, o código, a ordem, as etiquetas e o pé-direito do ambiente são do projeto depois da
/// importação: a pessoa pode ter renomeado, reordenado ou editado o pé-direito. Se o arquivo traz
/// outro pé-direito, a aplicação avisa (IR026) e mantém o do projeto.
pub(crate) fn preservar_ambiente(novo: &mut Ambiente, atual: &Ambiente) {
    novo.nome = atual.nome.clone();
    novo.codigo = atual.codigo;
    novo.ordem = atual.ordem;
    novo.etiquetas = atual.etiquetas.clone();
    novo.pe_direito = atual.pe_direito;
}

/// Projeto antigo grava a parede sem nível: ela vale o nível do ambiente (ou o mais baixo, se o
/// ambiente não tem nível). Se o arquivo põe a parede justamente nesse nível, ela segue sem nível,
/// como no projeto: não é mudança. `efetivo` é o nível que a parede tem depois da reimportação (ver
/// [`NiveisDepois::efetivo`]), o mesmo na prévia e na aplicação.
pub(crate) fn preservar_nivel_da_parede(
    novo: &mut Parede,
    atual: &Parede,
    efetivo: Option<Id<Nivel>>,
) {
    if atual.nivel.is_none() && novo.nivel == efetivo {
        novo.nivel = None;
    }
}

/// O que vale depois da reimportação, contado antes dela e pelo que o arquivo traz: o nível mais baixo do projeto
/// (os níveis do arquivo, com a ordem e as etiquetas do projeto, somados aos que o projeto não tem), o nível de
/// cada ambiente (o do arquivo, quando ele traz o ambiente; senão o do projeto) e os pavimentos cujo pé-direito
/// ninguém corrigiu.
pub(super) struct NiveisDepois {
    mais_baixo: Option<Id<Nivel>>,
    ambientes: HashMap<Id<Ambiente>, Option<Id<Nivel>>>,
    /// Só com `OpcoesDoRevit::pe_direito_na_faixa`: ver [`com_o_valor_da_conversao`].
    pe_direito_do_arquivo: HashSet<Id<Nivel>>,
    /// Os pavimentos do projeto, antes da importação, sem outro acima.
    ultimos: HashSet<Id<Nivel>>,
}

impl NiveisDepois {
    /// Conta sobre o projeto antes da importação. Quem aplica chama antes de inserir qualquer objeto.
    pub(super) fn calcular(conversao: &Conversao, projeto: VistaProjeto<'_>) -> Self {
        let mut niveis: Vec<(Id<Nivel>, Nivel)> = Vec::new();
        for (id, atual) in projeto.niveis().iter() {
            match conversao.niveis.iter().find(|(f, _)| *f == id) {
                Some((_, do_arquivo)) => {
                    let mut n = do_arquivo.clone();
                    preservar_nivel(&mut n, atual);
                    niveis.push((id, n));
                }
                None => niveis.push((id, atual.clone())),
            }
        }
        for (id, do_arquivo) in &conversao.niveis {
            if projeto.obter(*id).is_none() {
                niveis.push((*id, do_arquivo.clone()));
            }
        }
        let mais_baixo = niveis
            .iter()
            .min_by(|(_, a), (_, b)| {
                a.elevacao
                    .total_cmp(&b.elevacao)
                    .then(a.ordem.cmp(&b.ordem))
            })
            .map(|(id, _)| *id);
        let mut ambientes: HashMap<Id<Ambiente>, Option<Id<Nivel>>> = projeto
            .ambientes()
            .iter()
            .map(|(id, a)| (id, a.nivel))
            .collect();
        for (id, a) in &conversao.ambientes {
            ambientes.insert(*id, a.nivel);
        }
        let mut pe_direito_do_arquivo = HashSet::new();
        if conversao.pe_direito_na_faixa {
            // Entre os pavimentos do arquivo e entre todos: a pessoa pode ter criado um no meio.
            let do_arquivo: HashSet<Id<Nivel>> =
                conversao.niveis.iter().map(|(id, _)| *id).collect();
            let todos = || projeto.niveis().iter();
            pe_direito_do_arquivo.extend(com_o_valor_da_conversao(
                projeto,
                todos().collect(),
                true,
            ));
            pe_direito_do_arquivo.extend(com_o_valor_da_conversao(
                projeto,
                todos().filter(|(id, _)| do_arquivo.contains(id)).collect(),
                false,
            ));
        }
        let mais_alto = projeto
            .niveis()
            .iter()
            .map(|(_, n)| n.elevacao)
            .fold(f64::NEG_INFINITY, f64::max);
        let ultimos = projeto
            .niveis()
            .iter()
            .filter(|(_, n)| n.elevacao >= mais_alto)
            .map(|(id, _)| id)
            .collect();
        Self {
            mais_baixo,
            ambientes,
            pe_direito_do_arquivo,
            ultimos,
        }
    }

    /// O nível efetivo de uma parede do projeto que não tem nível, no ambiente dado (o ambiente que ela
    /// tem depois da reimportação, que é o do projeto).
    pub(super) fn efetivo(&self, ambiente: Id<Ambiente>) -> Option<Id<Nivel>> {
        self.ambientes
            .get(&ambiente)
            .copied()
            .flatten()
            .or(self.mais_baixo)
    }

    /// O pé-direito do pavimento no projeto é o que o arquivo de antes deu: ninguém o corrigiu.
    pub(super) fn pe_direito_do_arquivo(&self, nivel: Id<Nivel>) -> bool {
        self.pe_direito_do_arquivo.contains(&nivel)
    }

    /// O pavimento era o último do projeto.
    pub(super) fn ultimo_do_projeto(&self, nivel: Id<Nivel>) -> bool {
        self.ultimos.contains(&nivel)
    }
}

/// Os pavimentos em que o pé-direito é o que a conversão dá: a distância até o próximo ou, no último, os 2.800 mm. O
/// projeto não guarda de onde veio o valor, mas guarda as cotas: se ele confere com elas, não foi a pessoa que o pôs.
/// No último que veio do Revit os 2.800 mm sem a marca "A DEFINIR" são os que a pessoa confirmou, e não contam.
///
/// `todos` diz se `niveis` são todos os do projeto. Sem alguns deles, um pavimento do meio parece o último, e os
/// 2.800 mm que a pessoa digitou nele passariam pelos da conversão: ali só vale a distância.
fn com_o_valor_da_conversao(
    projeto: VistaProjeto<'_>,
    mut niveis: Vec<(Id<Nivel>, &Nivel)>,
    todos: bool,
) -> Vec<Id<Nivel>> {
    niveis.sort_by(|(_, a), (_, b)| a.elevacao.total_cmp(&b.elevacao));
    let mut achados = Vec::new();
    for (i, (id, n)) in niveis.iter().enumerate() {
        let proximo_nivel = niveis[i + 1..]
            .iter()
            .find(|(_, outro)| outro.elevacao > n.elevacao);
        let da_conversao = match proximo_nivel {
            Some((_, p)) => proximo(p.elevacao - n.elevacao, n.pe_direito),
            None => {
                todos
                    && proximo(n.pe_direito, PE_DIREITO_DO_ULTIMO_NIVEL_MM)
                    && !tem_etiqueta(projeto, &n.etiquetas, ETIQUETA_VEIO_DO_REVIT)
            }
        };
        if da_conversao {
            achados.push(*id);
        }
    }
    achados
}

/// Qual pé-direito vale num pavimento ou num ambiente que o projeto já tem.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum PeDireito {
    /// O do arquivo; sai a marca "A DEFINIR", se havia.
    DoArquivo,
    /// O do projeto, calado: o do arquivo é presumido, ou é o mesmo.
    DoProjeto,
    /// O do projeto, com o aviso `IR026`.
    DoProjetoComAviso,
    /// Os 2.800 mm, com a marca: o projeto tem a distância que não serve, ou os 2.800 mm sem marca, de uma importação
    /// sem a regra.
    ADefinir,
}

/// O que decide [`PeDireito`], além dos dois valores.
pub(super) struct SobreOPeDireito {
    /// O do arquivo é presumido: a distância que não serviu, ou `None` se não havia próximo pavimento.
    pub presumido: Option<Option<f64>>,
    /// O objeto do projeto tem a etiqueta "Veio do Revit".
    pub veio_do_revit: bool,
    /// O objeto do projeto ainda tem a marca "A DEFINIR: pé-direito".
    pub a_definir: bool,
    /// O pavimento (o do objeto, se ele é um ambiente) era o último do projeto. Fora dele, os 2.800 mm no projeto são
    /// os que a pessoa digitou, mesmo que no arquivo novo ele seja o último.
    pub ultimo_no_projeto: bool,
    /// Se ninguém mexeu, vale o do arquivo: o pavimento, vindo de IFC ou do Revit, que guarda o valor do arquivo de
    /// antes. O ambiente, nunca: o pé-direito dele é do projeto.
    pub segue_o_arquivo: bool,
}

impl PeDireito {
    /// Só com `OpcoesDoRevit::pe_direito_na_faixa`. O valor que a pessoa corrigiu, ou que ela confirmou tirando a
    /// marca, nunca sai.
    pub(super) fn escolher(do_arquivo: f64, do_projeto: f64, s: &SobreOPeDireito) -> Self {
        match s.presumido {
            // Sem a marca, o valor da conversão passaria por confirmado assim que o objeto fosse do Revit.
            Some(distancia)
                if !s.veio_do_revit
                    && !s.a_definir
                    && match distancia {
                        Some(distancia) => proximo(do_projeto, distancia),
                        None => {
                            s.ultimo_no_projeto
                                && proximo(do_projeto, PE_DIREITO_DO_ULTIMO_NIVEL_MM)
                        }
                    } =>
            {
                PeDireito::ADefinir
            }
            Some(_) => PeDireito::DoProjeto,
            None if s.a_definir || s.segue_o_arquivo => PeDireito::DoArquivo,
            None if proximo(do_arquivo, do_projeto) => PeDireito::DoProjeto,
            None => PeDireito::DoProjetoComAviso,
        }
    }
}

/// O cômodo pode ter sido reagrupado pela pessoa em outro ambiente: o ambiente é o do projeto. As
/// medidas travadas (conferidas na obra) são da pessoa: o arquivo não as traz, então ficam as do
/// projeto, mesmo que o contorno do arquivo tenha mudado. O nome vem do arquivo: o cômodo que o arquiteto
/// renomeou chega com o nome novo.
pub(crate) fn preservar_comodo(novo: &mut Comodo, atual: &Comodo) {
    novo.ambiente = atual.ambiente;
    novo.etiquetas = atual.etiquetas.clone();
    novo.medidas_travadas = atual.medidas_travadas.clone();
}

/// Como o cômodo: a parede pode ter sido levada para outro ambiente. O material de cada face é o que a
/// pessoa pintou: em cada face, se o projeto tem material fica o dele; se não tem e o arquivo trouxe um,
/// entra o do arquivo (a mesma regra do piso). `novo` já foi virado se o arquivo só escreveu a parede ao
/// contrário; na parede que girou, a pintura gira com ela. Hoje o arquivo nunca traz material de face.
pub(crate) fn preservar_parede(novo: &mut Parede, atual: &Parede) {
    novo.ambiente = atual.ambiente;
    novo.etiquetas = atual.etiquetas.clone();
    if atual.material_face_esquerda.is_some() || novo.material_face_esquerda.is_none() {
        novo.material_face_esquerda = atual.material_face_esquerda;
    }
    if atual.material_face_direita.is_some() || novo.material_face_direita.is_none() {
        novo.material_face_direita = atual.material_face_direita;
    }
}

/// O sentido de abertura (dobradiça e lado): o que a pessoa definiu no projeto fica; se o projeto
/// ainda não tinha sentido e o IFC trouxe um, entra o do arquivo.
pub(crate) fn preservar_abertura(novo: &mut Abertura, atual: &Abertura) {
    if atual.sentido.is_some() || novo.sentido.is_none() {
        novo.sentido = atual.sentido;
    }
    novo.etiquetas = atual.etiquetas.clone();
    // O detalhe: a folha e o número de folhas vêm do arquivo; o material, o acabamento e o código são
    // da pessoa e ficam se já existem no projeto.
    novo.detalhe = match (novo.detalhe.take(), &atual.detalhe) {
        (Some(do_arquivo), Some(do_projeto)) => Some(DetalheDaEsquadria {
            material: do_projeto.material,
            acabamento: do_projeto.acabamento.clone(),
            codigo: do_projeto.codigo.clone(),
            ..do_arquivo
        }),
        (Some(do_arquivo), None) => Some(do_arquivo),
        // S7: o arquivo não traz detalhe, mas tem dobradiça (porta de giro simples): a folha é de giro,
        // uma, e o que é da pessoa fica. Sem dobradiça no arquivo, o detalhe do projeto fica como está.
        (None, Some(do_projeto)) if novo.sentido.is_some() => Some(DetalheDaEsquadria {
            folha: TipoDeFolha::Giro,
            folhas: 1,
            ..do_projeto.clone()
        }),
        (None, do_projeto) => do_projeto.clone(),
    };
}

/// O acabamento do piso e do forro é do projeto. O texto de reserva do arquivo (ver
/// `Conversao::acabamentos_de_reserva`) é o que ele dá quando não diz o acabamento. Os dois lados são comparados
/// aparados. Igual ao do arquivo: fica o do projeto, calado. Vazio no projeto: entra o do arquivo, calado. Igual ao
/// texto de reserva: entra o do arquivo, com `IR039` se o arquivo diz outro texto. Senão fica o do projeto, e sai
/// `IR038` sempre que o arquivo diz outro texto, também quando é só o nome do elemento. `de_que` é "piso" ou "forro",
/// para o aviso.
fn preservar_acabamento(
    novo: &mut String,
    atual: &str,
    reserva: Option<&str>,
    de_que: &str,
) -> Vec<(&'static str, String)> {
    let do_projeto = atual.trim();
    let do_arquivo = novo.trim().to_string();
    if do_arquivo == do_projeto {
        *novo = atual.to_string();
        return Vec::new();
    }
    if do_projeto.is_empty() {
        return Vec::new();
    }
    if reserva.map(str::trim) == Some(do_projeto) {
        return vec![(
            "IR039",
            format!(
                "o acabamento do {de_que} era \"{do_projeto}\" e passou a \"{do_arquivo}\", como no arquivo"
            ),
        )];
    }
    *novo = atual.to_string();
    vec![(
        "IR038",
        format!(
            "o acabamento do {de_que} no arquivo (\"{do_arquivo}\") difere do projeto (\"{do_projeto}\"): mantido o do projeto"
        ),
    )]
}

/// A espessura do piso e do forro fica sempre a do projeto, inclusive 0 (a tela aceita 0). Arquivo com 0 é
/// revestimento sem corpo: não avisa. Senão, avisa (`IR038`) se a espessura do arquivo é outra.
fn preservar_espessura(novo: &mut f64, atual: f64, de_que: &str) -> Vec<(&'static str, String)> {
    let do_arquivo = std::mem::replace(novo, atual);
    if do_arquivo <= 0.0 || proximo(do_arquivo, atual) {
        return Vec::new();
    }
    vec![(
        "IR038",
        format!(
            "a espessura do {de_que} no arquivo ({} mm) difere do projeto ({} mm): mantida a do projeto",
            mm(do_arquivo),
            mm(atual)
        ),
    )]
}

/// Milímetros arredondados a 0,1, como no aviso do pé-direito (`aplicar::acertar_pe_direito`).
fn mm(v: f64) -> f64 {
    (v * 10.0).round() / 10.0
}

/// O material, o acabamento e a espessura do piso são do projeto, com as regras de `preservar_acabamento` e
/// `preservar_espessura`. Se o material não existe no projeto e o IFC trouxe um, entra o do arquivo. Devolve os avisos,
/// com o código (`IR038` ou `IR039`) e o texto; a aplicação os põe com o nome do cômodo.
pub(crate) fn preservar_piso(
    novo: &mut Piso,
    atual: &Piso,
    reserva: Option<&str>,
) -> Vec<(&'static str, String)> {
    if atual.material.is_some() || novo.material.is_none() {
        novo.material = atual.material;
    }
    novo.etiquetas = atual.etiquetas.clone();
    let mut avisos = preservar_acabamento(&mut novo.acabamento, &atual.acabamento, reserva, "piso");
    avisos.extend(preservar_espessura(
        &mut novo.espessura,
        atual.espessura,
        "piso",
    ));
    avisos
}

/// Como o piso, com uma exceção na espessura: a do projeto fica se ela cabe na altura que o arquivo traz, com a folga de
/// 0,1 mm (`prender_forro`). Se não cabe, fica a do arquivo, com `IR039`: o modelo recusaria a importação inteira.
/// `pe_direito` é o pé-direito efetivo do cômodo; `None` (sem pé-direito) vale a regra do piso.
pub(crate) fn preservar_forro(
    novo: &mut Forro,
    atual: &Forro,
    reserva: Option<&str>,
    pe_direito: Option<f64>,
) -> Vec<(&'static str, String)> {
    if atual.material.is_some() || novo.material.is_none() {
        novo.material = atual.material;
    }
    novo.etiquetas = atual.etiquetas.clone();
    let mut avisos =
        preservar_acabamento(&mut novo.acabamento, &atual.acabamento, reserva, "forro");
    let Some(pe) = pe_direito else {
        avisos.extend(preservar_espessura(
            &mut novo.espessura,
            atual.espessura,
            "forro",
        ));
        return avisos;
    };
    match prender_forro(novo.altura, atual.espessura, pe) {
        Some((altura, espessura)) => {
            novo.altura = altura;
            let do_arquivo = std::mem::replace(&mut novo.espessura, espessura);
            if do_arquivo > 0.0 && !proximo(do_arquivo, atual.espessura) {
                avisos.push((
                    "IR038",
                    format!(
                        "a espessura do forro no arquivo ({} mm) difere do projeto ({} mm): mantida a do projeto",
                        mm(do_arquivo),
                        mm(atual.espessura)
                    ),
                ));
            }
        }
        None => {
            if !proximo(novo.espessura, atual.espessura) {
                let no_projeto = if proximo(novo.altura, atual.altura) {
                    String::new()
                } else {
                    format!("; no projeto era {} mm", mm(atual.altura))
                };
                avisos.push((
                    "IR039",
                    format!(
                        "a espessura do forro no projeto ({} mm) não cabe no pé-direito do cômodo ({} mm) com a altura do arquivo ({} mm{no_projeto}): ficou a do arquivo ({} mm)",
                        mm(atual.espessura),
                        mm(pe),
                        mm(novo.altura),
                        mm(novo.espessura)
                    ),
                ));
            }
        }
    }
    avisos
}

pub(crate) fn preservar_pilar(novo: &mut Pilar, atual: &Pilar) {
    novo.nome = atual.nome.clone();
    novo.ambiente = atual.ambiente;
    novo.material = atual.material;
    novo.etiquetas = atual.etiquetas.clone();
}

pub(crate) fn preservar_viga(novo: &mut Viga, atual: &Viga) {
    novo.nome = atual.nome.clone();
    novo.ambiente = atual.ambiente;
    novo.material = atual.material;
    novo.etiquetas = atual.etiquetas.clone();
}

pub(crate) fn preservar_laje(novo: &mut Laje, atual: &Laje) {
    novo.nome = atual.nome.clone();
    novo.ambiente = atual.ambiente;
    novo.material = atual.material;
    novo.etiquetas = atual.etiquetas.clone();
}

/// A malha de referência: o ambiente, as dicas de chapa e as partes ocultas são da pessoa; a
/// posição e o nome vêm do arquivo. O recurso (.glb) é trocado só quando o conteúdo muda.
pub(crate) fn preservar_malha(novo: &mut ObjetoMalha, atual: &ObjetoMalha) {
    novo.ambiente = atual.ambiente;
    novo.dicas = atual.dicas.clone();
    novo.etiquetas = atual.etiquetas.clone();
    novo.partes_ocultas = atual.partes_ocultas.clone();
    novo.mm_por_unidade = atual.mm_por_unidade;
    novo.impressoes_das_partes = atual.impressoes_das_partes.clone();
}

/// R2 (ida e volta do Axiordos): a cobertura (ou a escada) de que a laje de cobertura (ou de patamar)
/// é parte já está no projeto, com o Id que o arquivo traz no GlobalId do agregador. Então a malha da
/// laje não entra de novo, na aplicação nem na prévia.
pub(super) fn agregador_no_projeto(projeto: VistaProjeto<'_>, agregador: AgregadorNativo) -> bool {
    match agregador {
        AgregadorNativo::Cobertura(uuid) => projeto.obter(Id::<Cobertura>::de_uuid(uuid)).is_some(),
        AgregadorNativo::Escada(uuid) => projeto.obter(Id::<Escada>::de_uuid(uuid)).is_some(),
    }
}

/// R5 (I1 ao contrário): o elemento do arquivo que o projeto já tem como nativo (parede, abertura,
/// pilar, viga, laje, cobertura, escada, cômodo, piso ou forro com o mesmo UUID) não entra como malha
/// de referência. A malha teria o mesmo Id e o objeto apareceria duas vezes no 3D e na exportação. Fica
/// o nativo (ver IR028). A lista cobre todo tipo que o exportador grava com corpo: sem um deles, a ida e
/// volta do próprio Axiordos duplicava a escada e a rampa (S5).
pub(super) fn nativo_no_projeto(projeto: VistaProjeto<'_>, uuid: Uuid) -> bool {
    projeto.obter(Id::<Parede>::de_uuid(uuid)).is_some()
        || projeto.obter(Id::<Abertura>::de_uuid(uuid)).is_some()
        || projeto.obter(Id::<Pilar>::de_uuid(uuid)).is_some()
        || projeto.obter(Id::<Viga>::de_uuid(uuid)).is_some()
        || projeto.obter(Id::<Laje>::de_uuid(uuid)).is_some()
        || projeto.obter(Id::<Cobertura>::de_uuid(uuid)).is_some()
        || projeto.obter(Id::<Escada>::de_uuid(uuid)).is_some()
        || projeto.obter(Id::<Comodo>::de_uuid(uuid)).is_some()
        || projeto.obter(Id::<Piso>::de_uuid(uuid)).is_some()
        || projeto.obter(Id::<Forro>::de_uuid(uuid)).is_some()
}

/// SHA-256 do conteúdo, em hexadecimal minúsculo: o mesmo `hash` que o pacote `arquivo` grava nos
/// recursos.
fn hash_do_conteudo(bytes: &[u8]) -> String {
    const DIGITOS: &[u8; 16] = b"0123456789abcdef";
    let mut texto = String::with_capacity(64);
    for b in Sha256::digest(bytes) {
        texto.push(DIGITOS[(b >> 4) as usize] as char);
        texto.push(DIGITOS[(b & 0x0f) as usize] as char);
    }
    texto
}

impl Conversao {
    /// Compara esta conversão com o projeto, pelo Id (GlobalId): o que entra, o que muda e o que
    /// fica igual. Não muda o projeto. É a prévia da reimportação; a aplicação é
    /// [`Conversao::aplicar_reimportacao`], e a conta é a mesma: aqui ela roda numa cópia, que se joga fora.
    pub fn comparar(&self, projeto: &Projeto) -> Comparacao {
        // O hash custa a leitura do .glb inteiro, e só conta onde o projeto já tem a malha. Os outros levam um nome
        // que não repete: a malha entra de qualquer jeito.
        let comparados: HashSet<*const u8> = self
            .referencias
            .iter()
            .filter(|r| projeto.obter(r.id).is_some())
            .map(|r| r.glb.as_ptr())
            .collect();
        let mut registrar = |bytes: &[u8], nome: &str| -> Result<Recurso, Infallible> {
            let hash = if comparados.contains(&bytes.as_ptr()) {
                hash_do_conteudo(bytes)
            } else {
                format!("ensaio-{:p}", bytes.as_ptr())
            };
            Ok(Recurso {
                hash,
                extensao: "glb".into(),
                nome_original: nome.to_string(),
            })
        };
        let mut resumo = ResumoAplicacao::default();
        // A transação valida a cópia como vai validar o projeto: o que ela recusar, a pessoa fica sabendo antes.
        let ensaio = projeto.clone().transacao("prévia do IFC", |tx| {
            self.aplicar_com(tx, &mut registrar, true, &mut resumo)
                .map_err(|e| match e {
                    ErroAplicacao::Modelo(e) => e,
                    ErroAplicacao::Registro(nunca) => match nunca {},
                })
        });
        let mut comparacao = resumo.comparacao;
        comparacao.avisos = resumo.avisos;
        comparacao.recusa = ensaio.err().map(|e| e.to_string());
        comparacao
    }

    /// A conversão só com os níveis escolhidos (os Ids de `niveis`). Um ambiente sem nível fica. Um
    /// cômodo, parede, abertura, piso, forro ou referência fica se o que o contém também fica. O
    /// relatório e os avisos continuam os do arquivo inteiro.
    pub fn so_niveis(&self, niveis: &[Id<Nivel>]) -> Conversao {
        let mut c = self.clone();
        c.niveis.retain(|(id, _)| niveis.contains(id));
        c.ambientes
            .retain(|(_, a)| a.nivel.is_none_or(|n| niveis.contains(&n)));
        let ambientes: HashSet<Id<Ambiente>> = c.ambientes.iter().map(|(id, _)| *id).collect();
        c.comodos.retain(|(_, k)| niveis.contains(&k.nivel));
        let comodos: HashSet<Id<Comodo>> = c.comodos.iter().map(|(id, _)| *id).collect();
        c.paredes.retain(|(_, p)| {
            ambientes.contains(&p.ambiente) && p.nivel.is_none_or(|n| niveis.contains(&n))
        });
        let paredes: HashSet<Id<Parede>> = c.paredes.iter().map(|(id, _)| *id).collect();
        c.aberturas.retain(|(_, a)| paredes.contains(&a.parede));
        let aberturas: HashSet<Id<Abertura>> = c.aberturas.iter().map(|(id, _)| *id).collect();
        c.pisos.retain(|(_, p)| comodos.contains(&p.comodo));
        let pisos: HashSet<Id<Piso>> = c.pisos.iter().map(|(id, _)| *id).collect();
        c.forros.retain(|(_, f)| comodos.contains(&f.comodo));
        let forros: HashSet<Id<Forro>> = c.forros.iter().map(|(id, _)| *id).collect();
        c.pilares.retain(|(_, p)| niveis.contains(&p.nivel));
        let pilares: HashSet<Id<Pilar>> = c.pilares.iter().map(|(id, _)| *id).collect();
        c.vigas.retain(|(_, v)| niveis.contains(&v.nivel));
        let vigas: HashSet<Id<Viga>> = c.vigas.iter().map(|(id, _)| *id).collect();
        c.lajes.retain(|(_, l)| niveis.contains(&l.nivel));
        let lajes: HashSet<Id<Laje>> = c.lajes.iter().map(|(id, _)| *id).collect();
        // Material que nenhum objeto que sobrou usa não entra: sem isso, a reimportação parcial
        // traria materiais órfãos dos níveis deixados de fora.
        let mut usados: HashSet<Id<Material>> = HashSet::new();
        usados.extend(c.pisos.iter().filter_map(|(_, p)| p.material));
        usados.extend(c.forros.iter().filter_map(|(_, f)| f.material));
        usados.extend(c.pilares.iter().filter_map(|(_, p)| p.material));
        usados.extend(c.vigas.iter().filter_map(|(_, v)| v.material));
        usados.extend(c.lajes.iter().filter_map(|(_, l)| l.material));
        usados.extend(c.paredes.iter().flat_map(|(_, p)| {
            [p.material_face_esquerda, p.material_face_direita]
                .into_iter()
                .flatten()
        }));
        c.materiais.retain(|(id, _)| usados.contains(id));
        c.referencias.retain(|r| ambientes.contains(&r.ambiente));
        let ficaram = c.objetos_por_uuid();
        c.a_conferir.retain(|a| ficaram.contains_key(&a.objeto.id));
        c.pes_direitos_a_definir.retain(|objeto, _| {
            ficaram.contains_key(&objeto.id) || ambientes.contains(&Id::de_uuid(objeto.id))
        });
        c.pavimento_criado = c.pavimento_criado.filter(|id| niveis.contains(id));
        c.paredes_sem_fase.retain(|id| paredes.contains(id));
        c.aberturas_sem_fase.retain(|id| aberturas.contains(id));
        c.pisos_sem_fase.retain(|id| pisos.contains(id));
        c.forros_sem_fase.retain(|id| forros.contains(id));
        // O acabamento de reserva só segue os pisos e forros que ficaram.
        let com_reserva: HashSet<Uuid> = pisos
            .iter()
            .map(|p| p.uuid())
            .chain(forros.iter().map(|f| f.uuid()))
            .collect();
        c.acabamentos_de_reserva
            .retain(|uuid, _| com_reserva.contains(uuid));
        c.pilares_sem_fase.retain(|id| pilares.contains(id));
        c.vigas_sem_fase.retain(|id| vigas.contains(id));
        c.lajes_sem_fase.retain(|id| lajes.contains(id));
        c
    }
}
