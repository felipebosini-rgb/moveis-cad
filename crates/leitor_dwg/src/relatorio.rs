//! O que um arquivo lido contém e o que a leitura encontrou pelo caminho.

use std::collections::{BTreeMap, HashSet};
use std::time::Duration;

use acadrust::notification::NotificationType;
use acadrust::{CadDocument, Entity, Handle, ReadStats, TableEntry};

/// Gravidade de um aviso da biblioteca.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum TipoAviso {
    /// Algo que a biblioteca ainda não implementa.
    NaoImplementado,
    /// Algo que ela não suporta neste contexto.
    NaoSuportado,
    /// Aviso comum (dado faltando, soma de verificação errada...).
    Aviso,
    /// Erro de que a leitura se recuperou (no modo tolerante).
    Erro,
}

impl TipoAviso {
    /// Nome em português.
    pub fn nome(self) -> &'static str {
        match self {
            Self::NaoImplementado => "não implementado",
            Self::NaoSuportado => "não suportado",
            Self::Aviso => "aviso",
            Self::Erro => "erro recuperado",
        }
    }
}

impl From<NotificationType> for TipoAviso {
    fn from(tipo: NotificationType) -> Self {
        match tipo {
            NotificationType::NotImplemented => Self::NaoImplementado,
            NotificationType::NotSupported => Self::NaoSuportado,
            NotificationType::Warning => Self::Aviso,
            NotificationType::Error => Self::Erro,
        }
    }
}

/// Um aviso da biblioteca. A mensagem é técnica, em inglês, e **pode conter nomes que estão no
/// desenho** (camadas, blocos, textos): serve para log, nunca para um relatório que saia do
/// computador do dono do arquivo.
#[derive(Debug, Clone, PartialEq)]
pub struct Aviso {
    /// Gravidade.
    pub tipo: TipoAviso,
    /// Mensagem original da biblioteca.
    pub mensagem: String,
}

/// Contagem de entidades por tipo (nome DXF: `LINE`, `CIRCLE`, `INSERT`...).
pub type ContagemPorTipo = BTreeMap<String, usize>;

/// Relatório de um arquivo lido.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Relatorio {
    /// Código da versão no cabeçalho, como `AC1032`.
    pub versao_codigo: String,
    /// Nome da versão, como `2018`.
    pub versao_nome: String,
    /// Tamanho do arquivo, em bytes.
    pub tamanho_arquivo: u64,
    /// Entidades do espaço do modelo, por tipo.
    pub entidades_modelo: ContagemPorTipo,
    /// Entidades das folhas (espaços de papel), por tipo.
    pub entidades_folhas: ContagemPorTipo,
    /// Entidades dentro de definições de bloco (inclui blocos anônimos de cotas), por tipo.
    pub entidades_blocos: ContagemPorTipo,
    /// Entidades que existem no desenho mas não estão na lista de nenhum bloco.
    pub entidades_sem_dono: usize,
    /// Camadas.
    pub camadas: usize,
    /// Definições de bloco (sem o modelo e as folhas).
    pub blocos: usize,
    /// Folhas (layouts de papel).
    pub folhas: usize,
    /// Estilos de texto.
    pub estilos_texto: usize,
    /// Estilos de cota.
    pub estilos_cota: usize,
    /// Tipos de linha.
    pub tipos_linha: usize,
    /// Avisos da biblioteca (no máximo mil; ver `avisos_omitidos`).
    pub avisos: Vec<Aviso>,
    /// Avisos que a biblioteca não guardou depois do limite dela.
    pub avisos_omitidos: usize,
    /// Diagnósticos estruturados por código (`checksum-mismatch`...), com a contagem.
    pub diagnosticos: BTreeMap<String, usize>,
    /// Registros de objetos encontrados no arquivo.
    pub registros_origem: usize,
    /// Registros que viraram entidade, objeto ou tabela.
    pub registros_decodificados: usize,
    /// Registros pulados (só no modo tolerante).
    pub registros_pulados: usize,
    /// Erros de que a leitura se recuperou.
    pub erros_recuperados: usize,
    /// `false` quando nem a lista de objetos foi lida: o desenho veio vazio.
    pub dados_utilizaveis: bool,
    /// Tempo de leitura do disco. `None` em [`ler_bytes`](crate::ler_bytes).
    pub tempo_disco: Option<Duration>,
    /// Tempo da interpretação (a biblioteca) e da contagem.
    pub tempo_leitura: Duration,
    /// Pico de memória alocada durante a leitura, em bytes. A lib não mede (não pode ter alocador
    /// próprio): quem mede, como o exemplo `relatorio`, preenche.
    pub pico_memoria: Option<u64>,
}

impl Relatorio {
    /// Total de entidades nos três grupos.
    pub fn total_entidades(&self) -> usize {
        [
            &self.entidades_modelo,
            &self.entidades_folhas,
            &self.entidades_blocos,
        ]
        .iter()
        .map(|c| c.values().sum::<usize>())
        .sum::<usize>()
            + self.entidades_sem_dono
    }

    /// Entidades de todos os grupos somadas por tipo.
    pub fn entidades_por_tipo(&self) -> ContagemPorTipo {
        let mut total = ContagemPorTipo::new();
        for grupo in [
            &self.entidades_modelo,
            &self.entidades_folhas,
            &self.entidades_blocos,
        ] {
            for (tipo, quantidade) in grupo {
                *total.entry(tipo.clone()).or_default() += quantidade;
            }
        }
        total
    }

    /// Quantidade de avisos de cada gravidade.
    pub fn avisos_por_tipo(&self) -> BTreeMap<TipoAviso, usize> {
        let mut contagem = BTreeMap::new();
        for aviso in &self.avisos {
            *contagem.entry(aviso.tipo).or_default() += 1;
        }
        contagem
    }
}

/// Conta as entidades de um documento por grupo e tipo, e as tabelas.
pub(crate) fn contar(documento: &CadDocument, relatorio: &mut Relatorio) {
    // Cada entidade conta uma vez só, mesmo que a lista de dois blocos a cite (arquivo estranho
    // ou estragado): assim `entidades_sem_dono` nunca precisa de subtração que esconda erro.
    let mut contadas: HashSet<Handle> = HashSet::new();
    for bloco in documento.block_records.iter() {
        let nome = bloco.name();
        let alvo = if nome.eq_ignore_ascii_case("*Model_Space") {
            &mut relatorio.entidades_modelo
        } else if nome.to_ascii_lowercase().starts_with("*paper_space") {
            relatorio.folhas += 1;
            &mut relatorio.entidades_folhas
        } else {
            relatorio.blocos += 1;
            &mut relatorio.entidades_blocos
        };
        for &handle in &bloco.entity_handles {
            if let Some(entidade) = documento.get_entity(handle)
                && contadas.insert(handle)
            {
                *alvo.entry(entidade.entity_type().to_string()).or_default() += 1;
            }
        }
    }
    // Todo handle contado existe em `entities()` (veio de `get_entity`), então `contadas` nunca
    // passa do total; se passasse, seria erro nosso e o `debug_assert` avisa.
    let total = documento.entities().count();
    debug_assert!(contadas.len() <= total);
    relatorio.entidades_sem_dono = total - contadas.len().min(total);
    relatorio.camadas = documento.layers.len();
    relatorio.estilos_texto = documento.text_styles.len();
    relatorio.estilos_cota = documento.dim_styles.len();
    relatorio.tipos_linha = documento.line_types.len();
}

/// Copia avisos e contagens da leitura.
pub(crate) fn copiar_avisos(
    documento: &CadDocument,
    estatisticas: &ReadStats,
    relatorio: &mut Relatorio,
) {
    relatorio.avisos = documento
        .notifications
        .iter()
        .map(|n| Aviso {
            tipo: n.notification_type.into(),
            mensagem: n.message.clone(),
        })
        .collect();
    relatorio.avisos_omitidos = documento.notifications.omitted_count();
    for diagnostico in &estatisticas.diagnostics {
        *relatorio
            .diagnosticos
            .entry(diagnostico.code.clone())
            .or_default() += 1;
    }
    relatorio.registros_origem = estatisticas.source_records;
    relatorio.registros_decodificados = estatisticas.decoded_source_records;
    relatorio.registros_pulados = estatisticas.skipped_source_records;
    relatorio.erros_recuperados = estatisticas.recovered_errors;
    relatorio.dados_utilizaveis = estatisticas.has_usable_drawing_data();
}
