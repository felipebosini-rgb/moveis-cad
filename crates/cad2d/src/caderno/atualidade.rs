//! Quadros velhos: o caderno gerado que não confere mais com o projeto (um cômodo renomeado, uma porta
//! trocada de tamanho, um móvel mudado). O programa acusa e não reescreve: quem gera o caderno de novo
//! resolve.
//!
//! Cobre os quadros da arquitetura (áreas, esquadrias e acabamentos), comparados com o quadro que o
//! projeto gera agora, e o índice dos móveis, velho quando um móvel do caderno mudou.

use std::collections::HashSet;

use modelo::{Desenho2D, Forma2D, Id, Prancha, Projeto, TipoDaVista};

use super::gerar_quadros_arquitetura;
use super::nucleo::{TipoDeCaderno, caderno_da_prancha, editadas_do_caderno};
use crate::vistas::camadas;

/// Os títulos dos quadros da arquitetura: o texto que começa cada quadro na folha.
pub const TITULO_AREAS: &str = "QUADRO DE ÁREAS";
pub const TITULO_ESQUADRIAS: &str = "QUADRO DE ESQUADRIAS";
pub const TITULO_ACABAMENTOS: &str = "QUADRO DE ACABAMENTOS";

/// Qual quadro da prancha ficou velho.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum QuadroDoCaderno {
    Areas,
    Esquadrias,
    Acabamentos,
    IndiceDosMoveis,
}

impl QuadroDoCaderno {
    fn de_titulo(texto: &str) -> Option<Self> {
        match texto {
            TITULO_AREAS => Some(Self::Areas),
            TITULO_ESQUADRIAS => Some(Self::Esquadrias),
            TITULO_ACABAMENTOS => Some(Self::Acabamentos),
            _ => None,
        }
    }

    fn nome(self) -> &'static str {
        match self {
            Self::Areas => "Quadro de áreas",
            Self::Esquadrias => "Quadro de esquadrias",
            Self::Acabamentos => "Quadro de acabamentos",
            Self::IndiceDosMoveis => "Índice dos móveis",
        }
    }
}

/// Um quadro de uma prancha do caderno que não confere mais com o projeto.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct QuadroVelho {
    pub prancha: Id<Prancha>,
    pub nome_da_prancha: String,
    pub quadro: QuadroDoCaderno,
    /// A prancha foi editada à mão depois de gerada: quem confere precisa olhar os dois.
    pub editada: bool,
}

impl QuadroVelho {
    /// A frase que a exportação e o painel A DEFINIR mostram.
    pub fn mensagem(&self) -> String {
        let base = format!(
            "{} desatualizado na prancha «{}»",
            self.quadro.nome(),
            self.nome_da_prancha
        );
        if self.editada {
            format!("{base}, editada à mão: gere o caderno de novo e confira os dois.")
        } else {
            format!("{base}: gere o caderno de novo.")
        }
    }
}

/// Os textos da camada dos quadros, na ordem das entidades.
fn textos_dos_quadros<'a>(entidades: impl Iterator<Item = &'a modelo::Entidade2D>) -> Vec<String> {
    entidades
        .filter(|e| e.comuns.camada == camadas::QUADRO)
        .filter_map(|e| match &e.forma {
            Forma2D::Texto(t) => Some(t.valor.clone()),
            _ => None,
        })
        .collect()
}

/// Os quadros de uma folha: o título e os textos até o próximo título, na ordem.
fn quadros_da_folha(textos: &[String]) -> Vec<(QuadroDoCaderno, Vec<String>)> {
    let mut quadros: Vec<(QuadroDoCaderno, Vec<String>)> = Vec::new();
    for t in textos {
        if let Some(q) = QuadroDoCaderno::de_titulo(t) {
            quadros.push((q, Vec::new()));
        } else if let Some((_, conteudo)) = quadros.last_mut() {
            conteudo.push(t.clone());
        }
    }
    quadros
}

/// A folha conta como editada à mão quando a regeneração a preserva: ou ela já está no conjunto das
/// editadas do caderno (automática e mudou), ou foi marcada como editada (`ETIQUETA_EDITADO`). A chave de
/// origem continua valendo nos dois casos (`caderno_da_prancha` não olha o valor).
fn editada_a_mao(
    prancha: &Prancha,
    editadas: &HashSet<Id<Prancha>>,
    id: Id<Prancha>,
    tipo: TipoDeCaderno,
) -> bool {
    editadas.contains(&id)
        || prancha
            .carimbo
            .campos
            .get(tipo.campo_origem())
            .map(String::as_str)
            == Some(super::ETIQUETA_EDITADO)
}

/// Prancha de índice: a do caderno dos móveis que não tem nenhuma janela de detalhe de marcenaria. É a
/// mesma regra de `pendencias_do_caderno_dos_moveis` (`vistas.is_empty()`); lá ela também escolhe a
/// prancha que a pendência cita.
fn e_prancha_de_indice(projeto: &Projeto, desenho: Option<&Desenho2D>) -> bool {
    let Some(desenho) = desenho else {
        return true;
    };
    !desenho.documento.folhas.iter().any(|f| {
        f.entidades.iter().any(|e| match &e.forma {
            Forma2D::Janela(j) => j
                .vista
                .and_then(|v| projeto.obter(v))
                .is_some_and(|def| matches!(def.tipo, TipoDaVista::DetalheDeMarcenaria { .. })),
            _ => false,
        })
    })
}

/// Uma prancha pedida que pode ter quadro velho: a da arquitetura com quadros gravados, ou a de índice.
enum Candidata<'a> {
    Arquitetura {
        id: Id<Prancha>,
        prancha: &'a Prancha,
        quadros: Vec<(QuadroDoCaderno, Vec<String>)>,
    },
    Indice {
        id: Id<Prancha>,
        prancha: &'a Prancha,
    },
}

/// Os quadros velhos do projeto, na ordem das pranchas.
///
/// Arquitetura: compara só os textos, em ordem, nunca a posição. Um quadro que cresce empurra os de baixo,
/// e eles continuam certos. Quadro que falta na folha não é acusado (quem edita pode ter apagado).
///
/// Marcenaria: o índice dos móveis é velho quando as pendências do caderno dos móveis têm alguma
/// `MovelMudou`: um móvel mudou, ou foi apagado e a folha que o cita não está editada à mão. Gerar o caderno
/// dos móveis de novo resolve.
pub fn quadros_velhos(projeto: &Projeto) -> Vec<QuadroVelho> {
    let todas: Vec<Id<Prancha>> = projeto
        .vista()
        .pranchas_em_ordem()
        .into_iter()
        .map(|(id, _)| id)
        .collect();
    quadros_velhos_de(projeto, &todas)
}

/// Os quadros velhos só das pranchas pedidas, na ordem das pranchas do projeto. Id que não é prancha de
/// caderno fica de fora. Só calcula o que as pedidas pedem: a referência do quadro da arquitetura só se
/// alguma pedida tem quadro gravado; o índice só se alguma pedida é índice; as editadas só do caderno que
/// aparece entre elas.
pub fn quadros_velhos_de(projeto: &Projeto, pranchas: &[Id<Prancha>]) -> Vec<QuadroVelho> {
    let vista = projeto.vista();
    let pedidas: HashSet<Id<Prancha>> = pranchas.iter().copied().collect();

    let mut candidatas: Vec<Candidata> = Vec::new();
    for (id, prancha) in vista.pranchas_em_ordem() {
        if !pedidas.contains(&id) {
            continue;
        }
        let desenho = vista.desenho_da_prancha(id).map(|(_, d)| d);
        match caderno_da_prancha(&prancha.carimbo) {
            Some(TipoDeCaderno::Arquitetura) => {
                let Some(desenho) = desenho else {
                    continue;
                };
                let textos: Vec<String> = desenho
                    .documento
                    .folhas
                    .iter()
                    .flat_map(|f| textos_dos_quadros(f.entidades.iter()))
                    .collect();
                let quadros = quadros_da_folha(&textos);
                if !quadros.is_empty() {
                    candidatas.push(Candidata::Arquitetura {
                        id,
                        prancha,
                        quadros,
                    });
                }
            }
            Some(TipoDeCaderno::Marcenaria) if e_prancha_de_indice(projeto, desenho) => {
                candidatas.push(Candidata::Indice { id, prancha });
            }
            Some(TipoDeCaderno::Marcenaria) | None => {}
        }
    }

    let tem_arquitetura = candidatas
        .iter()
        .any(|c| matches!(c, Candidata::Arquitetura { .. }));
    let tem_indice = candidatas
        .iter()
        .any(|c| matches!(c, Candidata::Indice { .. }));

    // O quadro que o projeto gera agora, calculado uma vez e só se alguma pedida tem quadro.
    let ref_quadros = if tem_arquitetura {
        let referencia = gerar_quadros_arquitetura(projeto, (35.0, 270.0), 1.0);
        quadros_da_folha(&textos_dos_quadros(referencia.modelo.iter()))
    } else {
        Vec::new()
    };
    let editadas_arq = if tem_arquitetura {
        editadas_do_caderno(vista, TipoDeCaderno::Arquitetura)
    } else {
        HashSet::new()
    };
    let indice_velho = tem_indice && super::marcenaria::indice_dos_moveis_velho(projeto);
    let editadas_mar = if indice_velho {
        editadas_do_caderno(vista, TipoDeCaderno::Marcenaria)
    } else {
        HashSet::new()
    };

    let mut velhos = Vec::new();
    for candidata in candidatas {
        match candidata {
            Candidata::Arquitetura {
                id,
                prancha,
                quadros,
            } => {
                let editada = editada_a_mao(prancha, &editadas_arq, id, TipoDeCaderno::Arquitetura);
                for (quadro, conteudo) in quadros {
                    let confere = ref_quadros
                        .iter()
                        .find(|(q, _)| *q == quadro)
                        .is_some_and(|(_, c)| *c == conteudo);
                    if !confere {
                        velhos.push(QuadroVelho {
                            prancha: id,
                            nome_da_prancha: prancha.nome.clone(),
                            quadro,
                            editada,
                        });
                    }
                }
            }
            Candidata::Indice { id, prancha } => {
                if indice_velho {
                    velhos.push(QuadroVelho {
                        prancha: id,
                        nome_da_prancha: prancha.nome.clone(),
                        quadro: QuadroDoCaderno::IndiceDosMoveis,
                        editada: editada_a_mao(
                            prancha,
                            &editadas_mar,
                            id,
                            TipoDeCaderno::Marcenaria,
                        ),
                    });
                }
            }
        }
    }
    velhos
}

/// As pranchas pedidas com quadro velho que não foram editadas à mão: são as que levam o selo da exportação
/// por causa do quadro (a editada não leva, por causa do quadro).
pub(super) fn pranchas_com_quadro_velho_nao_editado(
    projeto: &Projeto,
    pranchas: &[Id<Prancha>],
) -> HashSet<Id<Prancha>> {
    quadros_velhos_de(projeto, pranchas)
        .into_iter()
        .filter(|q| !q.editada)
        .map(|q| q.prancha)
        .collect()
}

#[cfg(test)]
mod testes {
    use super::*;

    /// Item 4 (A6b): todo título de quadro que `gerar_quadros_arquitetura` desenha (o texto da camada
    /// `AX-QUADRO` com o alinhamento horizontal 1, o do título em `desenhar_tabela_quadro`) tem entrada em
    /// `QuadroDoCaderno::de_titulo`. Se um quadro novo não entra ali, a conta de `quadros_da_folha` cai.
    /// Usa o projeto vazio: os três quadros saem sempre, com ou sem cômodo.
    #[test]
    fn quadro_novo_tem_entrada_em_de_titulo() {
        let projeto = Projeto::novo("Teste");
        let gerado = gerar_quadros_arquitetura(&projeto, (35.0, 270.0), 1.0);
        let titulos_desenhados = gerado
            .modelo
            .iter()
            .filter(|e| e.comuns.camada == camadas::QUADRO)
            .filter_map(|e| match &e.forma {
                Forma2D::Texto(t) if t.alinhamento_h == 1 => Some(t.valor.clone()),
                _ => None,
            })
            .count();
        let reconhecidos = quadros_da_folha(&textos_dos_quadros(gerado.modelo.iter())).len();
        assert!(titulos_desenhados > 0, "nenhum título de quadro desenhado");
        assert_eq!(
            reconhecidos, titulos_desenhados,
            "quadro novo sem entrada em QuadroDoCaderno: inclua em de_titulo"
        );
    }
}
