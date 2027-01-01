//! Motor da "Faxina do projeto" (etapa Q8b).
//!
//! Executa, de forma determinística, cancelável e em uma única transação desfazível:
//! 1. Reexame de todos os blocos importados com as regras atuais (laudo novo só acrescenta
//!    achados; respeita `liberado_pela_pessoa`).
//! 2. Aplicação das correções automáticas pendentes (o bloco registra o arquivo recebido em
//!    `arquivo_original`, pela regra da troca de recurso).
//! 3. Conversão de blocos importados antes da quarentena (sem versão limpa GLB) para versão limpa
//!    pelo Q3 (`importador::escrita_glb::escrever_glb`) e troca do recurso, recalculando partes
//!    ocultas pela impressão — parte cuja impressão não confere continua visível e entra no
//!    relatório.
//! 4. Remoção de materiais, recursos, laudos e imagens sem citação (órfãos).
//! 5. Cálculo do caminho da cópia de segurança `<nome>.antes-da-faxina.axarq` ao lado do arquivo
//!    original (a gravação física fica na camada que detém o pacote `.axarq`).
//!
//! Entre os passos 3 e 4, os originais guardados (`recurso_original` com bytes na sessão): cada
//! malha com cena carregada ganha a impressão digital do arquivo que a pessoa trouxe (se não tinha)
//! e perde a ligação ao original; a malha sem cena mantém o original. O recurso sai no passo 4, se
//! nada mais o cita; conta em `originais_removidos`.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::path::{Path, PathBuf};

use importador::Acompanhamento;
use importador::cena::{Cena as CenaImportada, Eixo};
use inspecao::{Codigo, Correcao, Gravidade, Laudo, RegrasDeInspecao};
use modelo::{
    ChaveDoLaudo, Id, ImpressaoDaParte, Material, ObjetoMalha, ParteDaMalha, Projeto, Quarentena,
    Recurso, Transformacao, VistaProjeto,
};
use vista3d::{ChaveCena, impressao_confere, impressao_da_parte, rotacao_do_eixo_para_cima};

use crate::peso::{formatar_mb, peso_do_projeto};
use crate::recurso_arquivo::hash_sha256;
use crate::sessao::quarentena::mesclar_laudo_aditivo;
use crate::sessao::{ArquivosDoRecurso, Sessao};

/// Por que a faxina do projeto falhou ou foi interrompida. O projeto **não** sofre alterações
/// parciais em nenhum caso de erro.
#[derive(Debug)]
pub enum ErroFaxina {
    /// O projeto está aberto só para leitura.
    SomenteLeitura,
    /// A pessoa cancelou a faxina antes do término (nenhuma alteração foi aplicada).
    Cancelada,
    /// Falha ao gerar ou reler a versão limpa GLB de um bloco.
    VersaoLimpa { nome: String, motivo: String },
    /// O projeto recusou a transação única da faxina.
    Projeto(modelo::Erro),
    /// Erro ao gravar a cópia de segurança ou o projeto limpo no disco.
    Gravacao(String),
    /// O projeto mudou (edição, desfazer ou refazer) depois que o plano foi calculado: o plano
    /// não é aplicado, para não sobrescrever a mudança. Nada foi alterado.
    ProjetoMudou,
    /// Uma parte isolada à mão não foi achada na versão limpa (a compactação mudou os índices dos
    /// nós). Manter o índice antigo isolaria outro nó, e soltá-la não cabe à faxina: nada foi
    /// alterado.
    ParteIsoladaSemCorrespondencia { nome: String, parte: ParteDaMalha },
}

impl std::fmt::Display for ErroFaxina {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            ErroFaxina::SomenteLeitura => {
                f.write_str("o projeto está aberto só para leitura: não dá para fazer a faxina")
            }
            ErroFaxina::Cancelada => {
                f.write_str("a faxina foi cancelada e nenhuma alteração foi aplicada")
            }
            ErroFaxina::VersaoLimpa { nome, motivo } => {
                write!(
                    f,
                    "não foi possível gerar a versão limpa de {nome}: {motivo}"
                )
            }
            ErroFaxina::Projeto(e) => write!(f, "o projeto recusou a faxina: {e}"),
            ErroFaxina::Gravacao(motivo) => write!(f, "erro ao salvar a faxina: {motivo}"),
            ErroFaxina::ProjetoMudou => f.write_str(
                "o projeto mudou enquanto a faxina calculava (edição, desfazer, refazer ou troca de projeto); nada foi alterado: rode a faxina de novo",
            ),
            ErroFaxina::ParteIsoladaSemCorrespondencia { nome, .. } => write!(
                f,
                "uma parte isolada de {nome} não foi achada na versão limpa; a faxina não foi aplicada e nada foi alterado. Tire o isolamento dessa parte e rode a faxina de novo"
            ),
        }
    }
}

impl std::error::Error for ErroFaxina {}

/// Uma parte que estava oculta num bloco e cuja impressão não conferiu após a conversão para a
/// versão limpa (permaneceu visível por segurança).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ParteQueNaoConferiu {
    /// Bloco importado afetado.
    pub objeto: Id<ObjetoMalha>,
    /// Nome do bloco para exibição no relatório.
    pub nome_bloco: String,
    /// Parte cuja impressão não conferiu.
    pub parte: ParteDaMalha,
}

/// Estimativa prévia do que a faxina vai fazer e quanto deve economizar, calculada sem alterar o
/// projeto (usando [`peso_do_projeto`] do Q8a).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EstimativaDaFaxina {
    /// Tamanho estimado atual do projeto em bytes (incluindo órfãos presentes).
    pub bytes_atuais: u64,
    /// Tamanho estimado após a faxina em bytes.
    pub bytes_depois_estimado: u64,
    /// Economia estimada em bytes.
    pub economia_estimada_bytes: u64,
    /// Quantidade de blocos importados que serão reexaminados com as regras atuais.
    pub blocos_para_reexaminar: usize,
    /// Quantidade de blocos com correções automáticas pendentes estimadas.
    pub blocos_com_correcoes_automaticas: usize,
    /// Quantidade de blocos importados antes da quarentena (sem versão limpa GLB).
    pub blocos_sem_versao_limpa: usize,
    /// Malhas com cena carregada cujo recurso em uso não é `glb` (arquivo cru). Só informa: não
    /// entra em `tem_trabalho`, no resumo nem na economia.
    pub blocos_com_arquivo_cru: usize,
    /// Quantidade de recursos sem citação (incluindo imagens de materiais órfãos).
    pub recursos_orfaos: usize,
    /// Quantidade de materiais sem citação no projeto.
    pub materiais_orfaos: usize,
    /// Quantidade de laudos sem citação na sessão.
    pub laudos_orfaos: usize,
    /// Quantidade de imagens de catálogo sem citação.
    pub imagens_orfas: usize,
    /// Quantos originais guardados (`recurso_original` com bytes, só citado por ele) a faxina tira.
    pub originais_guardados: usize,
    /// Bytes desses originais; já estão dentro de `bytes_atuais`.
    pub bytes_originais: u64,
    /// Quantos originais a faxina mantém: a versão em uso de bloco sem cena carregada não foi aberta.
    /// Não entra em `tem_trabalho` nem na economia estimada.
    pub originais_mantidos: usize,
}

impl EstimativaDaFaxina {
    /// Diz se há qualquer ação prevista pela faxina.
    pub fn tem_trabalho(&self) -> bool {
        self.blocos_para_reexaminar > 0
            || self.blocos_com_correcoes_automaticas > 0
            || self.blocos_sem_versao_limpa > 0
            || self.recursos_orfaos > 0
            || self.materiais_orfaos > 0
            || self.laudos_orfaos > 0
            || self.imagens_orfas > 0
            || self.originais_guardados > 0
    }

    /// Frases curtas em português simples descrevendo o que a faxina vai fazer.
    pub fn linhas_resumo(&self) -> Vec<String> {
        let mut linhas = Vec::new();
        if self.blocos_para_reexaminar > 0 {
            linhas.push(format!(
                "Reexaminar {} {} com as regras atuais",
                self.blocos_para_reexaminar,
                plural(self.blocos_para_reexaminar, "bloco", "blocos")
            ));
        }
        if self.blocos_com_correcoes_automaticas > 0 {
            linhas.push(format!(
                "Aplicar correções automáticas em {} {}",
                self.blocos_com_correcoes_automaticas,
                plural(self.blocos_com_correcoes_automaticas, "bloco", "blocos")
            ));
        }
        if self.blocos_sem_versao_limpa > 0 {
            linhas.push(format!(
                "Converter {} {} antigos para versão limpa",
                self.blocos_sem_versao_limpa,
                plural(self.blocos_sem_versao_limpa, "bloco", "blocos")
            ));
        }
        if self.originais_guardados > 0 {
            linhas.push(format!(
                "Tirar {} {} (cerca de {} MB)",
                self.originais_guardados,
                plural(
                    self.originais_guardados,
                    "original guardado",
                    "originais guardados"
                ),
                formatar_mb(self.bytes_originais)
            ));
        }
        if self.originais_mantidos > 0 {
            linhas.push(match self.originais_mantidos {
                1 => "Manter 1 original: a versão em uso do bloco não foi aberta".to_owned(),
                n => format!("Manter {n} originais: a versão em uso dos blocos não foi aberta"),
            });
        }
        let total_orfaos =
            self.recursos_orfaos + self.materiais_orfaos + self.laudos_orfaos + self.imagens_orfas;
        if total_orfaos > 0 {
            let mut partes = Vec::new();
            if self.recursos_orfaos > 0 {
                partes.push(format!(
                    "{} {}",
                    self.recursos_orfaos,
                    plural(self.recursos_orfaos, "recurso", "recursos")
                ));
            }
            if self.materiais_orfaos > 0 {
                partes.push(format!(
                    "{} {}",
                    self.materiais_orfaos,
                    plural(self.materiais_orfaos, "material", "materiais")
                ));
            }
            if self.laudos_orfaos > 0 {
                partes.push(format!(
                    "{} {}",
                    self.laudos_orfaos,
                    plural(self.laudos_orfaos, "laudo", "laudos")
                ));
            }
            if self.imagens_orfas > 0 {
                partes.push(format!(
                    "{} {}",
                    self.imagens_orfas,
                    plural(self.imagens_orfas, "imagem", "imagens")
                ));
            }
            linhas.push(format!("Remover sobras sem uso: {}", partes.join(", ")));
        }
        if linhas.is_empty() {
            linhas.push("O projeto já está limpo e em dia.".to_owned());
        }
        linhas
    }

    /// Texto curto da economia estimada (ex.: `"Economia estimada: cerca de 4,2 MB"`).
    pub fn texto_economia(&self) -> String {
        if self.economia_estimada_bytes == 0 {
            format!(
                "Tamanho atual: cerca de {} MB (economia estimada pequena)",
                formatar_mb(self.bytes_atuais)
            )
        } else {
            format!(
                "De cerca de {} MB para cerca de {} MB (economia estimada de {} MB)",
                formatar_mb(self.bytes_atuais),
                formatar_mb(self.bytes_depois_estimado),
                formatar_mb(self.economia_estimada_bytes)
            )
        }
    }
}

/// Relatório final devolvido ao término da faxina do projeto.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RelatorioDaFaxina {
    /// Tamanho estimado (ou real) do projeto antes da faxina, em bytes.
    pub bytes_antes: u64,
    /// Tamanho estimado (ou real) do projeto depois da faxina, em bytes.
    pub bytes_depois: u64,
    /// Quantidade de blocos corrigidos ou convertidos para versão limpa.
    pub blocos_corrigidos: usize,
    /// Quantidade de blocos isolados em quarentena (inteira ou parcial) pela faxina.
    pub blocos_isolados: usize,
    /// Partes ocultas cuja impressão não conferiu após a conversão para versão limpa
    /// (continuam visíveis por segurança).
    pub partes_que_nao_conferiram: Vec<ParteQueNaoConferiu>,
    /// Quantidade de recursos órfãos removidos da tabela de recursos.
    pub recursos_removidos: usize,
    /// Quantidade de originais guardados tirados (recurso que só o `recurso_original` citava).
    /// Não conta em `recursos_removidos`.
    pub originais_removidos: usize,
    /// Quantos originais a faxina manteve (a versão em uso do bloco não foi aberta), calculado antes
    /// da transação.
    pub originais_mantidos: usize,
    /// Quantidade de materiais órfãos removidos da tabela de materiais.
    pub materiais_removidos: usize,
    /// Quantidade de laudos órfãos removidos.
    pub laudos_removidos: usize,
    /// Quantidade de imagens de catálogo órfãs removidas.
    pub imagens_removidas: usize,
    /// Caminho da cópia de segurança `<nome>.antes-da-faxina.axarq`, quando o projeto tem arquivo.
    pub caminho_copia_seguranca: Option<PathBuf>,
}

impl RelatorioDaFaxina {
    /// Bytes efetivamente economizados (`bytes_antes - bytes_depois`, saturando em zero).
    pub fn bytes_economizados(&self) -> u64 {
        self.bytes_antes.saturating_sub(self.bytes_depois)
    }

    /// Resumo em uma frase do antes e depois em MB.
    pub fn texto_tamanho(&self) -> String {
        format!(
            "De {} MB para {} MB (economia de {} MB)",
            formatar_mb(self.bytes_antes),
            formatar_mb(self.bytes_depois),
            formatar_mb(self.bytes_economizados())
        )
    }
}

/// Calcula o caminho da cópia de segurança `<nome>.antes-da-faxina.axarq` ao lado de
/// `caminho_original`.
pub fn caminho_copia_seguranca(caminho_original: &Path) -> PathBuf {
    let pasta = caminho_original.parent().unwrap_or_else(|| Path::new(""));
    let extensao_e_axarq = caminho_original
        .extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| e.eq_ignore_ascii_case("axarq"));
    let base = if extensao_e_axarq {
        caminho_original
            .file_stem()
            .and_then(|s| s.to_str())
            .filter(|s| !s.is_empty())
            .unwrap_or("projeto")
            .to_owned()
    } else {
        caminho_original
            .file_name()
            .and_then(|s| s.to_str())
            .filter(|s| !s.is_empty())
            .unwrap_or("projeto")
            .to_owned()
    };
    pasta.join(format!("{base}.antes-da-faxina.axarq"))
}

/// Caminho livre para a cópia de segurança: `<nome>.antes-da-faxina.axarq` e, se já existir, a
/// numeração `<nome>.antes-da-faxina-2.axarq`, `-3`, ... Nunca sobrescreve a cópia de uma faxina
/// anterior.
pub fn caminho_copia_seguranca_livre(caminho_original: &Path) -> PathBuf {
    let base = caminho_copia_seguranca(caminho_original);
    if !base.exists() {
        return base;
    }
    let pasta = base.parent().map(Path::to_path_buf).unwrap_or_default();
    let stem = base
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("projeto")
        .to_owned();
    let mut n = 2usize;
    loop {
        let candidato = pasta.join(format!("{stem}-{n}.axarq"));
        if !candidato.exists() {
            return candidato;
        }
        n += 1;
    }
}

/// Estima o que a faxina vai fazer e quanto deve economizar (com as regras padrão), sem alterar o
/// projeto.
pub fn estimar_faxina(sessao: &Sessao) -> EstimativaDaFaxina {
    estimar_faxina_com_regras(sessao, &RegrasDeInspecao::padrao())
}

/// Estima a faxina usando a tabela de regras informada, sem alterar o projeto.
pub fn estimar_faxina_com_regras(sessao: &Sessao, regras: &RegrasDeInspecao) -> EstimativaDaFaxina {
    let projeto = sessao.projeto();
    let peso = peso_do_projeto(sessao);

    let mat_citados = projeto.vista().materiais_referenciados();
    let mat_orfaos: BTreeSet<Id<Material>> = projeto
        .materiais()
        .iter()
        .map(|(id, _)| id)
        .filter(|id| !mat_citados.contains(id))
        .collect();

    let rec_citados_ativos = recursos_citados_com_materiais_ativos(projeto.vista(), &mat_orfaos);
    let rec_orfaos: Vec<Id<Recurso>> = projeto
        .recursos()
        .iter()
        .map(|(id, _)| id)
        .filter(|id| !rec_citados_ativos.contains(id))
        .collect();

    let mut bytes_recursos_orfaos = 0u64;
    let mut imagens_orfas = 0usize;
    for &id_rec in &rec_orfaos {
        let tam = tamanho_recurso(sessao, id_rec);
        bytes_recursos_orfaos = bytes_recursos_orfaos.saturating_add(tam);
        if sessao.imagens_do_catalogo().contains_key(&id_rec) {
            imagens_orfas += 1;
        }
    }
    // Imagens presentes no mapa de catálogo cujo recurso nem existe mais na tabela.
    for &id_img in sessao.imagens_do_catalogo().keys() {
        if !projeto.recursos().contem(id_img) {
            imagens_orfas += 1;
        }
    }

    let laudos_citados: BTreeSet<String> = projeto
        .malhas()
        .iter()
        .filter_map(|(_, m)| m.laudo.as_ref().map(ChaveDoLaudo::nome_arquivo))
        .collect();
    let mut laudos_orfaos = 0usize;
    let mut bytes_laudos_orfaos = 0u64;
    for (nome, bytes) in sessao.laudos() {
        if !laudos_citados.contains(nome) {
            laudos_orfaos += 1;
            bytes_laudos_orfaos = bytes_laudos_orfaos.saturating_add(bytes.len() as u64);
        }
    }

    let mut blocos_para_reexaminar = 0usize;
    let mut blocos_com_correcoes_automaticas = 0usize;
    let mut blocos_sem_versao_limpa = 0usize;
    let mut blocos_com_arquivo_cru = 0usize;

    let peso_por_recurso: HashMap<Id<Recurso>, &crate::peso::PesoDoBloco> =
        peso.blocos.iter().map(|b| (b.recurso, b)).collect();
    let mut recursos_com_economia_textura = BTreeSet::new();
    // Recurso que uma referência usa fica no projeto de qualquer jeito: não conta economia.
    let recursos_de_referencia: BTreeSet<Id<Recurso>> = projeto
        .malhas()
        .iter()
        .filter(|(id, _)| sessao.e_do_arquiteto(*id))
        .map(|(_, m)| m.recurso)
        .collect();
    let mut economia_blocos = 0u64;

    for (id_obj, objeto) in projeto.malhas().iter() {
        // O modelo do arquiteto não entra na conta da faxina.
        if sessao.e_do_arquiteto(id_obj) {
            continue;
        }
        let chave_cena = ChaveCena::do_objeto(objeto);
        let Some(cena) = sessao.cenas_importadas().get(&chave_cena) else {
            continue;
        };
        blocos_para_reexaminar += 1;
        if projeto
            .obter(objeto.recurso)
            .is_some_and(|r| !r.extensao.eq_ignore_ascii_case("glb"))
        {
            blocos_com_arquivo_cru += 1;
        }

        let sem_versao_limpa = bloco_sem_versao_limpa(projeto, objeto);
        if sem_versao_limpa {
            blocos_sem_versao_limpa += 1;
        }

        let laudo_conhecido = sessao
            .laudos_pendentes()
            .get(&id_obj)
            .map(|p| p.laudo.clone())
            .or_else(|| sessao.laudo_do_objeto(id_obj));

        let tem_auto = match &laudo_conhecido {
            Some(l) if l.versao_das_regras >= regras.versao => {
                l.achados.iter().any(|a| a.correcao == Correcao::Automatica)
            }
            _ => {
                // Heurística leve (sem rodar o exame completo pesado na estimativa):
                // ocorrências corrigíveis ou texturas acima do limite B11.
                !cena.ocorrencias.is_empty()
                    || peso_por_recurso
                        .get(&objeto.recurso)
                        .is_some_and(|b| b.tem_textura_reduzivel)
            }
        };
        if tem_auto {
            blocos_com_correcoes_automaticas += 1;
        }

        if let Some(bloco_peso) = peso_por_recurso.get(&objeto.recurso)
            && bloco_peso.tem_textura_reduzivel
            && !recursos_de_referencia.contains(&objeto.recurso)
            && recursos_com_economia_textura.insert(objeto.recurso)
        {
            // Estimativa conservadora: redução de texturas gigantes costuma economizar ~50%.
            economia_blocos = economia_blocos.saturating_add(bloco_peso.bytes_textura / 2);
        }
    }

    // `peso.bytes_do_arquivo_estimado` conta apenas recursos citados e laudos citados;
    // somamos os órfãos atualmente presentes no projeto/sessão para o total pré-faxina.
    let bytes_orfaos = bytes_recursos_orfaos.saturating_add(bytes_laudos_orfaos);
    let bytes_atuais = peso.bytes_do_arquivo_estimado.saturating_add(bytes_orfaos);
    let economia_estimada_bytes = bytes_orfaos
        .saturating_add(peso.bytes_originais)
        .saturating_add(economia_blocos)
        .min(bytes_atuais);
    let bytes_depois_estimado = bytes_atuais.saturating_sub(economia_estimada_bytes);

    EstimativaDaFaxina {
        bytes_atuais,
        bytes_depois_estimado,
        economia_estimada_bytes,
        blocos_para_reexaminar,
        blocos_com_correcoes_automaticas,
        blocos_sem_versao_limpa,
        blocos_com_arquivo_cru,
        recursos_orfaos: rec_orfaos.len(),
        materiais_orfaos: mat_orfaos.len(),
        laudos_orfaos,
        originais_guardados: peso.originais_guardados,
        bytes_originais: peso.bytes_originais,
        originais_mantidos: crate::peso::originais_mantidos(sessao),
        imagens_orfas,
    }
}

/// Snapshot imutável da sessão para calcular a faxina em segundo plano (seguro entre threads,
/// sem segurar `&mut Sessao` e garantindo cancelamento sem alterações parciais).
pub struct SnapshotDaFaxina {
    bytes_antes: u64,
    /// Versão do projeto no momento do instantâneo (ver [`Sessao::versao_do_projeto`]).
    versao_do_projeto: u64,
    /// Sessão do projeto no momento do instantâneo (ver [`Sessao::identidade`]).
    identidade_sessao: u64,
    regras: RegrasDeInspecao,
    grupos: Vec<GrupoDeFaxina>,
}

struct GrupoDeFaxina {
    recurso_antigo: Id<Recurso>,
    extensao_antiga: String,
    nome_base: String,
    hash_antigo: String,
    mm_por_unidade_objeto: Option<f64>,
    cena: CenaImportada,
    objetos: Vec<ObjetoNoSnapshot>,
}

struct ObjetoNoSnapshot {
    id: Id<ObjetoMalha>,
    nome: String,
    posicao: Transformacao,
    partes_ocultas: Vec<ParteDaMalha>,
    impressoes_das_partes: Vec<ImpressaoDaParte>,
    partes_em_quarentena: Vec<ParteDaMalha>,
    impressoes_das_partes_em_quarentena: Vec<ImpressaoDaParte>,
    quarentena: Option<Quarentena>,
    liberado_pela_pessoa: bool,
    laudo_anterior: Option<Laudo>,
    sem_versao_limpa: bool,
}

/// Resultado calculado (em segundo plano ou síncrono) pronto para ser aplicado à sessão em uma
/// única transação atômica.
pub struct PlanoDaFaxina {
    bytes_antes: u64,
    /// Versão do projeto em que o plano foi calculado; a aplicação recusa se ela mudou.
    versao_do_projeto: u64,
    /// Sessão do projeto em que o plano foi calculado: um plano de outro projeto não é aplicado,
    /// mesmo com a mesma versão (o contador começa em 0 em toda sessão).
    identidade_sessao: u64,
    novos_recursos: Vec<NovoRecursoLimpo>,
    atualizacoes_objetos: Vec<AtualizacaoDeObjeto>,
    laudos_novos: BTreeMap<String, Vec<u8>>,
    blocos_corrigidos: usize,
    blocos_isolados: usize,
    partes_que_nao_conferiram: Vec<ParteQueNaoConferiu>,
}

struct NovoRecursoLimpo {
    hash: String,
    nome_arquivo: String,
    glb_bytes: Vec<u8>,
    cena_limpa: CenaImportada,
}

struct AtualizacaoDeObjeto {
    id: Id<ObjetoMalha>,
    /// `Some(hash)` quando o objeto deve apontar para o novo recurso GLB limpo de hash `hash`.
    novo_hash_recurso: Option<String>,
    /// `true` quando o bloco troca de recurso. O registro do arquivo recebido não está no plano
    /// (os bytes estão na sessão): sai de `Sessao::registro_ao_trocar_recurso`, na aplicação.
    troca_de_recurso: bool,
    limpar_mm_por_unidade: bool,
    nova_posicao: Option<Transformacao>,
    nova_chave_laudo: ChaveDoLaudo,
    novas_partes_ocultas: Vec<ParteDaMalha>,
    novas_impressoes_ocultas: Vec<ImpressaoDaParte>,
    nova_quarentena: Option<Quarentena>,
    novas_partes_quarentena: Vec<ParteDaMalha>,
    novas_impressoes_quarentena: Vec<ImpressaoDaParte>,
}

/// Captura um [`SnapshotDaFaxina`] imutável da sessão para cálculo em segundo plano.
pub fn preparar_snapshot_faxina(
    sessao: &Sessao,
    regras: RegrasDeInspecao,
) -> Result<SnapshotDaFaxina, ErroFaxina> {
    if sessao.somente_leitura() {
        return Err(ErroFaxina::SomenteLeitura);
    }
    let estimativa = estimar_faxina_com_regras(sessao, &regras);
    let projeto = sessao.projeto();

    // Agrupa objetos por (recurso, mm_por_unidade) em ordem determinística.
    let mut por_chave: BTreeMap<ChaveCena, Vec<(Id<ObjetoMalha>, &ObjetoMalha)>> = BTreeMap::new();
    for (id, obj) in projeto.malhas().iter() {
        // O modelo do arquiteto fica de fora: a faxina não o toca.
        if sessao.e_do_arquiteto(id) {
            continue;
        }
        let chave = ChaveCena::do_objeto(obj);
        if sessao.cenas_importadas().contains_key(&chave) {
            por_chave.entry(chave).or_default().push((id, obj));
        }
    }

    let mut grupos = Vec::with_capacity(por_chave.len());
    for (chave, lista) in por_chave {
        let Some(cena) = sessao
            .cenas_importadas()
            .get(&chave)
            .map(|c| c.as_ref().clone())
        else {
            continue;
        };
        let Some((_, primeiro)) = lista.first() else {
            continue;
        };
        let recurso_antigo = primeiro.recurso;
        let mm_por_unidade_objeto = primeiro.mm_por_unidade;
        let Some(rec) = projeto.obter(recurso_antigo) else {
            continue;
        };
        let nome_base = std::path::Path::new(&rec.nome_original)
            .file_stem()
            .and_then(|s| s.to_str())
            .filter(|s| !s.is_empty())
            .map_or_else(|| primeiro.nome.clone(), str::to_owned);

        let mut objetos = Vec::with_capacity(lista.len());
        for (id_obj, obj) in lista {
            objetos.push(ObjetoNoSnapshot {
                id: id_obj,
                nome: obj.nome.clone(),
                posicao: obj.posicao,
                partes_ocultas: obj.partes_ocultas.clone(),
                impressoes_das_partes: obj.impressoes_das_partes.clone(),
                partes_em_quarentena: obj.partes_em_quarentena.clone(),
                impressoes_das_partes_em_quarentena: obj
                    .impressoes_das_partes_em_quarentena
                    .clone(),
                quarentena: obj.quarentena.clone(),
                liberado_pela_pessoa: obj.liberado_pela_pessoa,
                laudo_anterior: sessao.laudo_do_objeto(id_obj),
                sem_versao_limpa: bloco_sem_versao_limpa(projeto, obj),
            });
        }

        grupos.push(GrupoDeFaxina {
            recurso_antigo,
            extensao_antiga: rec.extensao.clone(),
            nome_base,
            hash_antigo: rec.hash.clone(),
            mm_por_unidade_objeto,
            cena,
            objetos,
        });
    }

    Ok(SnapshotDaFaxina {
        bytes_antes: estimativa.bytes_atuais,
        versao_do_projeto: sessao.versao_do_projeto(),
        identidade_sessao: sessao.identidade(),
        regras,
        grupos,
    })
}

/// Executa o cálculo pesado da faxina (passos 1, 2 e 3) sobre o `snapshot`, reportando progresso e
/// respeitando cancelamento via `acomp`. Não toca no projeto nem na sessão.
pub fn calcular_plano_faxina(
    snapshot: SnapshotDaFaxina,
    acomp: &Acompanhamento,
) -> Result<PlanoDaFaxina, ErroFaxina> {
    if acomp.cancelado() {
        return Err(ErroFaxina::Cancelada);
    }

    let total_grupos = snapshot.grupos.len();
    let versao_do_projeto = snapshot.versao_do_projeto;
    let identidade_sessao = snapshot.identidade_sessao;
    let mut novos_recursos_por_hash: BTreeMap<String, NovoRecursoLimpo> = BTreeMap::new();
    let mut atualizacoes_objetos = Vec::new();
    let mut laudos_novos: BTreeMap<String, Vec<u8>> = BTreeMap::new();
    let mut blocos_corrigidos = 0usize;
    let mut blocos_isolados = 0usize;
    let mut partes_que_nao_conferiram = Vec::new();

    for (idx, grupo) in snapshot.grupos.into_iter().enumerate() {
        if acomp.cancelado() {
            return Err(ErroFaxina::Cancelada);
        }
        let nome_exibicao = grupo
            .objetos
            .first()
            .map_or_else(|| grupo.nome_base.clone(), |o| o.nome.clone());
        acomp.rotulo(&format!(
            "Examinando bloco {} de {}: {}",
            idx + 1,
            total_grupos,
            nome_exibicao
        ));
        if total_grupos > 0 {
            let inicio = idx as f64 / total_grupos as f64;
            let meio = (idx as f64 + 0.5) / total_grupos as f64;
            acomp.trecho(inicio, meio);
        }

        // Passo 1: Reexaminar o bloco com as regras atuais.
        let laudo_exame = inspecao::inspecionar_acompanhado(
            &grupo.cena,
            &grupo.cena.ocorrencias,
            &snapshot.regras,
            acomp,
        );
        if acomp.cancelado() {
            return Err(ErroFaxina::Cancelada);
        }

        // Passo 2: Aplicar correções automáticas pendentes.
        let tem_auto = laudo_exame
            .achados
            .iter()
            .any(|a| a.correcao == Correcao::Automatica);
        let (cena_apos_correcao, correcoes_feitas) = if tem_auto {
            inspecao::corrigir(&grupo.cena, &laudo_exame, &snapshot.regras)
        } else {
            (grupo.cena.clone(), Vec::new())
        };
        if acomp.cancelado() {
            return Err(ErroFaxina::Cancelada);
        }

        let houve_correcao = !correcoes_feitas.is_empty();
        let deslocamento_b07_mm = extrair_deslocamento_b07(&correcoes_feitas);

        // Passo 3: Se houve correção OU algum objeto do grupo ainda não tem versão limpa GLB,
        // gerar versão limpa pelo Q3 (`escrever_glb`) e reler.
        let precisa_versao_limpa = houve_correcao
            || grupo.extensao_antiga != "glb"
            || grupo.objetos.iter().any(|o| o.sem_versao_limpa);

        if total_grupos > 0 {
            let meio = (idx as f64 + 0.5) / total_grupos as f64;
            let fim = (idx as f64 + 1.0) / total_grupos as f64;
            acomp.trecho(meio, fim);
        }

        let (cena_final, novo_hash_glb, laudo_da_cena_final) = if precisa_versao_limpa {
            acomp.rotulo(&format!(
                "Gerando versão limpa ({} de {}): {}",
                idx + 1,
                total_grupos,
                nome_exibicao
            ));
            let cena_para_glb = normalizar_eixo_para_glb(&cena_apos_correcao);
            let glb_bytes = importador::escrita_glb::escrever_glb(&cena_para_glb).map_err(|e| {
                ErroFaxina::VersaoLimpa {
                    nome: nome_exibicao.clone(),
                    motivo: e.to_string(),
                }
            })?;
            if acomp.cancelado() {
                return Err(ErroFaxina::Cancelada);
            }
            let cena_limpa =
                crate::importacao::reler_versao_limpa(&glb_bytes, acomp).map_err(|e| {
                    if acomp.cancelado() {
                        ErroFaxina::Cancelada
                    } else {
                        ErroFaxina::VersaoLimpa {
                            nome: nome_exibicao.clone(),
                            motivo: format!("erro ao reler GLB limpo: {e}"),
                        }
                    }
                })?;
            if acomp.cancelado() {
                return Err(ErroFaxina::Cancelada);
            }
            let hash = hash_sha256(&glb_bytes);
            let laudo_limpo = inspecao::inspecionar_acompanhado(
                &cena_limpa,
                &cena_limpa.ocorrencias,
                &snapshot.regras,
                acomp,
            );
            if acomp.cancelado() {
                return Err(ErroFaxina::Cancelada);
            }
            let nome_glb = format!("{}.glb", grupo.nome_base);
            novos_recursos_por_hash
                .entry(hash.clone())
                .or_insert_with(|| NovoRecursoLimpo {
                    hash: hash.clone(),
                    nome_arquivo: nome_glb,
                    glb_bytes,
                    cena_limpa: cena_limpa.clone(),
                });
            (cena_limpa, Some(hash), laudo_limpo)
        } else {
            (grupo.cena.clone(), None, laudo_exame)
        };

        let trocou_recurso = novo_hash_glb
            .as_deref()
            .is_some_and(|h| h != grupo.hash_antigo || grupo.extensao_antiga != "glb");

        for obj in grupo.objetos {
            if acomp.cancelado() {
                return Err(ErroFaxina::Cancelada);
            }

            // Laudo final: quando o recurso não mudou (mesmo arquivo), preserva aditivamente os
            // achados anteriores ("laudo novo só acrescenta achados"). Quando o recurso foi
            // substituído pela versão limpa, o laudo reflete a versão limpa (preservando
            // aditivamente apenas se o hash resultante for o mesmo do anterior).
            let laudo_final = match &obj.laudo_anterior {
                Some(anterior) if !trocou_recurso => {
                    let (mesclado, _) =
                        mesclar_laudo_aditivo(anterior, laudo_da_cena_final.clone());
                    mesclado
                }
                _ => laudo_da_cena_final.clone(),
            };

            let hash_final = novo_hash_glb
                .clone()
                .unwrap_or_else(|| grupo.hash_antigo.clone());
            let mm_final = if novo_hash_glb.is_some() {
                cena_final.mm_por_unidade
            } else {
                grupo
                    .mm_por_unidade_objeto
                    .unwrap_or(grupo.cena.mm_por_unidade)
            };
            let nova_chave_laudo = ChaveDoLaudo {
                hash_recurso: hash_final,
                mm_por_unidade: mm_final,
                versao_regras: snapshot.regras.versao,
            };
            if let Ok(bytes_laudo) = serde_json::to_vec_pretty(&laudo_final) {
                laudos_novos.insert(nova_chave_laudo.nome_arquivo(), bytes_laudo);
            }

            // Recalcula partes ocultas pela impressão quando houve troca/conversão de recurso.
            let (novas_partes_ocultas, novas_impressoes_ocultas, nao_conferiram) =
                if novo_hash_glb.is_some() {
                    recalcular_partes_ocultas(
                        obj.id,
                        &obj.nome,
                        &grupo.cena,
                        &cena_final,
                        &obj.partes_ocultas,
                        &obj.impressoes_das_partes,
                    )
                } else {
                    (
                        obj.partes_ocultas.clone(),
                        obj.impressoes_das_partes.clone(),
                        Vec::new(),
                    )
                };
            partes_que_nao_conferiram.extend(nao_conferiram);

            // Quarentena a partir do laudo final, sempre respeitando `liberado_pela_pessoa`.
            let (nova_quarentena, novas_partes_quarentena, novas_impressoes_quarentena, isolado) =
                calcular_quarentena_do_objeto(
                    &obj,
                    &laudo_final,
                    &grupo.cena,
                    &cena_final,
                    novo_hash_glb.is_some(),
                )?;
            if isolado {
                blocos_isolados += 1;
            }
            if houve_correcao || obj.sem_versao_limpa {
                blocos_corrigidos += 1;
            }

            // Se B07 recentrou a malha, compensa na posição do objeto para manter o mundo igual.
            let nova_posicao = deslocamento_b07_mm
                .map(|centro_mm| compensar_deslocamento_b07(&obj.posicao, &grupo.cena, centro_mm));

            // Remove de partes_ocultas qualquer parte que entrou em quarentena (prevalece quarentena).
            let conj_quar: BTreeSet<ParteDaMalha> =
                novas_partes_quarentena.iter().copied().collect();
            let ocultas_filtradas: Vec<ParteDaMalha> = novas_partes_ocultas
                .into_iter()
                .filter(|p| !conj_quar.contains(p))
                .collect();
            let imp_ocultas_filtradas: Vec<ImpressaoDaParte> = novas_impressoes_ocultas
                .into_iter()
                .filter(|i| !conj_quar.contains(&i.parte))
                .collect();

            atualizacoes_objetos.push(AtualizacaoDeObjeto {
                id: obj.id,
                novo_hash_recurso: novo_hash_glb.clone(),
                troca_de_recurso: trocou_recurso,
                limpar_mm_por_unidade: novo_hash_glb.is_some(),
                nova_posicao,
                nova_chave_laudo,
                novas_partes_ocultas: ocultas_filtradas,
                novas_impressoes_ocultas: imp_ocultas_filtradas,
                nova_quarentena,
                novas_partes_quarentena,
                novas_impressoes_quarentena,
            });
        }
        let _ = grupo.recurso_antigo;
    }

    acomp.rotulo("Finalizando limpeza do projeto…");
    acomp.trecho(0.0, 1.0);
    if acomp.cancelado() {
        return Err(ErroFaxina::Cancelada);
    }

    Ok(PlanoDaFaxina {
        bytes_antes: snapshot.bytes_antes,
        versao_do_projeto,
        identidade_sessao,
        novos_recursos: novos_recursos_por_hash.into_values().collect(),
        atualizacoes_objetos,
        laudos_novos,
        blocos_corrigidos,
        blocos_isolados,
        partes_que_nao_conferiram,
    })
}

/// Aplica um [`PlanoDaFaxina`] na sessão em **uma única transação** (um único `desfazer()` desfaz
/// toda a faxina byte a byte) e executa o passo 4 (remoção de materiais, recursos, laudos e
/// imagens órfãos).
pub fn aplicar_plano_faxina(
    sessao: &mut Sessao,
    plano: PlanoDaFaxina,
) -> Result<RelatorioDaFaxina, ErroFaxina> {
    if sessao.somente_leitura() {
        return Err(ErroFaxina::SomenteLeitura);
    }
    if sessao.identidade() != plano.identidade_sessao
        || sessao.versao_do_projeto() != plano.versao_do_projeto
    {
        return Err(ErroFaxina::ProjetoMudou);
    }

    let imagens_catalogo_antes: BTreeSet<Id<Recurso>> =
        sessao.imagens_do_catalogo().keys().copied().collect();

    // Dados imutáveis necessários dentro da transação única.
    let recursos_para_inserir: Vec<(String, String)> = plano
        .novos_recursos
        .iter()
        .map(|r| (r.hash.clone(), r.nome_arquivo.clone()))
        .collect();
    let atualizacoes = plano.atualizacoes_objetos;
    // Registro do arquivo recebido de cada bloco que troca de recurso.
    // Os bytes ficam na sessão, não no plano: calcula-se aqui, antes da transação.
    let registros: Vec<Option<modelo::ArquivoRecebido>> = atualizacoes
        .iter()
        .map(|atu| {
            if !atu.troca_de_recurso {
                return None;
            }
            sessao
                .projeto()
                .malhas()
                .obter(atu.id)
                .and_then(|objeto| sessao.registro_ao_trocar_recurso(objeto))
        })
        .collect();

    // Originais guardados (`peso::originais_guardados`), calculados antes da transação: são os que a
    // faxina tira, e o passo 4b os conta à parte. A malha sem cena carregada mantém o original.
    let recursos_originais: BTreeSet<Id<Recurso>> = crate::peso::originais_guardados(sessao)
        .keys()
        .copied()
        .collect();
    let originais_mantidos = crate::peso::originais_mantidos(sessao);
    // Só a malha com cena carregada ganha a impressão digital dentro da transação (passo 2b).
    let registros_originais: Vec<(Id<ObjetoMalha>, modelo::ArquivoRecebido)> = sessao
        .projeto()
        .malhas()
        .iter()
        .filter_map(|(id_obj, objeto)| {
            let original = objeto.recurso_original?;
            if !sessao
                .cenas_importadas()
                .contains_key(&ChaveCena::do_objeto(objeto))
            {
                return None;
            }
            let rec = sessao.projeto().obter(original)?;
            let arquivos = sessao.arquivos_dos_recursos().get(&rec.hash)?;
            Some((id_obj, arquivos.arquivo_recebido()))
        })
        .collect();

    let mut mapa_hash_para_id: BTreeMap<String, Id<Recurso>> = BTreeMap::new();
    let mut materiais_removidos = 0usize;
    let mut recursos_removidos = 0usize;
    let mut originais_removidos = 0usize;
    let mut imagens_removidas = 0usize;

    let ((), registro) = sessao
        .executar_transacao_peso("Faxina do projeto", |tx| {
            // 1. Garante todos os recursos GLB limpos na tabela de recursos (reaproveitando por hash).
            for (hash, nome_arq) in &recursos_para_inserir {
                let existente = tx
                    .projeto()
                    .recursos()
                    .iter()
                    .find(|(_, r)| r.hash == *hash && r.extensao == "glb")
                    .map(|(id, _)| id);
                let id_rec = match existente {
                    Some(id) => id,
                    None => tx.inserir(Recurso {
                        hash: hash.clone(),
                        extensao: "glb".to_owned(),
                        nome_original: nome_arq.clone(),
                    }),
                };
                mapa_hash_para_id.insert(hash.clone(), id_rec);
            }

            // 2. Atualiza todos os ObjetoMalha (versão limpa, laudo, quarentena, partes ocultas).
            for (atu, registro) in atualizacoes.iter().zip(&registros) {
                if !tx.projeto().malhas().contem(atu.id) {
                    continue;
                }
                let novo_id_recurso = atu
                    .novo_hash_recurso
                    .as_ref()
                    .and_then(|h| mapa_hash_para_id.get(h).copied());
                tx.alterar(atu.id, |m| {
                    // A malha muda quando troca de recurso ou perde partes: o crédito diz isso uma vez.
                    let malha_muda = novo_id_recurso.is_some_and(|r| r != m.recurso)
                        || m.partes_ocultas != atu.novas_partes_ocultas;
                    if let Some(novo_rec) = novo_id_recurso {
                        let anterior = m.recurso;
                        if anterior != novo_rec {
                            if let Some(arquivo) = registro {
                                m.arquivo_original = Some(arquivo.clone());
                            }
                            // A malha deixou de ser a gerada: a receita sai.
                            m.parametrico = None;
                        }
                        m.recurso = novo_rec;
                        if m.recurso_original == Some(novo_rec) {
                            m.recurso_original = None;
                        }
                    }
                    if atu.limpar_mm_por_unidade {
                        m.mm_por_unidade = None;
                    }
                    if let Some(pos) = atu.nova_posicao {
                        m.posicao = pos;
                    }
                    m.laudo = Some(atu.nova_chave_laudo.clone());
                    m.partes_ocultas = atu.novas_partes_ocultas.clone();
                    m.impressoes_das_partes = atu.novas_impressoes_ocultas.clone();
                    m.quarentena = atu.nova_quarentena.clone();
                    m.partes_em_quarentena = atu.novas_partes_quarentena.clone();
                    m.impressoes_das_partes_em_quarentena = atu.novas_impressoes_quarentena.clone();
                    if malha_muda {
                        m.registrar_mudanca_de_malha(modelo::TRECHO_PARTES_REMOVIDAS);
                    }
                })?;
            }

            // 2b. Originais guardados: a malha ganha a impressão digital (se não tinha) e perde a
            //     ligação ao original. Vem antes da remoção de órfãos, para o original sair junto.
            for (id_obj, registro) in &registros_originais {
                if !tx.projeto().malhas().contem(*id_obj) {
                    continue;
                }
                tx.alterar(*id_obj, |m| {
                    if m.arquivo_original.is_none() {
                        m.arquivo_original = Some(registro.clone());
                    }
                    m.recurso_original = None;
                })?;
            }

            // 3. Passo 4a: remover materiais sem citação (órfãos).
            let mat_citados = tx.projeto().materiais_referenciados();
            let mat_orfaos: Vec<Id<Material>> = tx
                .projeto()
                .materiais()
                .iter()
                .map(|(id, _)| id)
                .filter(|id| !mat_citados.contains(id))
                .collect();
            for id_mat in mat_orfaos {
                tx.remover(id_mat)?;
                materiais_removidos += 1;
            }

            // 4. Passo 4b: remover recursos sem citação (órfãos, incluindo texturas dos materiais
            //    removidos e o recurso que um bloco usava antes de trocar, se nada mais o cita). O
            //    `recurso_original` só fica quando os bytes dele não estão na sessão, ou quando a
            //    versão em uso do bloco não foi aberta (sem cena carregada). O passo 2b tira a
            //    ligação dos que têm cena.
            let rec_citados = recursos_citados(tx.projeto());
            let rec_orfaos: Vec<Id<Recurso>> = tx
                .projeto()
                .recursos()
                .iter()
                .map(|(id, _)| id)
                .filter(|id| !rec_citados.contains(id))
                .collect();
            for id_rec in rec_orfaos {
                tx.remover(id_rec)?;
                if recursos_originais.contains(&id_rec) {
                    originais_removidos += 1;
                } else {
                    recursos_removidos += 1;
                }
                if imagens_catalogo_antes.contains(&id_rec) {
                    imagens_removidas += 1;
                }
            }

            Ok(())
        })
        .map_err(ErroFaxina::Projeto)?;

    // Registra arquivos, cenas limpas e laudos novos na sessão (mantendo os antigos em memória
    // para que `desfazer()` restaure a vista sem perda).
    for novo in plano.novos_recursos {
        let id_rec = mapa_hash_para_id.get(&novo.hash).copied();
        sessao.registrar_arquivo_de_recurso(
            novo.hash,
            ArquivosDoRecurso {
                nome_arquivo: novo.nome_arquivo,
                extensao_do_formato: "glb".to_owned(),
                principal: novo.glb_bytes.into(),
                externos: BTreeMap::new(),
            },
        );
        if let Some(id) = id_rec {
            sessao.registrar_cena_importada(ChaveCena::nova(id, None), novo.cena_limpa);
        }
    }

    for (nome_arquivo, bytes) in plano.laudos_novos {
        // Registra usando a chave canônica já montada.
        let chave = sessao
            .projeto()
            .malhas()
            .iter()
            .filter_map(|(_, m)| m.laudo.as_ref())
            .find(|c| c.nome_arquivo() == nome_arquivo)
            .cloned();
        if let Some(chave) = chave {
            sessao.registrar_laudo_bytes(&chave, bytes);
        }
    }

    let laudos_removidos = sessao.limpar_laudos_orfaos();
    // Os laudos pendentes das referências que a faxina pulou ficam: o modelo do arquiteto não é tocado.
    let laudos_das_referencias: Vec<_> = sessao
        .laudos_pendentes()
        .iter()
        .filter(|(id, _)| sessao.e_do_arquiteto(**id))
        .map(|(_, p)| p.clone())
        .collect();
    sessao.limpar_laudos_pendentes();
    sessao.receber_laudos_pendentes(laudos_das_referencias);
    sessao.finalizar_transacao_peso_sem_deselecionar(registro);

    let bytes_depois = peso_do_projeto(sessao).bytes_do_arquivo_estimado;
    let relatorio = RelatorioDaFaxina {
        bytes_antes: plano.bytes_antes,
        bytes_depois,
        blocos_corrigidos: plano.blocos_corrigidos,
        blocos_isolados: plano.blocos_isolados,
        partes_que_nao_conferiram: plano.partes_que_nao_conferiram,
        recursos_removidos,
        originais_removidos,
        originais_mantidos,
        materiais_removidos,
        laudos_removidos,
        imagens_removidas,
        caminho_copia_seguranca: None,
    };

    sessao.definir_mensagem(format!("Faxina concluída: {}", relatorio.texto_tamanho()));

    Ok(relatorio)
}

/// Executa a faxina completa do projeto (passos 1–4) em uma única transação desfazível, com
/// progresso e cancelamento via `acomp` e as regras padrão de inspeção.
pub fn executar_faxina_acompanhada(
    sessao: &mut Sessao,
    acomp: &Acompanhamento,
) -> Result<RelatorioDaFaxina, ErroFaxina> {
    executar_faxina_com_regras(sessao, &RegrasDeInspecao::padrao(), acomp)
}

/// Como [`executar_faxina_acompanhada`], usando a tabela de regras informada.
pub fn executar_faxina_com_regras(
    sessao: &mut Sessao,
    regras: &RegrasDeInspecao,
    acomp: &Acompanhamento,
) -> Result<RelatorioDaFaxina, ErroFaxina> {
    let snapshot = preparar_snapshot_faxina(sessao, regras.clone())?;
    let plano = calcular_plano_faxina(snapshot, acomp)?;
    aplicar_plano_faxina(sessao, plano)
}

/// Atalho síncrono sem cancelamento para [`executar_faxina_acompanhada`].
pub fn executar_faxina(sessao: &mut Sessao) -> Result<RelatorioDaFaxina, ErroFaxina> {
    executar_faxina_acompanhada(sessao, &Acompanhamento::default())
}

impl Sessao {
    /// Estima o que a faxina do projeto vai fazer e quanto deve economizar (sem alterar o projeto).
    pub fn estimar_faxina(&self) -> EstimativaDaFaxina {
        estimar_faxina(self)
    }

    /// Executa a faxina do projeto (passos 1–4) em uma única transação desfazível.
    pub fn executar_faxina(&mut self) -> Result<RelatorioDaFaxina, ErroFaxina> {
        executar_faxina(self)
    }

    /// Executa a faxina do projeto com progresso e cancelamento via `acomp`.
    pub fn executar_faxina_acompanhada(
        &mut self,
        acomp: &Acompanhamento,
    ) -> Result<RelatorioDaFaxina, ErroFaxina> {
        executar_faxina_acompanhada(self, acomp)
    }
}

// ---------------------------------------------------------------------------
// Auxiliares internos
// ---------------------------------------------------------------------------

fn plural<'a>(n: usize, singular: &'a str, plural: &'a str) -> &'a str {
    if n == 1 { singular } else { plural }
}

/// Diz se um bloco foi importado antes da quarentena (não tem laudo ou não está em versão limpa
/// `.glb`).
fn bloco_sem_versao_limpa(projeto: &Projeto, objeto: &ObjetoMalha) -> bool {
    if objeto.laudo.is_none() {
        return true;
    }
    projeto
        .obter(objeto.recurso)
        .is_some_and(|r| r.extensao != "glb")
}

/// Tamanho em bytes de um recurso conhecido na sessão.
fn tamanho_recurso(sessao: &Sessao, id_recurso: Id<Recurso>) -> u64 {
    let Some(rec) = sessao.projeto().obter(id_recurso) else {
        return 0;
    };
    if let Some(arqs) = sessao.arquivos_dos_recursos().get(&rec.hash) {
        return arqs.tamanho_no_arquivo();
    }
    if let Some(img) = sessao.imagens_do_catalogo().get(&id_recurso) {
        return img.len() as u64;
    }
    sessao.retido_no_arquivo_por_hash(&rec.hash).unwrap_or(0)
}

/// Coleta todos os recursos citados por malhas (`recurso` e `recurso_original`) e materiais.
fn recursos_citados(projeto: VistaProjeto<'_>) -> BTreeSet<Id<Recurso>> {
    recursos_citados_com_materiais_ativos(projeto, &BTreeSet::new())
}

/// Coleta recursos citados ignorando materiais que estão em `materiais_ignorados` (útil na
/// estimativa prévia antes da remoção dos materiais órfãos).
fn recursos_citados_com_materiais_ativos(
    projeto: VistaProjeto<'_>,
    materiais_ignorados: &BTreeSet<Id<Material>>,
) -> BTreeSet<Id<Recurso>> {
    let mut citados = BTreeSet::new();
    for (_, malha) in projeto.malhas().iter() {
        citados.insert(malha.recurso);
        citados.extend(malha.recurso_original);
    }
    for (id_mat, mat) in projeto.materiais().iter() {
        if materiais_ignorados.contains(&id_mat) {
            continue;
        }
        citados.extend(mat.textura);
        if let Some(mapas) = mat.aparencia.as_ref().and_then(|a| a.mapas.as_ref()) {
            citados.extend(mapas.relevo);
            citados.extend(mapas.rugosidade);
        }
    }
    for (id, _) in projeto.recursos().iter() {
        if crate::sessao::arquiteto::indice_citado(&projeto, id) {
            citados.insert(id);
        }
    }
    citados
}

/// Extrai o deslocamento em mm aplicado pela correção automática B07 (recentrar), se houve.
pub(crate) fn extrair_deslocamento_b07(correcoes: &[inspecao::CorrecaoFeita]) -> Option<[f64; 3]> {
    let b07 = correcoes.iter().find(|c| c.codigo == Codigo::B07)?;
    let arr = b07
        .dados_extras
        .as_ref()?
        .get("deslocamento_mm")?
        .as_array()?;
    if arr.len() != 3 {
        return None;
    }
    Some([arr[0].as_f64()?, arr[1].as_f64()?, arr[2].as_f64()?])
}

/// Compensa na `Transformacao` do objeto o deslocamento em mm subtraído da malha pelo B07,
/// preservando a posição exata do bloco no mundo.
pub(crate) fn compensar_deslocamento_b07(
    posicao: &Transformacao,
    cena_original: &CenaImportada,
    centro_mm: [f64; 3],
) -> Transformacao {
    let r_eixo = rotacao_do_eixo_para_cima(cena_original);
    let d_local = mul_mat3_vec3(&r_eixo, centro_mm);
    let d_mundo = mul_mat3_vec3(&posicao.rotacao, d_local);
    let mut nova = *posicao;
    nova.translacao[0] += d_mundo[0];
    nova.translacao[1] += d_mundo[1];
    nova.translacao[2] += d_mundo[2];
    nova
}

fn mul_mat3_vec3(m: &[[f64; 3]; 3], v: [f64; 3]) -> [f64; 3] {
    [
        m[0][0] * v[0] + m[0][1] * v[1] + m[0][2] * v[2],
        m[1][0] * v[0] + m[1][1] * v[1] + m[1][2] * v[2],
        m[2][0] * v[0] + m[2][1] * v[1] + m[2][2] * v[2],
    ]
}

/// Normaliza uma cena cujo `eixo_para_cima` não é `Eixo::Y` (por exemplo `.skp`, `.3ds`, `.fbx`)
/// antes de gravar GLB (que é sempre Y-up), para que a cena relida mantenha exatamente a mesma
/// orientação no mundo.
pub(crate) fn normalizar_eixo_para_glb(cena: &CenaImportada) -> CenaImportada {
    if cena.eixo_para_cima == Eixo::Y {
        return cena.clone();
    }
    // `vista3d` aplica em GLB (Y-up): (x', y', z') -> (x', -z', y').
    // - Se origem era Z-up: queremos (x', -z', y') = (x, y, z) => (x', y', z') = (x, z, -y).
    // - Se origem era X-up: `vista3d` aplicava (x, y, z) -> (y, z, x).
    //   Queremos (x', -z', y') = (y, z, x) => (x', y', z') = (y, x, -z).
    let rot_col_maior: [f64; 16] = match cena.eixo_para_cima {
        Eixo::Z => [
            1.0, 0.0, 0.0, 0.0, // coluna 0 (X -> X')
            0.0, 0.0, -1.0, 0.0, // coluna 1 (Y -> -Z')
            0.0, 1.0, 0.0, 0.0, // coluna 2 (Z -> Y')
            0.0, 0.0, 0.0, 1.0,
        ],
        Eixo::X => [
            0.0, 1.0, 0.0, 0.0, // coluna 0 (X -> Y')
            1.0, 0.0, 0.0, 0.0, // coluna 1 (Y -> X')
            0.0, 0.0, -1.0, 0.0, // coluna 2 (Z -> -Z')
            0.0, 0.0, 0.0, 1.0,
        ],
        Eixo::Y => unreachable!(),
    };

    let mut saida = cena.clone();
    for &r in &saida.raizes {
        if let Some(no) = saida.nos.get_mut(r) {
            no.matriz_local = mul_mat4(&rot_col_maior, &no.matriz_local);
        }
    }
    for no in &mut saida.nos {
        no.matriz_global = mul_mat4(&rot_col_maior, &no.matriz_global);
    }
    saida.eixo_para_cima = Eixo::Y;
    saida
}

fn mul_mat4(a: &[f64; 16], b: &[f64; 16]) -> [f64; 16] {
    let mut r = [0.0; 16];
    for col in 0..4 {
        for lin in 0..4 {
            let mut soma = 0.0;
            for k in 0..4 {
                soma += a[k * 4 + lin] * b[col * 4 + k];
            }
            r[col * 4 + lin] = soma;
        }
    }
    r
}

/// Recalcula `partes_ocultas` e `impressoes_das_partes` contra a `cena_limpa`:
/// - se a impressão confere diretamente no mesmo índice ou em uma única parte equivalente na
///   `cena_limpa`, mantém a parte oculta com a impressão atualizada;
/// - se não confere, a parte **continua visível** (sai de `partes_ocultas`) e entra em
///   `partes_que_nao_conferiram`.
pub(crate) fn recalcular_partes_ocultas(
    id_obj: Id<ObjetoMalha>,
    nome_bloco: &str,
    cena_antiga: &CenaImportada,
    cena_limpa: &CenaImportada,
    partes_ocultas: &[ParteDaMalha],
    impressoes_gravadas: &[ImpressaoDaParte],
) -> (
    Vec<ParteDaMalha>,
    Vec<ImpressaoDaParte>,
    Vec<ParteQueNaoConferiu>,
) {
    if partes_ocultas.is_empty() {
        return (Vec::new(), Vec::new(), Vec::new());
    }

    let por_parte: HashMap<ParteDaMalha, &ImpressaoDaParte> =
        impressoes_gravadas.iter().map(|i| (i.parte, i)).collect();

    let mut novas_partes = Vec::new();
    let mut novas_impressoes = Vec::new();
    let mut nao_conferiram = Vec::new();

    for &parte in partes_ocultas {
        // Usa a impressão gravada; em projetos bem antigos sem impressão gravada, calcula na cena
        // antiga antes da conversão.
        let imp_origem = por_parte
            .get(&parte)
            .map(|&i| i.clone())
            .or_else(|| impressao_da_parte(cena_antiga, parte));

        let Some(imp) = imp_origem else {
            nao_conferiram.push(ParteQueNaoConferiu {
                objeto: id_obj,
                nome_bloco: nome_bloco.to_owned(),
                parte,
            });
            continue;
        };

        // 1. Confere diretamente no mesmo índice.
        if impressao_confere(cena_limpa, &imp)
            && let Some(imp_nova) = impressao_da_parte(cena_limpa, imp.parte)
        {
            novas_partes.push(imp_nova.parte);
            novas_impressoes.push(imp_nova);
            continue;
        }

        // 2. Se índices de nós mudaram (ex.: nós ocultos B15 removidos), tenta correspondência
        //    única na nova cena limpa pela impressão (triângulos + caixa dentro de 0,1 mm).
        if let Some(imp_nova) = localizar_parte_unica_por_impressao(cena_limpa, &imp) {
            novas_partes.push(imp_nova.parte);
            novas_impressoes.push(imp_nova);
        } else {
            // Não conferiu: continua visível e entra no relatório!
            nao_conferiram.push(ParteQueNaoConferiu {
                objeto: id_obj,
                nome_bloco: nome_bloco.to_owned(),
                parte,
            });
        }
    }

    novas_partes.sort();
    novas_partes.dedup();
    novas_impressoes.sort_by_key(|i| i.parte);
    novas_impressoes.dedup_by_key(|i| i.parte);

    (novas_partes, novas_impressoes, nao_conferiram)
}

/// Procura na `cena` uma parte com a mesma impressão (mesmos triângulos e caixa dentro de 1 décimo
/// de mm). Só aceita quando a correspondência é única (para evitar esconder a peça errada).
fn localizar_parte_unica_por_impressao(
    cena: &CenaImportada,
    esperada: &ImpressaoDaParte,
) -> Option<ImpressaoDaParte> {
    let mut achada: Option<ImpressaoDaParte> = None;
    for (idx_no, no) in cena.nos.iter().enumerate() {
        if no.malha.is_none() {
            continue;
        }
        let candidatas: Vec<ParteDaMalha> = match esperada.parte.corpo {
            None => vec![ParteDaMalha {
                no: idx_no,
                corpo: None,
            }],
            Some(_) => (0..no.corpos.len())
                .map(|c| ParteDaMalha {
                    no: idx_no,
                    corpo: Some(c),
                })
                .collect(),
        };
        for cand in candidatas {
            let Some(atual) = impressao_da_parte(cena, cand) else {
                continue;
            };
            if atual.triangulos != esperada.triangulos {
                continue;
            }
            let caixa_bate = match (esperada.caixa, atual.caixa) {
                (Some(a), Some(b)) => a.iter().zip(&b).all(|(x, y)| (x - y).abs() <= 1),
                (None, None) | (None, Some(_)) => true,
                (Some(_), None) => false,
            };
            if caixa_bate {
                if achada.is_some() {
                    // Mais de uma parte bate com a mesma impressão: ambíguo, mantém visível.
                    return None;
                }
                achada = Some(atual);
            }
        }
    }
    achada
}

/// Quarentena calculada para um objeto: a quarentena do bloco, as partes isoladas, as impressões
/// delas e se o objeto ficou isolado.
type ResultadoDaQuarentena = (
    Option<Quarentena>,
    Vec<ParteDaMalha>,
    Vec<ImpressaoDaParte>,
    bool,
);

/// Calcula o estado de quarentena (inteira ou por partes) de um objeto após o reexame/correção.
///
/// Regra (briefing Q4, N2): a faxina só **acrescenta** isolamento. O que já estava em quarentena
/// (fusível B19, isolamento à mão ou achado de laudo anterior) continua isolado: o reexame não
/// tira bloco nem parte da quarentena. Só a pessoa tira (`tirar_da_quarentena`/`liberar`). Partes
/// isoladas são remapeadas pela impressão quando o recurso troca, para o índice **novo**: o índice
/// antigo não é mantido, porque pode ser outro nó (sadio) depois da compactação. Uma parte que não
/// confere recusa a faxina com [`ErroFaxina::ParteIsoladaSemCorrespondencia`].
/// Respeita `liberado_pela_pessoa`.
fn calcular_quarentena_do_objeto(
    obj: &ObjetoNoSnapshot,
    laudo_final: &Laudo,
    cena_antiga: &CenaImportada,
    cena_final: &CenaImportada,
    trocou_recurso: bool,
) -> Result<ResultadoDaQuarentena, ErroFaxina> {
    if obj.liberado_pela_pessoa {
        return Ok((None, Vec::new(), Vec::new(), false));
    }

    let mut codigos_bloco: BTreeSet<String> = BTreeSet::new();
    let mut partes_quar: BTreeSet<ParteDaMalha> = BTreeSet::new();

    for achado in &laudo_final.achados {
        let deve_isolar = match achado.gravidade {
            Gravidade::Bloqueante => true,
            Gravidade::Grave => achado.correcao == Correcao::Nenhuma,
            Gravidade::Informacao | Gravidade::Atencao => false,
        };
        if !deve_isolar {
            continue;
        }
        match achado.parte {
            None => {
                codigos_bloco.insert(achado.codigo.rotulo().to_owned());
            }
            Some(parte) => {
                if achado.gravidade == Gravidade::Bloqueante {
                    codigos_bloco.insert(achado.codigo.rotulo().to_owned());
                } else {
                    partes_quar.insert(parte);
                }
            }
        }
    }

    // Códigos que já isolavam o bloco continuam: a faxina nunca tira código da quarentena.
    if let Some(anterior) = &obj.quarentena {
        codigos_bloco.extend(anterior.codigos.iter().cloned());
    }
    if !codigos_bloco.is_empty() {
        let quarentena = Some(Quarentena {
            codigos: codigos_bloco.into_iter().collect(),
        });
        return Ok((quarentena, Vec::new(), Vec::new(), true));
    }

    // Partes já isoladas: só o índice novo (depois do remapeamento pela impressão) entra no
    // resultado. Uma parte que não confere não pode continuar no índice antigo, que pode ser outro
    // nó: a faxina recusa e avisa.
    let mut isoladas: BTreeMap<ParteDaMalha, Option<ImpressaoDaParte>> = BTreeMap::new();
    if trocou_recurso && !obj.partes_em_quarentena.is_empty() {
        let (novas, novas_impressoes, nao_conferiram) = recalcular_partes_ocultas(
            obj.id,
            &obj.nome,
            cena_antiga,
            cena_final,
            &obj.partes_em_quarentena,
            &obj.impressoes_das_partes_em_quarentena,
        );
        if let Some(parte) = nao_conferiram.first() {
            return Err(ErroFaxina::ParteIsoladaSemCorrespondencia {
                nome: obj.nome.clone(),
                parte: parte.parte,
            });
        }
        for parte in &novas {
            let imp = novas_impressoes.iter().find(|i| i.parte == *parte).cloned();
            isoladas.insert(*parte, imp);
        }
    } else {
        for parte in &obj.partes_em_quarentena {
            let imp = obj
                .impressoes_das_partes_em_quarentena
                .iter()
                .find(|i| i.parte == *parte)
                .cloned();
            isoladas.insert(*parte, imp);
        }
    }
    for parte in partes_quar {
        isoladas.insert(parte, impressao_da_parte(cena_final, parte));
    }

    if isoladas.is_empty() {
        return Ok((None, Vec::new(), Vec::new(), false));
    }
    let partes: Vec<ParteDaMalha> = isoladas.keys().copied().collect();
    let impressoes: Vec<ImpressaoDaParte> = isoladas.into_values().flatten().collect();
    Ok((None, partes, impressoes, true))
}
