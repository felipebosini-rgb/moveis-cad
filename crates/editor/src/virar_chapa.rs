//! Virar chapa (etapa 3A, V1b): a sugestão de conversão de um modelo livre do projeto em chapas. Monta a lista de
//! linhas da janela "Virar chapa": nome, medidas, material, veio, posição, e se a linha está marcada ou travada (com o
//! motivo). Nada aqui grava: o projeto só muda depois, com a confirmação.
//!
//! Medidas em `Medida` (micrômetros). A posição da chapa vai no sistema do objeto, em milímetros, como `Transformacao`.

use std::fmt;

use modelo::{
    GeometriaLivre, Id, Material, Medida, ObjetoLivre, Projeto, TipoMaterial, Transformacao, Veio,
    material_do_projeto_pelo_nome,
};
use modelo_livre::placa::{PecaDoDesenho, PlacaPlana};

use crate::importacao::LimitesDeEspessura;

/// Folga (mm) entre a espessura desenhada e a do material para o material servir: 0,05 mm.
const FOLGA_DA_ESPESSURA_MM: f64 = 0.05;

/// O material que a chapa vai usar.
#[derive(Clone, Debug, PartialEq)]
pub enum MaterialDaLinha {
    /// Uma chapa do projeto, de espessura que bate.
    DoProjeto(Id<Material>),
    /// Um material provisório, a trocar depois; `origem` é o material pintado, se há (dá a cor, a foto e o veio).
    Provisorio {
        nome: String,
        origem: Option<Id<Material>>,
    },
}

/// Uma linha da janela: uma peça do desenho.
#[derive(Clone, Debug, PartialEq)]
pub struct LinhaDeConversao {
    pub faces: Vec<u32>,
    pub instancia: Option<u32>,
    pub nome: String,
    /// O que a chapa seria; `None` se a peça não serve.
    pub chapa: Option<ChapaSugerida>,
    /// Vai virar chapa. Peça que não serve nunca fica marcada.
    pub marcada: bool,
    /// Por que não serve.
    pub motivo: Option<String>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct ChapaSugerida {
    pub comprimento: Medida,
    pub largura: Medida,
    /// A espessura gravada: a do material, se ele serve; senão a desenhada.
    pub espessura: Medida,
    pub material: MaterialDaLinha,
    pub veio: Veio,
    /// Posição da chapa no sistema do objeto do desenho livre.
    pub posicao: Transformacao,
    pub pinturas_diferentes: bool,
    pub perde_pintura: bool,
    /// A medida exata, para refazer a conta ao trocar o material.
    #[allow(dead_code)] // sem leitura na primeira sentada do V1b (a segunda lê)
    placa: PlacaPlana,
    /// O veio foi girado pela pessoa.
    #[allow(dead_code)] // sem leitura na primeira sentada do V1b (a segunda lê)
    veio_girado: bool,
}

/// A janela inteira.
#[derive(Clone, Debug)]
pub struct Conversao {
    objeto: Id<ObjetoLivre>,
    #[allow(dead_code)] // sem leitura na primeira sentada do V1b (a segunda lê)
    geometria: GeometriaLivre,
    linhas: Vec<LinhaDeConversao>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ErroVirarChapa {
    SomenteLeitura,
    Inexistente,
    NaoAbre,
    NadaEscolhido,
}

impl fmt::Display for ErroVirarChapa {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let texto = match self {
            Self::SomenteLeitura => "o projeto está aberto só para leitura",
            Self::Inexistente => "o modelo livre não está no projeto",
            Self::NaoAbre => "o modelo livre não abre",
            Self::NadaEscolhido => {
                "Não há peça para virar chapa. Escolha uma face da peça, ou o desenho inteiro."
            }
        };
        f.write_str(texto)
    }
}

impl Conversao {
    /// A conversão de `objeto`, com as linhas já contadas (ver `Sessao::preparar_virar_chapa`).
    pub(crate) fn nova(
        objeto: Id<ObjetoLivre>,
        geometria: GeometriaLivre,
        linhas: Vec<LinhaDeConversao>,
    ) -> Self {
        Conversao {
            objeto,
            geometria,
            linhas,
        }
    }

    pub fn objeto(&self) -> Id<ObjetoLivre> {
        self.objeto
    }

    pub fn linhas(&self) -> &[LinhaDeConversao] {
        &self.linhas
    }

    /// A geometria do objeto de onde a conversão saiu (para conferir, ao gravar, que ela não mudou).
    #[allow(dead_code)] // sem uso na primeira sentada do V1b (a segunda usa)
    pub(crate) fn geometria(&self) -> &GeometriaLivre {
        &self.geometria
    }

    /// Quantas linhas estão marcadas.
    pub fn marcadas(&self) -> usize {
        self.linhas.iter().filter(|l| l.marcada).count()
    }

    /// Quantas linhas não estão marcadas.
    pub fn que_ficam(&self) -> usize {
        self.linhas.iter().filter(|l| !l.marcada).count()
    }

    /// Quantas linhas marcadas perdem a pintura da peça.
    pub fn perdem_pintura(&self) -> usize {
        self.linhas
            .iter()
            .filter(|l| l.marcada && l.chapa.as_ref().is_some_and(|c| c.perde_pintura))
            .count()
    }

    /// Quantas linhas marcadas viram chapa provisória.
    pub fn provisorias(&self) -> usize {
        self.linhas
            .iter()
            .filter(|l| {
                l.marcada
                    && l.chapa
                        .as_ref()
                        .is_some_and(|c| matches!(c.material, MaterialDaLinha::Provisorio { .. }))
            })
            .count()
    }
}

/// O texto de uma medida para as frases: milímetros com vírgula, até 3 casas, sem zeros à direita (`18000` µm vira
/// "18"; `18060` vira "18,06"; `2900` vira "2,9").
pub fn texto_da_medida(m: Medida) -> String {
    let um = m.um();
    let sinal = if um < 0 { "-" } else { "" };
    let absoluto = um.unsigned_abs();
    let inteiro = absoluto / 1000;
    let decimal = absoluto % 1000;
    if decimal == 0 {
        return format!("{sinal}{inteiro}");
    }
    let casas = format!("{decimal:03}");
    format!("{sinal}{inteiro},{}", casas.trim_end_matches('0'))
}

/// O material do projeto cujo nome na face é `nome` (`mat-projeto:<id>`). Nome de fora ou material que não está no
/// projeto: `None`.
fn material_pintado<'a>(projeto: &'a Projeto, nome: &str) -> Option<(Id<Material>, &'a Material)> {
    let id = material_do_projeto_pelo_nome(nome)?;
    projeto.obter(id).map(|mat| (id, mat))
}

/// O veio da chapa: `Comprimento` ou `Largura` pelo sentido da pintura, trocados se a pessoa girou.
fn sentido_do_veio(no_comprimento: bool, girado: bool) -> Veio {
    if no_comprimento != girado {
        Veio::Comprimento
    } else {
        Veio::Largura
    }
}

/// A conta de uma linha: a chapa sugerida, ou o motivo de a peça não servir. Os `limites` são os da empresa.
pub(crate) fn conta_da_linha(
    projeto: &Projeto,
    placa: &PlacaPlana,
    limites: LimitesDeEspessura,
) -> Result<ChapaSugerida, String> {
    let (Some(espessura), Some(comprimento), Some(largura)) = (
        Medida::de_mm(placa.espessura_mm),
        Medida::de_mm(placa.comprimento_mm),
        Medida::de_mm(placa.largura_mm),
    ) else {
        return Err("é grande demais".to_string());
    };
    if comprimento.um() <= 0 || largura.um() <= 0 {
        return Err("é pequena demais".to_string());
    }
    if espessura < limites.minima || espessura > limites.maxima {
        return Err(format!(
            "tem {} mm de espessura; chapa vai de {} a {} mm",
            texto_da_medida(espessura),
            texto_da_medida(limites.minima),
            texto_da_medida(limites.maxima)
        ));
    }

    let pintado = placa
        .pintura
        .as_ref()
        .and_then(|p| material_pintado(projeto, &p.material));
    let (material, espessura_gravada) = match pintado {
        Some((id, mat)) => match mat.espessura() {
            Some(esp_material)
                if mat.e_chapa()
                    && (placa.espessura_mm - esp_material.mm()).abs()
                        <= FOLGA_DA_ESPESSURA_MM + 1e-9 =>
            {
                (MaterialDaLinha::DoProjeto(id), esp_material)
            }
            _ => (
                MaterialDaLinha::Provisorio {
                    nome: format!("Desenho · {} · {} mm", mat.nome, texto_da_medida(espessura)),
                    origem: Some(id),
                },
                espessura,
            ),
        },
        None => (
            MaterialDaLinha::Provisorio {
                nome: format!("Desenho · Sem material · {} mm", texto_da_medida(espessura)),
                origem: None,
            },
            espessura,
        ),
    };

    let veio = match (pintado, placa.pintura.as_ref()) {
        (Some((_, mat)), Some(pintura))
            if matches!(mat.tipo, TipoMaterial::Chapa { tem_veio: true, .. }) =>
        {
            sentido_do_veio(pintura.veio_no_comprimento, false)
        }
        _ => Veio::Indiferente,
    };

    // A face principal fica no lugar; a diferença de espessura vai para o verso. O canto da principal é o da
    // origem da chapa (eixos: comprimento, largura e normal, como em `posicao_da_chapa` do importador).
    let normal = placa.normal;
    let origem = placa.canto_mm - normal * espessura_gravada.mm();
    let posicao = Transformacao {
        translacao: origem.to_array(),
        rotacao: [
            [placa.eixo_comprimento.x, placa.eixo_largura.x, normal.x],
            [placa.eixo_comprimento.y, placa.eixo_largura.y, normal.y],
            [placa.eixo_comprimento.z, placa.eixo_largura.z, normal.z],
        ],
    };
    if !posicao.e_finita() || !posicao.e_rotacao() {
        return Err("está numa posição que a chapa não aceita".to_string());
    }

    Ok(ChapaSugerida {
        comprimento,
        largura,
        espessura: espessura_gravada,
        material,
        veio,
        posicao,
        pinturas_diferentes: placa.pinturas_diferentes,
        perde_pintura: placa.perde_pintura,
        placa: placa.clone(),
        veio_girado: false,
    })
}

/// O nome da linha: o do grupo da peça (ou o da instância), sem espaços nas pontas. Vazio ou "Peça" vira "Peça N",
/// com N a posição da linha (1 é a primeira).
fn nome_da_linha(nome: &str, posicao: usize) -> String {
    let limpo = nome.trim();
    if limpo.is_empty() || limpo == "Peça" {
        format!("Peça {}", posicao + 1)
    } else {
        limpo.to_string()
    }
}

/// A linha de uma peça do desenho, na posição `posicao` da lista (0 é a primeira). Peça que não serve fica desmarcada,
/// com o motivo, e sem chapa.
pub(crate) fn linha_da_peca(
    projeto: &Projeto,
    peca: &PecaDoDesenho,
    limites: LimitesDeEspessura,
    posicao: usize,
) -> LinhaDeConversao {
    let (chapa, motivo) = match &peca.medida {
        Err(motivo) => (None, Some(motivo.to_string())),
        Ok(placa) => match conta_da_linha(projeto, placa, limites) {
            Ok(chapa) => (Some(chapa), None),
            Err(motivo) => (None, Some(motivo)),
        },
    };
    LinhaDeConversao {
        faces: peca.faces.clone(),
        instancia: peca.instancia,
        nome: nome_da_linha(&peca.nome, posicao),
        chapa,
        marcada: motivo.is_none(),
        motivo,
    }
}
