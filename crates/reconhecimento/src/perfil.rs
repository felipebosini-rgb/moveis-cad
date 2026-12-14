//! Perfil de reconhecimento do escritório (regras de camada, bloco, espessuras aceitas e padrões
//! de altura/peitoril).

use serde::{Deserialize, Serialize};

use crate::normalizacao::{normalizar_identificador, palavras_normalizadas};

/// Classe semântica de uma camada ou nome de bloco (regra PAR-00).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ClasseCamada {
    Parede,
    Porta,
    Janela,
    Ignorar,
    Desconhecida,
}

/// Parâmetros de tolerância da regra PAR-01 (par de linhas de parede).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ToleranciasParede {
    pub angulo_max_graus: f64,
    pub espessura_min_mm: f64,
    pub espessura_max_mm: f64,
    pub sobreposicao_min_mm: f64,
    pub sobreposicao_min_fracao: f64,
}

impl Default for ToleranciasParede {
    fn default() -> Self {
        ToleranciasParede {
            angulo_max_graus: 0.5,
            espessura_min_mm: 50.0,
            espessura_max_mm: 400.0,
            sobreposicao_min_mm: 200.0,
            sobreposicao_min_fracao: 0.5,
        }
    }
}

/// Configuração de reconhecimento por escritório (serializável em JSON).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct PerfilDeReconhecimento {
    pub nome: String,
    pub camadas_parede: Vec<String>,
    pub camadas_porta: Vec<String>,
    pub camadas_janela: Vec<String>,
    pub camadas_ignorar: Vec<String>,
    pub blocos_porta: Vec<String>,
    pub blocos_janela: Vec<String>,
    pub espessuras_aceitas_mm: Vec<f64>,
    pub pe_direito_mm: f64,
    pub altura_porta_mm: f64,
    pub altura_janela_mm: f64,
    pub peitoril_janela_mm: f64,
    /// Patamar de escada em L ou em U, do padrão do escritório (sai marcado como do perfil).
    #[serde(default = "patamar_escada_padrao")]
    pub patamar_escada_mm: f64,
    pub tolerancias_parede: ToleranciasParede,
}

fn patamar_escada_padrao() -> f64 {
    800.0
}

impl Default for PerfilDeReconhecimento {
    fn default() -> Self {
        Self::padrao()
    }
}

impl PerfilDeReconhecimento {
    /// Perfil padrão conforme as seções D1 e D2 da especificação.
    pub fn padrao() -> Self {
        let s = |lista: &[&str]| lista.iter().map(|v| (*v).to_string()).collect();
        PerfilDeReconhecimento {
            nome: "Padrão".to_string(),
            camadas_parede: s(&[
                "PAREDE",
                "PAREDES",
                "PAR",
                "ALV",
                "ALVENARIA",
                "AWALL",
                "WALL",
                "MURO",
                "DRYWALL",
                "GESSO ACARTONADO",
                "DIVISORIA",
            ]),
            camadas_porta: s(&["PORTA", "PORTAS", "PT", "ADOOR", "DOOR"]),
            camadas_janela: s(&[
                "JANELA",
                "JANELAS",
                "JAN",
                "AGLAZ",
                "WINDOW",
                "CAIXILHO",
                "ESQUADRIA",
            ]),
            camadas_ignorar: s(&[
                "COTA",
                "DIM",
                "TEXTO",
                "TEXT",
                "HACH",
                "MOBILIARIO",
                "MOB",
                "LAYOUT",
                "LOUCA",
                "VEGETACAO",
                "CARIMBO",
                "MOLDURA",
                "EIXO",
                "GRID",
                "VIEWPORT",
                "DEFPOINTS",
            ]),
            blocos_porta: s(&["PORTA", "PORTAS", "PT", "ADOOR", "DOOR"]),
            blocos_janela: s(&[
                "JANELA",
                "JANELAS",
                "JAN",
                "AGLAZ",
                "WINDOW",
                "CAIXILHO",
                "ESQUADRIA",
            ]),
            espessuras_aceitas_mm: vec![
                70.0, 90.0, 100.0, 115.0, 120.0, 140.0, 150.0, 190.0, 200.0, 250.0,
            ],
            pe_direito_mm: 2800.0,
            altura_porta_mm: 2100.0,
            altura_janela_mm: 1200.0,
            peitoril_janela_mm: 1000.0,
            patamar_escada_mm: patamar_escada_padrao(),
            tolerancias_parede: ToleranciasParede::default(),
        }
    }

    /// Valida todos os campos numéricos do perfil (recusa NaN, infinito, negativo ou mínimo > máximo).
    pub fn validar(&self) -> Result<(), String> {
        let positivo = |v: f64, nome: &str| {
            if !v.is_finite() || v <= 0.0 {
                Err(format!("campo '{nome}' deve ser finito e positivo"))
            } else {
                Ok(())
            }
        };
        if self.nome.trim().is_empty() {
            return Err("nome do perfil não pode ser vazio".to_string());
        }
        positivo(self.pe_direito_mm, "pe_direito_mm")?;
        positivo(self.altura_porta_mm, "altura_porta_mm")?;
        positivo(self.altura_janela_mm, "altura_janela_mm")?;
        positivo(self.patamar_escada_mm, "patamar_escada_mm")?;
        if !self.peitoril_janela_mm.is_finite() || self.peitoril_janela_mm < 0.0 {
            return Err("campo 'peitoril_janela_mm' deve ser finito e não negativo".to_string());
        }
        for &e in &self.espessuras_aceitas_mm {
            positivo(e, "espessuras_aceitas_mm")?;
        }
        let t = &self.tolerancias_parede;
        positivo(t.angulo_max_graus, "angulo_max_graus")?;
        positivo(t.espessura_min_mm, "espessura_min_mm")?;
        positivo(t.espessura_max_mm, "espessura_max_mm")?;
        if t.espessura_min_mm > t.espessura_max_mm {
            return Err("espessura_min_mm não pode ser maior que espessura_max_mm".to_string());
        }
        positivo(t.sobreposicao_min_mm, "sobreposicao_min_mm")?;
        if !t.sobreposicao_min_fracao.is_finite()
            || t.sobreposicao_min_fracao <= 0.0
            || t.sobreposicao_min_fracao > 1.0
        {
            return Err("sobreposicao_min_fracao deve estar em (0, 1]".to_string());
        }
        Ok(())
    }

    /// Classifica um nome de camada segundo a regra PAR-00.
    pub fn classificar_camada(&self, nome: &str) -> ClasseCamada {
        if casa_lista(nome, &self.camadas_ignorar) {
            return ClasseCamada::Ignorar;
        }
        if casa_lista(nome, &self.camadas_parede) {
            return ClasseCamada::Parede;
        }
        if casa_lista(nome, &self.camadas_porta) {
            return ClasseCamada::Porta;
        }
        if casa_lista(nome, &self.camadas_janela) {
            return ClasseCamada::Janela;
        }
        ClasseCamada::Desconhecida
    }

    /// Classifica um nome de bloco (porta, janela ou desconhecida).
    pub fn classificar_bloco(&self, nome: &str) -> ClasseCamada {
        if casa_lista(nome, &self.blocos_porta) {
            return ClasseCamada::Porta;
        }
        if casa_lista(nome, &self.blocos_janela) {
            return ClasseCamada::Janela;
        }
        ClasseCamada::Desconhecida
    }

    /// Indica se `espessura_mm` está a menos de 2 mm de alguma espessura aceita do perfil.
    pub fn espessura_na_lista(&self, espessura_mm: f64) -> bool {
        self.espessuras_aceitas_mm
            .iter()
            .any(|&e| (espessura_mm - e).abs() < 2.0)
    }
}

/// Palavras curtas que só valem como palavra inteira (ou prefixo separado) para evitar falsos
/// positivos como "PARAPEITO" casando com "PAR".
const PALAVRAS_CURTAS: &[&str] = &["PAR", "PT", "JAN", "MOB", "ALV", "DIM"];

fn casa_lista(nome: &str, lista: &[String]) -> bool {
    let colado = normalizar_identificador(nome);
    if colado.is_empty() {
        return false;
    }
    let palavras = palavras_normalizadas(nome);
    for padrao in lista {
        let alvo = normalizar_identificador(padrao);
        if alvo.is_empty() {
            continue;
        }
        if PALAVRAS_CURTAS.contains(&alvo.as_str()) {
            // Vale como palavra inteira (ex.: "PAR", "A-PAR-01") ou início seguido de dígito
            // (ex.: "PAR1", "PT01"), mas nunca "PARAPEITO".
            if palavras.iter().any(|p| {
                p == &alvo
                    || p.strip_prefix(&alvo).is_some_and(|resto| {
                        resto.chars().next().is_some_and(|c| c.is_ascii_digit())
                    })
            }) {
                return true;
            }
        } else if colado.contains(&alvo) {
            return true;
        }
    }
    false
}
