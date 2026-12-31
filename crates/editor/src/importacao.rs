//! A importação de um modelo 3D em duas etapas: **preparar** (ler o arquivo e sugerir o que
//! vira chapa, sem tocar no projeto) e **confirmar** (pôr no projeto, numa transação só).
//!
//! A tela de importação do programa só espelha o que está aqui: a árvore de nós, as sugestões
//! de chapa com as suas travas e motivos, a unidade e o tamanho total, os avisos do importador
//! e a prévia 3D. Nada entra no projeto antes de [`Sessao::confirmar_importacao`].
//!
//! # Regras das sugestões
//!
//! - Uma sugestão por nó com malha de um corpo só ([`importador::cena::No::candidata`]) e uma
//!   por corpo solto que seja candidato a chapa ([`importador::cena::No::corpos`]).
//! - Vem **marcada** se a espessura está dentro dos limites da empresa
//!   (`PadraoConstrutivo::limites`, espessura mínima e máxima de chapa) **e** o contorno é
//!   retangular. Fora disso vem desmarcada e **travada**, com o motivo: a pessoa só pode
//!   desmarcar o que veio marcado, e marcar de novo o que desmarcou; o que veio travado entra
//!   como decoração.
//! - As medidas são arredondadas a 0,1 mm. O veio é relativo ao comprimento da chapa
//!   ([`Veio`]); o eixo de textura mais próximo do comprimento ou da largura vale (o modelo de
//!   dados só tem os dois sentidos); sem veio na textura vale `Indiferente`.
//!
//! # Unidade
//!
//! OBJ e 3DS não dizem a unidade: [`Importacao::definir_unidade`] **relê** o arquivo com a
//! unidade escolhida (a medição tem tolerâncias em mm, então não basta escalar as medidas),
//! mantendo as escolhas da pessoa por parte do modelo. glTF e Collada dizem a unidade: só se
//! mostra.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

use crate::indice_do_arquiteto::{IndicePronto, indice_pronto};

use importador::candidatas::Candidata;
use importador::cena::No;
use importador::recursos::RecursosEmMemoria;
use importador::{Acompanhamento, Cena, Formato, Opcoes};
use modelo::{Id, Material, Medida, ParteDaMalha, TipoMaterial, Transformacao, Tx, Veio};
use vista3d::matematica::{V3, cruz, dot, escalar, normalizar, subtrair};
use vista3d::{
    Caixa3, CenaVista, Linha3d, ReferenciaObjeto, caixa_da_decoracao, partes_da_importada,
    rotacao_do_eixo_para_cima,
};

use crate::original_recebido::OriginalRecebido;
use crate::sessao::{ArquivosDoRecurso, ErroImportar};

/// Unidades que a tela oferece para OBJ e 3DS: nome e quantos milímetros vale cada uma.
pub const UNIDADES: [(&str, f64); 4] = [("mm", 1.0), ("cm", 10.0), ("m", 1000.0), ("pol", 25.4)];

/// A unidade que o importador assume em OBJ e 3DS quando ninguém escolhe (milímetro).
pub const MM_POR_UNIDADE_PADRAO: f64 = 1.0;

/// A unidade que vale no FBX sem `UnitScaleFactor`: centímetro, que é o padrão do próprio FBX
/// (e o que o ufbx assume). A pessoa pode trocá-la como no OBJ.
pub const MM_POR_UNIDADE_PADRAO_FBX: f64 = 10.0;

/// As opções de leitura de um formato, com a unidade escolhida (se houver) ou a padrão do
/// formato: o FBX sem `UnitScaleFactor` vale [`MM_POR_UNIDADE_PADRAO_FBX`], os outros, a de
/// [`MM_POR_UNIDADE_PADRAO`]. É o que a primeira leitura e a releitura do projeto usam, para
/// que a unidade gravada e a relida batam.
pub(crate) fn opcoes_de_leitura(formato: Formato, mm_por_unidade: Option<f64>) -> Opcoes {
    let padrao = match formato {
        Formato::Fbx => MM_POR_UNIDADE_PADRAO_FBX,
        _ => MM_POR_UNIDADE_PADRAO,
    };
    Opcoes {
        mm_por_unidade_padrao: mm_por_unidade.unwrap_or(padrao),
        ..Opcoes::default()
    }
}

/// Confere se a versão limpa cabe num item do projeto (`max_entrada` do `.axarq`). Passou do limite (maior,
/// não igual), recusa a importação com texto claro, em vez de falhar ao confirmar com um erro técnico.
pub(crate) fn conferir_tamanho_da_versao_limpa(
    bytes: u64,
    limite: u64,
) -> Result<(), ErroImportar> {
    if bytes <= limite {
        return Ok(());
    }
    Err(ErroImportar::EscritaVersaoLimpa(format!(
        "o modelo ocuparia {} dentro do projeto, e o limite é {} por modelo. Apague no programa de origem o que não é usado (no SketchUp: Janela > Informações do modelo > Estatísticas > Limpar não utilizados) ou importe em partes.",
        formatar_mb(bytes),
        formatar_mb(limite)
    )))
}

/// Megabytes (base 1024) com uma casa e vírgula: 314572800 vira "300,0 MB".
fn formatar_mb(bytes: u64) -> String {
    format!("{:.1} MB", bytes as f64 / 1_048_576.0).replace('.', ",")
}

/// Relê a versão limpa que o próprio programa gravou (um `.glb`), com os limites de [`opcoes_da_versao_limpa`] e
/// sem prazo. Quem chama trata o erro do seu jeito.
pub(crate) fn reler_versao_limpa(
    bytes: &[u8],
    acomp: &Acompanhamento,
) -> Result<Cena, importador::ErroImportacao> {
    crate::leitura_de_modelo::ler_com_prazo(
        Formato::Glb,
        bytes,
        &importador::recursos::SemRecursos,
        &opcoes_da_versao_limpa(),
        acomp,
        std::time::Duration::MAX,
    )
}

/// As opções da releitura da versão limpa que o próprio programa gravou: os limites de
/// [`importador::cena::Limites::da_versao_limpa`], com a unidade padrão do `.glb`.
pub(crate) fn opcoes_da_versao_limpa() -> Opcoes {
    Opcoes {
        limites: importador::cena::Limites::da_versao_limpa(),
        ..opcoes_de_leitura(Formato::Glb, None)
    }
}

/// Tamanho da chapa inteira dos materiais provisórios (proposta do programador, por ser o
/// tamanho comercial mais comum: 2750 × 1850 mm).
pub(crate) const COMPRIMENTO_DA_CHAPA_PROVISORIA_MM: i32 = 2750;
pub(crate) const LARGURA_DA_CHAPA_PROVISORIA_MM: i32 = 1850;

/// Quantas linhas paralelas de veio a prévia desenha em cada face grande de uma chapa.
const LINHAS_DE_VEIO: usize = 5;

/// Como o modelo entra no projeto.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ComoEntra {
    /// Tudo como decoração (a malha importada), como na importação simples.
    Decoracao,
    /// As sugestões marcadas viram chapas de um móvel livre novo; o resto do modelo continua
    /// como decoração. Sem nenhuma marcada, equivale a [`ComoEntra::Decoracao`].
    ChapasLivres,
}

/// Limites de espessura de uma peça que pode virar chapa (os da empresa).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LimitesDeEspessura {
    pub minima: Medida,
    pub maxima: Medida,
}

/// Uma linha da árvore de nós que a tela mostra: um nó do modelo ou um corpo solto dele.
#[derive(Clone, Debug, PartialEq)]
pub struct LinhaDaArvore {
    /// O nó (`corpo: None`) ou o corpo solto.
    pub parte: ParteDaMalha,
    pub nome: String,
    /// Fundura na árvore: 0 nas raízes; um corpo solto fica um nível abaixo do nó dele.
    pub profundidade: usize,
    /// Índices dos nós filhos (em [`Cena::nos`]); vazio nas linhas de corpo.
    pub filhos: Vec<usize>,
    /// O nó tem malha (ou a linha é de um corpo).
    pub tem_malha: bool,
    /// Triângulos da malha do nó ou do corpo (0 sem malha).
    pub triangulos: usize,
    /// Índice em [`Importacao::sugestoes`] da sugestão desta linha, se há.
    pub sugestao: Option<usize>,
}

/// A sugestão de chapa de um nó ou de um corpo solto.
#[derive(Clone, Debug, PartialEq)]
pub struct Sugestao {
    /// A parte do modelo que a sugestão mede.
    pub alvo: ParteDaMalha,
    /// Nome da peça: o do nó, ou "Peça N" quando o nó não tem nome.
    pub nome: String,
    /// Medidas em mm, arredondadas a 0,1 mm.
    pub comprimento_mm: f64,
    pub largura_mm: f64,
    pub espessura_mm: f64,
    /// Nome do material do modelo, se a peça tem material.
    pub material: Option<String>,
    /// Índice do material em [`Cena::materiais`], se a peça tem material: é a identidade do
    /// material (dois materiais diferentes podem ter o mesmo nome).
    pub indice_do_material: Option<usize>,
    /// Cor do material do modelo (RGB), se a peça tem material.
    pub cor: Option<[u8; 3]>,
    /// O veio **que vai para a chapa**, já com o giro de 90° se a pessoa girou.
    pub veio: Veio,
    /// A pessoa girou o veio em 90° em relação ao do modelo.
    pub veio_girado: bool,
    /// Vai virar chapa na confirmação (só em [`ComoEntra::ChapasLivres`]).
    pub marcada: bool,
    /// Não dá para marcar (fora dos limites de espessura ou contorno não retangular): o
    /// `motivo` diz por quê.
    pub travada: bool,
    /// Por que a sugestão veio desmarcada.
    pub motivo: Option<String>,
    /// Veio do modelo, antes de qualquer giro.
    veio_do_modelo: Veio,
    candidata: Candidata,
}

/// A identidade estável de um corpo do modelo: o nó e o **menor índice de triângulo** do corpo
/// dentro do malha do nó. O índice do corpo em [`No::corpos`] não serve: a separação em corpos
/// depende da unidade (a solda de 0,03 mm vem depois da escala), e um corpo a mais ou a menos
/// desloca os índices dos seguintes. Os triângulos, ao contrário, são os mesmos em qualquer
/// leitura do mesmo arquivo. Um nó de um corpo só vale como o corpo que tem o triângulo 0.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct IdentidadeDaParte {
    no: usize,
    menor_triangulo: usize,
}

impl Sugestao {
    /// A peça não cabe na chapa inteira do material provisório (2750 × 1850 mm, sem refilo),
    /// pela mesma conta da conferência de chapas (`CH001`): com veio, a peça não gira (veio no
    /// comprimento: o comprimento vai no comprimento da chapa; veio na largura: ao contrário);
    /// sem veio, vale qualquer das duas orientações. A sugestão continua marcável: a tela só
    /// avisa, e a conferência vai acusar a pendência.
    pub fn maior_que_a_chapa_provisoria(&self) -> bool {
        let (pc, pl) = (decimos(self.comprimento_mm), decimos(self.largura_mm));
        let (uc, ul) = (
            COMPRIMENTO_DA_CHAPA_PROVISORIA_MM * 10,
            LARGURA_DA_CHAPA_PROVISORIA_MM * 10,
        );
        let direto = pc <= uc && pl <= ul;
        let girado = pc <= ul && pl <= uc;
        let cabe = match self.veio {
            Veio::Indiferente => direto || girado,
            Veio::Comprimento => direto,
            Veio::Largura => girado,
        };
        !cabe
    }
}

/// Quais sugestões uma marcação em lote alcança (ver [`Importacao::marcar_todas`] e irmãs).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Escopo {
    /// Todas as sugestões do modelo.
    Todas,
    /// As sugestões de um material do modelo (`None` = as sem material).
    Material(Option<usize>),
    /// A parte da árvore e, se é um nó, tudo que está embaixo dela (ver `marcar_do_ramo`).
    Ramo(ParteDaMalha),
}

/// Se a sugestão está no escopo. `ramo` é a máscara dos nós da subárvore (só para `Ramo` de nó).
fn alcanca(escopo: Escopo, ramo: Option<&[bool]>, s: &Sugestao) -> bool {
    match escopo {
        Escopo::Todas => true,
        Escopo::Material(material) => s.indice_do_material == material,
        Escopo::Ramo(parte) if parte.corpo.is_some() => s.alvo == parte,
        Escopo::Ramo(_) => ramo.is_some_and(|nos| nos.get(s.alvo.no).copied().unwrap_or(false)),
    }
}

/// O que a pessoa mudou numa sugestão (guardado pela identidade do corpo, para sobreviver à
/// troca de unidade).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct Escolha {
    /// `Some` só se a pessoa marcou ou desmarcou.
    marcada: Option<bool>,
    veio_girado: bool,
}

/// O que a confirmação pôs no projeto.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ResultadoDaImportacao {
    /// A decoração criada (a malha importada, menos as partes que viraram chapa).
    pub decoracao: Option<Id<modelo::ObjetoMalha>>,
    /// O móvel livre criado, quando houve chapas.
    pub movel: Option<Id<modelo::Movel>>,
    /// As chapas criadas, na ordem das sugestões.
    pub chapas: Vec<Id<modelo::Chapa>>,
    /// A remessa do arquiteto criada, quando a importação foi a de um projeto do arquiteto.
    pub remessa: Option<Id<modelo::Remessa>>,
}

/// Aviso exibido quando o exame automático falha por erro interno e o bloco entra isolado (`B00`).
pub const AVISO_FALHA_EXAME: &str = "Não foi possível examinar este bloco";

/// Resposta da pessoa para um achado que pede confirmação (`Correcao::PedeConfirmacao`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RespostaDeDecisao {
    Pendente,
    Aplicar,
    Manter,
}

/// Uma decisão obrigatória vinculada a um achado do laudo (`B06`, `B17` ou `B12`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DecisaoObrigatoria {
    /// Índice do achado correspondente em [`inspecao::Laudo::achados`].
    pub indice_achado: usize,
    pub codigo: inspecao::Codigo,
    pub parte: Option<ParteDaMalha>,
    pub resposta: RespostaDeDecisao,
}

/// Estado resumido exibido na faixa "Saúde do bloco" no topo da tela de importação.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EstadoDeSaude {
    Saudavel,
    Corrigido { quantidade: usize },
    PrecisaDecisao { quantidade: usize },
    VaiEntrarIsolado,
}

/// Resultado interno do exame, correção e escrita/releitura da versão limpa.
#[derive(Clone, Debug)]
pub(crate) struct SaidaDoExame {
    pub cena_limpa: Arc<Cena>,
    /// A cena depois das correções automáticas, guardada só quando alguma decisão a lê (o B17,
    /// ver [`precisa_da_cena_corrigida`]). `None` quando o laudo não tem B17, ou quando não há
    /// laudo (exame falhou).
    pub cena_corrigida: Option<Arc<Cena>>,
    pub bytes_limpos: Arc<[u8]>,
    pub laudo: Option<inspecao::Laudo>,
    pub correcoes: Vec<inspecao::CorrecaoFeita>,
    pub falha_exame: bool,
    pub quarentena_codigos: Vec<String>,
    pub partes_em_quarentena: Vec<ParteDaMalha>,
    /// Para cada nó da cena lida, o índice do mesmo nó em `cena_corrigida` (`None` se saiu).
    pub mapa_nos: Vec<Option<usize>>,
}

fn determinante_3x3(m: &[f64; 16]) -> f64 {
    m[0] * (m[5] * m[10] - m[6] * m[9]) - m[4] * (m[1] * m[10] - m[2] * m[9])
        + m[8] * (m[1] * m[6] - m[2] * m[5])
}

/// Tira os pontos perdidos (B17) da cena corrigida. Recusa, sem alterar nada, quando nenhum ponto
/// sairia ([`ErroImportar::PontosPerdidosNaoRemovidos`]) ou quando o bloco ficaria sem triângulo
/// ([`ErroImportar::PontosPerdidosApagariamOBloco`]).
fn remover_pontos_perdidos(
    cena: &Cena,
    caixa: [f64; 6],
    parte_alvo: Option<ParteDaMalha>,
) -> Result<(Cena, u64), ErroImportar> {
    let (sem_perdidos, removidos) = inspecao::remover_pontos_perdidos_b17(cena, caixa, parte_alvo);
    if removidos == 0 {
        return Err(ErroImportar::PontosPerdidosNaoRemovidos);
    }
    if total_triangulos_visiveis(&sem_perdidos) == 0 {
        return Err(ErroImportar::PontosPerdidosApagariamOBloco);
    }
    Ok((sem_perdidos, removidos))
}

fn total_triangulos_visiveis(cena: &Cena) -> usize {
    let mut oculto = vec![false; cena.nos.len()];
    for (i, no) in cena.nos.iter().enumerate() {
        let pai_oculto = no.pai.and_then(|p| oculto.get(p).copied()).unwrap_or(false);
        let este_oculto = no
            .extras
            .as_ref()
            .and_then(|e| e.get("skp"))
            .and_then(|s| s.get("visivel"))
            .and_then(serde_json::Value::as_bool)
            == Some(false);
        oculto[i] = pai_oculto || este_oculto;
    }
    cena.nos
        .iter()
        .enumerate()
        .filter(|(i, _)| !oculto[*i])
        .filter_map(|(_, no)| no.malha.and_then(|m| cena.malhas.get(m)))
        .map(|m| m.triangulos.len())
        .sum()
}

fn sobra_b01_na_cena(cena: &Cena) -> bool {
    let tem_ocorrencia = cena.ocorrencias.iter().any(|o| {
        matches!(
            o.codigo,
            importador::CodigoDeOcorrencia::VerticeNaoFinito
                | importador::CodigoDeOcorrencia::MatrizNaoFinita
        )
    });
    if tem_ocorrencia {
        return true;
    }
    for no in &cena.nos {
        if no.matriz_global.iter().any(|v| !v.is_finite()) {
            return true;
        }
    }
    for malha in &cena.malhas {
        for tri in &malha.triangulos {
            if tri
                .posicoes
                .iter()
                .any(|p| p.iter().any(|c| !c.is_finite()))
            {
                return true;
            }
        }
    }
    false
}

fn frase_de_decisoes(quantidade: usize) -> String {
    match quantidade {
        1 => "1 problema precisa da sua decisão".to_owned(),
        n => format!("{n} problemas precisam da sua decisão"),
    }
}

fn calcular_quarentena(
    laudo: Option<&inspecao::Laudo>,
    correcoes: &[inspecao::CorrecaoFeita],
    falha_exame: bool,
    cena_limpa: &Cena,
) -> (Vec<String>, Vec<ParteDaMalha>) {
    if falha_exame {
        return (vec!["B00".to_owned()], Vec::new());
    }
    let Some(laudo) = laudo else {
        return (Vec::new(), Vec::new());
    };
    let corrigidos: BTreeSet<inspecao::Codigo> = correcoes.iter().map(|c| c.codigo).collect();
    let mut codigos: BTreeSet<String> = BTreeSet::new();
    let mut partes: BTreeSet<ParteDaMalha> = BTreeSet::new();
    let mut tem_b05a = false;

    for a in &laudo.achados {
        let nao_corrigido =
            a.correcao != inspecao::Correcao::Automatica || !corrigidos.contains(&a.codigo);
        if a.gravidade == inspecao::Gravidade::Bloqueante && nao_corrigido {
            codigos.insert(a.codigo.rotulo().to_owned());
        }
        if matches!(
            a.gravidade,
            inspecao::Gravidade::Grave | inspecao::Gravidade::Bloqueante
        ) && a.correcao == inspecao::Correcao::Nenhuma
        {
            if a.codigo == inspecao::Codigo::B05a {
                tem_b05a = true;
            } else if let Some(parte) = a.parte
                && parte.no < cena_limpa.nos.len()
            {
                partes.insert(parte);
            }
        }
    }

    if total_triangulos_visiveis(cena_limpa) == 0 {
        codigos.insert("B16".to_owned());
    }
    if laudo
        .achados
        .iter()
        .any(|a| a.codigo == inspecao::Codigo::B01)
        && sobra_b01_na_cena(cena_limpa)
    {
        codigos.insert("B01".to_owned());
    }
    if tem_b05a {
        for (idx_no, no) in cena_limpa.nos.iter().enumerate() {
            if no.malha.is_some() {
                let det = determinante_3x3(&no.matriz_global);
                if det.is_finite() && det.abs() < 1e-12 {
                    partes.insert(ParteDaMalha {
                        no: idx_no,
                        corpo: None,
                    });
                }
            }
        }
    }

    (codigos.into_iter().collect(), partes.into_iter().collect())
}

/// Se alguma decisão do laudo precisa da cena corrigida. Só o B17 ("Remover pontos perdidos") lê
/// essa cena; as outras decisões (B06, B12) não. Fica verdadeiro mesmo depois de "Manter", porque a
/// pessoa pode mudar a resposta e a reimportação pergunta de novo.
fn precisa_da_cena_corrigida(laudo: Option<&inspecao::Laudo>) -> bool {
    extrair_decisoes(laudo)
        .iter()
        .any(|d| d.codigo == inspecao::Codigo::B17)
}

fn extrair_decisoes(laudo: Option<&inspecao::Laudo>) -> Vec<DecisaoObrigatoria> {
    let Some(laudo) = laudo else {
        return Vec::new();
    };
    laudo
        .achados
        .iter()
        .enumerate()
        .filter(|(_, a)| a.correcao == inspecao::Correcao::PedeConfirmacao)
        .map(|(indice_achado, a)| DecisaoObrigatoria {
            indice_achado,
            codigo: a.codigo,
            parte: a.parte,
            resposta: RespostaDeDecisao::Pendente,
        })
        .collect()
}

/// Executa o exame (70%–85%), correção + versão limpa GLB + releitura (85%–100%), com proteção
/// contra pânico no examinador (`B00`) e checagem de cancelamento em todas as fases.
pub(crate) fn examinar_e_limpar_com<F>(
    cena_lida: Cena,
    regras: &inspecao::RegrasDeInspecao,
    acomp: &Acompanhamento,
    examinador: F,
) -> Result<SaidaDoExame, ErroImportar>
where
    F: FnOnce(
        &Cena,
        &[importador::Ocorrencia],
        &inspecao::RegrasDeInspecao,
        &Acompanhamento,
    ) -> inspecao::Laudo,
{
    if acomp.cancelado() {
        return Err(ErroImportar::Arquivo(importador::ErroImportacao::Cancelado));
    }

    // Fase 2: exame (70% a 85%).
    acomp.trecho(0.70, 0.85);
    acomp.etapa("Examinando o bloco", 0);
    let resultado_exame = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        examinador(&cena_lida, &cena_lida.ocorrencias, regras, acomp)
    }));
    if acomp.cancelado() {
        return Err(ErroImportar::Arquivo(importador::ErroImportacao::Cancelado));
    }
    let (laudo, falha_exame) = match resultado_exame {
        Ok(l) => (Some(l), false),
        Err(_) => (None, true),
    };

    // Fase 3: correção, escrita da versão limpa e releitura (85% a 100%).
    acomp.trecho(0.85, 1.0);
    acomp.etapa("Corrigindo e gerando versão limpa", 3);
    acomp.avancar(0);

    let (cena_corrigida, correcoes, mapa_nos) = match &laudo {
        Some(l) => inspecao::corrigir_com_mapa_de_nos(cena_lida, l, regras),
        None => {
            let mapa_nos: Vec<Option<usize>> = (0..cena_lida.nos.len()).map(Some).collect();
            (cena_lida, Vec::new(), mapa_nos)
        }
    };
    if acomp.cancelado() {
        return Err(ErroImportar::Arquivo(importador::ErroImportacao::Cancelado));
    }
    acomp.avancar(1);

    let bytes_limpos = importador::escrita_glb::escrever_glb(&cena_corrigida)
        .map_err(|e| ErroImportar::EscritaVersaoLimpa(e.to_string()))?;
    conferir_tamanho_da_versao_limpa(
        bytes_limpos.len() as u64,
        arquivo::Limites::default().max_entrada,
    )?;
    // Só o B17 lê a cena corrigida. Ela fica guardada só quando alguma decisão precisa dela; senão
    // sai da memória antes da releitura do `.glb`, para não haver duas cenas grandes ao mesmo tempo.
    let cena_corrigida = if precisa_da_cena_corrigida(laudo.as_ref()) {
        Some(Arc::new(cena_corrigida))
    } else {
        drop(cena_corrigida);
        None
    };
    if acomp.cancelado() {
        return Err(ErroImportar::Arquivo(importador::ErroImportacao::Cancelado));
    }
    acomp.avancar(2);

    let cena_limpa = reler_versao_limpa(&bytes_limpos, acomp).map_err(|e| match e {
        importador::ErroImportacao::Cancelado => ErroImportar::Arquivo(e),
        outro => ErroImportar::EscritaVersaoLimpa(outro.to_string()),
    })?;
    if acomp.cancelado() {
        return Err(ErroImportar::Arquivo(importador::ErroImportacao::Cancelado));
    }
    acomp.avancar(3);

    let (quarentena_codigos, partes_em_quarentena) =
        calcular_quarentena(laudo.as_ref(), &correcoes, falha_exame, &cena_limpa);

    Ok(SaidaDoExame {
        cena_limpa: Arc::new(cena_limpa),
        cena_corrigida,
        bytes_limpos: bytes_limpos.into(),
        laudo,
        correcoes,
        falha_exame,
        quarentena_codigos,
        partes_em_quarentena,
        mapa_nos,
    })
}

pub(crate) fn examinar_e_limpar(
    cena_lida: Cena,
    regras: &inspecao::RegrasDeInspecao,
    acomp: &Acompanhamento,
) -> Result<SaidaDoExame, ErroImportar> {
    examinar_e_limpar_com(cena_lida, regras, acomp, inspecao::inspecionar_acompanhado)
}

/// A prévia 3D do modelo inteiro: uma cena com um objeto por parte, na ordem de
/// [`PreviaDoModelo::partes`] (o id do objeto é a posição mais um).
#[derive(Clone, Debug)]
pub struct PreviaDoModelo {
    pub cena: CenaVista,
    pub partes: Vec<ParteDaMalha>,
}

impl PreviaDoModelo {
    /// A parte do modelo por trás de um id da imagem de id (0 = fundo).
    pub fn parte_do_id(&self, id: u32) -> Option<ParteDaMalha> {
        id.checked_sub(1)
            .and_then(|i| self.partes.get(i as usize))
            .copied()
    }

    /// Os ids da cena de uma linha da árvore: o do corpo, ou todos os do nó se a linha é do
    /// nó (`corpo: None`).
    pub fn ids_da_parte(&self, parte: ParteDaMalha) -> Vec<u32> {
        self.partes
            .iter()
            .enumerate()
            .filter(|(_, p)| p.no == parte.no && (parte.corpo.is_none() || p.corpo == parte.corpo))
            .map(|(i, _)| i as u32 + 1)
            .collect()
    }
}

/// A frase do aviso de medição incompleta: a medição de chapas parou no orçamento de triângulos,
/// e as peças que ficaram de fora não viram chapa sugerida.
fn aviso_de_medicao_incompleta(incompleta: importador::cena::MedicaoIncompleta) -> String {
    let limite = separar_milhares(incompleta.limite);
    if incompleta.nos_sem_medir == 1 {
        format!(
            "Modelo grande: 1 peça não foi analisada para virar chapa (limite de {limite} triângulos)."
        )
    } else {
        format!(
            "Modelo grande: {} peças não foram analisadas para virar chapa (limite de {limite} triângulos).",
            separar_milhares(incompleta.nos_sem_medir)
        )
    }
}

/// Um número com ponto a cada três dígitos (`20.000.000`).
fn separar_milhares(n: usize) -> String {
    let digitos = n.to_string();
    let mut texto = String::with_capacity(digitos.len() + digitos.len() / 3);
    for (i, c) in digitos.chars().enumerate() {
        if i > 0 && (digitos.len() - i).is_multiple_of(3) {
            texto.push('.');
        }
        texto.push(c);
    }
    texto
}

/// Um modelo lido, examinado, corrigido e medido, à espera da confirmação da pessoa.
/// Não mexe no projeto até [`crate::Sessao::confirmar_importacao`].
#[derive(Clone, Debug)]
pub struct Importacao {
    /// Arquivo recebido, como a pessoa trouxe (usado para reler ao trocar a unidade). O projeto
    /// guarda só a impressão digital dele (`arquivo_original`, ver `registro_do_arquivo`).
    original: OriginalRecebido,
    /// Versão limpa `.glb` produzida pelo escritor Q3.
    arquivos_limpos: ArquivosDoRecurso,
    /// Para cada nó da cena lida (índices dos laudos e das decisões), o índice dele em
    /// `cena_corrigida`, ou `None` se o B13/B15 tirou o nó.
    mapa_nos_corrigidos: Vec<Option<usize>>,
    nome: String,
    formato: Formato,
    /// Cena relida a partir da versão limpa `.glb` (base para árvore, sugestões e prévia).
    cena: Arc<Cena>,
    /// Cena após correções automáticas (antes da escrita GLB), usada para aplicar B17 sem reler.
    /// `None` quando o laudo não tem B17 (só o B17 lê esta cena), ou quando não há laudo.
    cena_corrigida: Option<Arc<Cena>>,
    /// Se o arquivo original informava a unidade (preservado após a releitura do GLB limpo).
    unidade_informada_original: bool,
    /// Unidade em mm/unidade do arquivo original (preservada após a releitura do GLB limpo).
    mm_por_unidade_original: f64,
    /// Fator de escala extra aplicado por decisão B06 em formatos com unidade fixa.
    escala_extra_b06: f64,
    /// Laudo do exame (`None` somente se o exame falhou internamente).
    laudo: Option<inspecao::Laudo>,
    /// Correções automáticas aplicadas nesta importação.
    correcoes: Vec<inspecao::CorrecaoFeita>,
    /// `true` quando o exame falhou/panicou: bloco entra em quarentena (`B00`) sem laudo.
    falha_exame: bool,
    /// Códigos de quarentena do bloco inteiro (ordenados e sem repetição).
    quarentena_codigos: Vec<String>,
    /// Partes com achado Grave/Bloqueante sem correção (índices válidos na `cena` limpa).
    partes_em_quarentena: Vec<ParteDaMalha>,
    /// Decisões obrigatórias (`B06`, `B17`, `B12`) que precisam ser respondidas antes de confirmar.
    decisoes: Vec<DecisaoObrigatoria>,
    /// `true` quando a versão limpa e o laudo foram reaproveitados de importação anterior (mesmo SHA-256).
    reaproveitado: bool,
    limites: LimitesDeEspessura,
    /// A caixa do modelo no mundo, calculada uma vez por leitura (em `nova` e a cada troca de
    /// unidade): refazê-la custa uma malha inteira (soldagem e arestas), e a tela a consulta a
    /// cada evento.
    caixa: Caixa3,
    sugestoes: Vec<Sugestao>,
    escolhas: BTreeMap<IdentidadeDaParte, Escolha>,
    /// Avisos da última troca de unidade sobre escolhas que não puderam ser mantidas.
    avisos_das_escolhas: Vec<String>,
    /// A impressão canônica de geometria da cena, calculada no máximo uma vez por cena (ver
    /// [`Importacao::impressao_de_geometria`]). Trocar a cena (decisão, unidade) a descarta.
    impressao_da_cena: std::sync::OnceLock<String>,
    /// O índice de blocos do arquivo do arquiteto (ver [`Importacao::indice_do_arquiteto`]). Trocar a cena ou as
    /// correções o descarta, junto com a impressão.
    indice_do_arquiteto: std::sync::OnceLock<Result<Arc<IndicePronto>, String>>,
    /// Crédito do objeto do acervo (CC-BY 4.0), copiado para o objeto na inserção. `None` para qualquer
    /// outra importação.
    credito: Option<modelo::CreditoDoObjeto>,
}

impl Importacao {
    #[cfg(test)]
    pub(crate) fn nova(
        arquivos: ArquivosDoRecurso,
        nome: String,
        formato: Formato,
        cena: Cena,
        limites: LimitesDeEspessura,
    ) -> Self {
        let original = OriginalRecebido {
            nome_arquivo: arquivos.nome_arquivo.clone(),
            tamanho: arquivos.principal.len() as u64,
            sha256: crate::recurso_arquivo::hash_sha256(&arquivos.principal),
            fonte: crate::original_recebido::FonteDoOriginal::Memoria(Arc::clone(
                &arquivos.principal,
            )),
            externos: Arc::new(arquivos.externos.clone()),
        };
        let unidade_informada_original = cena.unidade_informada;
        let mm_por_unidade_original = cena.mm_por_unidade;
        let arquivos_limpos = arquivos.clone();
        let cena = Arc::new(cena);
        let cena_corrigida = Some(Arc::clone(&cena));
        let mapa_nos_corrigidos = (0..cena.nos.len()).map(Some).collect();
        let sugestoes = criar_sugestoes(&cena, limites);
        let caixa = caixa_da_decoracao(&cena);
        Importacao {
            original,
            arquivos_limpos,
            mapa_nos_corrigidos,
            nome,
            formato,
            cena,
            cena_corrigida,
            unidade_informada_original,
            mm_por_unidade_original,
            escala_extra_b06: 1.0,
            laudo: None,
            correcoes: Vec::new(),
            falha_exame: false,
            quarentena_codigos: Vec::new(),
            partes_em_quarentena: Vec::new(),
            decisoes: Vec::new(),
            reaproveitado: false,
            limites,
            caixa,
            sugestoes,
            escolhas: BTreeMap::new(),
            avisos_das_escolhas: Vec::new(),
            impressao_da_cena: std::sync::OnceLock::new(),
            indice_do_arquiteto: std::sync::OnceLock::new(),
            credito: None,
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub(crate) fn nova_examinada(
        original: OriginalRecebido,
        nome: String,
        formato: Formato,
        unidade_informada_original: bool,
        mm_por_unidade_original: f64,
        saida: SaidaDoExame,
        limites: LimitesDeEspessura,
        reaproveitado: bool,
    ) -> Self {
        let arquivos_limpos = ArquivosDoRecurso {
            nome_arquivo: original.nome_arquivo.clone(),
            extensao_do_formato: "glb".to_owned(),
            principal: saida.bytes_limpos,
            externos: BTreeMap::new(),
        };
        let decisoes = extrair_decisoes(saida.laudo.as_ref());
        let sugestoes = criar_sugestoes(&saida.cena_limpa, limites);
        let caixa = caixa_da_decoracao(&saida.cena_limpa);
        Importacao {
            original,
            arquivos_limpos,
            mapa_nos_corrigidos: saida.mapa_nos,
            nome,
            formato,
            cena: saida.cena_limpa,
            cena_corrigida: saida.cena_corrigida,
            unidade_informada_original,
            mm_por_unidade_original,
            escala_extra_b06: 1.0,
            laudo: saida.laudo,
            correcoes: saida.correcoes,
            falha_exame: saida.falha_exame,
            quarentena_codigos: saida.quarentena_codigos,
            partes_em_quarentena: saida.partes_em_quarentena,
            decisoes,
            reaproveitado,
            limites,
            caixa,
            sugestoes,
            escolhas: BTreeMap::new(),
            avisos_das_escolhas: Vec::new(),
            impressao_da_cena: std::sync::OnceLock::new(),
            indice_do_arquiteto: std::sync::OnceLock::new(),
            credito: None,
        }
    }

    // ------------------------------------------------------------ leitura

    /// Nome do arquivo, sem pasta (`armario.obj`).
    pub fn nome_do_arquivo(&self) -> &str {
        &self.original.nome_arquivo
    }

    /// Nome do modelo: o do arquivo sem a extensão (o do móvel e o da decoração).
    pub fn nome(&self) -> &str {
        &self.nome
    }

    /// Troca o nome do modelo: o objeto do acervo leva o nome do item (em português), não o do
    /// arquivo `.glb` (que traz o id do acervo).
    pub(crate) fn definir_nome(&mut self, nome: String) {
        self.nome = nome;
    }

    /// Põe o crédito do objeto do acervo (ou tira, com `None`). Só a inserção do acervo chama isto.
    pub(crate) fn definir_credito(&mut self, credito: Option<modelo::CreditoDoObjeto>) {
        self.credito = credito;
    }

    /// Crédito que o objeto leva, se veio de um item CC-BY do acervo.
    pub(crate) fn credito(&self) -> Option<&modelo::CreditoDoObjeto> {
        self.credito.as_ref()
    }

    pub fn formato(&self) -> Formato {
        self.formato
    }

    /// Nome do formato para a tela ("glTF binário (.glb)").
    pub fn nome_do_formato(&self) -> &'static str {
        match self.formato {
            Formato::Glb => "glTF binário (.glb)",
            Formato::Gltf => "glTF (.gltf)",
            Formato::Obj => "Wavefront OBJ (.obj)",
            Formato::Collada => "Collada (.dae)",
            Formato::TresDs => "3D Studio (.3ds)",
            Formato::Fbx => "Autodesk FBX (.fbx)",
            Formato::Skp => "SketchUp (.skp)",
            _ => "modelo 3D",
        }
    }

    /// A cena lida (para a prévia e para o que a tela quiser conferir).
    pub fn cena(&self) -> &Cena {
        &self.cena
    }

    /// A mesma cena de [`Importacao::cena`], compartilhada (sem copiar), para a sessão guardá-la.
    pub fn cena_compartilhada(&self) -> &Arc<Cena> {
        &self.cena
    }

    /// A cena corrigida, compartilhada (sem copiar). `None` quando o laudo não tem B17, porque
    /// nenhuma decisão lê essa cena (ver [`precisa_da_cena_corrigida`]).
    pub(crate) fn cena_corrigida_compartilhada(&self) -> Option<&Arc<Cena>> {
        self.cena_corrigida.as_ref()
    }

    /// A impressão canônica de geometria da cena (`inspecao::impressao_de_geometria`), guardada:
    /// a confirmação a usa para achar um recurso igual no projeto, sem refazer o SHA-256 da cena.
    /// Quem prepara a importação em segundo plano a calcula ali (ver
    /// [`Importacao::aquecer_impressao_de_geometria`]), e a tela não paga.
    pub fn impressao_de_geometria(&self) -> &str {
        self.impressao_da_cena
            .get_or_init(|| inspecao::impressao_de_geometria(&self.cena))
    }

    /// Calcula já a impressão de geometria (ver [`Importacao::impressao_de_geometria`]). Para a
    /// thread que prepara a importação, antes de entregá-la à tela.
    pub fn aquecer_impressao_de_geometria(&self) {
        let _ = self.impressao_de_geometria();
    }

    /// O índice de blocos do arquivo (o que a remessa do arquiteto grava), calculado na primeira vez e guardado até
    /// a cena ou as correções mudarem. `Err` com a mensagem do erro (ver `indice_pronto`).
    pub fn indice_do_arquiteto(&self) -> Result<Arc<IndicePronto>, String> {
        self.indice_do_arquiteto
            .get_or_init(|| indice_pronto(&self.cena, &self.correcoes).map(Arc::new))
            .clone()
    }

    /// Calcula já o índice de blocos (ver [`Importacao::indice_do_arquiteto`]). Para a thread que prepara a importação.
    pub fn aquecer_indice_do_arquiteto(&self) {
        let _ = self.indice_do_arquiteto();
    }

    /// Se o índice de blocos já foi calculado (ver [`Importacao::aquecer_indice_do_arquiteto`]).
    pub fn indice_do_arquiteto_calculado(&self) -> bool {
        self.indice_do_arquiteto.get().is_some()
    }

    /// Se a impressão de geometria já foi calculada (a thread que prepara a importação a calcula antes de entregá-la).
    pub fn impressao_calculada(&self) -> bool {
        self.impressao_da_cena.get().is_some()
    }

    /// Os externos do arquivo recebido, compartilhados (para o cache de reimportação).
    pub(crate) fn externos_compartilhados(&self) -> &Arc<BTreeMap<String, Vec<u8>>> {
        &self.original.externos
    }

    /// Versão limpa `.glb` pronta para ser gravada no projeto.
    pub(crate) fn arquivos_limpos(&self) -> &ArquivosDoRecurso {
        &self.arquivos_limpos
    }

    /// SHA-256 do arquivo original (chave do cache de reimportação).
    pub fn hash_original(&self) -> &str {
        &self.original.sha256
    }

    /// Por onde se relê o arquivo principal (memória ou disco). Só para os testes do disco.
    #[cfg(test)]
    pub(crate) fn fonte_do_original(&self) -> &crate::original_recebido::FonteDoOriginal {
        &self.original.fonte
    }

    /// A impressão digital do arquivo que a pessoa trouxe (nome, tamanho e SHA-256), que o bloco
    /// guarda em `arquivo_original`. Usa o `hash_original` já calculado.
    pub fn registro_do_arquivo(&self) -> modelo::ArquivoRecebido {
        modelo::ArquivoRecebido::novo(
            &self.original.nome_arquivo,
            self.original.tamanho,
            self.original.sha256.clone(),
        )
    }

    /// Laudo do exame deste bloco (`None` apenas se o exame falhou internamente).
    pub fn laudo(&self) -> Option<&inspecao::Laudo> {
        self.laudo.as_ref()
    }

    /// Correções automáticas aplicadas antes da gravação da versão limpa.
    pub fn correcoes(&self) -> &[inspecao::CorrecaoFeita] {
        &self.correcoes
    }

    /// `true` quando o exame automático falhou/panicou: bloco entra isolado (`B00`) sem laudo.
    pub fn falha_exame(&self) -> bool {
        self.falha_exame
    }

    /// `true` quando alguma correção automática aplicada muda o aspecto visual do bloco. Nesse caso
    /// o bloco não se deduplica por geometria e ganha o crédito de malha corrigida.
    pub fn correcao_mudou_o_visual(&self) -> bool {
        self.correcoes.iter().any(|c| c.muda_o_visual)
    }

    /// Códigos que colocam o bloco inteiro em quarentena ao confirmar (`B00`, `B16`, `B01`...).
    pub fn quarentena_codigos(&self) -> &[String] {
        &self.quarentena_codigos
    }

    /// Partes específicas com achado Grave/Bloqueante sem correção (ex.: `B05a`).
    pub fn partes_em_quarentena(&self) -> &[ParteDaMalha] {
        &self.partes_em_quarentena
    }

    /// Decisões obrigatórias (`B06`, `B17`, `B12`) associadas aos achados do laudo.
    pub fn decisoes(&self) -> &[DecisaoObrigatoria] {
        &self.decisoes
    }

    /// Quantas decisões obrigatórias ainda não foram respondidas pela pessoa.
    pub fn decisoes_pendentes(&self) -> usize {
        self.decisoes
            .iter()
            .filter(|d| d.resposta == RespostaDeDecisao::Pendente)
            .count()
    }

    /// A importação só pode ser confirmada quando todas as decisões obrigatórias foram respondidas.
    pub fn pode_confirmar(&self) -> bool {
        self.decisoes_pendentes() == 0
    }

    /// `true` quando a versão limpa e o laudo foram reaproveitados de importação anterior (mesmo SHA-256).
    pub fn reaproveitado(&self) -> bool {
        self.reaproveitado
    }

    /// Estado resumido para a faixa "Saúde do bloco" no topo da tela de importação.
    pub fn estado_de_saude(&self) -> EstadoDeSaude {
        if self.falha_exame
            || !self.quarentena_codigos.is_empty()
            || !self.partes_em_quarentena.is_empty()
        {
            return EstadoDeSaude::VaiEntrarIsolado;
        }
        let pendentes = self.decisoes_pendentes();
        if pendentes > 0 {
            return EstadoDeSaude::PrecisaDecisao {
                quantidade: pendentes,
            };
        }
        let corrigidos = self.correcoes.len();
        if corrigidos > 0 {
            return EstadoDeSaude::Corrigido {
                quantidade: corrigidos,
            };
        }
        EstadoDeSaude::Saudavel
    }

    /// Frase-resumo exibida na faixa "Saúde do bloco".
    pub fn frase_de_saude(&self) -> String {
        match self.estado_de_saude() {
            EstadoDeSaude::Saudavel => "Bloco saudável".to_owned(),
            EstadoDeSaude::Corrigido { quantidade: 1 } => "1 problema corrigido".to_owned(),
            EstadoDeSaude::Corrigido { quantidade } => {
                format!("{quantidade} problemas corrigidos")
            }
            EstadoDeSaude::PrecisaDecisao { quantidade } => frase_de_decisoes(quantidade),
            // O isolamento não dispensa as decisões: sem dizer isso, "Importar" fica desligado
            // e a faixa não mostra o motivo.
            EstadoDeSaude::VaiEntrarIsolado => match self.decisoes_pendentes() {
                0 => "Este bloco vai entrar isolado".to_owned(),
                n => format!("Este bloco vai entrar isolado · {}", frase_de_decisoes(n)),
            },
        }
    }

    /// Responde a uma decisão obrigatória (`indice_decisao` em [`Importacao::decisoes`]).
    ///
    /// - `B06` com `aplicar = true`: aplica o fator sugerido (relendo com a nova unidade quando
    ///   o formato permite, ou ajustando a escala) e refaz exame + correção + versão limpa.
    /// - `B17` com `aplicar = true`: remove os pontos perdidos da cena corrigida, reescreve e
    ///   relê a versão limpa.
    /// - `B12` com `aplicar = true`: reservado para Q8c (não libera; use `aplicar = false` para
    ///   "Manter assim").
    /// - `aplicar = false`: marca a decisão como "Manter" sem alterar a geometria.
    pub fn responder_decisao(
        &mut self,
        indice_decisao: usize,
        aplicar: bool,
    ) -> Result<(), ErroImportar> {
        let Some(decisao) = self.decisoes.get(indice_decisao).cloned() else {
            return Ok(());
        };
        if !aplicar {
            self.decisoes[indice_decisao].resposta = RespostaDeDecisao::Manter;
            return Ok(());
        }
        match decisao.codigo {
            inspecao::Codigo::B06 => {
                let fator = self
                    .laudo
                    .as_ref()
                    .and_then(|l| l.achados.get(decisao.indice_achado))
                    .and_then(|a| a.dados_extras.as_ref())
                    .and_then(|d| d.get("fator_sugerido"))
                    .and_then(serde_json::Value::as_f64)
                    .filter(|f| f.is_finite() && *f > 0.0);
                let Some(fator) = fator else {
                    self.decisoes[indice_decisao].resposta = RespostaDeDecisao::Manter;
                    return Ok(());
                };
                if self.pode_trocar_unidade() {
                    let nova_unidade = self.mm_por_unidade_original * fator;
                    self.definir_unidade(nova_unidade)?;
                } else {
                    self.aplicar_escala_b06(fator)?;
                }
                Ok(())
            }
            inspecao::Codigo::B17 => {
                // O B07 já recentrou a cena: a caixa tem de ser a da cena atual (o laudo guarda a
                // caixa de antes da correção). Sem caixa ou sem ponto removido, nada muda e a
                // decisão não vira "Aplicar": a pessoa é avisada.
                // Sem cena corrigida guardada (o laudo não tinha B17 na importação), não há o que
                // remover: a decisão não vira "Aplicar".
                let Some(cena_corrigida) = self.cena_corrigida.as_ref() else {
                    return Err(ErroImportar::PontosPerdidosNaoRemovidos);
                };
                let Some(caixa) = inspecao::caixa_p99_da_cena(cena_corrigida) else {
                    return Err(ErroImportar::PontosPerdidosNaoRemovidos);
                };
                // A decisão aponta para o nó da cena lida; a cena corrigida pode ter perdido nós
                // (B13/B15) e reindexado os restantes. O nó é achado pelo mapa da correção.
                let parte_alvo = match decisao.parte {
                    None => None,
                    Some(p) => match self.mapa_nos_corrigidos.get(p.no).copied().flatten() {
                        Some(no) => Some(ParteDaMalha { no, corpo: p.corpo }),
                        None => return Err(ErroImportar::PontosPerdidosNaoRemovidos),
                    },
                };
                let (cena_sem_perdidos, removidos) =
                    remover_pontos_perdidos(cena_corrigida, caixa, parte_alvo)?;
                // Reexame da cena que sobrou: laudo, quarentena e versão limpa são refeitos. A
                // remoção é uma mudança visual (o bloco segue com o registro do arquivo recebido).
                let regras = inspecao::RegrasDeInspecao::padrao();
                let mut saida =
                    examinar_e_limpar(cena_sem_perdidos, &regras, &Acompanhamento::default())?;
                let mut correcoes = std::mem::take(&mut self.correcoes);
                correcoes.push(inspecao::CorrecaoFeita {
                    codigo: inspecao::Codigo::B17,
                    parte: decisao.parte,
                    quantidade: removidos,
                    muda_o_visual: true,
                    dados_extras: None,
                });
                correcoes.append(&mut saida.correcoes);
                saida.correcoes = correcoes;
                // `atualizar_com_saida` refaz as decisões a partir do laudo novo.
                self.atualizar_com_saida(saida);
                Ok(())
            }
            inspecao::Codigo::B12 => {
                // "Ver versão mais leve" não muda a geração: a tela abre a prévia de simplificação
                // (sem gravar nada) e a decisão segue pendente até "Manter assim".
                Ok(())
            }
            _ => {
                self.decisoes[indice_decisao].resposta = RespostaDeDecisao::Aplicar;
                Ok(())
            }
        }
    }

    /// Aplica um fator de escala sugerido pelo `B06` em formatos com unidade fixa (ex.: GLB/SKP),
    /// refazendo exame, correção e versão limpa.
    fn aplicar_escala_b06(&mut self, fator: f64) -> Result<(), ErroImportar> {
        let bytes = self.original.reler()?;
        let novo_fator = self.escala_extra_b06 * fator;
        let mut fonte = RecursosEmMemoria::novo();
        for (nome, conteudo) in self.original.externos.iter() {
            fonte = fonte.com(nome, conteudo.clone());
        }
        let opcoes = opcoes_de_leitura(self.formato, None);
        let mut cena_lida = crate::leitura_de_modelo::ler_com_prazo_compartilhado(
            self.formato,
            bytes,
            &fonte,
            &opcoes,
            &Acompanhamento::default(),
            std::time::Duration::MAX,
        )
        .map_err(ErroImportar::Arquivo)?;
        cena_lida.mm_por_unidade *= novo_fator;
        let regras = inspecao::RegrasDeInspecao::padrao();
        let saida = examinar_e_limpar(cena_lida, &regras, &Acompanhamento::default())?;
        self.escala_extra_b06 = novo_fator;
        self.atualizar_com_saida(saida);
        Ok(())
    }

    fn atualizar_com_saida(&mut self, saida: SaidaDoExame) {
        self.arquivos_limpos.principal = saida.bytes_limpos;
        self.cena_corrigida = saida.cena_corrigida;
        self.mapa_nos_corrigidos = saida.mapa_nos;
        self.laudo = saida.laudo;
        self.correcoes = saida.correcoes;
        self.falha_exame = saida.falha_exame;
        self.quarentena_codigos = saida.quarentena_codigos;
        self.partes_em_quarentena = saida.partes_em_quarentena;
        self.decisoes = extrair_decisoes(self.laudo.as_ref());
        self.reaproveitado = false;
        let antiga = std::mem::replace(&mut self.cena, saida.cena_limpa);
        self.impressao_da_cena = std::sync::OnceLock::new();
        self.indice_do_arquiteto = std::sync::OnceLock::new();
        self.avisos_das_escolhas = self.migrar_escolhas(&antiga);
        self.caixa = caixa_da_decoracao(&self.cena);
        self.sugestoes = criar_sugestoes(&self.cena, self.limites);
        self.reaplicar_escolhas();
    }

    pub(crate) fn mapa_nos_corrigidos(&self) -> &[Option<usize>] {
        &self.mapa_nos_corrigidos
    }

    pub(crate) fn unidade_informada_original(&self) -> bool {
        self.unidade_informada_original
    }

    pub(crate) fn mm_por_unidade_original(&self) -> f64 {
        self.mm_por_unidade_original
    }

    /// Os avisos do importador, em português (para a faixa recolhível).
    pub fn avisos(&self) -> Vec<String> {
        let mut avisos = Vec::with_capacity(self.cena.avisos.len() + 2);
        if self.falha_exame {
            avisos.push(AVISO_FALHA_EXAME.to_owned());
        }
        if let Some(incompleta) = self.cena.medicao_incompleta {
            avisos.push(aviso_de_medicao_incompleta(incompleta));
        }
        avisos.extend(self.cena.avisos.iter().cloned());
        avisos
    }

    /// Avisos da última troca de unidade: escolhas da pessoa (marcar, girar o veio) que não se
    /// puderam manter porque um corpo novo juntou peças com escolhas diferentes (o corpo
    /// voltou ao padrão).
    pub fn avisos_das_escolhas(&self) -> &[String] {
        &self.avisos_das_escolhas
    }

    /// A identidade estável da parte (ver [`IdentidadeDaParte`]), para achá-la de novo depois
    /// de trocar a unidade.
    pub fn identidade_da_parte(&self, parte: ParteDaMalha) -> Option<IdentidadeDaParte> {
        identidade_do_alvo(&self.cena, parte)
    }

    /// A parte que hoje tem a identidade dada: o corpo que contém o triângulo, ou o nó quando
    /// ele já não se divide em corpos. `None` se o nó ou o triângulo não existem mais.
    pub fn parte_da_identidade(&self, id: IdentidadeDaParte) -> Option<ParteDaMalha> {
        let no = self.cena.nos.get(id.no)?;
        let malha = no.malha.and_then(|m| self.cena.malhas.get(m))?;
        if no.corpos.len() >= 2 {
            let c = no
                .corpos
                .iter()
                .position(|c| c.triangulos.binary_search(&id.menor_triangulo).is_ok())?;
            Some(ParteDaMalha {
                no: id.no,
                corpo: Some(c),
            })
        } else {
            (id.menor_triangulo < malha.triangulos.len()).then_some(ParteDaMalha {
                no: id.no,
                corpo: None,
            })
        }
    }

    /// Limites de espessura da empresa usados nas sugestões.
    pub fn limites(&self) -> LimitesDeEspessura {
        self.limites
    }

    /// As sugestões de chapa, na ordem dos nós do modelo.
    pub fn sugestoes(&self) -> &[Sugestao] {
        &self.sugestoes
    }

    /// A sugestão de uma parte do modelo.
    pub fn sugestao_de(&self, alvo: ParteDaMalha) -> Option<&Sugestao> {
        self.sugestoes.iter().find(|s| s.alvo == alvo)
    }

    /// Quantas sugestões estão marcadas.
    pub fn marcadas(&self) -> usize {
        self.sugestoes.iter().filter(|s| s.marcada).count()
    }

    /// A árvore de nós do modelo, em pré-ordem, com uma linha a mais por corpo solto de cada
    /// nó que tem dois ou mais.
    pub fn linhas(&self) -> Vec<LinhaDaArvore> {
        let mut profundidades = vec![0usize; self.cena.nos.len()];
        let mut linhas = Vec::new();
        // Parte → índice da sugestão, de uma vez (procurar linha a linha seria quadrático).
        let indices: BTreeMap<ParteDaMalha, usize> = self
            .sugestoes
            .iter()
            .enumerate()
            .map(|(k, s)| (s.alvo, k))
            .collect();
        for (i, no) in self.cena.nos.iter().enumerate() {
            // Os nós vêm em pré-ordem: o pai já tem a profundidade.
            let profundidade = no.pai.map_or(0, |p| profundidades[p] + 1);
            profundidades[i] = profundidade;
            let malha = no.malha.and_then(|m| self.cena.malhas.get(m));
            let com_corpos = no.corpos.len() >= 2;
            let parte = ParteDaMalha { no: i, corpo: None };
            linhas.push(LinhaDaArvore {
                parte,
                nome: nome_do_no(&self.cena, i).unwrap_or_else(|| format!("Nó {}", i + 1)),
                profundidade,
                filhos: no.filhos.clone(),
                tem_malha: malha.is_some(),
                triangulos: malha.map_or(0, |m| m.triangulos.len()),
                sugestao: indices.get(&parte).copied(),
            });
            if com_corpos {
                for (c, corpo) in no.corpos.iter().enumerate() {
                    let parte = ParteDaMalha {
                        no: i,
                        corpo: Some(c),
                    };
                    linhas.push(LinhaDaArvore {
                        parte,
                        nome: format!("Corpo {}", c + 1),
                        profundidade: profundidade + 1,
                        filhos: Vec::new(),
                        tem_malha: true,
                        triangulos: corpo.triangulos.len(),
                        sugestao: indices.get(&parte).copied(),
                    });
                }
            }
        }
        linhas
    }

    // ------------------------------------------------------------ unidade e tamanho

    /// Se o arquivo diz a unidade (glTF e Collada); senão vale a que a pessoa escolher.
    pub fn unidade_informada(&self) -> bool {
        self.unidade_informada_original
    }

    /// Se a pessoa pode trocar a unidade: só em OBJ, 3DS e FBX, que podem não dizer a unidade
    /// e em que trocá-la relê o arquivo. No glTF a unidade vem do arquivo; no Collada, do
    /// arquivo ou, sem `<unit>`, 1 metro pela especificação
    /// ([`Importacao::unidade_e_padrao_do_formato`]): trocar não teria efeito nenhum, então a
    /// tela só mostra.
    pub fn pode_trocar_unidade(&self) -> bool {
        matches!(self.formato, Formato::Obj | Formato::TresDs | Formato::Fbx)
            && !self.unidade_informada_original
    }

    /// A unidade não veio do arquivo, mas é a que o **formato** manda (o Collada sem `<unit>`
    /// vale 1 metro): a tela mostra "1 m, padrão do formato" só para conferir.
    pub fn unidade_e_padrao_do_formato(&self) -> bool {
        !self.unidade_informada_original && !self.pode_trocar_unidade()
    }

    /// Quantos milímetros vale uma unidade do arquivo original, como a cena foi lida.
    pub fn mm_por_unidade(&self) -> f64 {
        self.mm_por_unidade_original
    }

    /// A unidade para gravar no `ObjetoMalha`: como a versão limpa gravada é sempre `.glb`
    /// (metros já declarados pelo glTF 2.0), o recurso limpo dispensa sobrescrita de unidade
    /// (`None`). Em testes legados que constroem `Importacao::nova` sem versão limpa GLB,
    /// devolve a unidade escolhida.
    pub fn unidade_escolhida(&self) -> Option<f64> {
        let explicita = matches!(self.formato, Formato::Fbx)
            || self.mm_por_unidade_original != MM_POR_UNIDADE_PADRAO;
        (!self.unidade_informada_original && explicita).then_some(self.mm_por_unidade_original)
    }

    /// Nome curto da unidade lida ("mm", "cm", "m", "pol"), se for uma das oferecidas.
    pub fn nome_da_unidade(&self) -> Option<&'static str> {
        UNIDADES
            .iter()
            .find(|(_, mm)| (mm - self.mm_por_unidade_original).abs() < 1e-9)
            .map(|(nome, _)| *nome)
    }

    /// Troca a unidade e **relê** o arquivo (OBJ, 3DS e FBX), refazendo o exame, as correções e
    /// a versão limpa. As escolhas da pessoa (marcar, girar o veio) acompanham o **corpo**
    /// (pela [`IdentidadeDaParte`]), e não o índice dele, que muda com a unidade.
    pub fn definir_unidade(&mut self, mm_por_unidade: f64) -> Result<(), ErroImportar> {
        if !(mm_por_unidade.is_finite() && mm_por_unidade > 0.0) {
            return Err(ErroImportar::UnidadeInvalida);
        }
        if !self.pode_trocar_unidade() {
            return Err(ErroImportar::UnidadeInformadaNoArquivo);
        }
        if (mm_por_unidade - self.mm_por_unidade_original).abs() < f64::EPSILON {
            return Ok(());
        }
        let bytes = self.original.reler()?;
        let mut fonte = RecursosEmMemoria::novo();
        for (nome, conteudo) in self.original.externos.iter() {
            fonte = fonte.com(nome, conteudo.clone());
        }
        let opcoes = opcoes_de_leitura(self.formato, Some(mm_por_unidade));
        let cena_lida = crate::leitura_de_modelo::ler_compartilhado(
            self.formato,
            bytes,
            &fonte,
            &opcoes,
            &Acompanhamento::default(),
        )
        .map_err(ErroImportar::Arquivo)?;
        self.mm_por_unidade_original = cena_lida.mm_por_unidade;
        self.escala_extra_b06 = 1.0;
        if self.arquivos_limpos.extensao_do_formato == "glb" {
            let regras = inspecao::RegrasDeInspecao::padrao();
            let saida = examinar_e_limpar(cena_lida, &regras, &Acompanhamento::default())?;
            self.atualizar_com_saida(saida);
        } else {
            let antiga = std::mem::replace(&mut self.cena, Arc::new(cena_lida));
            self.impressao_da_cena = std::sync::OnceLock::new();
            self.indice_do_arquiteto = std::sync::OnceLock::new();
            self.avisos_das_escolhas = self.migrar_escolhas(&antiga);
            self.caixa = caixa_da_decoracao(&self.cena);
            self.sugestoes = criar_sugestoes(&self.cena, self.limites);
            self.reaplicar_escolhas();
        }
        Ok(())
    }

    /// Largura (x), profundidade (y) e altura (z) da caixa do modelo no mundo, em mm. `None`
    /// se o modelo não tem triângulos.
    pub fn tamanho_total_mm(&self) -> Option<[f64; 3]> {
        (!self.caixa.e_vazia()).then(|| subtrair(self.caixa.max, self.caixa.min))
    }

    /// A caixa do modelo no mundo (mm, Z para cima, posição identidade), guardada desde a
    /// leitura: serve para assentar a decoração e para o tamanho total, sem refazer a malha.
    pub fn caixa_do_modelo(&self) -> Caixa3 {
        self.caixa
    }

    /// O tamanho total em texto: "2,40 m × 0,60 m × 0,90 m" (largura × profundidade ×
    /// altura). Modelo vazio dá "sem geometria".
    pub fn tamanho_total_texto(&self) -> String {
        match self.tamanho_total_mm() {
            Some(t) => t
                .iter()
                .map(|mm| format!("{:.2} m", mm / 1000.0).replace('.', ","))
                .collect::<Vec<_>>()
                .join(" × "),
            None => "sem geometria".to_owned(),
        }
    }

    // ------------------------------------------------------------ escolhas

    /// Marca ou desmarca uma sugestão. Desmarcar vale sempre; marcar só vale para o que não
    /// está travado. Devolve se a sugestão existe e o pedido foi aceito.
    pub fn marcar(&mut self, alvo: ParteDaMalha, marcada: bool) -> bool {
        let Some(s) = self.sugestoes.iter_mut().find(|s| s.alvo == alvo) else {
            return false;
        };
        if marcada && s.travada {
            return false;
        }
        s.marcada = marcada;
        if let Some(id) = identidade_do_alvo(&self.cena, alvo) {
            self.escolhas.entry(id).or_default().marcada = Some(marcada);
        }
        true
    }

    /// Marca ou desmarca **todas** as sugestões (as travadas não viram marcadas). Devolve quantas
    /// mudaram. Cada uma grava a escolha, como [`Importacao::marcar`].
    pub fn marcar_todas(&mut self, marcada: bool) -> usize {
        self.marcar_no_escopo(Escopo::Todas, marcada)
    }

    /// Marca ou desmarca as sugestões de um material do modelo (`None` = as sem material), pela
    /// identidade do material. Devolve quantas mudaram.
    pub fn marcar_do_material(&mut self, material: Option<usize>, marcada: bool) -> usize {
        self.marcar_no_escopo(Escopo::Material(material), marcada)
    }

    /// Marca ou desmarca a parte `no` e tudo que está embaixo dela na árvore: se é um nó, os nós
    /// descendentes e os corpos de todos eles; se é um corpo solto, só esse corpo. Devolve quantas
    /// mudaram.
    pub fn marcar_do_ramo(&mut self, no: ParteDaMalha, marcada: bool) -> usize {
        self.marcar_no_escopo(Escopo::Ramo(no), marcada)
    }

    /// Quantas sugestões do escopo mudariam com `marcar_*(…, marcada)`: a tela usa para desabilitar
    /// os botões sem efeito. Não muda nada.
    pub fn mudariam_ao_marcar(&self, escopo: Escopo, marcada: bool) -> usize {
        let ramo = self.ramo_do_escopo(escopo);
        self.sugestoes
            .iter()
            .filter(|s| {
                alcanca(escopo, ramo.as_deref(), s)
                    && !(marcada && s.travada)
                    && s.marcada != marcada
            })
            .count()
    }

    /// O núcleo das marcações em lote: uma passada pelas sugestões (sem `marcar` em laço, que
    /// procura a sugestão linha a linha).
    fn marcar_no_escopo(&mut self, escopo: Escopo, marcada: bool) -> usize {
        let ramo = self.ramo_do_escopo(escopo);
        let mut mudaram = 0;
        for s in self
            .sugestoes
            .iter_mut()
            .filter(|s| alcanca(escopo, ramo.as_deref(), s))
        {
            if marcada && s.travada {
                continue;
            }
            if s.marcada != marcada {
                s.marcada = marcada;
                mudaram += 1;
            }
            if let Some(id) = identidade_do_alvo(&self.cena, s.alvo) {
                self.escolhas.entry(id).or_default().marcada = Some(marcada);
            }
        }
        mudaram
    }

    /// Para um escopo `Ramo` de um nó (não de um corpo), a máscara dos nós da subárvore, pelo
    /// índice do nó em [`Cena::nos`]. `None` nos outros casos.
    fn ramo_do_escopo(&self, escopo: Escopo) -> Option<Vec<bool>> {
        let Escopo::Ramo(parte) = escopo else {
            return None;
        };
        if parte.corpo.is_some() {
            return None;
        }
        let mut nos = vec![false; self.cena.nos.len()];
        let mut pilha = vec![parte.no];
        while let Some(i) = pilha.pop() {
            let Some(visto) = nos.get_mut(i) else {
                continue;
            };
            if std::mem::replace(visto, true) {
                continue;
            }
            pilha.extend(self.cena.nos[i].filhos.iter().copied());
        }
        Some(nos)
    }

    /// Gira o veio da sugestão em 90° (Comprimento e Largura trocam). `Indiferente` não muda:
    /// a tela desabilita o botão. Devolve se girou.
    pub fn girar_veio(&mut self, alvo: ParteDaMalha) -> bool {
        let Some(s) = self.sugestoes.iter_mut().find(|s| s.alvo == alvo) else {
            return false;
        };
        if s.veio_do_modelo == Veio::Indiferente {
            return false;
        }
        s.veio_girado = !s.veio_girado;
        s.veio = veio_efetivo(s.veio_do_modelo, s.veio_girado);
        if let Some(id) = identidade_do_alvo(&self.cena, alvo) {
            self.escolhas.entry(id).or_default().veio_girado = s.veio_girado;
        }
        true
    }

    /// Gira o veio de todas as sugestões **marcadas** de um material do modelo, pela identidade
    /// dele ([`Sugestao::indice_do_material`]; `None` = as sem material), e não pelo nome: dois
    /// materiais podem ter o mesmo nome. Devolve quantas girou.
    pub fn girar_veio_do_material(&mut self, material: Option<usize>) -> usize {
        let alvos: Vec<ParteDaMalha> = self
            .sugestoes
            .iter()
            .filter(|s| s.marcada && s.indice_do_material == material)
            .map(|s| s.alvo)
            .collect();
        alvos.into_iter().filter(|a| self.girar_veio(*a)).count()
    }

    /// Se há veio a girar em alguma sugestão **marcada** do material (mesma conta de
    /// [`Importacao::girar_veio_do_material`], sem girar).
    pub fn pode_girar_veio_do_material(&self, material: Option<usize>) -> bool {
        self.sugestoes.iter().any(|s| {
            s.marcada && s.indice_do_material == material && s.veio_do_modelo != Veio::Indiferente
        })
    }

    fn reaplicar_escolhas(&mut self) {
        for s in &mut self.sugestoes {
            let Some(e) =
                identidade_do_alvo(&self.cena, s.alvo).and_then(|id| self.escolhas.get(&id))
            else {
                continue;
            };
            if let Some(m) = e.marcada {
                s.marcada = m && !s.travada;
            }
            if e.veio_girado && s.veio_do_modelo != Veio::Indiferente {
                s.veio_girado = true;
                s.veio = veio_efetivo(s.veio_do_modelo, true);
            }
        }
    }

    /// Leva as escolhas da leitura `antiga` para a leitura atual (`self.cena`): cada corpo novo
    /// herda a escolha dos corpos antigos de que veio (os triângulos são os mesmos nas duas
    /// leituras). Se ele juntou corpos com escolhas diferentes, volta ao padrão. Devolve os
    /// avisos desses casos.
    fn migrar_escolhas(&mut self, antiga: &Cena) -> Vec<String> {
        if self.escolhas.is_empty() {
            return Vec::new();
        }
        // Triângulo → corpo antigo, por nó.
        let mut dono: Vec<Vec<Option<IdentidadeDaParte>>> = vec![Vec::new(); antiga.nos.len()];
        for (i, no) in antiga.nos.iter().enumerate() {
            let Some(malha) = no.malha.and_then(|m| antiga.malhas.get(m)) else {
                continue;
            };
            dono[i] = vec![None; malha.triangulos.len()];
            for (id, triangulos) in corpos_do_no(no, malha.triangulos.len(), i) {
                for t in triangulos {
                    if let Some(d) = dono[i].get_mut(t) {
                        *d = Some(id);
                    }
                }
            }
        }
        let mut novas = BTreeMap::new();
        let mut avisos = Vec::new();
        for (i, no) in self.cena.nos.iter().enumerate() {
            let Some(malha) = no.malha.and_then(|m| self.cena.malhas.get(m)) else {
                continue;
            };
            for (id, triangulos) in corpos_do_no(no, malha.triangulos.len(), i) {
                let antigos: BTreeSet<IdentidadeDaParte> = triangulos
                    .iter()
                    .filter_map(|&t| dono.get(i)?.get(t).copied().flatten())
                    .collect();
                // Corpo antigo sem escolha vale o padrão.
                let escolhas: BTreeSet<(Option<bool>, bool)> = antigos
                    .iter()
                    .map(|a| {
                        let e = self.escolhas.get(a).copied().unwrap_or_default();
                        (e.marcada, e.veio_girado)
                    })
                    .collect();
                match escolhas.len() {
                    0 => {}
                    1 => {
                        if let Some(e) = antigos.iter().find_map(|a| self.escolhas.get(a)) {
                            novas.insert(id, *e);
                        }
                    }
                    _ => {
                        let nome =
                            nome_do_no(&self.cena, i).unwrap_or_else(|| format!("Nó {}", i + 1));
                        let parte = if no.corpos.len() >= 2 {
                            let c = no
                                .corpos
                                .iter()
                                .position(|c| c.triangulos.first() == Some(&id.menor_triangulo))
                                .map_or(String::new(), |c| format!(" · corpo {}", c + 1));
                            format!("{nome}{c}")
                        } else {
                            nome
                        };
                        avisos.push(format!(
                            "Ao trocar a unidade, «{parte}» juntou peças que tinham escolhas diferentes (marcar ou veio girado) e voltou ao padrão. Confira."
                        ));
                    }
                }
            }
        }
        self.escolhas = novas;
        avisos
    }

    // ------------------------------------------------------------ o que entra

    /// Todas as partes do modelo (um nó com malha de um corpo, ou cada corpo de um nó com
    /// vários), para saber o que sobra como decoração.
    pub(crate) fn todas_as_partes(&self) -> Vec<ParteDaMalha> {
        let mut partes = Vec::new();
        for (i, no) in self.cena.nos.iter().enumerate() {
            let Some(malha) = no.malha.and_then(|m| self.cena.malhas.get(m)) else {
                continue;
            };
            if no.corpos.len() >= 2 {
                partes.extend((0..no.corpos.len()).map(|c| ParteDaMalha {
                    no: i,
                    corpo: Some(c),
                }));
            } else if !malha.triangulos.is_empty() {
                partes.push(ParteDaMalha { no: i, corpo: None });
            }
        }
        partes
    }

    /// Onde fica a chapa de uma sugestão, no sistema do móvel, supondo o móvel posto onde a
    /// decoração ficaria (só translação, aplicada por quem chama): a caixa
    /// `[0, comprimento] × [0, largura] × [0, espessura]` da chapa coincide com a caixa da
    /// geometria importada, vista pela mesma transformação que a vista 3D usa na decoração.
    pub(crate) fn posicao_da_chapa(&self, s: &Sugestao) -> Option<Transformacao> {
        posicao_da_chapa(&self.cena, s)
    }

    // ------------------------------------------------------------ prévia

    /// A prévia 3D do modelo inteiro: um objeto por nó (ou por corpo solto), com as cores do
    /// modelo, na posição em que o modelo está no arquivo (eixo para cima e unidade já
    /// aplicados).
    pub fn previa(&self) -> PreviaDoModelo {
        let mut cena = CenaVista::vazia();
        let mut partes = Vec::new();
        for p in partes_da_importada(&self.cena) {
            let nome = nome_do_no(&self.cena, p.parte.no).unwrap_or_default();
            cena.adicionar(
                ReferenciaObjeto::Decoracao { malha: Id::novo() },
                nome,
                p.malha,
            );
            partes.push(p.parte);
        }
        PreviaDoModelo { cena, partes }
    }

    /// Linhas finas paralelas ao veio sobre as duas faces grandes de cada sugestão marcada
    /// com veio (o importador não decodifica texturas: é assim que se vê o sentido).
    pub fn linhas_de_veio(&self) -> Vec<Linha3d> {
        const COR: [u8; 4] = [92, 58, 28, 255];
        let mut linhas = Vec::new();
        for s in self.sugestoes.iter().filter(|s| s.marcada) {
            if s.veio == Veio::Indiferente {
                continue;
            }
            let Some(pose) = self.posicao_da_chapa(s) else {
                continue;
            };
            let (c, l, e) = (s.comprimento_mm, s.largura_mm, s.espessura_mm);
            // Um pouco para fora das faces, para não brigar com elas.
            let folga = (e * 0.02).max(0.05);
            for z in [e + folga, -folga] {
                for k in 1..=LINHAS_DE_VEIO {
                    let t = k as f64 / (LINHAS_DE_VEIO + 1) as f64;
                    let (a, b) = match s.veio {
                        Veio::Comprimento => ([0.02 * c, t * l, z], [0.98 * c, t * l, z]),
                        _ => ([t * c, 0.02 * l, z], [t * c, 0.98 * l, z]),
                    };
                    linhas.push(Linha3d {
                        a: pose.aplicar(a),
                        b: pose.aplicar(b),
                        cor: COR,
                    });
                }
            }
        }
        linhas
    }
}

// ---------------------------------------------------------------- cálculo das sugestões

/// Nome de um nó: o do nó, ou o da malha dele.
fn nome_do_no(cena: &Cena, indice: usize) -> Option<String> {
    let no: &No = cena.nos.get(indice)?;
    let limpo = |n: &Option<String>| {
        n.as_deref()
            .map(str::trim)
            .filter(|n| !n.is_empty())
            .map(str::to_owned)
    };
    limpo(&no.nome).or_else(|| {
        no.malha
            .and_then(|m| cena.malhas.get(m))
            .and_then(|m| limpo(&m.nome))
    })
}

/// A identidade da parte numa leitura: ver [`IdentidadeDaParte`]. `None` se a parte não existe.
fn identidade_do_alvo(cena: &Cena, alvo: ParteDaMalha) -> Option<IdentidadeDaParte> {
    let no = cena.nos.get(alvo.no)?;
    let menor_triangulo = match alvo.corpo {
        Some(c) => *no.corpos.get(c)?.triangulos.first()?,
        None => 0,
    };
    Some(IdentidadeDaParte {
        no: alvo.no,
        menor_triangulo,
    })
}

/// Os corpos de um nó com malha (`triangulos` triângulos), cada um com a identidade e os
/// triângulos: os corpos soltos, ou a malha inteira quando é um corpo só.
fn corpos_do_no(no: &No, triangulos: usize, indice: usize) -> Vec<(IdentidadeDaParte, Vec<usize>)> {
    if no.corpos.len() >= 2 {
        no.corpos
            .iter()
            .filter_map(|c| {
                let menor_triangulo = *c.triangulos.first()?;
                let id = IdentidadeDaParte {
                    no: indice,
                    menor_triangulo,
                };
                Some((id, c.triangulos.clone()))
            })
            .collect()
    } else if triangulos > 0 {
        let id = IdentidadeDaParte {
            no: indice,
            menor_triangulo: 0,
        };
        vec![(id, (0..triangulos).collect())]
    } else {
        Vec::new()
    }
}

/// Um número de milímetros em texto, com vírgula e sem zeros à direita: "18", "18,5".
pub fn texto_mm(mm: f64) -> String {
    let t = format!("{mm:.1}");
    t.strip_suffix(".0").unwrap_or(&t).replace('.', ",")
}

fn arredondar_decimo(mm: f64) -> f64 {
    (mm * 10.0).round() / 10.0
}

fn decimos(mm: f64) -> i32 {
    (mm * 10.0).round() as i32
}

fn veio_efetivo(do_modelo: Veio, girado: bool) -> Veio {
    match (do_modelo, girado) {
        (Veio::Comprimento, true) => Veio::Largura,
        (Veio::Largura, true) => Veio::Comprimento,
        (v, _) => v,
    }
}

fn criar_sugestoes(cena: &Cena, limites: LimitesDeEspessura) -> Vec<Sugestao> {
    let mut sugestoes = Vec::new();
    for (i, no) in cena.nos.iter().enumerate() {
        if no.malha.is_none() {
            continue;
        }
        let nome_no = nome_do_no(cena, i);
        if no.corpos.len() >= 2 {
            for (c, corpo) in no.corpos.iter().enumerate() {
                if let Some(cand) = &corpo.candidata {
                    let nome = match &nome_no {
                        Some(n) => format!("{n} · corpo {}", c + 1),
                        None => format!("Peça {}", sugestoes.len() + 1),
                    };
                    sugestoes.push(nova_sugestao(
                        cena,
                        limites,
                        ParteDaMalha {
                            no: i,
                            corpo: Some(c),
                        },
                        cand,
                        nome,
                    ));
                }
            }
        } else if let Some(cand) = &no.candidata {
            let nome = nome_no.unwrap_or_else(|| format!("Peça {}", sugestoes.len() + 1));
            sugestoes.push(nova_sugestao(
                cena,
                limites,
                ParteDaMalha { no: i, corpo: None },
                cand,
                nome,
            ));
        }
    }
    sugestoes
}

fn nova_sugestao(
    cena: &Cena,
    limites: LimitesDeEspessura,
    alvo: ParteDaMalha,
    cand: &Candidata,
    nome: String,
) -> Sugestao {
    let comprimento_mm = arredondar_decimo(cand.comprimento_mm);
    let largura_mm = arredondar_decimo(cand.largura_mm);
    let espessura_mm = arredondar_decimo(cand.espessura_mm);
    let espessura = Medida::de_decimos(decimos(espessura_mm));
    let material = cand
        .material
        .and_then(|i| cena.materiais.get(i).map(|m| (i, m)));
    let nome_do_material = material.map(|(i, m)| {
        m.nome
            .as_deref()
            .map(str::trim)
            .filter(|n| !n.is_empty())
            .map_or_else(|| format!("Material {}", i + 1), str::to_owned)
    });
    let cor = material.map(|(_, m)| {
        let c = |v: f64| (v.clamp(0.0, 1.0) * 255.0).round() as u8;
        [c(m.cor_base[0]), c(m.cor_base[1]), c(m.cor_base[2])]
    });

    let triedro = triedro_ortonormal(cand);
    let veio_do_modelo = match (&cand.veio, &triedro) {
        (Some(v), Some([ec, el, _])) => {
            if dot(v.direcao, *ec).abs() >= dot(v.direcao, *el).abs() {
                Veio::Comprimento
            } else {
                Veio::Largura
            }
        }
        _ => Veio::Indiferente,
    };

    let dentro = espessura >= limites.minima && espessura <= limites.maxima;
    let motivo = if !dentro {
        Some(format!(
            "Espessura de {} mm fora do limite da empresa ({} a {} mm): entra como decoração.",
            texto_mm(espessura_mm),
            texto_mm(limites.minima.mm()),
            texto_mm(limites.maxima.mm()),
        ))
    } else if !cand.retangular {
        Some(
            "Contorno não retangular: o núcleo de chapas ainda não recorta formas; entra como decoração."
                .to_owned(),
        )
    } else if triedro.is_none() {
        Some("Eixos da peça inválidos; entra como decoração.".to_owned())
    } else {
        None
    };
    let travada = motivo.is_some();
    Sugestao {
        alvo,
        nome,
        comprimento_mm,
        largura_mm,
        espessura_mm,
        material: nome_do_material,
        indice_do_material: material.map(|(i, _)| i),
        cor,
        veio: veio_do_modelo,
        veio_girado: false,
        marcada: !travada,
        travada,
        motivo,
        veio_do_modelo,
        candidata: *cand,
    }
}

// ---------------------------------------------------------------- posição da chapa

/// Os eixos da candidata (comprimento, largura, espessura), unitários, perpendiculares entre
/// si e de mão direita (`comprimento × largura = espessura`, determinante +1). O importador
/// já entrega um triedro de mão direita com a precisão da tolerância angular (0,05°); aqui se
/// reortonormaliza: o comprimento fica como está, a espessura perde a parte paralela a ele, e a
/// largura é o produto vetorial. Se a candidata viesse com triedro de mão esquerda, o eixo da
/// largura troca de sinal (a caixa é simétrica: a chapa é a mesma). `None` se algo não é
/// finito ou os eixos são paralelos.
fn triedro_ortonormal(c: &Candidata) -> Option<[V3; 3]> {
    let finito = |v: V3| v.iter().all(|x| x.is_finite());
    if !(finito(c.eixo_comprimento) && finito(c.eixo_espessura) && finito(c.centro)) {
        return None;
    }
    let ec = normalizar(c.eixo_comprimento);
    let ee_bruto = subtrair(c.eixo_espessura, escalar(ec, dot(c.eixo_espessura, ec)));
    let norma = dot(ee_bruto, ee_bruto).sqrt();
    if !(norma.is_finite() && norma > 1e-6) || dot(ec, ec) < 0.5 {
        return None;
    }
    let ee = escalar(ee_bruto, 1.0 / norma);
    // `ee × ec`: comprimento × largura = espessura, de mão direita.
    let el = cruz(ee, ec);
    Some([ec, el, ee])
}

fn posicao_da_chapa(cena: &Cena, s: &Sugestao) -> Option<Transformacao> {
    let [ec, el, ee] = triedro_ortonormal(&s.candidata)?;
    let r = Transformacao {
        translacao: [0.0; 3],
        rotacao: rotacao_do_eixo_para_cima(cena),
    };
    let (ec_m, el_m, ee_m) = (
        r.aplicar_vetor(ec),
        r.aplicar_vetor(el),
        r.aplicar_vetor(ee),
    );
    let centro = r.aplicar_vetor(s.candidata.centro);
    // O canto de origem da chapa: do centro, meio comprimento, meia largura e meia espessura
    // para trás (com as medidas arredondadas, que são as da chapa).
    let origem = [
        (s.comprimento_mm, ec_m),
        (s.largura_mm, el_m),
        (s.espessura_mm, ee_m),
    ]
    .into_iter()
    .fold(centro, |p, (medida, eixo)| {
        subtrair(p, escalar(eixo, medida / 2.0))
    });
    let pose = Transformacao {
        // As colunas da rotação são os eixos locais da chapa vistos no sistema do móvel.
        rotacao: [
            [ec_m[0], el_m[0], ee_m[0]],
            [ec_m[1], el_m[1], ee_m[1]],
            [ec_m[2], el_m[2], ee_m[2]],
        ],
        translacao: origem,
    };
    (pose.e_finita() && pose.e_rotacao()).then_some(pose)
}

// ---------------------------------------------------------------- material das chapas

/// O que a chapa pede do material.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct PedidoDeMaterial {
    /// Índice do material em [`Cena::materiais`]: a identidade do material do modelo (o nome
    /// não identifica: dois materiais podem ter o mesmo nome).
    pub indice_no_modelo: Option<usize>,
    /// Nome do material no modelo, se há.
    pub nome_no_modelo: Option<String>,
    pub espessura: Medida,
    pub tem_veio: bool,
    pub cor: Option<[u8; 3]>,
}

/// Um grupo de chapas que dividem o mesmo material provisório.
struct GrupoDeMaterial {
    indice_no_modelo: Option<usize>,
    espessura: Medida,
    tem_veio: bool,
    cor: Option<[u8; 3]>,
    /// Nome do material do modelo, já distinguido de outro material de mesmo nome (`"Wood (2)"`).
    nome_do_material: String,
}

/// **Decisão em aberto com o Felipe** (programada a opção recomendada, isolada aqui para
/// trocar fácil): dá um material do projeto a cada chapa importada. A opção programada cria,
/// para cada trio (material do modelo, espessura, com ou sem veio), **um** material provisório
/// `Importado · <material> · <espessura> mm` (código `IMPORTADO-<n>`, chapa de 2750 × 1850 mm
/// sem refilo, com a cor do material do modelo) e reaproveita um provisório que o projeto já
/// tenha com o mesmo nome, a mesma espessura **e o mesmo `tem_veio`**. A pessoa troca pelo
/// material da empresa depois. Devolve um id por pedido, na mesma ordem.
///
/// - O grupo vem da **identidade** do material do modelo (o índice dele na cena), e não do
///   nome: dois materiais diferentes com o mesmo nome não se fundem (o segundo ganha o sufixo
///   `" (2)"`, o terceiro `" (3)"`).
/// - Um provisório de mesmo nome e espessura mas de `tem_veio` diferente **não** serve (uma
///   chapa com veio num material sem veio deixaria o plano de corte girá-la): cria-se outro,
///   com o sufixo `" · com veio"` ou `" · sem veio"` no nome.
pub(crate) fn materiais_provisorios(
    tx: &mut Tx<'_>,
    pedidos: &[PedidoDeMaterial],
) -> Vec<Id<Material>> {
    // Nome único de cada material do modelo, em ordem de aparição.
    let mut nomes_por_material: Vec<(Option<usize>, String)> = Vec::new();
    let mut do_pedido: Vec<usize> = Vec::with_capacity(pedidos.len());
    let mut grupos: Vec<GrupoDeMaterial> = Vec::new();
    for p in pedidos {
        let nome_do_material = match nomes_por_material
            .iter()
            .find(|(i, _)| *i == p.indice_no_modelo)
        {
            Some((_, n)) => n.clone(),
            None => {
                let base = p.nome_no_modelo.as_deref().unwrap_or("Sem material");
                let mut nome = base.to_owned();
                let mut k = 2;
                while nomes_por_material.iter().any(|(_, n)| *n == nome) {
                    nome = format!("{base} ({k})");
                    k += 1;
                }
                nomes_por_material.push((p.indice_no_modelo, nome.clone()));
                nome
            }
        };
        let posicao = grupos.iter().position(|g| {
            g.indice_no_modelo == p.indice_no_modelo
                && g.espessura == p.espessura
                && g.tem_veio == p.tem_veio
        });
        let i = match posicao {
            Some(i) => {
                grupos[i].cor = grupos[i].cor.or(p.cor);
                i
            }
            None => {
                grupos.push(GrupoDeMaterial {
                    indice_no_modelo: p.indice_no_modelo,
                    espessura: p.espessura,
                    tem_veio: p.tem_veio,
                    cor: p.cor,
                    nome_do_material,
                });
                grupos.len() - 1
            }
        };
        do_pedido.push(i);
    }

    let mut proximo_codigo = tx
        .projeto()
        .materiais()
        .iter()
        .filter_map(|(_, m)| m.codigo.strip_prefix("IMPORTADO-")?.parse::<u32>().ok())
        .max()
        .map_or(1, |n| n.saturating_add(1));
    let mut ids = Vec::with_capacity(grupos.len());
    for g in grupos {
        let base = format!(
            "Importado · {} · {} mm",
            g.nome_do_material,
            texto_mm(g.espessura.mm())
        );
        let sufixo = if g.tem_veio {
            " · com veio"
        } else {
            " · sem veio"
        };
        let com_sufixo = format!("{base}{sufixo}");
        let (espessura, tem_veio) = (g.espessura, g.tem_veio);
        let existente = tx
            .projeto()
            .materiais()
            .iter()
            .find(|(_, m)| {
                (m.nome == base || m.nome == com_sufixo)
                    && matches!(
                        &m.tipo,
                        TipoMaterial::Chapa { espessura: e, tem_veio: v, .. }
                            if *e == espessura && *v == tem_veio
                    )
            })
            .map(|(id, _)| id);
        let id = existente.unwrap_or_else(|| {
            // O nome base se o projeto ainda não o usa (com outro `tem_veio`); senão o sufixo.
            let nome_em_uso = |n: &str| tx.projeto().materiais().iter().any(|(_, m)| m.nome == n);
            let mut nome = base.clone();
            if nome_em_uso(&nome) {
                nome = com_sufixo.clone();
                let mut k = 2;
                while nome_em_uso(&nome) {
                    nome = format!("{com_sufixo} ({k})");
                    k += 1;
                }
            }
            let codigo = format!("IMPORTADO-{proximo_codigo}");
            proximo_codigo = proximo_codigo.saturating_add(1);
            tx.inserir(Material {
                nome,
                codigo,
                revisao: 0,
                codigos_externos: BTreeMap::new(),
                tipo: TipoMaterial::Chapa {
                    espessura,
                    comprimento: Medida::de_decimos(COMPRIMENTO_DA_CHAPA_PROVISORIA_MM * 10),
                    largura: Medida::de_decimos(LARGURA_DA_CHAPA_PROVISORIA_MM * 10),
                    tem_veio,
                    refilo: Medida::ZERO,
                },
                cor: g.cor,
                textura: None,
                aparencia: None,
            })
        });
        ids.push(id);
    }
    do_pedido.into_iter().map(|i| ids[i]).collect()
}

#[cfg(test)]
mod testes {
    use super::*;
    use importador::ler_bytes;
    use vista3d::partes_da_importada;

    fn candidata(ec: V3, ee: V3, el: V3) -> Candidata {
        Candidata {
            comprimento_mm: 600.0,
            largura_mm: 400.0,
            espessura_mm: 18.0,
            eixo_comprimento: ec,
            eixo_largura: el,
            eixo_espessura: ee,
            centro: [0.0; 3],
            retangular: true,
            espessura_constante: true,
            material: None,
            veio: None,
        }
    }

    fn det(c: [V3; 3]) -> f64 {
        dot(cruz(c[0], c[1]), c[2])
    }

    #[test]
    fn triedro_de_mao_esquerda_vira_mao_direita() {
        // Largura com o sinal trocado (x × (-y) = -z, mas a espessura dada é +z): mão esquerda.
        let c = candidata([1.0, 0.0, 0.0], [0.0, 0.0, 1.0], [0.0, -1.0, 0.0]);
        let t = triedro_ortonormal(&c).unwrap();
        assert!((det(t) - 1.0).abs() < 1e-12);
        // O eixo da largura é o que fecha o triedro com os outros dois.
        assert_eq!(t[1], [0.0, 1.0, 0.0]);
    }

    #[test]
    fn triedro_reortonormaliza_eixos_com_erro_pequeno() {
        let ee = normalizar([0.0005, 0.0002, 1.0]);
        let c = candidata([1.0, 0.0, 0.0], ee, [0.0, 1.0, 0.0]);
        let [ec, el, ee] = triedro_ortonormal(&c).unwrap();
        for (a, b) in [(ec, el), (ec, ee), (el, ee)] {
            assert!(dot(a, b).abs() < 1e-12);
        }
        for v in [ec, el, ee] {
            assert!((dot(v, v) - 1.0).abs() < 1e-12);
        }
        assert!((det([ec, el, ee]) - 1.0).abs() < 1e-12);
    }

    #[test]
    fn triedro_de_eixos_paralelos_ou_invalidos_e_recusado() {
        let paralelos = candidata([1.0, 0.0, 0.0], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0]);
        assert!(triedro_ortonormal(&paralelos).is_none());
        let nan = candidata([f64::NAN, 0.0, 0.0], [0.0, 0.0, 1.0], [0.0, 1.0, 0.0]);
        assert!(triedro_ortonormal(&nan).is_none());
    }

    #[test]
    fn numeros_em_texto_com_virgula_e_sem_zero_a_direita() {
        assert_eq!(texto_mm(18.0), "18");
        assert_eq!(texto_mm(18.5), "18,5");
        assert_eq!(texto_mm(2400.0), "2400");
        assert_eq!(texto_mm(0.04), "0");
    }

    #[test]
    fn veio_efetivo_gira_so_comprimento_e_largura() {
        assert_eq!(veio_efetivo(Veio::Comprimento, true), Veio::Largura);
        assert_eq!(veio_efetivo(Veio::Largura, true), Veio::Comprimento);
        assert_eq!(veio_efetivo(Veio::Indiferente, true), Veio::Indiferente);
        assert_eq!(veio_efetivo(Veio::Largura, false), Veio::Largura);
    }

    #[test]
    fn orcamento_de_medicao_esgotado_vira_aviso_na_frente() {
        // Caixa de 12 triângulos com orçamento de 11: a medição para e o aviso aparece primeiro.
        use importador::recursos::SemRecursos;
        let mut opcoes = Opcoes::default();
        opcoes.limites.max_triangulos_medidos = 11;
        let cena = ler_bytes(Formato::Obj, CAIXA_OBJ.as_bytes(), &SemRecursos, &opcoes).unwrap();
        assert!(cena.medicao_incompleta.is_some());
        let arquivos = ArquivosDoRecurso {
            nome_arquivo: "c.obj".into(),
            extensao_do_formato: "obj".into(),
            principal: std::sync::Arc::from(CAIXA_OBJ.as_bytes()),
            externos: BTreeMap::new(),
        };
        let limites = LimitesDeEspessura {
            minima: Medida::de_decimos(30),
            maxima: Medida::de_decimos(400),
        };
        let importacao = Importacao::nova(arquivos, "c".into(), Formato::Obj, cena, limites);
        let avisos = importacao.avisos();
        assert_eq!(
            avisos.first().map(String::as_str),
            Some(
                "Modelo grande: 1 peça não foi analisada para virar chapa (limite de 11 triângulos)."
            )
        );
    }

    #[test]
    fn modelo_medido_inteiro_nao_tem_aviso_de_medicao() {
        let importacao = importacao_de_tres_caixas();
        assert!(
            importacao
                .avisos()
                .iter()
                .all(|a| !a.starts_with("Modelo grande"))
        );
    }

    #[test]
    fn separar_milhares_usa_pontos() {
        assert_eq!(separar_milhares(0), "0");
        assert_eq!(separar_milhares(999), "999");
        assert_eq!(separar_milhares(1000), "1.000");
        assert_eq!(separar_milhares(20_000_000), "20.000.000");
    }

    // ---- a posição da chapa nos três eixos "para cima" e o veio sobre a chapa

    const CAIXA_OBJ: &str = "o c\n\
v 10 20 30\nv 610 20 30\nv 610 420 30\nv 10 420 30\nv 10 20 48\nv 610 20 48\nv 610 420 48\nv 10 420 48\n\
f 1 3 2\nf 1 4 3\nf 5 6 7\nf 5 7 8\nf 1 2 6\nf 1 6 5\nf 4 7 3\nf 4 8 7\nf 1 5 8\nf 1 8 4\nf 2 3 7\nf 2 7 6\n";

    fn importacao_com_eixo(eixo: importador::cena::Eixo) -> Importacao {
        use importador::recursos::SemRecursos;
        let mut cena = ler_bytes(
            Formato::Obj,
            CAIXA_OBJ.as_bytes(),
            &SemRecursos,
            &Opcoes::default(),
        )
        .unwrap();
        cena.eixo_para_cima = eixo;
        let arquivos = ArquivosDoRecurso {
            nome_arquivo: "c.obj".into(),
            extensao_do_formato: "obj".into(),
            principal: std::sync::Arc::from(CAIXA_OBJ.as_bytes()),
            externos: BTreeMap::new(),
        };
        let limites = LimitesDeEspessura {
            minima: Medida::de_decimos(30),
            maxima: Medida::de_decimos(400),
        };
        Importacao::nova(arquivos, "c".into(), Formato::Obj, cena, limites)
    }

    fn cantos_da_chapa(i: &Importacao) -> Vec<V3> {
        let s = &i.sugestoes()[0];
        let pose = i.posicao_da_chapa(s).expect("pose");
        assert!(pose.e_rotacao());
        let (c, l, e) = (s.comprimento_mm, s.largura_mm, s.espessura_mm);
        let mut cantos = Vec::new();
        for x in [0.0, c] {
            for y in [0.0, l] {
                for z in [0.0, e] {
                    cantos.push(pose.aplicar([x, y, z]));
                }
            }
        }
        cantos
    }

    #[test]
    fn a_chapa_coincide_com_a_geometria_nos_tres_eixos_para_cima() {
        use importador::cena::Eixo;
        for eixo in [Eixo::X, Eixo::Y, Eixo::Z] {
            let i = importacao_com_eixo(eixo);
            assert_eq!(i.sugestoes().len(), 1, "{eixo:?}");
            let geometria: Vec<V3> = partes_da_importada(i.cena())[0].malha.posicoes.clone();
            let cantos = cantos_da_chapa(&i);
            assert_eq!(geometria.len(), 8);
            for c in &cantos {
                assert!(
                    geometria
                        .iter()
                        .any(|g| (0..3).all(|k| (g[k] - c[k]).abs() < 1e-6)),
                    "{eixo:?}: canto {c:?} fora de {geometria:?}"
                );
            }
        }
    }

    #[test]
    fn as_linhas_de_veio_ficam_nas_faces_da_chapa() {
        // Sem textura não há veio: dá um veio à mão para conferir onde as linhas caem.
        let mut i = importacao_com_eixo(importador::cena::Eixo::X);
        i.sugestoes[0].veio = Veio::Largura;
        let pose = i.posicao_da_chapa(&i.sugestoes[0]).unwrap();
        let linhas = i.linhas_de_veio();
        assert_eq!(linhas.len(), 2 * LINHAS_DE_VEIO);
        let (c, l, e) = (600.0, 400.0, 18.0);
        let inversa = pose.inversa();
        for linha in &linhas {
            let (a, b) = (inversa.aplicar(linha.a), inversa.aplicar(linha.b));
            // Veio na largura: x constante, y de uma ponta à outra, fora do miolo da chapa
            // (colado a uma das duas faces grandes).
            assert!((a[0] - b[0]).abs() < 1e-9);
            assert!(a[0] > 0.0 && a[0] < c);
            assert!(a[1] < 0.05 * l && b[1] > 0.95 * l);
            assert!((a[2] - b[2]).abs() < 1e-9);
            assert!(a[2] < 0.0 || a[2] > e, "{a:?}");
            assert!(a[2] > -1.0 && a[2] < e + 1.0, "{a:?}");
        }
    }

    // ---- D2: o corpo novo que junta corpos com escolhas diferentes volta ao padrão

    /// Um OBJ com três caixas soltas (A, B, C) num objeto só: três corpos num nó.
    fn tres_caixas_obj() -> String {
        let mut texto = "o Armario\n".to_owned();
        let mut vertices = 0;
        for x0 in [0.0, 200.0, 400.0] {
            for z in [0.0, 18.0] {
                for (dx, dy) in [(0.0, 0.0), (100.0, 0.0), (100.0, 50.0), (0.0, 50.0)] {
                    texto += &format!("v {} {} {}\n", x0 + dx, dy, z);
                }
            }
            for f in [
                [0, 3, 2, 1],
                [4, 5, 6, 7],
                [0, 1, 5, 4],
                [3, 7, 6, 2],
                [0, 4, 7, 3],
                [1, 2, 6, 5],
            ] {
                let vs: Vec<String> = f.iter().map(|&i| (vertices + i + 1).to_string()).collect();
                texto += &format!("f {}\n", vs.join(" "));
            }
            vertices += 8;
        }
        texto
    }

    fn importacao_de_tres_caixas() -> Importacao {
        use importador::recursos::SemRecursos;
        let texto = tres_caixas_obj();
        let cena = ler_bytes(
            Formato::Obj,
            texto.as_bytes(),
            &SemRecursos,
            &Opcoes::default(),
        )
        .unwrap();
        let arquivos = ArquivosDoRecurso {
            nome_arquivo: "t.obj".into(),
            extensao_do_formato: "obj".into(),
            principal: std::sync::Arc::from(texto.into_bytes()),
            externos: BTreeMap::new(),
        };
        let limites = LimitesDeEspessura {
            minima: Medida::de_decimos(30),
            maxima: Medida::de_decimos(400),
        };
        Importacao::nova(arquivos, "t".into(), Formato::Obj, cena, limites)
    }

    #[test]
    fn corpo_que_junta_corpos_com_escolhas_diferentes_volta_ao_padrao_e_avisa() {
        let mut i = importacao_de_tres_caixas();
        assert_eq!(i.cena.nos[0].corpos.len(), 3);
        let corpo = |c| ParteDaMalha {
            no: 0,
            corpo: Some(c),
        };
        // A e C desmarcadas (sem textura não há veio: só a marcação conta).
        assert!(i.marcar(corpo(0), false));
        assert!(i.marcar(corpo(2), false));

        // Uma leitura "nova" em que A e B viraram um corpo só (C continua).
        let antiga = Cena::clone(&i.cena);
        let mut nova = antiga.clone();
        let mut juntos = nova.nos[0].corpos[0].triangulos.clone();
        juntos.extend(nova.nos[0].corpos[1].triangulos.iter().copied());
        juntos.sort_unstable();
        nova.nos[0].corpos[0].triangulos = juntos;
        nova.nos[0].corpos.remove(1);
        i.cena = Arc::new(nova);
        let avisos = i.migrar_escolhas(&antiga);
        assert_eq!(avisos.len(), 1, "{avisos:?}");
        assert!(avisos[0].contains("Armario") && avisos[0].contains("corpo 1"));
        // O corpo juntado (menor triângulo 0) não tem escolha; C (que não se juntou) mantém.
        assert_eq!(i.escolhas.len(), 1);
        let (id, e) = i.escolhas.iter().next().unwrap();
        assert_eq!(id.menor_triangulo, i.cena.nos[0].corpos[1].triangulos[0]);
        assert_eq!(e.marcada, Some(false));
    }

    #[test]
    fn corpo_que_junta_corpos_com_a_mesma_escolha_a_herda() {
        let mut i = importacao_de_tres_caixas();
        let corpo = |c| ParteDaMalha {
            no: 0,
            corpo: Some(c),
        };
        assert!(i.marcar(corpo(0), false));
        assert!(i.marcar(corpo(1), false));
        let antiga = Cena::clone(&i.cena);
        let mut nova = antiga.clone();
        let mut juntos = nova.nos[0].corpos[0].triangulos.clone();
        juntos.extend(nova.nos[0].corpos[1].triangulos.iter().copied());
        juntos.sort_unstable();
        nova.nos[0].corpos[0].triangulos = juntos;
        nova.nos[0].corpos.remove(1);
        i.cena = Arc::new(nova);
        assert!(i.migrar_escolhas(&antiga).is_empty());
        assert_eq!(i.escolhas.len(), 1);
        assert_eq!(i.escolhas.values().next().unwrap().marcada, Some(false));
    }

    /// Uma caixa de 600 x 400 x 18 mm com um material cinza de sRGB 0,5, como o leitor de .skp e o
    /// glTF a entregam (a cena guarda sRGB em todos os formatos).
    fn cena_com_material_cinza_meio() -> Cena {
        use importador::candidatas::Triangulo;
        use importador::cena::{
            CenaBruta, Eixo, Formato, Malha, Material, NoBruto, Opcoes, montar,
        };
        let p = |x: f64, y: f64, z: f64| [x, y, z];
        let v = [
            p(0.0, 0.0, 0.0),
            p(600.0, 0.0, 0.0),
            p(600.0, 400.0, 0.0),
            p(0.0, 400.0, 0.0),
            p(0.0, 0.0, 18.0),
            p(600.0, 0.0, 18.0),
            p(600.0, 400.0, 18.0),
            p(0.0, 400.0, 18.0),
        ];
        const FACES: [[usize; 3]; 12] = [
            [0, 2, 1],
            [0, 3, 2],
            [4, 5, 6],
            [4, 6, 7],
            [0, 1, 5],
            [0, 5, 4],
            [1, 2, 6],
            [1, 6, 5],
            [2, 3, 7],
            [2, 7, 6],
            [3, 0, 4],
            [3, 4, 7],
        ];
        let triangulos = FACES
            .iter()
            .map(|f| Triangulo {
                posicoes: [v[f[0]], v[f[1]], v[f[2]]],
                uvs: None,
                uv_para_veio: true,
                material: Some(0),
            })
            .collect();
        let bruta = CenaBruta {
            formato: Formato::Obj,
            nos: vec![NoBruto {
                nome: Some("Lateral".into()),
                filhos: Vec::new(),
                matriz_local: [
                    1.0, 0.0, 0.0, 0.0, //
                    0.0, 1.0, 0.0, 0.0, //
                    0.0, 0.0, 1.0, 0.0, //
                    0.0, 0.0, 0.0, 1.0,
                ],
                malha: Some(0),
                extras: None,
            }],
            raizes: vec![0],
            malhas: vec![Malha {
                nome: None,
                triangulos,
                extras: None,
            }],
            materiais: vec![Material {
                nome: Some("Cinza".into()),
                cor_base: [0.5, 0.5, 0.5, 1.0],
                textura_cor_base: None,
                opacidade: 1.0,
                vidro: false,
                extras: None,
            }],
            texturas: Vec::new(),
            mm_por_unidade: 1.0,
            unidade_informada: true,
            eixo_para_cima: Eixo::Z,
            avisos: Vec::new(),
            ocorrencias: Vec::new(),
            gerador: None,
            extras: None,
        };
        montar(bruta, &Opcoes::default()).expect("a caixa de teste monta")
    }

    /// Prova o **consumidor** da cena (a sugestão multiplica o sRGB por 255), não o formato: a cena
    /// já vem com 0,5 de sRGB. Quem prova a conversão do glTF e do .skp são `gltf_montado.rs` e
    /// `leitor_skp/tests/gerados.rs`.
    #[test]
    fn material_cinza_de_srgb_meio_aparece_como_128_na_sugestao() {
        let cena = cena_com_material_cinza_meio();
        let limites = LimitesDeEspessura {
            minima: Medida::de_decimos(30),
            maxima: Medida::de_decimos(400),
        };
        let sugestoes = criar_sugestoes(&cena, limites);
        assert_eq!(sugestoes.len(), 1);
        let cor = sugestoes[0].cor.expect("a chapa tem material");
        for canal in cor {
            assert!((i32::from(canal) - 128).abs() <= 1, "canal {canal}");
        }
    }

    /// R4: "Remover pontos perdidos" nunca apaga o bloco inteiro e não marca como aplicada uma
    /// remoção que não tirou nada. Testa a função direto, com caixas que forçam cada caso.
    #[test]
    fn remover_pontos_b17_recusa_apagar_o_bloco_e_remocao_sem_pontos() {
        let obj = b"o C\nv 0 0 0\nv 100 0 0\nv 0 100 0\nf 1 2 3\n";
        let mut s = crate::Sessao::nova();
        let imp = s
            .preparar_importacao(obj, "tri.obj", &importador::recursos::SemRecursos)
            .expect("preparar");
        // A remoção é testada direto sobre a cena; o triângulo não muda com a correção, então a
        // cena relida do `.glb` limpo serve (a corrigida só existe quando o laudo tem B17).
        let cena = imp.cena().clone();
        // Caixa longe da geometria: o único triângulo fica de fora, e sairia (apagaria o bloco).
        let longe = [1e12, 1e12, 1e12, 1e12 + 1.0, 1e12 + 1.0, 1e12 + 1.0];
        assert!(matches!(
            remover_pontos_perdidos(&cena, longe, None),
            Err(ErroImportar::PontosPerdidosApagariamOBloco)
        ));
        // Caixa que pega tudo: nenhum ponto sai, e a remoção é recusada (não vira "Aplicar").
        let tudo = [-1e9, -1e9, -1e9, 1e9, 1e9, 1e9];
        assert!(matches!(
            remover_pontos_perdidos(&cena, tudo, None),
            Err(ErroImportar::PontosPerdidosNaoRemovidos)
        ));
    }
}

#[cfg(test)]
mod testes_da_versao_limpa {
    use super::*;

    const MB: u64 = 1024 * 1024;

    #[test]
    fn versao_limpa_igual_ao_limite_passa() {
        assert!(conferir_tamanho_da_versao_limpa(256 * MB, 256 * MB).is_ok());
    }

    #[test]
    fn versao_limpa_um_byte_acima_do_limite_falha_com_o_texto_final() {
        let erro =
            conferir_tamanho_da_versao_limpa(300 * MB + 1, 256 * MB).expect_err("passa do limite");
        assert!(matches!(erro, ErroImportar::EscritaVersaoLimpa(_)));
        assert_eq!(
            erro.to_string(),
            "Não foi possível gerar a versão limpa do bloco: o modelo ocuparia 300,0 MB dentro do projeto, e o limite é 256,0 MB por modelo. Apague no programa de origem o que não é usado (no SketchUp: Janela > Informações do modelo > Estatísticas > Limpar não utilizados) ou importe em partes."
        );
    }
}

#[cfg(test)]
mod testes_do_glb_grande {
    use super::*;
    use importador::recursos::SemRecursos;

    /// GLB pequeno com `malhas` malhas que apontam para os MESMOS acessores (um triângulo repetido por índice) e
    /// um nó por malha. Triângulos lidos: `malhas × triangulos_por_malha`. Monta o JSON e o binário à mão.
    fn glb_com_malhas_que_compartilham_acessores(
        malhas: usize,
        triangulos_por_malha: usize,
    ) -> Vec<u8> {
        // Posições: um triângulo (3 vértices de 3 floats), 36 bytes no começo do binário.
        let mut binario: Vec<u8> = Vec::new();
        for vertice in [[0.0f32, 0.0, 0.0], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0]] {
            for coordenada in vertice {
                binario.extend_from_slice(&coordenada.to_le_bytes());
            }
        }
        // Índices u32 0, 1, 2 repetidos: `triangulos_por_malha` triângulos (3 índices cada).
        let inicio_dos_indices = binario.len();
        for _ in 0..triangulos_por_malha {
            for indice in [0u32, 1, 2] {
                binario.extend_from_slice(&indice.to_le_bytes());
            }
        }
        let bytes_dos_indices = triangulos_por_malha * 3 * 4;
        let raizes: Vec<String> = (0..malhas).map(|m| m.to_string()).collect();
        let nos: Vec<String> = (0..malhas).map(|m| format!(r#"{{"mesh":{m}}}"#)).collect();
        let meshes: Vec<&str> = (0..malhas)
            .map(|_| r#"{"primitives":[{"attributes":{"POSITION":0},"indices":1}]}"#)
            .collect();
        let json = format!(
            r#"{{"asset":{{"version":"2.0"}},"scene":0,"scenes":[{{"nodes":[{}]}}],"nodes":[{}],"meshes":[{}],"accessors":[{{"bufferView":0,"componentType":5126,"count":3,"type":"VEC3","min":[0.0,0.0,0.0],"max":[1.0,1.0,0.0]}},{{"bufferView":1,"componentType":5125,"count":{},"type":"SCALAR"}}],"bufferViews":[{{"buffer":0,"byteOffset":0,"byteLength":36}},{{"buffer":0,"byteOffset":{},"byteLength":{}}}],"buffers":[{{"byteLength":{}}}]}}"#,
            raizes.join(","),
            nos.join(","),
            meshes.join(","),
            triangulos_por_malha * 3,
            inicio_dos_indices,
            bytes_dos_indices,
            binario.len()
        );
        let mut json_bytes = json.into_bytes();
        while !json_bytes.len().is_multiple_of(4) {
            json_bytes.push(b' ');
        }
        let mut bin = binario;
        while !bin.len().is_multiple_of(4) {
            bin.push(0);
        }
        let total = 12 + 8 + json_bytes.len() + 8 + bin.len();
        let mut glb = Vec::with_capacity(total);
        glb.extend_from_slice(b"glTF");
        glb.extend_from_slice(&2u32.to_le_bytes());
        glb.extend_from_slice(&(total as u32).to_le_bytes());
        glb.extend_from_slice(&(json_bytes.len() as u32).to_le_bytes());
        glb.extend_from_slice(b"JSON");
        glb.extend_from_slice(&json_bytes);
        glb.extend_from_slice(&(bin.len() as u32).to_le_bytes());
        glb.extend_from_slice(b"BIN\0");
        glb.extend_from_slice(&bin);
        glb
    }

    /// GLB de uma malha em faixa (`"mode":5`) com 4.200.002 índices u8, todos 200 (não há vértice 200 nos três
    /// da posição): anuncia 4.200.000 triângulos e tem uns 4 MB. Com o limite de fora (4 milhões) a leitura para
    /// na contagem; com o da versão limpa passa dela e para no primeiro triângulo, por índice fora do intervalo.
    /// Monta o JSON e o binário à mão.
    fn glb_faixa_grande_e_invalida() -> Vec<u8> {
        const INDICES: usize = 4_200_002;
        // Posições: três vértices de 3 floats, 36 bytes no começo do binário.
        let mut binario: Vec<u8> = Vec::new();
        for vertice in [[0.0f32, 0.0, 0.0], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0]] {
            for coordenada in vertice {
                binario.extend_from_slice(&coordenada.to_le_bytes());
            }
        }
        // Índices u8 de 1 byte cada, todos 200: fora dos três vértices.
        binario.resize(binario.len() + INDICES, 200);
        let bytes_do_binario = binario.len();
        let json = format!(
            r#"{{"asset":{{"version":"2.0"}},"scene":0,"scenes":[{{"nodes":[0]}}],"nodes":[{{"mesh":0}}],"meshes":[{{"primitives":[{{"attributes":{{"POSITION":0}},"indices":1,"mode":5}}]}}],"accessors":[{{"bufferView":0,"componentType":5126,"count":3,"type":"VEC3","min":[0.0,0.0,0.0],"max":[1.0,1.0,0.0]}},{{"bufferView":1,"componentType":5121,"count":{INDICES},"type":"SCALAR"}}],"bufferViews":[{{"buffer":0,"byteOffset":0,"byteLength":36}},{{"buffer":0,"byteOffset":36,"byteLength":{INDICES}}}],"buffers":[{{"byteLength":{bytes_do_binario}}}]}}"#
        );
        let mut json_bytes = json.into_bytes();
        while !json_bytes.len().is_multiple_of(4) {
            json_bytes.push(b' ');
        }
        let mut bin = binario;
        while !bin.len().is_multiple_of(4) {
            bin.push(0);
        }
        let total = 12 + 8 + json_bytes.len() + 8 + bin.len();
        let mut glb = Vec::with_capacity(total);
        glb.extend_from_slice(b"glTF");
        glb.extend_from_slice(&2u32.to_le_bytes());
        glb.extend_from_slice(&(total as u32).to_le_bytes());
        glb.extend_from_slice(&(json_bytes.len() as u32).to_le_bytes());
        glb.extend_from_slice(b"JSON");
        glb.extend_from_slice(&json_bytes);
        glb.extend_from_slice(&(bin.len() as u32).to_le_bytes());
        glb.extend_from_slice(b"BIN\0");
        glb.extend_from_slice(&bin);
        glb
    }

    #[test]
    #[cfg_attr(debug_assertions, ignore = "rodada diária: 4,2 milhões de triângulos")]
    fn item_da_biblioteca_com_4_2_milhoes_entra_e_o_mesmo_glb_de_fora_e_recusado() {
        let glb = glb_com_malhas_que_compartilham_acessores(42, 100_000);
        let sessao = crate::sessao::Sessao::nova();
        let pedido = sessao
            .pedido_de_importacao()
            .unwrap_or_else(|_| panic!("pedido de importação"));
        match pedido.preparar_objeto_da_biblioteca(
            &glb,
            "Bloco grande",
            "bloco.glb",
            None,
            &Acompanhamento::default(),
        ) {
            Ok(_) => {}
            Err(erro) => panic!("a biblioteca recusou o item de 4,2 milhões: {erro:?}"),
        }
        let pedido = sessao
            .pedido_de_importacao()
            .unwrap_or_else(|_| panic!("pedido de importação"));
        match pedido.preparar(&glb, "bloco.glb", &SemRecursos, &Acompanhamento::default()) {
            Err(erro) => assert!(
                format!("{erro:?}").contains("LimiteExcedido"),
                "o arquivo de fora devia ser recusado por triângulos: {erro:?}"
            ),
            Ok(_) => panic!("o arquivo de fora devia ser recusado com 4 milhões"),
        }
    }

    /// A releitura da versão limpa aceita 4,2 milhões de triângulos (42 malhas de 100 mil, com os mesmos
    /// acessores), e a leitura com o padrão de 4 milhões recusa o mesmo GLB. Quebra com `Opcoes::default()`.
    #[test]
    #[cfg_attr(debug_assertions, ignore = "rodada diária: 4,2 milhões de triângulos")]
    fn releitura_da_versao_limpa_le_4_2_milhoes_e_a_leitura_padrao_recusa() {
        let glb = glb_com_malhas_que_compartilham_acessores(42, 100_000);
        let cena = reler_versao_limpa(&glb, &Acompanhamento::default())
            .unwrap_or_else(|erro| panic!("a releitura da versão limpa recusou: {erro:?}"));
        assert_eq!(total_triangulos_visiveis(&cena), 4_200_000);
        match crate::leitura_de_modelo::ler(
            Formato::Glb,
            &glb,
            &SemRecursos,
            &opcoes_de_leitura(Formato::Glb, None),
            &Acompanhamento::default(),
        ) {
            Err(erro) => assert!(
                format!("{erro:?}").contains("LimiteExcedido"),
                "a leitura padrão devia recusar por triângulos: {erro:?}"
            ),
            Ok(_) => panic!("a leitura padrão devia recusar 4,2 milhões"),
        }
    }

    /// A releitura da versão limpa passa da contagem (4,2 milhões) e para no índice 200, fora dos três
    /// vértices; a leitura com o padrão de fora recusa o mesmo GLB por triângulos, na contagem.
    #[test]
    fn releitura_da_versao_limpa_usa_o_limite_da_versao_limpa() {
        let glb = glb_faixa_grande_e_invalida();
        match reler_versao_limpa(&glb, &Acompanhamento::default()) {
            Err(erro) => assert!(
                format!("{erro:?}").contains("IndiceForaDoIntervalo"),
                "a releitura da versão limpa devia parar no índice: {erro:?}"
            ),
            Ok(_) => panic!("a releitura da versão limpa devia recusar o índice 200"),
        }
        match crate::leitura_de_modelo::ler(
            Formato::Glb,
            &glb,
            &SemRecursos,
            &opcoes_de_leitura(Formato::Glb, None),
            &Acompanhamento::default(),
        ) {
            Err(erro) => assert!(
                format!("{erro:?}").contains("LimiteExcedido"),
                "a leitura padrão devia recusar por triângulos: {erro:?}"
            ),
            Ok(_) => panic!("a leitura padrão devia recusar 4,2 milhões de triângulos"),
        }
    }

    /// O item da biblioteca é lido com o limite da versão limpa (para no índice 200); o mesmo GLB de fora é
    /// recusado por triângulos. Quebra se `opcoes_de_origem` deixar de trocar o limite do item do programa.
    #[test]
    fn item_da_biblioteca_usa_o_limite_da_versao_limpa_e_o_de_fora_nao() {
        let glb = glb_faixa_grande_e_invalida();
        let sessao = crate::sessao::Sessao::nova();
        let pedido = sessao
            .pedido_de_importacao()
            .unwrap_or_else(|_| panic!("pedido de importação"));
        match pedido.preparar_objeto_da_biblioteca(
            &glb,
            "Bloco grande",
            "bloco.glb",
            None,
            &Acompanhamento::default(),
        ) {
            Err(erro) => assert!(
                format!("{erro:?}").contains("IndiceForaDoIntervalo"),
                "a biblioteca devia parar no índice 200: {erro:?}"
            ),
            Ok(_) => panic!("a biblioteca devia recusar o índice 200"),
        }
        let pedido = sessao
            .pedido_de_importacao()
            .unwrap_or_else(|_| panic!("pedido de importação"));
        match pedido.preparar(&glb, "bloco.glb", &SemRecursos, &Acompanhamento::default()) {
            Err(erro) => assert!(
                format!("{erro:?}").contains("LimiteExcedido"),
                "o arquivo de fora devia ser recusado por triângulos: {erro:?}"
            ),
            Ok(_) => panic!("o arquivo de fora devia ser recusado com 4,2 milhões"),
        }
    }

    /// Proteção rápida (sem montar o GLB de 4,2 milhões): a versão limpa aceita mais triângulos que o arquivo de
    /// fora, e o arquivo de fora continua no padrão abaixo de 4,1 milhões. Só confere os valores das funções:
    /// quem prova que cada caminho usa o limite certo são os testes `releitura_da_versao_limpa_usa_o_limite_da_versao_limpa`
    /// e `item_da_biblioteca_usa_o_limite_da_versao_limpa_e_o_de_fora_nao` (aqui) e `reabrir_o_projeto_usa_o_limite_da_versao_limpa`
    /// (em `limite_do_skp.rs`).
    #[test]
    fn a_versao_limpa_le_mais_triangulos_que_o_arquivo_de_fora() {
        assert!(opcoes_da_versao_limpa().limites.max_triangulos_lidos >= 4_200_000);
        assert!(
            opcoes_de_leitura(Formato::Glb, None)
                .limites
                .max_triangulos_lidos
                < 4_100_000
        );
    }
}
