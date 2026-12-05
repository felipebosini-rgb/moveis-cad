//! Etapa 1: converte um desenho DWG lido pela `acadrust` ([`CadDocument`]) para o documento do
//! CAD 2D ([`Documento2D`], o mesmo que o leitor de DXF do `cad2d` produz).
//!
//! # O que a conversão garante
//!
//! - **O resultado é o que `cad2d::ler_dxf` daria para o mesmo desenho**: as convenções (graus,
//!   cor, espessura, extrusão, alinhamento de texto, bloco anônimo `*D` das cotas...) são as do
//!   leitor de DXF. Os testes comparam os dois caminhos (DWG convertido x DXF lido).
//! - **Nada é perdido em silêncio**: o que o [`Documento2D`] não representa (sólidos 3D,
//!   chamadas, imagens...) é contado e vira um aviso agregado, no mesmo estilo do leitor de DXF.
//! - **Nenhum número `NaN` ou infinito entra no documento**: a entidade que traz um é
//!   descartada e contada.
//! - **Nenhum panic nem laço sem fim por dado do arquivo**: nada aqui usa `unwrap`, e as
//!   referências de bloco circulares só geram aviso (o documento é só dado).
//!
//! # Organização
//!
//! - `tabelas`: cabeçalho, camadas, tipos de linha e estilos de texto;
//! - `estilos_cota`: estilos de cota (variáveis pelo código de grupo do DXF);
//! - `entidades`: propriedades comuns e as entidades simples;
//! - `texto`: TEXT, MTEXT, ATTDEF, INSERT e ATTRIB;
//! - `hachura`: HATCH;
//! - `cotas`: DIMENSION e os ajustes da cota;
//! - `guardadas`: ELLIPSE, SPLINE, 3DFACE, RAY, XLINE e TRACE, guardadas como grupos de DXF;
//! - `blocos`: blocos, espaço do modelo, folhas (layouts) e janelas.

mod blocos;
mod chamada;
mod cotas;
mod entidades;
mod estilos_cota;
mod guardadas;
mod hachura;
mod tabelas;
mod texto;

use std::collections::{BTreeMap, HashMap, HashSet};

use acadrust::CadDocument;
use acadrust::entities::EntityType;
use acadrust::types::{Handle, Vector2, Vector3};
use modelo::{Documento2D, Entidade2D, Forma2D, Id, Vetor3D};

/// O documento convertido e os avisos da conversão.
#[derive(Debug, Clone, PartialEq)]
pub struct Conversao {
    /// O desenho, no documento do CAD 2D.
    pub documento: Documento2D,
    /// O que não foi convertido ou foi ajustado, em português, sem repetição. A mensagem pode
    /// citar nomes que estão no desenho (blocos, folhas): serve para a tela do dono do arquivo,
    /// não para um relatório que saia do computador dele.
    pub avisos: Vec<String>,
}

/// Converte o desenho. Não falha: o que não pode ser convertido vira aviso.
///
/// `versao` é o código do cabeçalho do arquivo (como `AC1032`); vazio usa o da própria
/// biblioteca.
pub fn converter(documento: &CadDocument) -> Conversao {
    converter_com_versao(documento, "")
}

/// Como [`converter`], com o código de versão do arquivo (do [`Relatorio`](crate::Relatorio)).
pub fn converter_com_versao(documento: &CadDocument, versao: &str) -> Conversao {
    let mut ctx = Ctx::novo(documento);
    ctx.converter_tudo(versao);
    ctx.concluir()
}

/// Avisos sem repetição, na ordem em que apareceram.
#[derive(Default)]
struct Avisos {
    lista: Vec<String>,
    vistos: HashSet<String>,
}

impl Avisos {
    fn avisar(&mut self, texto: impl Into<String>) {
        let texto = texto.into();
        if self.vistos.insert(texto.clone()) {
            self.lista.push(texto);
        }
    }
}

/// Estado de uma conversão.
pub(crate) struct Ctx<'a> {
    pub(crate) doc: &'a CadDocument,
    pub(crate) saida: Documento2D,
    avisos: Avisos,
    /// Tipo (nome no DXF) -> quantidade de entidades não convertidas.
    nao_convertidas: BTreeMap<String, usize>,
    /// Entidades com número não finito, descartadas.
    nao_finitas: usize,
    /// Handle da entidade do DWG -> `Id` da entidade convertida (para contornos de janela e
    /// ligações de cota).
    pub(crate) ids: HashMap<Handle, Id<Entidade2D>>,
    /// Handle da camada -> nome.
    pub(crate) camada_por_handle: HashMap<Handle, String>,
    /// Janelas do papel com contorno de recorte: (handle da janela, handle do contorno).
    pub(crate) recortes: Vec<(Handle, Handle)>,
    /// Chamadas (LEADER) com anotação: (handle da chamada, handle da anotação), resolvidos quando a
    /// lista inteira já foi convertida.
    pub(crate) anotacoes: Vec<(Handle, Handle)>,
    /// O DWG é anterior ao R2000 (AC1015): não tem espessura de linha.
    pub(crate) espessura_antiga: bool,
    /// Handle do BLOCK_RECORD -> registro (o primeiro com esse handle). Montado uma
    /// vez: procurar na tabela a cada cota ou folha seria quadrático.
    pub(crate) registro_por_handle: HashMap<Handle, &'a acadrust::tables::BlockRecord>,
    /// Handle do BLOCK_RECORD -> nome (só os de nome não vazio).
    pub(crate) nome_de_bloco: HashMap<Handle, String>,
    /// Handle do estilo de texto -> nome (só os de nome não vazio).
    pub(crate) nome_de_estilo_de_texto: HashMap<Handle, String>,
}

impl<'a> Ctx<'a> {
    fn novo(doc: &'a CadDocument) -> Self {
        Ctx {
            doc,
            saida: Documento2D::default(),
            avisos: Avisos::default(),
            nao_convertidas: BTreeMap::new(),
            nao_finitas: 0,
            ids: HashMap::new(),
            camada_por_handle: HashMap::new(),
            recortes: Vec::new(),
            anotacoes: Vec::new(),
            espessura_antiga: doc.version < acadrust::types::DxfVersion::AC1015,
            registro_por_handle: indice_de_registros(doc),
            nome_de_bloco: nomes_de_blocos(doc),
            nome_de_estilo_de_texto: nomes_de_estilos_de_texto(doc),
        }
    }

    pub(crate) fn avisar(&mut self, texto: impl Into<String>) {
        self.avisos.avisar(texto);
    }

    /// Conta uma entidade que o documento não representa.
    pub(crate) fn ignorar(&mut self, tipo: &str) {
        *self.nao_convertidas.entry(tipo.to_owned()).or_default() += 1;
    }

    fn converter_tudo(&mut self, versao: &str) {
        self.saida.versao_lida = if versao.is_empty() {
            self.doc.version.as_str().to_owned()
        } else {
            versao.to_owned()
        };
        self.cabecalho();
        self.tabelas();
        self.estilos_de_cota();
        self.blocos_e_modelo();
        self.folhas();
        self.associacoes();
    }

    fn concluir(mut self) -> Conversao {
        if !self.nao_convertidas.is_empty() {
            let resumo = self
                .nao_convertidas
                .iter()
                .map(|(tipo, quantidade)| format!("{tipo}: {quantidade}"))
                .collect::<Vec<_>>()
                .join(", ");
            self.avisos.avisar(format!(
                "Entidades do DWG não convertidas (tipo: quantidade): {resumo}."
            ));
        }
        if self.nao_finitas > 0 {
            let q = self.nao_finitas;
            self.avisos.avisar(format!(
                "{q} entidade(s) com número inválido (não finito) no DWG foram descartadas."
            ));
        }
        for nome in cad2d::documento::blocos_com_referencia_circular(&self.saida) {
            self.avisos.avisar(format!(
                "O bloco \"{nome}\" se insere, direta ou indiretamente, nele mesmo (referência \
                 circular)."
            ));
        }
        Conversao {
            documento: self.saida,
            avisos: self.avisos.lista,
        }
    }

    /// Guarda a entidade convertida: descarta (e conta) a que tem número não finito e registra
    /// o `Id` pelo handle.
    pub(crate) fn aceitar(&mut self, handle: Handle, entidade: Entidade2D) -> Option<Entidade2D> {
        if matches!(&entidade.forma, Forma2D::Guardada { tipo, .. } if tipo.is_empty()) {
            // Guardada com número não finito (já contada por `guardadas`).
            return None;
        }
        if !entidade.numeros_finitos() {
            self.nao_finitas += 1;
            return None;
        }
        if !handle.is_null() {
            self.ids.insert(handle, entidade.id);
        }
        Some(entidade)
    }

    /// Converte as entidades de uma lista de handles (de um bloco do DWG).
    pub(crate) fn converter_lista(&mut self, handles: &[Handle]) -> Vec<Entidade2D> {
        let mut saida = Vec::with_capacity(handles.len());
        for &handle in handles {
            let Some(entidade) = self.doc.get_entity(handle) else {
                continue;
            };
            if let Some(convertida) = self.entidade(entidade) {
                saida.push(convertida);
            }
        }
        self.resolver_chamadas(&mut saida);
        saida
    }

    /// Converte uma entidade. `None`: não representada (contada) ou descartada.
    pub(crate) fn entidade(&mut self, e: &EntityType) -> Option<Entidade2D> {
        let handle = e.common().handle;
        let convertida = self.forma_da_entidade(e)?;
        self.aceitar(handle, convertida)
    }
}

// ---------------------------------------------------------------------------------------
// Conversões pequenas de tipos
// ---------------------------------------------------------------------------------------

/// `Vector3` da `acadrust` -> `Vetor3D`.
pub(crate) fn v3(v: &Vector3) -> Vetor3D {
    Vetor3D::novo(v.x, v.y, v.z)
}

fn indice_de_registros(doc: &CadDocument) -> HashMap<Handle, &acadrust::tables::BlockRecord> {
    let mut m = HashMap::new();
    for b in doc.block_records.iter() {
        m.entry(b.handle).or_insert(b);
    }
    m
}

fn nomes_de_blocos(doc: &CadDocument) -> HashMap<Handle, String> {
    let mut m = HashMap::new();
    for b in doc.block_records.iter().filter(|b| !b.name.is_empty()) {
        m.entry(b.handle).or_insert_with(|| b.name.clone());
    }
    m
}

fn nomes_de_estilos_de_texto(doc: &CadDocument) -> HashMap<Handle, String> {
    let mut m = HashMap::new();
    for s in doc.text_styles.iter().filter(|s| !s.name.is_empty()) {
        m.entry(s.handle).or_insert_with(|| s.name.clone());
    }
    m
}

/// `Vector2` -> `Ponto2D`.
pub(crate) fn p2(v: &Vector2) -> modelo::Ponto2D {
    modelo::Ponto2D::novo(v.x, v.y)
}

/// Radianos (a `acadrust`) -> graus (o documento).
pub(crate) fn graus(radianos: f64) -> f64 {
    radianos.to_degrees()
}
