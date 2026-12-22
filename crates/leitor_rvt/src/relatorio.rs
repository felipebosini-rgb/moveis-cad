//! O que a leitura encontrou: a versão, as contagens dos elementos, o que saiu aproximado e os
//! tempos. Nenhum campo traz caminho nem nome do arquivo.

use std::collections::BTreeMap;
use std::time::Duration;

/// Confiança que a biblioteca `rvt` declara para a versão do Revit, na sua matriz de suporte
/// embutida. É o que ela declara, **não** o que medimos aqui.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Confianca {
    /// A `rvt` declara o suporte como `partial` (2023, 2024 e 2025 na matriz dela).
    Parcial,
    /// A `rvt` declara o suporte como `experimental` (as outras versões que ela lê).
    #[default]
    Experimental,
}

impl Confianca {
    /// Traduz o status da matriz da `rvt`. Status que não seja `partial` ou `experimental`
    /// (inclusive `unsupported`) é `None`: quem chama trata como versão não lida.
    pub(crate) fn da_matriz(status: &str) -> Option<Self> {
        match status {
            "partial" => Some(Self::Parcial),
            "experimental" => Some(Self::Experimental),
            _ => None,
        }
    }
}

/// Elemento que saiu **aproximado**: a `rvt` não reconstruiu a forma dele e desenhou uma caixa
/// (ou uma caixa girada) no lugar. O IFC marca a origem em `BodySource`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Aproximado {
    /// GlobalId do elemento no IFC gerado. Vazio quando o elemento não tem GlobalId.
    pub global_id: String,
    /// Tipo IFC do elemento (`IfcWall`, `IfcSlab`...).
    pub tipo: String,
    /// Valor de `BodySource` do elemento: a origem da forma aproximada, como a `rvt` a declara.
    pub motivo: String,
}

/// Contagens e tempos de uma leitura.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Relatorio {
    /// Ano da versão do Revit em que o projeto foi salvo.
    pub ano: u32,
    /// Confiança que a `rvt` declara para esse ano (ver [`Confianca`]).
    pub confianca: Confianca,
    /// Quantos elementos há de cada tipo IFC.
    pub elementos_por_tipo: BTreeMap<String, usize>,
    /// Elementos no IFC gerado (todos os tipos).
    pub elementos: usize,
    /// Elementos que têm forma (extrusão, sólido ou mapa de representação).
    pub elementos_com_forma: usize,
    /// Níveis (pavimentos) no IFC gerado.
    pub niveis: usize,
    /// Elementos aproximados (ver [`Aproximado`]).
    pub aproximados: Vec<Aproximado>,
    /// Quantos elementos saíram de cada origem de forma (`BodySource`).
    pub fontes: BTreeMap<String, usize>,
    /// Avisos da biblioteca e da exportação, como a `rvt` os escreve (em inglês; este leitor não os
    /// traduz). O nome do arquivo salvo, quando a `rvt` o informa, sai trocado por `(arquivo)`.
    pub avisos: Vec<String>,
    /// O que indica que o modelo pode estar **incompleto**, em português. Vazio = nada indica falta.
    /// Preenchido por: paradas no orçamento de trabalho da `rvt`, limite de varredura do leitor
    /// (`walker-max-*`), gráficos salvos não lidos, registros de elemento que não foram exportados
    /// por falta de ElementId declarado, nenhum pavimento recuperado, tabela de elementos não
    /// reconhecida, registros que a busca de áreas não interpretou, fases não lidas, e escadas de
    /// vários pavimentos que não puderam ser lidas ou ficaram sem cópia dos andares de cima.
    /// Uma parte que saiu por limite de tamanho não chega aqui:
    /// vira erro ([`Erro::ConteudoGrande`](crate::Erro::ConteudoGrande)). A leitura continua `Ok`.
    pub incompleto: Vec<String>,
    /// Tempo de abrir o contêiner e conferir que é projeto do Revit.
    pub tempo_abrir: Duration,
    /// Tempo de montar o modelo (a exportação da `rvt`).
    pub tempo_converter: Duration,
    /// Tempo de escrever o IFC.
    pub tempo_escrever: Duration,
    /// Tempo total dentro da thread de leitura.
    pub tempo_total: Duration,
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn matriz_so_traduz_partial_e_experimental() {
        assert_eq!(Confianca::da_matriz("partial"), Some(Confianca::Parcial));
        assert_eq!(
            Confianca::da_matriz("experimental"),
            Some(Confianca::Experimental)
        );
        assert_eq!(Confianca::da_matriz("unsupported"), None);
        assert_eq!(Confianca::da_matriz("verified"), None);
    }
}
