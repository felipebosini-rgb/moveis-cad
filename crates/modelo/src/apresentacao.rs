//! Etiquetas, cenas e desenhos 2D.

use serde::{Deserialize, Serialize};

use crate::ambiente::Ambiente;
use crate::desenho2d::Documento2D;
use crate::id::Id;
use crate::prancha::Prancha;
use crate::vista::DefinicaoDeVista;

/// Etiqueta (camada). Qualquer objeto que tem o campo `etiquetas` pode levar várias.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Etiqueta {
    pub nome: String,
    /// Cor RGB.
    pub cor: [u8; 3],
    pub visivel: bool,
}

/// Marca "A DEFINIR" da altura de parede ou de abertura que veio do padrão do escritório (o
/// perfil do reconhecimento) e ainda não foi confirmada pelo usuário.
pub const ETIQUETA_A_DEFINIR_ALTURA: &str = "A DEFINIR: altura";
/// Marca "A DEFINIR" do peitoril de abertura que veio do padrão do escritório.
pub const ETIQUETA_A_DEFINIR_PEITORIL: &str = "A DEFINIR: peitoril";
/// Marca "A DEFINIR" do pé-direito de nível que veio do padrão do escritório.
pub const ETIQUETA_A_DEFINIR_PE_DIREITO: &str = "A DEFINIR: pé-direito";
/// Marca "A DEFINIR" da cota do nível que veio do padrão do escritório (a cota 0 do COM-05).
pub const ETIQUETA_A_DEFINIR_COTA: &str = "A DEFINIR: cota";
/// Marca "A DEFINIR" do nível de saída ou de chegada de uma escada, quando a elevação de algum
/// dos dois níveis ainda não foi confirmada (veio do padrão do escritório).
pub const ETIQUETA_A_DEFINIR_NIVEL: &str = "A DEFINIR: nível";
/// Marca "A DEFINIR" do patamar de escada em L ou em U, que veio do padrão do escritório.
pub const ETIQUETA_A_DEFINIR_PATAMAR: &str = "A DEFINIR: patamar";
/// Marca de objeto criado pelo reconhecimento de um desenho DWG.
pub const ETIQUETA_RECONHECIDO_DO_DWG: &str = "Reconhecido do DWG";
/// Marca de objeto criado pela leitura de um arquivo do Revit (`.rvt`). É só de origem: não sai quando a
/// pessoa confere o objeto e não gera pendência no caderno.
pub const ETIQUETA_VEIO_DO_REVIT: &str = "Veio do Revit";
/// Começo do nome de toda marca "A CONFERIR": depois dele vem o motivo. O caderno trata como pendência a
/// etiqueta com "conferir" no nome, e como valor do escritório a que tem "perfil": nenhum motivo pode ter essa
/// segunda palavra.
pub const PREFIXO_A_CONFERIR: &str = "A CONFERIR: ";

/// Por que um objeto que veio do Revit pede conferência. Cada motivo é uma etiqueta de nome fixo, sem
/// medida no nome (o tamanho da diferença vai no aviso da importação), para o projeto não ganhar uma
/// etiqueta por parede. Um objeto pode levar mais de uma.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum MotivoAConferir {
    /// A forma não foi lida, e entrou uma caixa no lugar dela.
    FormaEmCaixa,
    /// O último desenho salvo pelo Revit contradiz a altura ou a espessura calculada da parede.
    AlturaOuEspessura,
    /// O último desenho salvo pelo Revit contradiz o comprimento calculado da parede.
    Comprimento,
    /// A parede não tem desenho salvo com que conferir o cálculo.
    SemDesenhoSalvo,
    /// A ponta em degrau ou em corte oblíquo da parede foi simplificada com risco para o comprimento.
    PontaSimplificada,
    /// O fundo do furo era inclinado com queda grande, e o peitoril entrou pelo trecho plano.
    PeitorilSimplificado,
    /// O arquivo novo do Revit traz este objeto só como malha, sem as medidas: ele ficou no projeto como estava. É a
    /// aplicação que dá e tira esta marca, e não a leitura. O projeto não guarda que ela já foi conferida: trazer o
    /// mesmo arquivo de novo a repõe.
    SoAForma,
}

impl MotivoAConferir {
    /// Todos os motivos, na ordem da lista.
    pub const TODOS: [MotivoAConferir; 7] = [
        MotivoAConferir::FormaEmCaixa,
        MotivoAConferir::AlturaOuEspessura,
        MotivoAConferir::Comprimento,
        MotivoAConferir::SemDesenhoSalvo,
        MotivoAConferir::PontaSimplificada,
        MotivoAConferir::PeitorilSimplificado,
        MotivoAConferir::SoAForma,
    ];

    /// O nome da etiqueta. Fica gravado nos projetos: não muda. Começa sempre por [`PREFIXO_A_CONFERIR`].
    pub const fn etiqueta(self) -> &'static str {
        match self {
            MotivoAConferir::FormaEmCaixa => "A CONFERIR: forma em caixa",
            MotivoAConferir::AlturaOuEspessura => "A CONFERIR: altura ou espessura",
            MotivoAConferir::Comprimento => "A CONFERIR: comprimento",
            MotivoAConferir::SemDesenhoSalvo => "A CONFERIR: sem desenho salvo",
            MotivoAConferir::PontaSimplificada => "A CONFERIR: ponta simplificada",
            MotivoAConferir::PeitorilSimplificado => "A CONFERIR: peitoril simplificado",
            MotivoAConferir::SoAForma => "A CONFERIR: o Revit agora traz só a forma",
        }
    }

    /// O motivo por extenso, para a pessoa saber o que conferir.
    pub const fn explicacao(self) -> &'static str {
        match self {
            MotivoAConferir::FormaEmCaixa => {
                "a forma não foi lida do Revit: entrou uma caixa no lugar dela"
            }
            MotivoAConferir::AlturaOuEspessura => {
                "o desenho salvo pelo Revit não bate com o cálculo: confira altura, espessura e comprimento"
            }
            MotivoAConferir::Comprimento => {
                "o comprimento calculado é diferente do último desenho salvo pelo Revit"
            }
            MotivoAConferir::SemDesenhoSalvo => {
                "o Revit não salvou um desenho desta parede para conferir as medidas"
            }
            MotivoAConferir::PontaSimplificada => {
                "a ponta em degrau ou inclinada entrou reta: confira o comprimento e o canto"
            }
            MotivoAConferir::PeitorilSimplificado => {
                "o fundo do vão é inclinado e o peitoril entrou pelo trecho plano: confira a altura"
            }
            MotivoAConferir::SoAForma => {
                "o arquivo novo do Revit não traz as medidas deste objeto: ele ficou como estava e pode ter mudado"
            }
        }
    }

    /// O motivo de uma etiqueta, pelo nome exato. `None` para outra etiqueta, inclusive a de um motivo que
    /// uma versão mais nova do programa tenha criado.
    pub fn da_etiqueta(nome: &str) -> Option<Self> {
        Self::TODOS.into_iter().find(|m| m.etiqueta() == nome)
    }
}

/// Projeção da câmera.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "tipo", rename_all = "snake_case")]
pub enum Projecao {
    /// Campo de visão vertical em graus.
    Perspectiva { campo_de_visao: f64 },
    /// Altura da área visível em mm.
    Ortogonal { altura: f64 },
}

/// Câmera salva, em mm, com o eixo Z para cima.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Camera {
    pub posicao: [f64; 3],
    pub alvo: [f64; 3],
    /// Direção "para cima" da imagem.
    pub cima: [f64; 3],
    pub projecao: Projecao,
}

/// Cena: câmera salva, ambiente e etiquetas visíveis.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Cena {
    pub nome: String,
    pub camera: Camera,
    /// `None` = projeto inteiro.
    pub ambiente: Option<Id<Ambiente>>,
    pub etiquetas_visiveis: Vec<Id<Etiqueta>>,
}

/// A quem pertence um desenho 2D.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(tag = "tipo", rename_all = "snake_case")]
pub enum DonoDesenho {
    Projeto,
    Ambiente {
        ambiente: Id<Ambiente>,
    },
    /// O desenho livre de uma vista nomeada (etapa 6A): só o que o usuário desenha por cima da
    /// vista gerada. No máximo um por vista.
    Vista {
        vista: Id<DefinicaoDeVista>,
    },
    /// O conteúdo do papel de uma prancha (etapa 6A): a folha com as janelas de vista, textos e
    /// linhas de papel. No máximo um por prancha.
    Prancha {
        prancha: Id<Prancha>,
    },
}

/// De onde vem um desenho do projeto de dono `Projeto`. A Planta escolhe o **desenho livre** (o que o usuário
/// desenha) entre os desenhos `Livre`: uma vista 2D gerada do corte 3D é `VistaDeCorte` e nunca toma o lugar dele.
/// É um marcador aditivo: sem o campo (arquivos anteriores), o desenho é `Livre`, e os desenhos `Livre` não o
/// gravam, então o JSON deles fica como era.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum OrigemDesenho {
    /// O desenho livre do projeto (o que o usuário desenha na Planta).
    #[default]
    Livre,
    /// A vista 2D gerada do corte 3D (o seletor da Planta abre e fecha; o desenho livre não a escolhe).
    VistaDeCorte,
}

impl OrigemDesenho {
    /// `true` para `Livre`: o campo não entra no JSON (desenho antigo e desenho livre ficam iguais).
    pub fn e_livre(&self) -> bool {
        *self == OrigemDesenho::Livre
    }
}

/// Desenho 2D no estilo DXF (camadas, entidades, cotas, folhas).
///
/// O conteúdo é um [`Documento2D`]: tabelas, entidades do modelo, blocos e folhas do papel
/// (ver o módulo `desenho2d`). Nas versões 1 e 2 do formato este campo era `conteudo`, um
/// texto opaco reservado; a conversão para a versão 3 guarda esse texto em
/// [`Documento2D::legado_texto`].
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Desenho2D {
    pub dono: DonoDesenho,
    pub nome: String,
    pub documento: Documento2D,
    /// A origem (ver [`OrigemDesenho`]). Ausente nos arquivos anteriores: `Livre`.
    #[serde(default, skip_serializing_if = "OrigemDesenho::e_livre")]
    pub origem: OrigemDesenho,
}

#[cfg(test)]
mod testes {
    use super::*;
    use crate::desenho2d::Documento2D;

    fn desenho(origem: OrigemDesenho) -> Desenho2D {
        Desenho2D {
            dono: DonoDesenho::Projeto,
            nome: "Planta".into(),
            documento: Documento2D::novo(),
            origem,
        }
    }

    /// O caderno (`cad2d::caderno::pendencias`) olha palavras no nome da etiqueta: "perfil" quer dizer valor do
    /// escritório, e "conferir", pendência. A marca de origem não pode ter nenhuma das duas.
    #[test]
    fn nomes_das_marcas_do_revit_sao_fixos_e_nao_confundem_o_caderno() {
        let nomes: Vec<&str> = MotivoAConferir::TODOS.map(|m| m.etiqueta()).to_vec();
        assert_eq!(
            nomes,
            [
                "A CONFERIR: forma em caixa",
                "A CONFERIR: altura ou espessura",
                "A CONFERIR: comprimento",
                "A CONFERIR: sem desenho salvo",
                "A CONFERIR: ponta simplificada",
                "A CONFERIR: peitoril simplificado",
                "A CONFERIR: o Revit agora traz só a forma",
            ],
            "o nome fica gravado nos projetos"
        );
        for m in MotivoAConferir::TODOS {
            let nome = m.etiqueta();
            assert!(nome.starts_with(PREFIXO_A_CONFERIR), "{nome}");
            assert!(nome.to_ascii_lowercase().contains("conferir"), "{nome}");
            assert!(!nome.to_lowercase().contains("perfil"), "{nome}");
            assert_eq!(MotivoAConferir::da_etiqueta(nome), Some(m));
            assert!(!m.explicacao().is_empty(), "{nome}");
        }
        assert_eq!(ETIQUETA_VEIO_DO_REVIT, "Veio do Revit");
        let origem = ETIQUETA_VEIO_DO_REVIT.to_lowercase();
        for palavra in ["conferir", "perfil", "duvida", "dúvida"] {
            assert!(!origem.contains(palavra));
        }
        for outro in [
            ETIQUETA_VEIO_DO_REVIT,
            "A CONFERIR: motivo novo",
            "conferir",
            "",
        ] {
            assert_eq!(MotivoAConferir::da_etiqueta(outro), None);
        }
    }

    #[test]
    fn desenho_livre_nao_grava_a_origem_e_o_antigo_abre_como_livre() {
        // O desenho livre sai do mesmo jeito de antes (sem o campo): arquivo antigo e novo ficam iguais.
        let json = serde_json::to_value(desenho(OrigemDesenho::Livre)).unwrap();
        assert!(json.get("origem").is_none(), "{json}");
        // Um desenho sem o campo (arquivo anterior) abre como livre.
        let antigo: Desenho2D = serde_json::from_value(json).unwrap();
        assert_eq!(antigo.origem, OrigemDesenho::Livre);
    }

    #[test]
    fn vista_de_corte_grava_a_origem_e_volta_igual() {
        let vista = desenho(OrigemDesenho::VistaDeCorte);
        let json = serde_json::to_value(&vista).unwrap();
        assert_eq!(json["origem"], "vista_de_corte");
        let volta: Desenho2D = serde_json::from_value(json).unwrap();
        assert_eq!(volta, vista);
    }
}
