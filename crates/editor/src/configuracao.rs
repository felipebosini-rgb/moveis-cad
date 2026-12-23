//! Configuração do usuário (gravada pelo programa na pasta de configuração do sistema; este
//! pacote só cuida do conteúdo, em texto JSON).

use serde::{Deserialize, Serialize};

use crate::mouse::EsquemaMouse;

/// Esquema usado enquanto a pessoa não escolheu.
pub const ESQUEMA_PADRAO: EsquemaMouse = EsquemaMouse::SketchUp;

/// Modo de trabalho da pessoa: que menus, ferramentas e painéis a tela mostra. Fica na
/// configuração do usuário (não no projeto): a mesma pessoa abre projetos de obra e de móvel
/// com o mesmo modo, e quem usa o programa para os dois troca no seletor do cabeçalho.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ModoDeTrabalho {
    /// Marcenaria: móveis, chapas, fabricação. É o modo de partida.
    #[default]
    Marcenaria,
    /// Arquitetura: obra (níveis, cômodos, pisos, forros, objetos de construção).
    Arquitetura,
}

/// Dados do escritório (PR 9b, item 2): quem assina as pranchas, com o registro profissional e o
/// contato. Ficam na configuração do usuário, fora do projeto: o carimbo copia estes campos para cada
/// prancha quando o caderno é gerado (ver `cad2d::caderno`). Campo vazio é "não preenchido".
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct DadosDoEscritorio {
    /// Nome do escritório.
    pub nome: String,
    /// Arquiteto responsável.
    pub arquiteto: String,
    /// Registro profissional (CAU ou CREA), em texto livre.
    pub registro: String,
    pub telefone: String,
    pub email: String,
    pub site: String,
    /// Caminho do arquivo do logotipo no computador (opcional; vazio = sem logotipo).
    pub logotipo: String,
}

impl DadosDoEscritorio {
    /// Os mesmos dados com os espaços das pontas tirados de cada campo: é o que se grava.
    pub fn aparados(&self) -> Self {
        DadosDoEscritorio {
            nome: self.nome.trim().to_owned(),
            arquiteto: self.arquiteto.trim().to_owned(),
            registro: self.registro.trim().to_owned(),
            telefone: self.telefone.trim().to_owned(),
            email: self.email.trim().to_owned(),
            site: self.site.trim().to_owned(),
            logotipo: self.logotipo.trim().to_owned(),
        }
    }
}

/// Configuração do usuário.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Configuracao {
    /// Versão do formato da configuração.
    #[serde(default = "versao_atual")]
    pub versao: u32,
    /// O programa de que a pessoa vem; `None` na primeira abertura (ainda não escolheu).
    #[serde(default)]
    pub esquema_mouse: Option<EsquemaMouse>,
    /// Modo de trabalho escolhido no cabeçalho. Arquivos antigos (sem o campo) ficam em
    /// marcenaria, como sempre foram.
    #[serde(default)]
    pub modo_de_trabalho: ModoDeTrabalho,
    /// Dados do escritório para o carimbo das pranchas (ausentes no arquivo: tudo vazio).
    #[serde(default)]
    pub escritorio: DadosDoEscritorio,
    /// Pasta da biblioteca da empresa, se a pessoa escolheu uma. Ausente (ou vazia) = a pasta padrão deste
    /// computador (quem resolve o caminho é o programa, não este pacote). Campo novo e opcional: quem não
    /// escolheu não o grava.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pasta_da_biblioteca: Option<String>,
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
            modo_de_trabalho: ModoDeTrabalho::Marcenaria,
            escritorio: DadosDoEscritorio::default(),
            pasta_da_biblioteca: None,
        }
    }

    /// A pasta da biblioteca escolhida pela pessoa, sem espaços nas pontas. `None` = a padrão.
    pub fn pasta_da_biblioteca(&self) -> Option<&str> {
        self.pasta_da_biblioteca
            .as_deref()
            .map(str::trim)
            .filter(|p| !p.is_empty())
    }

    /// Troca a pasta da biblioteca (`None` ou vazio volta à pasta padrão).
    pub fn escolher_pasta_da_biblioteca(&mut self, pasta: Option<String>) {
        self.pasta_da_biblioteca = pasta.map(|p| p.trim().to_owned()).filter(|p| !p.is_empty());
    }

    /// Os dados do escritório em uso.
    pub fn dados_do_escritorio(&self) -> &DadosDoEscritorio {
        &self.escritorio
    }

    /// Troca os dados do escritório (já aparados por quem chama).
    pub fn escolher_dados_do_escritorio(&mut self, dados: DadosDoEscritorio) {
        self.escritorio = dados;
    }

    /// O modo de trabalho em uso.
    pub fn modo_de_trabalho(&self) -> ModoDeTrabalho {
        self.modo_de_trabalho
    }

    pub fn escolher_modo_de_trabalho(&mut self, modo: ModoDeTrabalho) {
        self.modo_de_trabalho = modo;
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
    fn pasta_da_biblioteca_e_opcional_e_vai_e_volta() {
        let mut c = Configuracao::primeira_abertura();
        assert!(
            !c.para_texto().contains("pasta_da_biblioteca"),
            "quem não escolheu a pasta não grava o campo"
        );
        c.escolher_pasta_da_biblioteca(Some("  /rede/biblioteca  ".into()));
        assert_eq!(c.pasta_da_biblioteca(), Some("/rede/biblioteca"));
        assert_eq!(Configuracao::de_texto(&c.para_texto()).unwrap(), c);
        c.escolher_pasta_da_biblioteca(Some("   ".into()));
        assert_eq!(c.pasta_da_biblioteca(), None, "vazio vale como a padrão");
    }

    #[test]
    fn ida_e_volta_em_texto() {
        for esquema in [
            None,
            Some(EsquemaMouse::Promob),
            Some(EsquemaMouse::SketchUp),
        ] {
            for modo in [ModoDeTrabalho::Marcenaria, ModoDeTrabalho::Arquitetura] {
                let c = Configuracao {
                    versao: 1,
                    esquema_mouse: esquema,
                    modo_de_trabalho: modo,
                    escritorio: DadosDoEscritorio::default(),
                    pasta_da_biblioteca: None,
                };
                assert_eq!(Configuracao::de_texto(&c.para_texto()).unwrap(), c);
            }
        }
    }

    #[test]
    fn modo_de_trabalho_padrao_e_marcenaria_e_arquivo_antigo_tambem() {
        let c = Configuracao::primeira_abertura();
        assert_eq!(c.modo_de_trabalho(), ModoDeTrabalho::Marcenaria);
        // Configuração gravada antes do campo: segue em marcenaria.
        let antiga = Configuracao::de_texto(r#"{"versao":1,"esquema_mouse":"promob"}"#).unwrap();
        assert_eq!(antiga.modo_de_trabalho(), ModoDeTrabalho::Marcenaria);
        assert_eq!(antiga.esquema(), EsquemaMouse::Promob);
    }

    #[test]
    fn escolher_modo_grava_no_texto_com_nome_estavel() {
        let mut c = Configuracao::primeira_abertura();
        c.escolher_modo_de_trabalho(ModoDeTrabalho::Arquitetura);
        assert_eq!(c.modo_de_trabalho(), ModoDeTrabalho::Arquitetura);
        let v: serde_json::Value = serde_json::from_str(&c.para_texto()).unwrap();
        assert_eq!(v["modo_de_trabalho"], "arquitetura");
        assert!(
            c.e_primeira_abertura(),
            "escolher o modo não escolhe o esquema"
        );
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

    #[test]
    fn dados_do_escritorio_vao_e_voltam_pelo_texto() {
        let mut c = Configuracao::primeira_abertura();
        c.escolher_dados_do_escritorio(DadosDoEscritorio {
            nome: "Atelier Exemplo".into(),
            arquiteto: "Ana Exemplo".into(),
            registro: "CAU A12345-6".into(),
            telefone: "(11) 5555-0000".into(),
            email: "contato@exemplo.test".into(),
            site: "exemplo.test".into(),
            logotipo: "/tmp/logo.png".into(),
        });
        let volta = Configuracao::de_texto(&c.para_texto()).unwrap();
        assert_eq!(volta.dados_do_escritorio(), c.dados_do_escritorio());
        assert!(
            c.e_primeira_abertura(),
            "os dados do escritório não escolhem o esquema"
        );
    }

    #[test]
    fn arquivo_sem_escritorio_fica_tudo_vazio() {
        let antiga = Configuracao::de_texto(r#"{"versao":1,"esquema_mouse":"promob"}"#).unwrap();
        assert_eq!(antiga.dados_do_escritorio(), &DadosDoEscritorio::default());
        assert_eq!(antiga.esquema(), EsquemaMouse::Promob);
    }

    #[test]
    fn campo_do_escritorio_que_falta_fica_vazio() {
        let c = Configuracao::de_texto(r#"{"escritorio":{"nome":"Atelier"}}"#).unwrap();
        assert_eq!(c.dados_do_escritorio().nome, "Atelier");
        assert_eq!(c.dados_do_escritorio().registro, "");
    }

    #[test]
    fn aparados_tira_espacos_das_pontas() {
        let d = DadosDoEscritorio {
            nome: "  Atelier  ".into(),
            registro: " CREA 123 ".into(),
            ..DadosDoEscritorio::default()
        };
        let a = d.aparados();
        assert_eq!(a.nome, "Atelier");
        assert_eq!(a.registro, "CREA 123");
        assert_eq!(a.telefone, "");
    }
}
