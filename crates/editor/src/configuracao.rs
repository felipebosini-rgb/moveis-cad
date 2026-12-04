//! Configuração do usuário (gravada pelo programa na pasta de configuração do sistema; este
//! pacote só cuida do conteúdo, em texto JSON).

use serde::{Deserialize, Serialize};

use crate::mouse::EsquemaMouse;

/// Esquema usado enquanto a pessoa não escolheu.
pub const ESQUEMA_PADRAO: EsquemaMouse = EsquemaMouse::SketchUp;

/// Configuração do usuário.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Configuracao {
    /// Versão do formato da configuração.
    #[serde(default = "versao_atual")]
    pub versao: u32,
    /// O programa de que a pessoa vem; `None` na primeira abertura (ainda não escolheu).
    #[serde(default)]
    pub esquema_mouse: Option<EsquemaMouse>,
}

fn versao_atual() -> u32 {
    1
}

impl Default for Configuracao {
    fn default() -> Self {
        Self::primeira_abertura()
    }
}

impl Configuracao {
    /// A configuração de quem abre o programa pela primeira vez: sem esquema escolhido.
    pub fn primeira_abertura() -> Self {
        Configuracao {
            versao: versao_atual(),
            esquema_mouse: None,
        }
    }

    /// Se a pessoa ainda não escolheu o esquema (o programa deve perguntar).
    pub fn e_primeira_abertura(&self) -> bool {
        self.esquema_mouse.is_none()
    }

    /// O esquema em uso (o padrão enquanto não houver escolha).
    pub fn esquema(&self) -> EsquemaMouse {
        self.esquema_mouse.unwrap_or(ESQUEMA_PADRAO)
    }

    pub fn escolher_esquema(&mut self, esquema: EsquemaMouse) {
        self.esquema_mouse = Some(esquema);
    }

    /// Texto JSON para gravar em disco.
    pub fn para_texto(&self) -> String {
        serde_json::to_string_pretty(self).unwrap_or_else(|_| "{}".into())
    }

    /// Lê o texto gravado. Texto vazio ou quebrado dá o erro; quem chama decide se volta à
    /// primeira abertura.
    pub fn de_texto(texto: &str) -> Result<Self, serde_json::Error> {
        serde_json::from_str(texto)
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn primeira_abertura_nao_tem_esquema() {
        let c = Configuracao::primeira_abertura();
        assert!(c.e_primeira_abertura());
        assert_eq!(c.esquema(), ESQUEMA_PADRAO);
        assert_eq!(Configuracao::default(), c);
    }

    #[test]
    fn escolher_tira_da_primeira_abertura() {
        let mut c = Configuracao::primeira_abertura();
        c.escolher_esquema(EsquemaMouse::AutoCad);
        assert!(!c.e_primeira_abertura());
        assert_eq!(c.esquema(), EsquemaMouse::AutoCad);
    }

    #[test]
    fn ida_e_volta_em_texto() {
        for esquema in [
            None,
            Some(EsquemaMouse::Promob),
            Some(EsquemaMouse::SketchUp),
        ] {
            let c = Configuracao {
                versao: 1,
                esquema_mouse: esquema,
            };
            assert_eq!(Configuracao::de_texto(&c.para_texto()).unwrap(), c);
        }
    }

    #[test]
    fn texto_gravado_tem_o_formato_esperado() {
        let mut c = Configuracao::primeira_abertura();
        c.escolher_esquema(EsquemaMouse::AutoCad);
        let v: serde_json::Value = serde_json::from_str(&c.para_texto()).unwrap();
        assert_eq!(v["esquema_mouse"], "autocad");
        assert_eq!(v["versao"], 1);
    }

    #[test]
    fn objeto_vazio_e_primeira_abertura_e_campos_novos_sao_ignorados() {
        let c = Configuracao::de_texto("{}").unwrap();
        assert!(c.e_primeira_abertura());
        let c = Configuracao::de_texto(r#"{"esquema_mouse":"promob","futuro":42}"#).unwrap();
        assert_eq!(c.esquema(), EsquemaMouse::Promob);
    }

    #[test]
    fn texto_quebrado_da_erro() {
        assert!(Configuracao::de_texto("").is_err());
        assert!(Configuracao::de_texto("{esquema").is_err());
        assert!(Configuracao::de_texto(r#"{"esquema_mouse":"blender"}"#).is_err());
    }
}
