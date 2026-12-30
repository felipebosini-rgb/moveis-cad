//! Núcleo comum dos cadernos (M5a, extraído do D7): o que o caderno de arquitetura e o da marcenaria
//! fazem igual. Aplicar o plano num passo só, reconhecer prancha editada, preservar, selo CONFERIR e
//! exportação.
//!
//! Cada caderno tem as suas chaves no `Carimbo::campos` ([`TipoDeCaderno`]) e as suas pendências
//! ([`pendencias_do_caderno`]). Um caderno não enxerga a prancha do outro: para ele, ela é como uma
//! prancha feita à mão (preservada, com o número ocupado, sem ser marcada nem atualizada), e o casamento
//! por nome só olha as pranchas do próprio caderno.
//!
//! Só a arquitetura tem o modo das etiquetas, os formatos antigos da impressão digital, a FASE de
//! versão anterior e a lista de pendências; essas partes valem só para `Arquitetura`.

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

use modelo::{
    Carimbo, DefinicaoDeVista, Desenho2D, Entidade2D, Folha, Forma2D, Id, Janela, ModeloDoCarimbo,
    Prancha, Projeto, Propriedades, Vetor3D, VistaProjeto,
};

use super::carimbo::{atualizar_campos_do_caderno_de, registro_do_caderno_de};
use super::{Pendencia, PlanoDoCaderno, PranchaPlanejada, ResultadoAplicacao};
use crate::prancha::carimbo::NOME_DO_BLOCO_ARQUITETURA;
use crate::prancha::incorporar_carimbo;
use crate::vistas::camadas;

/// Os dois cadernos. Cada um tem as chaves do `Carimbo::campos` que o identificam (a origem, a
/// assinatura, o registro dos campos e o que não coube), para que um não confunda a prancha do outro.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum TipoDeCaderno {
    Arquitetura,
    Marcenaria,
}

/// Chave da origem da prancha do caderno dos móveis (a da arquitetura é `ORIGEM_CADERNO`). Mora no
/// `modelo`, onde o `valores_automaticos` a usa para contar os grupos de pranchas (D8, M5b).
pub use modelo::CAMPO_ORIGEM_CADERNO_MOVEIS;
/// Chave da impressão digital da prancha do caderno dos móveis.
pub const CAMPO_ASSINATURA_MOVEIS: &str = "ASSINATURA_CADERNO_MOVEIS";
/// Chave do registro (JSON) dos campos que o caderno dos móveis escreveu na prancha.
pub const CAMPO_DO_CADERNO_MOVEIS: &str = "CAMPOS_DO_CADERNO_MOVEIS";
/// Chave do que não coube, no caderno dos móveis.
pub const CAMPO_NAO_CABE_MOVEIS: &str = "NAO_CABE_MOVEIS";
/// Chave da escala fixa que não coube, no caderno dos móveis.
pub const CAMPO_NAO_CABE_FIXA_MOVEIS: &str = "NAO_CABE_FIXA_MOVEIS";
/// Chave da folha fixa que não coube, no caderno dos móveis (M5b, correções 2, item 3): a pendência de quem lê o
/// carimbo diz o mesmo que a do plano, com a folha escolhida.
pub const CAMPO_NAO_CABE_FOLHA_FIXA_MOVEIS: &str = "NAO_CABE_FOLHA_FIXA_MOVEIS";

/// Chave do registro dos móveis no carimbo das pranchas (M5b, correções 1a): `uuid:digital` separados por
/// vírgula, até 36 por chave (cabe em 2.000 caracteres). Passando de 36, a prancha segue em chaves numeradas
/// (`MOVEIS_DO_CADERNO_2`, ...), até 8 chaves por prancha (revisão 1, parte B, item 7). Cada móvel vai em todas as
/// pranchas dele (M5b, correções 2, item 1); o que não tem prancha, nas do índice. É o que a conferência lê para pôr "mudou",
/// "apagado" e "sem peças" na exportação, mesmo que o móvel não tenha vista.
pub const CAMPO_MOVEIS_DO_CADERNO: &str = "MOVEIS_DO_CADERNO";

/// Se a chave é uma do registro dos móveis: `MOVEIS_DO_CADERNO`, ou essa mesma seguida de `_` e um número.
pub fn e_chave_do_registro_dos_moveis(chave: &str) -> bool {
    chave == CAMPO_MOVEIS_DO_CADERNO
        || chave
            .strip_prefix(CAMPO_MOVEIS_DO_CADERNO)
            .and_then(|r| r.strip_prefix('_'))
            .is_some_and(|n| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()))
}

/// Chave dos rótulos com que as pranchas de móvel foram geradas (M5b, correções 4, item 5; correções 5a, item 2): uma
/// linha `uuid=rótulo` por móvel que a prancha mostra, o dono primeiro. Quando um móvel ganha outro rótulo, a prancha
/// editada à mão acompanha o nome novo, e as janelas dos outros móveis também.
pub const CAMPO_ROTULO_DO_MOVEL: &str = "ROTULO_DO_MOVEL";
/// Chave dos rótulos antigos que ainda aparecem no texto que a pessoa escreveu (nome da prancha, título da vista),
/// uma linha `uuid=rótulo` por antigo. A conferência cobra quando algum ainda é citado (M5b, correções 4, item 5).
pub const CAMPO_ROTULO_ANTIGO_DO_MOVEL: &str = "ROTULO_ANTIGO_DO_MOVEL";

/// As chaves internas do caderno dos móveis, para [`super::e_campo_interno_do_caderno`].
pub(super) const CAMPOS_INTERNOS_MOVEIS: [&str; 9] = [
    CAMPO_ORIGEM_CADERNO_MOVEIS,
    CAMPO_ASSINATURA_MOVEIS,
    CAMPO_DO_CADERNO_MOVEIS,
    CAMPO_NAO_CABE_MOVEIS,
    CAMPO_NAO_CABE_FIXA_MOVEIS,
    CAMPO_NAO_CABE_FOLHA_FIXA_MOVEIS,
    CAMPO_MOVEIS_DO_CADERNO,
    CAMPO_ROTULO_DO_MOVEL,
    CAMPO_ROTULO_ANTIGO_DO_MOVEL,
];

impl TipoDeCaderno {
    /// A chave da origem (`GERADO` ou `EDITADO`) que identifica a prancha deste caderno.
    pub fn campo_origem(self) -> &'static str {
        match self {
            TipoDeCaderno::Arquitetura => super::CAMPO_ORIGEM_CADERNO,
            TipoDeCaderno::Marcenaria => CAMPO_ORIGEM_CADERNO_MOVEIS,
        }
    }

    /// A chave da impressão digital da prancha deste caderno.
    pub fn campo_assinatura(self) -> &'static str {
        match self {
            TipoDeCaderno::Arquitetura => super::CAMPO_ASSINATURA,
            TipoDeCaderno::Marcenaria => CAMPO_ASSINATURA_MOVEIS,
        }
    }

    /// A chave do registro (JSON) dos campos que o caderno escreveu na prancha.
    pub fn campo_registro(self) -> &'static str {
        match self {
            TipoDeCaderno::Arquitetura => super::CAMPO_DO_CADERNO,
            TipoDeCaderno::Marcenaria => CAMPO_DO_CADERNO_MOVEIS,
        }
    }

    /// A chave do "não coube" (vista que não cabe nem na maior folha, na menor escala).
    pub fn campo_nao_cabe(self) -> &'static str {
        match self {
            TipoDeCaderno::Arquitetura => super::CAMPO_NAO_CABE,
            TipoDeCaderno::Marcenaria => CAMPO_NAO_CABE_MOVEIS,
        }
    }

    /// A chave do "não coube" com a escala fixa pedida.
    pub fn campo_nao_cabe_fixa(self) -> &'static str {
        match self {
            TipoDeCaderno::Arquitetura => super::CAMPO_NAO_CABE_FIXA,
            TipoDeCaderno::Marcenaria => CAMPO_NAO_CABE_FIXA_MOVEIS,
        }
    }

    /// A chave do modo das etiquetas de cômodo. Só a arquitetura tem: o caderno dos móveis não tem
    /// cômodos.
    pub fn campo_modo(self) -> Option<&'static str> {
        match self {
            TipoDeCaderno::Arquitetura => Some(super::CAMPO_MODO_CADERNO),
            TipoDeCaderno::Marcenaria => None,
        }
    }

    /// O nome da transação da geração (aparece no desfazer).
    pub fn nome_da_transacao(self) -> &'static str {
        match self {
            TipoDeCaderno::Arquitetura => "Gerar caderno de arquitetura",
            TipoDeCaderno::Marcenaria => "Gerar caderno dos móveis",
        }
    }
}

/// O caderno a que a prancha pertence, pela chave de origem que ela carrega. `None` se é feita à mão.
/// Não olha o valor (`GERADO` ou `EDITADO`): a prancha editada continua sendo do seu caderno.
pub fn caderno_da_prancha(carimbo: &Carimbo) -> Option<TipoDeCaderno> {
    if carimbo
        .campos
        .contains_key(TipoDeCaderno::Arquitetura.campo_origem())
    {
        Some(TipoDeCaderno::Arquitetura)
    } else if carimbo
        .campos
        .contains_key(TipoDeCaderno::Marcenaria.campo_origem())
    {
        Some(TipoDeCaderno::Marcenaria)
    } else {
        None
    }
}

/// FNV-1a de 64 bits: estável entre execuções e versões do Rust, ao contrário do `DefaultHasher`.
pub(super) fn fnv1a(bytes: &[u8]) -> u64 {
    let mut h = FnvEscritor::novo();
    h.absorver(bytes);
    h.valor()
}

/// O mesmo FNV-1a de [`fnv1a`], como `Write`: o que o `serde_json` escreve entra no hash sem virar texto na
/// memória (a digital dos móveis, M5b, correções 1c). É a única implementação do algoritmo.
pub(super) struct FnvEscritor(u64);

impl FnvEscritor {
    pub(super) const fn novo() -> Self {
        FnvEscritor(0xcbf2_9ce4_8422_2325)
    }

    fn absorver(&mut self, bytes: &[u8]) {
        for b in bytes {
            self.0 ^= u64::from(*b);
            self.0 = self.0.wrapping_mul(0x0000_0100_0000_01b3);
        }
    }

    pub(super) const fn valor(&self) -> u64 {
        self.0
    }
}

impl std::io::Write for FnvEscritor {
    fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
        self.absorver(bytes);
        Ok(bytes.len())
    }

    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

/// Como a impressão digital da prancha é calculada. A de agora ([`Self::Atual`]) deixa de fora os campos do
/// carimbo, a revisão e a data (S2 da 2ª revisão do PR 144): editar um deles não torna a prancha editada, e a
/// regeneração a substitui, levando o que a pessoa mudou (ver [`edicoes_a_mao`]). As outras duas conferem
/// as pranchas gravadas pelas versões anteriores da arquitetura, para que elas não pareçam mudadas só por isso.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum FormatoDaImpressao {
    /// Sem os campos, a revisão nem a data (S2).
    Atual,
    /// Sem os campos, com a revisão e a data (P5 da 1ª revisão, branch).
    DaP5,
    /// Com os campos do carimbo, menos os internos (antes da P5).
    DeAntesDaP5,
}

/// Os formatos que a conferência aceita para cada caderno. Os antigos são só da arquitetura: a
/// marcenaria nasceu com o formato atual.
fn formatos_da_impressao(tipo: TipoDeCaderno) -> &'static [FormatoDaImpressao] {
    match tipo {
        TipoDeCaderno::Arquitetura => &[
            FormatoDaImpressao::Atual,
            FormatoDaImpressao::DaP5,
            FormatoDaImpressao::DeAntesDaP5,
        ],
        TipoDeCaderno::Marcenaria => &[FormatoDaImpressao::Atual],
    }
}

/// Impressão digital da prancha como o caderno a deixou: nome, número, formato, margens, modelo do carimbo e
/// desenho. Muda com qualquer outra edição.
fn assinatura_da_prancha(projeto: VistaProjeto<'_>, id_pr: Id<Prancha>) -> Option<String> {
    impressao_digital(projeto, id_pr, FormatoDaImpressao::Atual)
}

fn impressao_digital(
    projeto: VistaProjeto<'_>,
    id_pr: Id<Prancha>,
    formato: FormatoDaImpressao,
) -> Option<String> {
    let prancha = projeto.obter(id_pr)?;
    let (_, desenho) = projeto
        .desenhos()
        .iter()
        .find(|(_, d)| d.dono == modelo::DonoDesenho::Prancha { prancha: id_pr })?;
    let mut carimbo = prancha.carimbo.clone();
    match formato {
        FormatoDaImpressao::Atual => {
            carimbo.campos.clear();
            carimbo.revisao.clear();
            carimbo.data = None;
        }
        FormatoDaImpressao::DaP5 => carimbo.campos.clear(),
        // Só a arquitetura grava esses formatos: as chaves são as dela.
        FormatoDaImpressao::DeAntesDaP5 => {
            carimbo.campos.remove(super::CAMPO_ORIGEM_CADERNO);
            carimbo.campos.remove(super::CAMPO_MODO_CADERNO);
            carimbo.campos.remove(super::CAMPO_ASSINATURA);
            carimbo.campos.remove(super::CAMPO_DO_CADERNO);
        }
    }
    let texto = serde_json::to_string(&(
        &prancha.nome,
        prancha.numero,
        &prancha.formato,
        &prancha.margens,
        &carimbo,
        &desenho.documento,
    ))
    .ok()?;
    Some(format!("{:016x}", fnv1a(texto.as_bytes())))
}

/// Vistas que cada prancha mostra (pelas janelas do desenho dela).
fn vistas_das_pranchas(
    projeto: VistaProjeto<'_>,
) -> HashMap<Id<Prancha>, Vec<Id<DefinicaoDeVista>>> {
    let mut mapa: HashMap<Id<Prancha>, Vec<Id<DefinicaoDeVista>>> = HashMap::new();
    for (_, des) in projeto.desenhos().iter() {
        let modelo::DonoDesenho::Prancha { prancha } = des.dono else {
            continue;
        };
        for folha in &des.documento.folhas {
            for ent in &folha.entidades {
                if let Forma2D::Janela(j) = &ent.forma
                    && let Some(id_v) = j.vista
                {
                    mapa.entry(prancha).or_default().push(id_v);
                }
            }
        }
    }
    mapa
}

/// As vistas que só aparecem em prancha da marcenaria: a arquitetura, que acha a vista pelo nome, as
/// pula. Vista que também está em outra prancha, ou em nenhuma, não entra. Sem prancha da marcenaria, vazio.
pub(super) fn vistas_so_da_marcenaria(projeto: VistaProjeto<'_>) -> HashSet<Id<DefinicaoDeVista>> {
    let e_da_marcenaria =
        |p: &Prancha| caderno_da_prancha(&p.carimbo) == Some(TipoDeCaderno::Marcenaria);
    if !projeto.pranchas().iter().any(|(_, p)| e_da_marcenaria(p)) {
        return HashSet::new();
    }
    let mut da_marcenaria = HashSet::new();
    let mut de_outras = HashSet::new();
    for (id, vistas) in vistas_das_pranchas(projeto) {
        if projeto.obter(id).is_some_and(e_da_marcenaria) {
            da_marcenaria.extend(vistas);
        } else {
            de_outras.extend(vistas);
        }
    }
    da_marcenaria.retain(|v| !de_outras.contains(v));
    da_marcenaria
}

/// B8: o que a regeneração tira, com o nome de cada item: as pranchas do caderno que não mudaram e
/// as vistas delas que nenhuma prancha preservada mostra e que não têm desenho livre. É o mesmo
/// critério de [`aplicar_caderno`], calculado antes da transação.
#[allow(clippy::type_complexity)]
fn ids_que_saem(
    projeto: &Projeto,
    tipo: TipoDeCaderno,
    nomes_do_plano: &BTreeSet<String>,
) -> (
    Vec<(String, Id<Prancha>)>,
    Vec<(String, Id<DefinicaoDeVista>)>,
) {
    let vista = projeto.vista();
    let vistas_por_prancha = vistas_das_pranchas(vista);
    let mut pranchas = Vec::new();
    let mut preservadas: HashSet<Id<DefinicaoDeVista>> = HashSet::new();
    for (id, _num, automatica, mudou) in classificar_pranchas(vista, tipo) {
        match projeto.pranchas().obter(id) {
            Some(p) if sai_na_regeneracao(p, automatica, mudou, nomes_do_plano, tipo) => {
                pranchas.push((p.nome.clone(), id));
            }
            _ => {
                preservadas.extend(vistas_por_prancha.get(&id).into_iter().flatten().copied());
            }
        }
    }
    let com_desenho_proprio: HashSet<Id<DefinicaoDeVista>> = vista
        .desenhos()
        .iter()
        .filter_map(|(_, des)| match des.dono {
            modelo::DonoDesenho::Vista { vista } => Some(vista),
            _ => None,
        })
        .collect();
    let mut vistas: Vec<(String, Id<DefinicaoDeVista>)> = Vec::new();
    for (_, id_pr) in &pranchas {
        for &v in vistas_por_prancha.get(id_pr).into_iter().flatten() {
            if preservadas.contains(&v) || com_desenho_proprio.contains(&v) {
                continue;
            }
            if vistas.iter().any(|(_, x)| *x == v) {
                continue;
            }
            if let Some(def) = projeto.vistas().obter(v) {
                vistas.push((def.nome.clone(), v));
            }
        }
    }
    (pranchas, vistas)
}

/// S1 (2ª revisão): as FASEs que o caderno antigo da arquitetura, sem o registro dos campos, gravava numa
/// prancha. Numa prancha sem registro, a FASE com um desses valores é do caderno, não uma edição à mão.
const FASES_DO_CADERNO_ANTIGO: [&str; 2] = [super::FASE_PADRAO_CADERNO, super::CARIMBO_PENDENCIA];

/// As edições à mão de uma prancha do caderno que a regeneração leva à prancha nova (P5 e S2).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
struct EdicoesDoCarimbo {
    /// Os campos: `(campo, Some(valor))` para o valor novo, `(campo, None)` para o campo apagado.
    campos: Vec<(String, Option<String>)>,
    /// A revisão, se é diferente da que o caderno escreve (`R00`).
    revisao: Option<String>,
    /// A data, se a pessoa a escolheu (o caderno a deixa em branco).
    data: Option<String>,
}

impl EdicoesDoCarimbo {
    fn nenhuma(&self) -> bool {
        self.campos.is_empty() && self.revisao.is_none() && self.data.is_none()
    }
}

/// P5 e S2: as edições que a pessoa fez à mão no carimbo de uma prancha do caderno (campos, revisão e
/// data), para levá-las à prancha que a regeneração põe no lugar dela. O que o caderno escreve (o registro,
/// os internos, o selo CONFERIR gerado, a revisão `R00` e a data em branco) não entra: o plano novo decide.
fn edicoes_a_mao(carimbo: &Carimbo, tipo: TipoDeCaderno) -> EdicoesDoCarimbo {
    let registro = registro_do_caderno_de(carimbo, tipo.campo_registro());
    let sem_registro = registro.is_none();
    let gravados = registro.unwrap_or_default();
    let mut edicoes = EdicoesDoCarimbo {
        revisao: (carimbo.revisao != Carimbo::default().revisao).then(|| carimbo.revisao.clone()),
        data: carimbo.data.clone(),
        ..EdicoesDoCarimbo::default()
    };
    for (chave, valor) in &carimbo.campos {
        if super::e_campo_interno_do_caderno(chave)
            || (chave == "OBSERVACOES" && valor == super::CARIMBO_PENDENCIA)
        {
            continue;
        }
        // S1: a prancha de antes do registro traz a FASE que o caderno antigo gravou; não é edição à mão.
        // Só a arquitetura teve essa FASE.
        if sem_registro
            && tipo == TipoDeCaderno::Arquitetura
            && chave == super::CAMPO_FASE_CADERNO
            && FASES_DO_CADERNO_ANTIGO.contains(&valor.as_str())
        {
            continue;
        }
        if gravados.get(chave) != Some(valor) {
            edicoes.campos.push((chave.clone(), Some(valor.clone())));
        }
    }
    for chave in gravados.keys() {
        if !carimbo.campos.contains_key(chave) {
            edicoes.campos.push((chave.clone(), None));
        }
    }
    edicoes
}

/// P5: a prancha automática que não mudou além dos campos do carimbo sai na regeneração. Se ela tem campos
/// editados à mão, sai só quando o plano tem uma prancha do mesmo nome para levá-los; senão fica no projeto.
fn sai_na_regeneracao(
    prancha: &Prancha,
    automatica: bool,
    mudou: bool,
    nomes_do_plano: &BTreeSet<String>,
    tipo: TipoDeCaderno,
) -> bool {
    automatica
        && !mudou
        && (edicoes_a_mao(&prancha.carimbo, tipo).nenhuma()
            || nomes_do_plano.contains(&prancha.nome))
}

/// O nome que o programa antigo dava à fachada: "Fachada" com a direção do olhar (`olhando_para: Norte`
/// era "Fachada Norte", que mostra o lado sul). Só serve para achar o nome antigo nas folhas preservadas.
fn direcao_do_nome_antigo(olhar: modelo::DirecaoCardeal) -> &'static str {
    match olhar {
        modelo::DirecaoCardeal::Norte => "Norte",
        modelo::DirecaoCardeal::Sul => "Sul",
        modelo::DirecaoCardeal::Leste => "Leste",
        modelo::DirecaoCardeal::Oeste => "Oeste",
    }
}

/// O aviso do nome antigo de fachada: no máximo um por folha do caderno (contrato A7b).
/// 1. Folha preservada com nome antigo ("Fachada X", X = olhar de uma fachada dela) e sem fachada com o nome
///    novo do próprio olhar: a frase da folha.
/// 2. Senão, folha preservada com uma vista de nome antigo: a frase da vista.
/// 3. Folha que sai e nasce outra de mesmo nome, mostrando uma fachada com o olhar antigo e com edição do
///    carimbo que vai para a folha nova: a frase do carimbo mantido.
fn avisos_do_nome_antigo_da_fachada(
    projeto: &Projeto,
    tipo: TipoDeCaderno,
    nomes_do_plano: &BTreeSet<String>,
) -> Vec<String> {
    let vista = projeto.vista();
    let vistas_por_prancha = vistas_das_pranchas(vista);
    let velho =
        |olhar: modelo::DirecaoCardeal| format!("Fachada {}", direcao_do_nome_antigo(olhar));
    let novo = |olhar: modelo::DirecaoCardeal| {
        format!("Fachada {}", crate::vistas::nome_da_fachada(olhar))
    };
    let lado = |olhar: modelo::DirecaoCardeal| crate::vistas::nome_da_fachada(olhar).to_lowercase();
    let mut avisos = Vec::new();
    for (id, _num, automatica, mudou) in classificar_pranchas(vista, tipo) {
        let Some(p) = projeto.pranchas().obter(id) else {
            continue;
        };
        if caderno_da_prancha(&p.carimbo) != Some(tipo) {
            continue;
        }
        // As fachadas da folha: (nome da vista, olhar).
        let fachadas: Vec<(String, modelo::DirecaoCardeal)> = vistas_por_prancha
            .get(&id)
            .into_iter()
            .flatten()
            .filter_map(|v| {
                let def = projeto.vistas().obter(*v)?;
                match &def.tipo {
                    modelo::TipoDaVista::Fachada { olhando_para } => {
                        Some((def.nome.clone(), *olhando_para))
                    }
                    _ => None,
                }
            })
            .collect();
        if sai_na_regeneracao(p, automatica, mudou, nomes_do_plano, tipo) {
            let leva_edicao = !edicoes_a_mao(&p.carimbo, tipo).nenhuma();
            let mostra_antigo = fachadas.iter().any(|(_, o)| p.nome == velho(*o));
            if leva_edicao && mostra_antigo {
                let lado_novo = p
                    .nome
                    .strip_prefix("Fachada ")
                    .unwrap_or(&p.nome)
                    .to_lowercase();
                avisos.push(format!(
                    "A folha «{}» agora mostra o lado {}, e o que você escreveu no carimbo dela foi mantido. Confira.",
                    p.nome, lado_novo,
                ));
            }
            continue;
        }
        let olhar_antigo = fachadas
            .iter()
            .find(|(_, o)| p.nome == velho(*o))
            .map(|(_, o)| *o);
        let nome_novo_certo = fachadas.iter().any(|(_, o)| p.nome == novo(*o));
        if let Some(olhar) = olhar_antigo
            && !nome_novo_certo
        {
            avisos.push(format!(
                "A folha «{}», editada à mão, usa o nome antigo: ela mostra o lado {}. Confira o nome dela.",
                p.nome,
                lado(olhar),
            ));
        } else if let Some((nome_vista, olhar)) = fachadas.iter().find(|(n, o)| *n == velho(*o)) {
            avisos.push(format!(
                "A vista «{}» da folha «{}», editada à mão, usa o nome antigo: ela mostra o lado {}. Confira o nome da vista.",
                nome_vista,
                p.nome,
                lado(*olhar),
            ));
        }
    }
    avisos
}

/// Os números das pranchas de um plano: o que cada prancha do plano vai levar (na ordem do plano) e os
/// números das pranchas do mesmo caderno que ficam (preservadas). Quem decide os números é
/// [`numeros_planejados`]; `aplicar_caderno` e o índice dos móveis usam os mesmos.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) struct NumerosPlanejados {
    pub das_pranchas: Vec<u32>,
    pub preservadas_do_caderno: Vec<u32>,
}

/// Os números que cada prancha do plano leva ao ser aplicada: o menor número livre a partir de 1, depois
/// dos números que ficam ocupados por qualquer prancha preservada (de qualquer caderno, ou feita à mão).
/// É a mesma conta que a aplicação fazia dentro da transação, para que o índice dos móveis e as pranchas
/// digam o mesmo número.
pub(super) fn numeros_planejados(
    projeto: VistaProjeto<'_>,
    tipo: TipoDeCaderno,
    plano: &PlanoDoCaderno,
) -> NumerosPlanejados {
    let nomes_do_plano: BTreeSet<String> =
        plano.pranchas.iter().map(|pp| pp.nome.clone()).collect();
    let mut ocupados: HashSet<u32> = HashSet::new();
    let mut preservadas_do_caderno = Vec::new();
    for (id, num, automatica, mudou) in classificar_pranchas(projeto, tipo) {
        let sai = projeto
            .pranchas()
            .obter(id)
            .is_some_and(|p| sai_na_regeneracao(p, automatica, mudou, &nomes_do_plano, tipo));
        if sai {
            continue;
        }
        ocupados.insert(num);
        let do_caderno = projeto
            .pranchas()
            .obter(id)
            .is_some_and(|p| caderno_da_prancha(&p.carimbo) == Some(tipo));
        if do_caderno {
            preservadas_do_caderno.push(num);
        }
    }
    let mut das_pranchas = Vec::with_capacity(plano.pranchas.len());
    let mut prox = 1u32;
    for _ in &plano.pranchas {
        while ocupados.contains(&prox) {
            prox += 1;
        }
        das_pranchas.push(prox);
        ocupados.insert(prox);
        prox += 1;
    }
    NumerosPlanejados {
        das_pranchas,
        preservadas_do_caderno,
    }
}

/// P5 e S2: o carimbo da prancha nova, com as edições à mão da prancha que ela substitui (ver [`edicoes_a_mao`]).
fn carimbo_com_edicoes(carimbo: &Carimbo, edicoes: Option<&EdicoesDoCarimbo>) -> Carimbo {
    let mut c = carimbo.clone();
    let Some(edicoes) = edicoes else {
        return c;
    };
    for (chave, valor) in &edicoes.campos {
        match valor {
            Some(v) => {
                c.campos.insert(chave.clone(), v.clone());
            }
            None => {
                c.campos.remove(chave);
            }
        }
    }
    if let Some(revisao) = &edicoes.revisao {
        c.revisao = revisao.clone();
    }
    if let Some(data) = &edicoes.data {
        c.data = Some(data.clone());
    }
    c
}

/// As pranchas do caderno que foram mudadas depois da geração (automáticas com conteúdo mudado), como
/// [`pranchas_editadas_do_caderno`], mas em conjunto, para quem confere muitas pranchas de uma vez.
pub(super) fn editadas_do_caderno(
    projeto: VistaProjeto<'_>,
    tipo: TipoDeCaderno,
) -> HashSet<Id<Prancha>> {
    classificar_pranchas(projeto, tipo)
        .into_iter()
        .filter(|(_, _, automatica, mudou)| *automatica && *mudou)
        .map(|(id, _, _, _)| id)
        .collect()
}

/// Classifica as pranchas para a regeneração de um caderno: `(id, número, é do caderno, foi mudada)`. É do
/// caderno a prancha que tem a origem dele; a de outro caderno (ou feita à mão) sai como `false`, e assim
/// fica no projeto como está. Mudada é a prancha do caderno cuja impressão digital não confere (ou que não
/// tem uma), ou que mostra uma vista com desenho livre.
fn classificar_pranchas(
    projeto: VistaProjeto<'_>,
    tipo: TipoDeCaderno,
) -> Vec<(Id<Prancha>, u32, bool, bool)> {
    let vistas_por_prancha = vistas_das_pranchas(projeto);
    let vistas_anotadas: HashSet<Id<DefinicaoDeVista>> = projeto
        .desenhos()
        .iter()
        .filter_map(|(_, des)| match des.dono {
            modelo::DonoDesenho::Vista { vista } => Some(vista),
            _ => None,
        })
        .collect();
    projeto
        .pranchas()
        .iter()
        .map(|(id, p)| {
            let automatica = p
                .carimbo
                .campos
                .get(tipo.campo_origem())
                .map(String::as_str)
                == Some(super::ETIQUETA_GERADO);
            let assinatura_confere = match p.carimbo.campos.get(tipo.campo_assinatura()) {
                Some(gravada) => formatos_da_impressao(tipo).iter().any(|f| {
                    impressao_digital(projeto, id, *f).as_deref() == Some(gravada.as_str())
                }),
                // Prancha do caderno sem impressão digital (gerada por versão anterior, ou sem a
                // conferência de agora): não dá para saber se foi editada, então ela é preservada.
                None => false,
            };
            let vista_anotada = vistas_por_prancha
                .get(&id)
                .is_some_and(|vs| vs.iter().any(|v| vistas_anotadas.contains(v)));
            let mudou = automatica && (!assinatura_confere || vista_anotada);
            (id, p.numero, automatica, mudou)
        })
        .collect()
}

/// Pranchas do caderno que foram mudadas depois da geração (anotação, linha, carimbo ou vista anotada). A
/// próxima geração as preserva e gera a nova ao lado. A tela pode usar a lista para avisar.
pub fn pranchas_editadas_do_caderno(projeto: &Projeto, tipo: TipoDeCaderno) -> Vec<Id<Prancha>> {
    classificar_pranchas(projeto.vista(), tipo)
        .into_iter()
        .filter(|(_, _, automatica, mudou)| *automatica && *mudou)
        .map(|(id, _, _, _)| id)
        .collect()
}

/// As pendências que o caderno leva para a exportação final. A arquitetura usa as suas (cômodo sem piso,
/// caimento etc., ver [`super::pendencias`]). A marcenaria usa as dos móveis (ambiente sem código, móvel
/// sem número, peça sem número, móvel sem peça, móvel que mudou). Assim, um cômodo sem piso não trava o PDF
/// dos móveis.
pub fn pendencias_do_caderno(projeto: &Projeto, tipo: TipoDeCaderno) -> Vec<Pendencia> {
    match tipo {
        TipoDeCaderno::Arquitetura => super::pendencias(projeto),
        TipoDeCaderno::Marcenaria => super::marcenaria::pendencias_do_caderno_dos_moveis(projeto),
    }
}

/// Aplica um plano de caderno ao projeto em **uma única transação** (um passo de desfazer) e devolve também
/// o [`Registro`](modelo::Registro) dela. Na regeneração do caderno `tipo`:
/// - pranchas criadas antes pelo mesmo caderno e não editadas são substituídas, com o mesmo `Id`;
/// - pranchas editadas (ou feitas à mão, ou de outro caderno) são **preservadas**, com o número ocupado.
///
/// `entidades_de_papel(k, prancha)` devolve as entidades que a prancha `k` do plano leva no papel: chamada
/// para toda prancha, na ordem do plano. Quem chama já as manda na camada `AX-QUADRO` (o núcleo não troca a
/// camada delas); a camada é criada na prancha que tem entidades de papel ou `incluir_quadros`. `centro_modelo`
/// é o centro usado quando a vista ainda não tem caixa (na arquitetura, é a `caixa_modelo_xy`): quem chama o
/// calcula.
///
/// A prancha do plano tem de trazer em `carimbo.campos` a chave `tipo.campo_registro()` com o JSON dos campos
/// que o caderno escreveu (o que `registro_dos_campos` faz; os mesmos de `plano.carimbo.campos`). Sem o
/// registro, todo campo parece mudado à mão: os valores velhos vão para a prancha nova, e a prancha editada
/// nunca recebe valor novo.
pub fn aplicar_caderno<F>(
    projeto: &mut Projeto,
    tipo: TipoDeCaderno,
    plano: &PlanoDoCaderno,
    entidades_de_papel: F,
    centro_modelo: (f64, f64),
) -> Result<(ResultadoAplicacao, modelo::Registro), modelo::Erro>
where
    F: Fn(usize, &PranchaPlanejada) -> Vec<Entidade2D>,
{
    aplicar_caderno_com_rotulos(
        projeto,
        tipo,
        plano,
        entidades_de_papel,
        centro_modelo,
        None,
    )
}

/// Como [`aplicar_caderno`], com os rótulos de agora dos móveis (só o caderno dos móveis os passa). Com eles, na
/// mesma transação, as pranchas editadas que foram geradas com outro rótulo acompanham o nome novo (M5b, correções
/// 4, item 5; ver `marcenaria::retitulos_das_editadas`).
pub(super) fn aplicar_caderno_com_rotulos<F>(
    projeto: &mut Projeto,
    tipo: TipoDeCaderno,
    plano: &PlanoDoCaderno,
    entidades_de_papel: F,
    centro_modelo: (f64, f64),
    rotulos: Option<&BTreeMap<Id<modelo::Movel>, String>>,
) -> Result<(ResultadoAplicacao, modelo::Registro), modelo::Erro>
where
    F: Fn(usize, &PranchaPlanejada) -> Vec<Entidade2D>,
{
    let campo_origem = tipo.campo_origem();
    let campo_registro = tipo.campo_registro();
    // R12: pranchas do caderno sem impressão digital (versão anterior) que a regeneração mantém. Só a
    // arquitetura tem versões anteriores; na marcenaria, a prancha sem digital fica preservada e não é
    // listada aqui.
    let de_versao_anterior: Vec<Id<Prancha>> = if tipo == TipoDeCaderno::Arquitetura {
        classificar_pranchas(projeto.vista(), tipo)
            .into_iter()
            .filter(|(id, _, automatica, mudou)| {
                *automatica
                    && *mudou
                    && projeto
                        .pranchas()
                        .obter(*id)
                        .is_some_and(|p| !p.carimbo.campos.contains_key(tipo.campo_assinatura()))
            })
            .map(|(id, ..)| id)
            .collect()
    } else {
        Vec::new()
    };

    // A1: cada janela enquadra a própria vista. As vistas são medidas antes da transação, numa
    // cópia do projeto com as vistas planejadas (com ids escolhidos aqui), para saber a caixa do
    // desenho de cada uma e a escala que a faz caber na célula da prancha.
    // B8: a vista planejada com o nome de uma vista automática que sai na regeneração herda o id
    // dela, para o id não mudar a cada geração.
    let nomes_do_plano: BTreeSet<String> =
        plano.pranchas.iter().map(|pp| pp.nome.clone()).collect();
    let (pranchas_que_saem, vistas_que_saem) = ids_que_saem(projeto, tipo, &nomes_do_plano);
    let avisos_do_nome_antigo = avisos_do_nome_antigo_da_fachada(projeto, tipo, &nomes_do_plano);
    // P5: as edições à mão de cada prancha que sai, para a prancha nova de mesmo nome.
    let edicoes_do_plano: BTreeMap<String, EdicoesDoCarimbo> = pranchas_que_saem
        .iter()
        .filter_map(|(nome, id)| {
            let edicoes = edicoes_a_mao(&projeto.pranchas().obter(*id)?.carimbo, tipo);
            (!edicoes.nenhuma()).then(|| (nome.clone(), edicoes))
        })
        .collect();
    let mut vistas_livres = vistas_que_saem;
    let ids_vistas: Vec<Id<DefinicaoDeVista>> = plano
        .vistas
        .iter()
        .map(|vp| {
            match vistas_livres
                .iter()
                .position(|(nome, _)| *nome == vp.definicao.nome)
            {
                Some(i) => vistas_livres.remove(i).1,
                None => Id::novo(),
            }
        })
        .collect();
    let caixas = super::caixas_das_vistas_planejadas(projeto, &plano.vistas)?;
    let mut enquadramentos: Vec<Option<((f64, f64), u32)>> = vec![None; plano.vistas.len()];
    for pp in &plano.pranchas {
        for celula in super::celulas_da_prancha(
            pp,
            &caixas,
            &plano.vistas,
            super::reserva_do_caderno(tipo, &plano.carimbo),
        ) {
            let Some(caixa) = caixas.get(celula.v_idx).copied().flatten() else {
                continue;
            };
            let den0 = plano
                .vistas
                .get(celula.v_idx)
                .map_or(50, |v| v.definicao.escala.denominador());
            enquadramentos[celula.v_idx] = Some(match tipo {
                // A marcenaria leva a escala do plano (M5b): o enquadramento só centra a caixa.
                TipoDeCaderno::Marcenaria => (
                    ((caixa[0] + caixa[2]) * 0.5, (caixa[1] + caixa[3]) * 0.5),
                    den0,
                ),
                TipoDeCaderno::Arquitetura => {
                    super::enquadrar_na_celula(caixa, celula.jw, celula.jh, den0)
                }
            });
        }
    }

    // Os números das pranchas novas saem de `numeros_planejados` (a mesma conta que o índice dos móveis usa).
    let numeros = numeros_planejados(projeto.vista(), tipo, plano);
    let mut pranchas_livres = pranchas_que_saem;
    let (res, registro) = projeto.transacao(tipo.nome_da_transacao(), |tx| {
        // A2/A3: prancha gerada só é substituída se continua como o caderno a deixou. Prancha
        // com conteúdo mudado (anotação, linha, carimbo) ou com vista anotada (desenho livre) vira
        // "editado" e é preservada, com as vistas dela.
        let mut preservadas = Vec::new();
        let mut removidas = Vec::new();
        let mut marcar_editadas = Vec::new();
        for (id, _num, automatica, mudou) in classificar_pranchas(tx.projeto(), tipo) {
            let sai =
                tx.projeto().pranchas().obter(id).is_some_and(|p| {
                    sai_na_regeneracao(p, automatica, mudou, &nomes_do_plano, tipo)
                });
            if sai {
                removidas.push(id);
            } else {
                preservadas.push(id);
                // Mudada, ou automática com campos editados sem prancha no plano que os leve (P5): fica
                // como editada.
                if automatica {
                    marcar_editadas.push(id);
                }
            }
        }
        for id in marcar_editadas {
            tx.alterar(id, |p: &mut Prancha| {
                p.carimbo
                    .campos
                    .insert(campo_origem.to_owned(), super::ETIQUETA_EDITADO.to_owned());
            })?;
        }

        // PR 9b, item 4: nas pranchas preservadas, os campos que o caderno escreveu recebem os valores
        // novos, menos os que a pessoa mudou à mão (ver `atualizar_campos_do_caderno_de`).
        for id in &preservadas {
            let tem_registro = tx
                .projeto()
                .obter(*id)
                .is_some_and(|p| registro_do_caderno_de(&p.carimbo, campo_registro).is_some());
            if tem_registro {
                tx.alterar(*id, |p: &mut Prancha| {
                    atualizar_campos_do_caderno_de(
                        &mut p.carimbo,
                        &plano.carimbo.campos,
                        campo_registro,
                    );
                })?;
            }
        }
        // M5b, correções 4, item 5: a editada gerada com o rótulo velho leva o nome do rótulo de agora.
        if let Some(rotulos) = rotulos {
            let ajuste =
                super::marcenaria::retitulos_das_editadas(tx.projeto(), &preservadas, rotulos);
            // O desenho leva o mesmo nome, como em `renomear_prancha` e `renomear_vista` (M5b, correções 5b, item 3).
            for (id, nome) in ajuste.pranchas {
                let desenho = tx.projeto().desenho_da_prancha(id).map(|(d, _)| d);
                tx.alterar(id, |p: &mut Prancha| p.nome = nome.clone())?;
                if let Some(d) = desenho {
                    tx.alterar(d, |x: &mut modelo::Desenho2D| x.nome = nome)?;
                }
            }
            for (id, nome) in ajuste.vistas {
                let desenho = tx.projeto().desenho_da_vista(id).map(|(d, _)| d);
                tx.alterar(id, |v: &mut modelo::DefinicaoDeVista| v.nome = nome.clone())?;
                if let Some(d) = desenho {
                    tx.alterar(d, |x: &mut modelo::Desenho2D| x.nome = nome)?;
                }
            }
            for (id, rotulos_da_prancha, antigos) in ajuste.rotulos {
                tx.alterar(id, |p: &mut Prancha| {
                    match rotulos_da_prancha {
                        Some(texto) => {
                            p.carimbo
                                .campos
                                .insert(CAMPO_ROTULO_DO_MOVEL.to_owned(), texto);
                        }
                        None => {
                            p.carimbo.campos.remove(CAMPO_ROTULO_DO_MOVEL);
                        }
                    }
                    match antigos {
                        Some(texto) => {
                            p.carimbo
                                .campos
                                .insert(CAMPO_ROTULO_ANTIGO_DO_MOVEL.to_owned(), texto);
                        }
                        None => {
                            p.carimbo.campos.remove(CAMPO_ROTULO_ANTIGO_DO_MOVEL);
                        }
                    }
                })?;
            }
        }
        let vistas_por_prancha = vistas_das_pranchas(tx.projeto());
        let mut vistas_em_preservadas = HashSet::new();
        let mut vistas_em_removidas = BTreeSet::new();
        for id in &preservadas {
            vistas_em_preservadas.extend(vistas_por_prancha.get(id).into_iter().flatten().copied());
        }
        for id in &removidas {
            vistas_em_removidas.extend(vistas_por_prancha.get(id).into_iter().flatten().copied());
        }
        // Uma vista que tem desenho próprio (anotações feitas na vista pela planta) não pode ser
        // removida: `remover` recusa, e as anotações se perderiam. Fica no projeto.
        let vistas_com_desenho_proprio: HashSet<Id<DefinicaoDeVista>> = tx
            .projeto()
            .desenhos()
            .iter()
            .filter_map(|(_, des)| match des.dono {
                modelo::DonoDesenho::Vista { vista } => Some(vista),
                _ => None,
            })
            .collect();
        let vistas_para_remover: Vec<Id<DefinicaoDeVista>> = vistas_em_removidas
            .into_iter()
            .filter(|v| !vistas_em_preservadas.contains(v))
            .filter(|v| !vistas_com_desenho_proprio.contains(v))
            .collect();

        for id in removidas {
            tx.remover_prancha_em_cascata(id)?;
        }
        for id_vista in vistas_para_remover {
            if tx.projeto().obter(id_vista).is_some() {
                tx.remover(id_vista)?;
            }
        }

        // Insere todas as definições de vista planejadas (com a escala que faz o desenho caber).
        let mut vistas_criadas = Vec::with_capacity(plano.vistas.len());
        for (k, vp) in plano.vistas.iter().enumerate() {
            let mut definicao = vp.definicao.clone();
            if let Some((_, den)) = enquadramentos[k]
                && let Some(escala) = modelo::EscalaDaVista::nova(den)
            {
                definicao.escala = escala;
            }
            tx.inserir_com_id(ids_vistas[k], definicao)?;
            vistas_criadas.push(ids_vistas[k]);
        }

        // Insere pranchas com janelas posicionadas dentro da área útil.
        let mut pranchas_criadas = Vec::with_capacity(plano.pranchas.len());
        for (k, pp) in plano.pranchas.iter().enumerate() {
            let numero = numeros.das_pranchas.get(k).copied().unwrap_or(k as u32 + 1);

            let mut carimbo = carimbo_com_edicoes(&pp.carimbo, edicoes_do_plano.get(&pp.nome));
            // A origem forçada só na marcenaria: a arquitetura já a traz no plano, e o código de antes do
            // M5a não a escrevia aqui.
            if tipo == TipoDeCaderno::Marcenaria {
                carimbo
                    .campos
                    .insert(campo_origem.to_owned(), super::ETIQUETA_GERADO.to_owned());
            }
            let prancha = Prancha {
                nome: pp.nome.clone(),
                numero,
                formato: pp.formato,
                margens: pp.margens,
                carimbo,
                tabela_de_penas: None,
            };
            // B8: a prancha automática de mesmo nome que saiu leva o seu id.
            let id_pr = match pranchas_livres
                .iter()
                .position(|(nome, _)| *nome == pp.nome)
            {
                Some(i) => {
                    let (_, id) = pranchas_livres.remove(i);
                    tx.inserir_com_id(id, prancha)?;
                    tx.garantir_desenho_da_prancha(id)?;
                    id
                }
                None => tx.criar_prancha(prancha)?,
            };
            let id_des = tx.garantir_desenho_da_prancha(id_pr)?;
            if let ModeloDoCarimbo::Bloco { .. } = pp.carimbo.modelo {
                // O bloco entra na tabela de blocos do desenho da prancha (o desenho é novo, sem conflito).
                let nome_do_bloco = tx.alterar(id_des, |des: &mut Desenho2D| {
                    incorporar_carimbo(&mut des.documento, &plano.carimbo.pacote).nome_do_bloco
                })?;
                tx.alterar(id_pr, |p: &mut Prancha| {
                    p.carimbo.modelo = ModeloDoCarimbo::Bloco {
                        nome: nome_do_bloco,
                    };
                })?;
            }

            let celulas = super::celulas_da_prancha(
                pp,
                &caixas,
                &plano.vistas,
                super::reserva_do_caderno(tipo, &plano.carimbo),
            );
            // O papel da prancha (os quadros, na arquitetura; o que a marcenaria puser) vem de quem chama.
            let papel = entidades_de_papel(k, pp);
            let com_camada = pp.incluir_quadros || !papel.is_empty();

            tx.alterar(id_des, |des| {
                if des.documento.folhas.is_empty() {
                    des.documento.folhas.push(Folha::nova("Folha"));
                    des.documento.folha_ativa = Some(0);
                }
                let folha = &mut des.documento.folhas[0];

                for celula in &celulas {
                    let Some(&id_v) = vistas_criadas.get(celula.v_idx) else {
                        continue;
                    };
                    let k = celula.k;
                    let (jw, jh) = (celula.jw, celula.jh);
                    let (cx, cy) = (celula.cx, celula.cy);
                    // A1: a janela mira o centro da própria vista, com a escala que cabe o desenho.
                    let (centro_da_vista, denom) = enquadramentos
                        .get(celula.v_idx)
                        .copied()
                        .flatten()
                        .unwrap_or_else(|| {
                            let den = plano
                                .vistas
                                .get(celula.v_idx)
                                .map_or(50, |v| v.definicao.escala.denominador());
                            (centro_modelo, den)
                        });
                    let denom = f64::from(denom);

                    let janela = Janela {
                        centro: Vetor3D::novo(cx, cy, 0.0),
                        largura: jw,
                        altura: jh,
                        centro_vista: Vetor3D::novo(centro_da_vista.0, centro_da_vista.1, 0.0),
                        alvo: Vetor3D::default(),
                        altura_vista: jh * denom,
                        giro: 0.0,
                        numero: (k + 2) as i32,
                        vista: Some(id_v),
                        travada: false,
                        ..Janela::default()
                    };
                    folha.entidades.push(Entidade2D {
                        id: Id::novo(),
                        comuns: Propriedades::default(),
                        forma: Forma2D::Janela(janela),
                    });
                }

                // Papel na camada AX-QUADRO diretamente no papel da prancha. Quem chama já manda as
                // entidades nessa camada; o núcleo só a cria, se ainda não existe.
                if com_camada {
                    if !des
                        .documento
                        .camadas
                        .iter()
                        .any(|c| c.nome == camadas::QUADRO)
                    {
                        let mut cq = modelo::Camada::nova(camadas::QUADRO);
                        cq.cor = 7;
                        cq.espessura = 18;
                        des.documento.camadas.push(cq);
                    }
                    folha.entidades.extend(papel);
                }
            })?;
            // A2: impressão digital da prancha como o caderno a deixou.
            let assinatura = assinatura_da_prancha(tx.projeto(), id_pr).unwrap_or_default();
            tx.alterar(id_pr, |p: &mut Prancha| {
                p.carimbo
                    .campos
                    .insert(tipo.campo_assinatura().to_owned(), assinatura);
            })?;

            pranchas_criadas.push(id_pr);
        }

        Ok((vistas_criadas, pranchas_criadas, preservadas))
    })?;

    let (vistas_criadas, pranchas_criadas, pranchas_preservadas) = res;
    Ok((
        ResultadoAplicacao {
            vistas_criadas,
            pranchas_criadas,
            pranchas_preservadas,
            pranchas_de_versao_anterior: de_versao_anterior,
            pendencias: plano.pendencias.clone(),
            avisos: plano
                .avisos
                .iter()
                .cloned()
                .chain(avisos_do_nome_antigo)
                .collect(),
        },
        registro,
    ))
}

/// O selo do carimbo na exportação (A10): CONFERIR enquanto houver pendência e a fase padrão
/// quando não houver. Só troca o que o caderno escreveu; o que a pessoa digitou fica.
/// S4: com o carimbo da empresa sem OBSERVACOES (`sem_observacoes`), o selo vai na FASE, qualquer que seja a fase.
pub(super) fn selo_da_exportacao(
    carimbo: &Carimbo,
    com_pendencia: bool,
    sem_observacoes: bool,
) -> Carimbo {
    let mut c = carimbo.clone();
    let fase = c.campos.get(super::CAMPO_FASE_CADERNO).cloned();
    if com_pendencia && sem_observacoes {
        c.campos.insert(
            super::CAMPO_FASE_CADERNO.to_owned(),
            super::CARIMBO_PENDENCIA.to_owned(),
        );
    } else if com_pendencia {
        if fase.as_deref() == Some(super::FASE_PADRAO_CADERNO) {
            c.campos.insert(
                super::CAMPO_FASE_CADERNO.to_owned(),
                super::CARIMBO_PENDENCIA.to_owned(),
            );
        }
        let vazia = c
            .campos
            .get("OBSERVACOES")
            .is_none_or(|o| o.trim().is_empty());
        if vazia {
            c.campos.insert(
                "OBSERVACOES".to_owned(),
                super::CARIMBO_PENDENCIA.to_owned(),
            );
        }
        // A FASE foi digitada e as observações também: o CONFERIR vai à frente das observações, só
        // na cópia da exportação (o que a pessoa escreveu fica).
        let mostra = |campo: &str| {
            c.campos
                .get(campo)
                .is_some_and(|v| v.contains(super::CARIMBO_PENDENCIA))
        };
        if !mostra(super::CAMPO_FASE_CADERNO) && !mostra("OBSERVACOES") {
            let obs = c.campos.get("OBSERVACOES").cloned().unwrap_or_default();
            c.campos.insert(
                "OBSERVACOES".to_owned(),
                format!("{} - {obs}", super::CARIMBO_PENDENCIA),
            );
        }
    } else {
        if fase.as_deref() == Some(super::CARIMBO_PENDENCIA) {
            c.campos.insert(
                super::CAMPO_FASE_CADERNO.to_owned(),
                super::FASE_PADRAO_CADERNO.to_owned(),
            );
        }
        if c.campos.get("OBSERVACOES").map(String::as_str) == Some(super::CARIMBO_PENDENCIA) {
            c.campos.remove("OBSERVACOES");
        }
    }
    c
}

/// O bloco tem o atributo `etiqueta` (um ATTDEF com essa etiqueta).
pub(super) fn bloco_tem_atributo(bloco: &modelo::Bloco, etiqueta: &str) -> bool {
    bloco
        .entidades
        .iter()
        .any(|e| matches!(&e.forma, Forma2D::DefinicaoAtributo(d) if d.etiqueta == etiqueta))
}

/// S4 (2ª revisão): a prancha leva um carimbo da empresa cujo bloco não tem OBSERVACOES, onde o selo CONFERIR
/// iria. Pelo bloco no desenho da prancha; `false` se o bloco não está lá (fica como antes).
pub(super) fn bloco_da_empresa_sem_observacoes(
    projeto: &Projeto,
    id: Id<Prancha>,
    prancha: &Prancha,
) -> bool {
    let ModeloDoCarimbo::Bloco { nome } = &prancha.carimbo.modelo else {
        return false;
    };
    if nome == NOME_DO_BLOCO_ARQUITETURA {
        return false;
    }
    projeto
        .vista()
        .desenho_da_prancha(id)
        .and_then(|(_, des)| des.documento.bloco(nome))
        .is_some_and(|bloco| !bloco_tem_atributo(bloco, "OBSERVACOES"))
}

/// Cópia do projeto com o selo da exportação gravado nas pranchas pedidas (só na cópia). Cada prancha é
/// tratada pelas pendências do caderno dela (a que não tem caderno segue a arquitetura, como antes).
pub(super) fn projeto_com_selo(projeto: &Projeto, pranchas: &[Id<Prancha>]) -> Option<Projeto> {
    // Só os cadernos presentes entre as pranchas pedidas contam as pendências (exportar a marcenaria não
    // percorre as da arquitetura). A prancha sem caderno segue a arquitetura, como antes.
    let caderno_de =
        |p: &Prancha| caderno_da_prancha(&p.carimbo).unwrap_or(TipoDeCaderno::Arquitetura);
    let presentes: HashSet<TipoDeCaderno> = pranchas
        .iter()
        .filter_map(|&id| projeto.obter(id).map(caderno_de))
        .collect();
    let pendentes: HashSet<TipoDeCaderno> = presentes
        .into_iter()
        .filter(|&t| !pendencias_do_caderno(projeto, t).is_empty())
        .collect();
    // Quadro velho não editado: leva o selo só a sua prancha (ver `atualidade`).
    let com_quadro_velho =
        super::atualidade::pranchas_com_quadro_velho_nao_editado(projeto, pranchas);
    let ajuste: Vec<(Id<Prancha>, Carimbo)> = pranchas
        .iter()
        .filter_map(|&id| {
            projeto.obter(id).map(|p| {
                let com_pendencia =
                    pendentes.contains(&caderno_de(p)) || com_quadro_velho.contains(&id);
                let sem_observacoes = bloco_da_empresa_sem_observacoes(projeto, id, p);
                (
                    id,
                    selo_da_exportacao(&p.carimbo, com_pendencia, sem_observacoes),
                )
            })
        })
        .collect();
    let mut copia = projeto.clone();
    copia
        .transacao("selo do caderno na exportação", |tx| {
            for (id, carimbo) in ajuste {
                tx.alterar(id, |p: &mut Prancha| p.carimbo = carimbo)?;
            }
            Ok(())
        })
        .ok()?;
    Some(copia)
}
