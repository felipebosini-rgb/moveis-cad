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

/// Vínculo de um vão com a peça em que ele fica, guardado fora do IFC quando a peça veio da malha
/// salva: a malha já tem o furo, e o corte do IFC (`IfcRelVoidsElement`) a cortaria de novo.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct VinculoDeVao {
    /// GlobalId da peça que tem o furo: a parede (ou a laje de patamar).
    pub hospedeiro: String,
    /// GlobalId do vão (`IfcOpeningElement`), que continua no IFC.
    pub vao: String,
    /// GlobalId do que preenche o vão (porta, janela). `None` quando nada o preenche.
    pub preenchimento: Option<String>,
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
    /// GlobalIds das paredes desenhadas pela malha salva do Revit. O **comprimento delas é "a
    /// conferir"**: a malha divide os cantos de outro jeito que o IFC do Revit, então uma parede
    /// sozinha não serve para orçar nem para cortar. E cerca de 5% delas (até 9,5% num projeto, nos
    /// de 2024 comparados) nem ocupam o mesmo espaço que no IFC do Revit, sem que se saiba quais.
    pub paredes_da_malha: Vec<String>,
    /// GlobalIds das paredes com forma que **não** vieram da malha: ficaram com o contorno calculado
    /// (ou com a caixa do registro; nesse caso estão também em `aproximados`).
    pub paredes_calculadas: Vec<String>,
    /// Das `paredes_da_malha`, os GlobalIds daquelas em que a malha difere do cálculo em mais de 5 mm
    /// na base, no topo ou na espessura. A malha é o último desenho salvo e pode estar desatualizada:
    /// a conferir.
    pub paredes_com_malha_divergente: Vec<String>,
    /// Vãos das peças que vieram da malha (ver [`VinculoDeVao`]). É por aqui que a porta ou a janela
    /// chega à parede, porque o IFC gerado não traz esse corte.
    pub vinculos_de_vaos: Vec<VinculoDeVao>,
    /// Avisos da biblioteca e da exportação, como a `rvt` os escreve (em inglês; este leitor não os
    /// traduz). O nome do arquivo salvo, quando a `rvt` o informa, sai trocado por `(arquivo)`. No
    /// fim podem vir avisos deste leitor sobre a malha salva, em português.
    pub avisos: Vec<String>,
    /// O que indica que o modelo pode estar **incompleto**, em português. Vazio = nada indica falta.
    /// Preenchido por: paradas no orçamento de trabalho da `rvt`, limite de varredura do leitor
    /// (`walker-max-*`), gráficos salvos não lidos, registros de elemento que não foram exportados
    /// por falta de ElementId declarado, nenhum pavimento recuperado, tabela de elementos não
    /// reconhecida, registros que a busca de áreas não interpretou, fases não lidas, e escadas de
    /// vários pavimentos que não puderam ser lidas ou ficaram sem cópia dos andares de cima.
    /// Também quando a malha salva das paredes não pôde ser lida, inclusive por um limite de tamanho
    /// passado só nessa etapa: elas ficam com o contorno calculado. Uma parte que a exportação deixou
    /// de ler por limite de tamanho não chega aqui: vira erro
    /// ([`Erro::ConteudoGrande`](crate::Erro::ConteudoGrande)). A leitura continua `Ok`.
    pub incompleto: Vec<String>,
    /// Tempo de abrir o contêiner e conferir que é projeto do Revit.
    pub tempo_abrir: Duration,
    /// Tempo de montar o modelo (a exportação da `rvt`), sem a segunda passada.
    pub tempo_converter: Duration,
    /// Tempo da segunda passada, que põe a malha salva nas paredes. Zero quando ela não rodou.
    pub tempo_malha: Duration,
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
