//! Perfil de exportação IFC: tudo o que muda de um escritório para outro (autoria, o que entra
//! no arquivo, como os móveis viram objetos, nomes dos objetos, espessura da folha de porta e
//! janela). **Nada aqui é fixo para um escritório.**
//!
//! O perfil é gravado em JSON versionado ([`VERSAO_FORMATO_PERFIL_IFC`]); campos novos entram
//! com valor padrão (perfil antigo abre) e chaves desconhecidas são aceitas de propósito (perfil
//! de versão mais nova abre, perdendo o que este programa não conhece). Perfil inválido nunca
//! gera arquivo.

use std::fmt;

use serde::{Deserialize, Serialize};

/// Versão do formato JSON do perfil. Sobe quando um campo muda de sentido.
pub const VERSAO_FORMATO_PERFIL_IFC: u32 = 1;

/// Espessura padrão da folha de porta e janela, em mm.
pub const FOLHA_PADRAO_MM: f64 = 40.0;

/// Maior espessura de folha aceita, em mm.
pub const FOLHA_MAXIMA_MM: f64 = 500.0;

/// Maior tamanho de um nome ou rótulo do perfil, em caracteres.
pub const TAMANHO_MAXIMO_DE_TEXTO: usize = 120;

/// Os marcadores que um nome aceita: `{n}` (ordem do objeto do mesmo tipo, a partir de 1),
/// `{ambiente}` (nome do ambiente da parede, abertura ou móvel), `{comodo}` e `{acabamento}`
/// (piso, forro e cômodo), `{objeto}` (o nome da abertura, no nome do vazio) e `{cliente}` (na
/// descrição do projeto). O texto que entra no lugar de um marcador nunca é trocado de novo.
/// Marcador que não cabe ao campo vira texto vazio. Terreno, edifício e nível implícito não
/// têm marcador.
pub const MARCADORES: [&str; 6] = [
    "{n}",
    "{ambiente}",
    "{comodo}",
    "{acabamento}",
    "{objeto}",
    "{cliente}",
];

/// Perfil de exportação IFC completo.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct PerfilIfc {
    pub versao_formato: u32,
    pub identificacao: Identificacao,
    #[serde(default)]
    pub autoria: Autoria,
    #[serde(default)]
    pub incluir: Incluir,
    #[serde(default)]
    pub moveis: ModoMoveis,
    /// Espessura da folha de porta e janela, em mm (a folha é uma caixa simples no meio da
    /// parede; o vão mede o que o projeto diz).
    #[serde(default = "folha_padrao")]
    pub espessura_da_folha_mm: f64,
    #[serde(default)]
    pub nomes: Nomes,
}

fn folha_padrao() -> f64 {
    FOLHA_PADRAO_MM
}

/// Quem é o perfil.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Identificacao {
    pub nome: String,
    #[serde(default)]
    pub descricao: String,
}

/// Autoria que vai no cabeçalho do arquivo e no histórico de propriedade.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Autoria {
    pub autor: String,
    pub organizacao: String,
}

impl Default for Autoria {
    fn default() -> Self {
        Autoria {
            autor: "Axiordos Arq".to_owned(),
            organizacao: "Axiordos Arq".to_owned(),
        }
    }
}

/// O que entra no arquivo. Níveis e a estrutura (projeto, terreno, edifício) sempre entram.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Incluir {
    #[serde(default = "verdadeiro")]
    pub paredes: bool,
    /// Portas, janelas e vãos (o vazio na parede e a folha). Sem paredes, não há onde abrir.
    #[serde(default = "verdadeiro")]
    pub aberturas: bool,
    #[serde(default = "verdadeiro")]
    pub comodos: bool,
    #[serde(default = "verdadeiro")]
    pub pisos: bool,
    #[serde(default = "verdadeiro")]
    pub forros: bool,
    #[serde(default = "verdadeiro")]
    pub lajes: bool,
    #[serde(default = "verdadeiro")]
    pub coberturas: bool,
    #[serde(default = "verdadeiro")]
    pub escadas: bool,
    #[serde(default = "verdadeiro")]
    pub moveis: bool,
}

fn verdadeiro() -> bool {
    true
}

impl Default for Incluir {
    fn default() -> Self {
        Incluir {
            paredes: true,
            aberturas: true,
            comodos: true,
            pisos: true,
            forros: true,
            lajes: true,
            coberturas: true,
            escadas: true,
            moveis: true,
        }
    }
}

/// Como um móvel vira objeto IFC.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ModoMoveis {
    /// Um `IfcFurniture` por móvel, com cada chapa como um `IfcPlate` agregado a ele (nome,
    /// material e medidas de cada peça ficam no arquivo).
    #[default]
    Partes,
    /// Um `IfcFurniture` por móvel, com todas as chapas num só corpo (arquivo bem menor; as
    /// peças não aparecem como objetos).
    CorpoUnico,
}

/// Nomes dos objetos no arquivo. Ver [`MARCADORES`].
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Nomes {
    #[serde(default = "nome_terreno")]
    pub terreno: String,
    /// `None`: o nome da obra.
    #[serde(default)]
    pub edificio: Option<String>,
    /// Nome do nível que reúne o que está num ambiente sem nível (elevação zero).
    #[serde(default = "nome_nivel_implicito")]
    pub nivel_implicito: String,
    #[serde(default = "nome_parede")]
    pub parede: String,
    #[serde(default = "nome_porta")]
    pub porta: String,
    #[serde(default = "nome_janela")]
    pub janela: String,
    #[serde(default = "nome_vao")]
    pub vao: String,
    #[serde(default = "nome_piso")]
    pub piso: String,
    #[serde(default = "nome_forro")]
    pub forro: String,
    /// Nome curto do cômodo (`IfcSpace.Name`; no Revit e no ArchiCAD é o "número" do ambiente).
    /// O nome inteiro do cômodo vai sempre em `LongName`.
    #[serde(default = "nome_comodo")]
    pub comodo: String,
    /// Nome do vazio de cada abertura.
    #[serde(default = "nome_vazio")]
    pub vazio: String,
    /// Descrição do `IfcProject`, escrita só quando a obra tem cliente. `None`: sem descrição.
    #[serde(default = "descricao_do_projeto")]
    pub descricao_projeto: Option<String>,
}

fn nome_terreno() -> String {
    "Terreno".to_owned()
}
fn nome_nivel_implicito() -> String {
    "Sem nível (elevação 0)".to_owned()
}
fn nome_parede() -> String {
    "Parede {n}".to_owned()
}
fn nome_porta() -> String {
    "Porta {n}".to_owned()
}
fn nome_janela() -> String {
    "Janela {n}".to_owned()
}
fn nome_vao() -> String {
    "Vão {n}".to_owned()
}
fn nome_piso() -> String {
    "Piso {comodo}".to_owned()
}
fn nome_forro() -> String {
    "Forro {comodo}".to_owned()
}
fn nome_comodo() -> String {
    "{comodo}".to_owned()
}
fn nome_vazio() -> String {
    "Vão de {objeto}".to_owned()
}
fn descricao_do_projeto() -> Option<String> {
    Some("Cliente: {cliente}".to_owned())
}

impl Default for Nomes {
    fn default() -> Self {
        Nomes {
            terreno: nome_terreno(),
            edificio: None,
            nivel_implicito: nome_nivel_implicito(),
            parede: nome_parede(),
            porta: nome_porta(),
            janela: nome_janela(),
            vao: nome_vao(),
            piso: nome_piso(),
            forro: nome_forro(),
            comodo: nome_comodo(),
            vazio: nome_vazio(),
            descricao_projeto: descricao_do_projeto(),
        }
    }
}

/// Problema encontrado ao validar um perfil.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ErroPerfil {
    /// Caminho do campo, por exemplo `nomes.parede`.
    pub campo: String,
    pub mensagem: String,
}

impl fmt::Display for ErroPerfil {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}: {}", self.campo, self.mensagem)
    }
}

impl std::error::Error for ErroPerfil {}

fn erro(campo: &str, mensagem: impl Into<String>) -> ErroPerfil {
    ErroPerfil {
        campo: campo.to_owned(),
        mensagem: mensagem.into(),
    }
}

impl PerfilIfc {
    /// O JSON do perfil, bonito e estável (a ordem dos campos é a da declaração).
    pub fn para_json(&self) -> String {
        serde_json::to_string_pretty(self).expect("o perfil sempre vira JSON")
    }

    /// Lê o JSON de um perfil e o valida.
    pub fn de_json(texto: &str) -> Result<PerfilIfc, ErroLeituraPerfil> {
        let perfil: PerfilIfc = serde_json::from_str(texto).map_err(ErroLeituraPerfil::Json)?;
        let erros = perfil.validar();
        if erros.is_empty() {
            Ok(perfil)
        } else {
            Err(ErroLeituraPerfil::Invalido(erros))
        }
    }

    /// Todos os problemas do perfil (lista vazia = válido).
    pub fn validar(&self) -> Vec<ErroPerfil> {
        let mut erros = Vec::new();
        if self.versao_formato != VERSAO_FORMATO_PERFIL_IFC {
            erros.push(erro(
                "versao_formato",
                format!(
                    "versão {} não é a {} que este programa entende",
                    self.versao_formato, VERSAO_FORMATO_PERFIL_IFC
                ),
            ));
        }
        texto_obrigatorio(&mut erros, "identificacao.nome", &self.identificacao.nome);
        texto_obrigatorio(&mut erros, "autoria.autor", &self.autoria.autor);
        texto_obrigatorio(&mut erros, "autoria.organizacao", &self.autoria.organizacao);
        if !(self.espessura_da_folha_mm.is_finite()
            && self.espessura_da_folha_mm > 0.0
            && self.espessura_da_folha_mm <= FOLHA_MAXIMA_MM)
        {
            erros.push(erro(
                "espessura_da_folha_mm",
                format!("precisa estar entre 0 (exclusive) e {FOLHA_MAXIMA_MM} mm"),
            ));
        }
        let n = &self.nomes;
        for (campo, valor) in [
            ("nomes.terreno", Some(&n.terreno)),
            ("nomes.nivel_implicito", Some(&n.nivel_implicito)),
            ("nomes.edificio", n.edificio.as_ref()),
        ] {
            if let Some(valor) = valor {
                texto_obrigatorio(&mut erros, campo, valor);
                if valor.contains(['{', '}']) {
                    erros.push(erro(campo, "este nome não aceita marcadores ({...})"));
                }
            }
        }
        if let Some(d) = &n.descricao_projeto {
            texto_obrigatorio(&mut erros, "nomes.descricao_projeto", d);
            marcadores_conhecidos(&mut erros, "nomes.descricao_projeto", d);
        }
        for (campo, valor) in [
            ("nomes.parede", &n.parede),
            ("nomes.porta", &n.porta),
            ("nomes.janela", &n.janela),
            ("nomes.vao", &n.vao),
            ("nomes.piso", &n.piso),
            ("nomes.forro", &n.forro),
            ("nomes.comodo", &n.comodo),
            ("nomes.vazio", &n.vazio),
        ] {
            texto_obrigatorio(&mut erros, campo, valor);
            marcadores_conhecidos(&mut erros, campo, valor);
        }
        erros
    }
}

fn texto_obrigatorio(erros: &mut Vec<ErroPerfil>, campo: &str, valor: &str) {
    if valor.trim().is_empty() {
        erros.push(erro(campo, "não pode ficar vazio"));
    } else if valor.chars().count() > TAMANHO_MAXIMO_DE_TEXTO {
        erros.push(erro(
            campo,
            format!("passa de {TAMANHO_MAXIMO_DE_TEXTO} caracteres"),
        ));
    }
}

/// Recusa `{qualquer_coisa}` que não esteja em [`MARCADORES`] (erro de digitação que sairia
/// literal no arquivo).
fn marcadores_conhecidos(erros: &mut Vec<ErroPerfil>, campo: &str, valor: &str) {
    let mut resto = valor;
    while let Some(i) = resto.find('{') {
        let depois = &resto[i..];
        match depois.find('}') {
            Some(f) => {
                let marcador = &depois[..=f];
                if !MARCADORES.contains(&marcador) {
                    erros.push(erro(
                        campo,
                        format!(
                            "marcador {marcador} desconhecido (valem {})",
                            MARCADORES.join(", ")
                        ),
                    ));
                }
                resto = &depois[f + 1..];
            }
            None => {
                erros.push(erro(campo, "chave '{' sem o '}' correspondente"));
                break;
            }
        }
    }
}

/// Falha ao ler um perfil do JSON.
#[derive(Debug)]
pub enum ErroLeituraPerfil {
    Json(serde_json::Error),
    Invalido(Vec<ErroPerfil>),
}

impl fmt::Display for ErroLeituraPerfil {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ErroLeituraPerfil::Json(e) => write!(f, "perfil IFC ilegível: {e}"),
            ErroLeituraPerfil::Invalido(erros) => {
                write!(f, "perfil IFC inválido")?;
                for e in erros {
                    write!(f, "; {e}")?;
                }
                Ok(())
            }
        }
    }
}

impl std::error::Error for ErroLeituraPerfil {}

/// Os perfis de fábrica: pontos de partida que a empresa duplica e ajusta.
pub fn perfis_de_fabrica() -> Vec<PerfilIfc> {
    vec![
        PerfilIfc {
            versao_formato: VERSAO_FORMATO_PERFIL_IFC,
            identificacao: Identificacao {
                nome: "Coordenação (completo)".to_owned(),
                descricao: "Obra inteira, cada chapa de móvel como objeto: para o arquiteto \
                            conferir o projeto de marcenaria no modelo dele."
                    .to_owned(),
            },
            autoria: Autoria::default(),
            incluir: Incluir::default(),
            moveis: ModoMoveis::Partes,
            espessura_da_folha_mm: FOLHA_PADRAO_MM,
            nomes: Nomes::default(),
        },
        PerfilIfc {
            versao_formato: VERSAO_FORMATO_PERFIL_IFC,
            identificacao: Identificacao {
                nome: "Leve (móvel em corpo único)".to_owned(),
                descricao: "Cada móvel é um só corpo: arquivo bem menor, sem as peças.".to_owned(),
            },
            autoria: Autoria::default(),
            incluir: Incluir::default(),
            moveis: ModoMoveis::CorpoUnico,
            espessura_da_folha_mm: FOLHA_PADRAO_MM,
            nomes: Nomes::default(),
        },
    ]
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn perfis_de_fabrica_sao_validos() {
        for p in perfis_de_fabrica() {
            assert_eq!(p.validar(), vec![], "{}", p.identificacao.nome);
        }
    }

    #[test]
    fn json_vai_e_volta() {
        for p in perfis_de_fabrica() {
            let json = p.para_json();
            assert_eq!(PerfilIfc::de_json(&json).unwrap(), p);
        }
    }

    #[test]
    fn perfil_minimo_abre_com_padroes_e_chave_desconhecida_e_aceita() {
        let json = r#"{"versao_formato":1,"identificacao":{"nome":"X"},"futuro":42}"#;
        let p = PerfilIfc::de_json(json).unwrap();
        assert_eq!(p.incluir, Incluir::default());
        assert_eq!(p.nomes, Nomes::default());
        assert_eq!(p.moveis, ModoMoveis::Partes);
        assert_eq!(p.espessura_da_folha_mm, FOLHA_PADRAO_MM);
    }

    #[test]
    fn recusa_versao_nome_vazio_folha_e_marcador_errado() {
        let mut p = perfis_de_fabrica().remove(0);
        p.versao_formato = 2;
        p.identificacao.nome = "  ".into();
        p.espessura_da_folha_mm = 0.0;
        p.nomes.parede = "Parede {numero}".into();
        p.nomes.porta = "Porta {n".into();
        p.nomes.piso = String::new();
        p.nomes.terreno = "Terreno {n}".into();
        p.nomes.edificio = Some("Ed {comodo}".into());
        p.nomes.nivel_implicito = "Nível {ambiente}".into();
        p.nomes.vazio = "Vão de {abertura}".into();
        let campos: Vec<String> = p.validar().into_iter().map(|e| e.campo).collect();
        for esperado in [
            "versao_formato",
            "identificacao.nome",
            "espessura_da_folha_mm",
            "nomes.parede",
            "nomes.porta",
            "nomes.piso",
            "nomes.terreno",
            "nomes.edificio",
            "nomes.nivel_implicito",
            "nomes.vazio",
        ] {
            assert!(
                campos.iter().any(|c| c == esperado),
                "{esperado}: {campos:?}"
            );
        }
        for ruim in [f64::NAN, f64::INFINITY, -1.0, 500.1] {
            let mut p = perfis_de_fabrica().remove(0);
            p.espessura_da_folha_mm = ruim;
            assert_eq!(p.validar().len(), 1, "{ruim}");
        }
    }

    #[test]
    fn de_json_recusa_json_quebrado_e_perfil_invalido() {
        assert!(matches!(
            PerfilIfc::de_json("{"),
            Err(ErroLeituraPerfil::Json(_))
        ));
        let json = r#"{"versao_formato":9,"identificacao":{"nome":"X"}}"#;
        assert!(matches!(
            PerfilIfc::de_json(json),
            Err(ErroLeituraPerfil::Invalido(_))
        ));
    }
}
