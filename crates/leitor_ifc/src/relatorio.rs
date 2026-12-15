//! O que um modelo lido contém e o que a leitura encontrou pelo caminho.

use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::time::Duration;

use crate::erro::formatar_tamanho;

/// Bytes como megabytes para as mensagens (`1.536,0 MB` não: `1.536 MB` com vírgula).
pub(crate) fn formatar_mb(bytes: u64) -> String {
    formatar_tamanho(bytes)
}

/// Esquema declarado no arquivo (`FILE_SCHEMA`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Esquema {
    /// IFC 2x3.
    Ifc2x3,
    /// IFC4 (sem a 4.3).
    Ifc4,
    /// IFC 4.3 (IFC4X3, com os complementos ADD2 e posteriores).
    Ifc4x3,
    /// Outro nome de esquema, como ele está no arquivo.
    Outro(String),
    /// O arquivo não declara esquema.
    Desconhecido,
}

impl Esquema {
    /// Nome para o relatório.
    pub fn nome(&self) -> &str {
        match self {
            Self::Ifc2x3 => "IFC2X3",
            Self::Ifc4 => "IFC4",
            Self::Ifc4x3 => "IFC4X3",
            Self::Outro(nome) => nome,
            Self::Desconhecido => "desconhecido",
        }
    }

    /// O nome usado pela biblioteca de geometria (`IFC2X3`, `IFC4`, `IFC4X3`), quando há.
    pub(crate) fn nome_da_biblioteca(&self) -> Option<&'static str> {
        match self {
            Self::Ifc2x3 => Some("IFC2X3"),
            Self::Ifc4 => Some("IFC4"),
            Self::Ifc4x3 => Some("IFC4X3_ADD2"),
            _ => None,
        }
    }
}

/// Caixa alinhada aos eixos, em milímetros (mínimo e máximo de cada eixo).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Caixa {
    /// Menor x, y e z.
    pub minimo: [f64; 3],
    /// Maior x, y e z.
    pub maximo: [f64; 3],
}

impl Caixa {
    /// Caixa que contém as duas (uma vazia é ignorada).
    pub fn uniao(a: Option<Caixa>, b: Caixa) -> Caixa {
        match a {
            None => b,
            Some(a) => Caixa {
                minimo: [
                    a.minimo[0].min(b.minimo[0]),
                    a.minimo[1].min(b.minimo[1]),
                    a.minimo[2].min(b.minimo[2]),
                ],
                maximo: [
                    a.maximo[0].max(b.maximo[0]),
                    a.maximo[1].max(b.maximo[1]),
                    a.maximo[2].max(b.maximo[2]),
                ],
            },
        }
    }
}

/// Tamanho e contagem do `.ifczip` (quando o arquivo era um zip).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ResumoZip {
    /// Entradas do zip (todas, não só o `.ifc`).
    pub entradas: usize,
    /// Tamanho real do `.ifc` descompactado, em bytes.
    pub tamanho_descompactado: u64,
}

/// Quantas falhas de elemento o relatório guarda com o detalhe (tipo, GlobalId, motivo). As que
/// passam disso só entram na contagem (`Relatorio::falhas_de_elementos_omitidas`).
pub const FALHAS_DETALHADAS_MAXIMAS: usize = 100;

/// Um elemento que a geometria não montou (falha da biblioteca ou limite do objeto). O arquivo
/// segue sem ele.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FalhaDeElemento {
    /// Número do registro no arquivo (`#n`).
    pub id_express: u32,
    /// Tipo IFC do elemento (ex.: `IFCWALL`).
    pub tipo: String,
    /// GlobalId do elemento, como está no arquivo (vazio se não der para ler).
    pub global_id: String,
    /// Motivo, em português.
    pub motivo: String,
}

/// Relatório de um modelo lido.
#[derive(Debug, Clone, PartialEq)]
pub struct Relatorio {
    /// Esquema declarado.
    pub esquema: Esquema,
    /// Sistema de origem (6º argumento de `FILE_NAME`).
    pub origem: Option<String>,
    /// Nome da aplicação (`ApplicationFullName` de `IFCAPPLICATION`).
    pub aplicativo: Option<String>,
    /// Unidade de comprimento do projeto, como está no arquivo (ex.: `MILLIMETRE`).
    pub unidade_comprimento: String,
    /// Quantos metros tem uma unidade (ex.: 0,001 para milímetros).
    pub escala_metros: f64,
    /// Tamanho do arquivo como foi lido do disco (ou dos bytes), em bytes.
    pub tamanho_arquivo: u64,
    /// Tamanho do texto STEP que foi analisado (o `.ifc`, já descompactado).
    pub tamanho_texto: u64,
    /// `.ifczip`: entradas e tamanho do `.ifc`. `None` para STEP puro.
    pub zip: Option<ResumoZip>,
    /// Entidades (registros `#n=...`) no total.
    pub entidades_total: usize,
    /// Entidades por tipo (nome como está no arquivo).
    pub entidades_por_tipo: BTreeMap<String, usize>,
    /// Elementos de construção: entidades `IfcProduct` (ou subtipo) com representação.
    pub elementos_construcao: usize,
    /// Elementos que geraram malha com pelo menos um triângulo.
    pub elementos_com_malha: usize,
    /// Elementos com representação que a biblioteca leu sem erro, mas sem triângulos.
    pub elementos_sem_malha: usize,
    /// Elementos em que a geometria falhou.
    pub elementos_com_falha: usize,
    /// Falhas por tipo e motivo resumido (ex.: `IFCWALL: ...` -> 3).
    pub falhas: BTreeMap<String, usize>,
    /// Uma entrada por elemento que falhou, com tipo, GlobalId e motivo (até
    /// [`FALHAS_DETALHADAS_MAXIMAS`]).
    pub falhas_de_elementos: Vec<FalhaDeElemento>,
    /// Falhas de elemento além de [`FALHAS_DETALHADAS_MAXIMAS`]: só contadas.
    pub falhas_de_elementos_omitidas: usize,
    /// Aberturas (`IfcOpeningElement`, com representação) que não viraram malha porque os vazios já
    /// as aplicam nos hospedeiros (ver [`Opcoes::aplicar_vazios`](crate::Opcoes)).
    pub aberturas_nao_geradas: usize,
    /// Elementos com mais aberturas que [`Opcoes::aberturas_maximas_por_hospedeiro`](crate::Opcoes):
    /// saíram da malha **sem** os vazios (o aviso diz quantas aberturas o maior tinha).
    pub elementos_sem_vazios: usize,
    /// Elementos que saíram da malha **sem** os vazios porque um vão deles tem mais itens que
    /// `ITENS_MAXIMOS_DO_VAO` (o recorte custa quase cúbico nos itens).
    pub elementos_sem_vazios_por_itens: usize,
    /// Triângulos somados de todos os elementos.
    pub triangulos_total: u64,
    /// Bytes guardados nas malhas (posições, normais e índices de cada `MalhaLida`).
    pub bytes_malhas: u64,
    /// Caixa do modelo inteiro, em mm (só com geometria).
    pub caixa_modelo_mm: Option<Caixa>,
    /// Maior cadeia de referências encadeadas (`#1` -> `#2` -> ...).
    pub profundidade_referencias: u32,
    /// Referências que voltam para um registro ainda aberto (ciclos).
    pub ciclos_referencias: usize,
    /// Se a geometria foi pedida nas opções.
    pub geometria_pedida: bool,
    /// Memória estimada da leitura, em bytes (estimativa do nosso cálculo, não medida; ver
    /// `docs/leitor-ifc-etapa0.md`, §11).
    pub memoria_estimada: u64,
    /// Maior saída de um objeto, como a biblioteca conta (`output_bytes`): o pico transitório de
    /// uma montagem. Zero sem geometria.
    pub maior_saida_de_objeto: u64,
    /// Pico de memória alocada, quando alguém mede (o exemplo `relatorio`, no Linux). A biblioteca
    /// não mede; a leitura deixa `None`.
    pub pico_memoria: Option<u64>,
    /// Tempo de leitura do disco. `None` em [`ler_bytes`](crate::ler_bytes).
    pub tempo_disco: Option<Duration>,
    /// Tempo de descompactar o `.ifczip` (zero para STEP puro).
    pub tempo_descompactar: Duration,
    /// Tempo do escaneamento (registros, contagens, referências).
    pub tempo_escanear: Duration,
    /// Tempo da geometria (zero sem geometria).
    pub tempo_geometria: Duration,
    /// Tempo total dentro da thread de leitura.
    pub tempo_total: Duration,
    /// Avisos, em português (para o relatório e o log).
    pub avisos: Vec<String>,
}

impl Default for Relatorio {
    fn default() -> Self {
        Self {
            esquema: Esquema::Desconhecido,
            origem: None,
            aplicativo: None,
            unidade_comprimento: String::new(),
            escala_metros: 1.0,
            tamanho_arquivo: 0,
            tamanho_texto: 0,
            zip: None,
            entidades_total: 0,
            entidades_por_tipo: BTreeMap::new(),
            elementos_construcao: 0,
            elementos_com_malha: 0,
            elementos_sem_malha: 0,
            elementos_com_falha: 0,
            falhas: BTreeMap::new(),
            falhas_de_elementos: Vec::new(),
            falhas_de_elementos_omitidas: 0,
            aberturas_nao_geradas: 0,
            elementos_sem_vazios: 0,
            elementos_sem_vazios_por_itens: 0,
            triangulos_total: 0,
            bytes_malhas: 0,
            caixa_modelo_mm: None,
            profundidade_referencias: 0,
            ciclos_referencias: 0,
            geometria_pedida: false,
            memoria_estimada: 0,
            maior_saida_de_objeto: 0,
            pico_memoria: None,
            tempo_disco: None,
            tempo_descompactar: Duration::ZERO,
            tempo_escanear: Duration::ZERO,
            tempo_geometria: Duration::ZERO,
            tempo_total: Duration::ZERO,
            avisos: Vec::new(),
        }
    }
}

impl Relatorio {
    /// Texto do relatório em português, com os 30 tipos mais comuns.
    pub fn texto(&self) -> String {
        let mut s = String::new();
        let _ = writeln!(s, "Esquema: {}", self.esquema.nome());
        if let Some(origem) = &self.origem {
            let _ = writeln!(s, "Sistema de origem: {origem}");
        }
        if let Some(app) = &self.aplicativo {
            let _ = writeln!(s, "Aplicativo: {app}");
        }
        let _ = writeln!(
            s,
            "Unidade de comprimento: {} (1 unidade = {} m)",
            self.unidade_comprimento, self.escala_metros
        );
        let _ = writeln!(
            s,
            "Arquivo: {} ({} de texto STEP)",
            formatar_tamanho(self.tamanho_arquivo),
            formatar_tamanho(self.tamanho_texto)
        );
        if let Some(zip) = &self.zip {
            let _ = writeln!(
                s,
                "Pacote .ifczip: {} entradas; .ifc de {}",
                zip.entradas,
                formatar_tamanho(zip.tamanho_descompactado)
            );
        }
        let _ = writeln!(s, "Entidades: {}", self.entidades_total);
        let mut tipos: Vec<(&String, &usize)> = self.entidades_por_tipo.iter().collect();
        tipos.sort_by(|a, b| b.1.cmp(a.1).then(a.0.cmp(b.0)));
        for (tipo, quantidade) in tipos.iter().take(30) {
            let _ = writeln!(s, "  {tipo}: {quantidade}");
        }
        if self.entidades_por_tipo.len() > 30 {
            let _ = writeln!(s, "  (mais {} tipos)", self.entidades_por_tipo.len() - 30);
        }
        let _ = writeln!(
            s,
            "Profundidade de referências: {} (ciclos: {})",
            self.profundidade_referencias, self.ciclos_referencias
        );
        let _ = writeln!(
            s,
            "Elementos de construção (com representação): {}",
            self.elementos_construcao
        );
        if self.geometria_pedida {
            let _ = writeln!(
                s,
                "Geometria: {} com malha, {} sem triângulos, {} com falha",
                self.elementos_com_malha, self.elementos_sem_malha, self.elementos_com_falha
            );
            for (motivo, quantidade) in &self.falhas {
                let _ = writeln!(s, "  falha {motivo}: {quantidade}");
            }
            for falha in self.falhas_de_elementos.iter().take(20) {
                let _ = writeln!(
                    s,
                    "  elemento #{} {} {}: {}",
                    falha.id_express, falha.tipo, falha.global_id, falha.motivo
                );
            }
            let omitidas = self.falhas_de_elementos_omitidas
                + self.falhas_de_elementos.len().saturating_sub(20);
            if omitidas > 0 {
                let _ = writeln!(s, "  (mais {omitidas} falha(s) de elemento)");
            }
            let _ = writeln!(s, "Triângulos: {}", self.triangulos_total);
            let _ = writeln!(
                s,
                "Malhas guardadas: {}",
                formatar_tamanho(self.bytes_malhas)
            );
            if self.aberturas_nao_geradas > 0 {
                let _ = writeln!(
                    s,
                    "Aberturas sem malha (os vazios já as aplicam): {}",
                    self.aberturas_nao_geradas
                );
            }
            if let Some(c) = &self.caixa_modelo_mm {
                let _ = writeln!(
                    s,
                    "Caixa do modelo (mm): x {:.1} a {:.1}, y {:.1} a {:.1}, z {:.1} a {:.1}",
                    c.minimo[0], c.maximo[0], c.minimo[1], c.maximo[1], c.minimo[2], c.maximo[2]
                );
            }
        }
        let _ = writeln!(
            s,
            "Tempos: disco {}; descompactar {:.2} s; escanear {:.2} s; geometria {:.2} s; total {:.2} s",
            self.tempo_disco.map_or_else(
                || "não medido".to_string(),
                |t| format!("{:.2} s", t.as_secs_f64())
            ),
            self.tempo_descompactar.as_secs_f64(),
            self.tempo_escanear.as_secs_f64(),
            self.tempo_geometria.as_secs_f64(),
            self.tempo_total.as_secs_f64()
        );
        let _ = writeln!(
            s,
            "Memória estimada: {}; pico medido: {}",
            formatar_tamanho(self.memoria_estimada),
            self.pico_memoria
                .map_or_else(|| "não medido".to_string(), formatar_tamanho)
        );
        for aviso in &self.avisos {
            let _ = writeln!(s, "Aviso: {aviso}");
        }
        s
    }
}
