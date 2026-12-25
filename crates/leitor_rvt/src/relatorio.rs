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
/// (reta, girada ou inclinada) no lugar. O IFC marca a origem em `BodySource`.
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

/// Por que uma parede pede conferência (ver [`Relatorio::paredes_a_conferir`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum MotivoDeConferir {
    /// Base, topo ou espessura da malha salva a mais de 5 mm do cálculo. A parede é desenhada pela malha
    /// (está em [`Relatorio::paredes_da_malha`]), a menos que a malha não sirva para desenhar.
    AlturaOuEspessura,
    /// Uma ponta da malha salva a mais de 5 mm da calculada, sem que a repartição normal do canto
    /// explique (a regra está no topo de `malha_salva.rs`).
    Comprimento,
    /// Não houve conferência: a parede não tem malha salva inteira, a leitura dela falhou ou não deu
    /// para medir as duas.
    SemMalha,
    /// A própria exportação já desenhou a parede pela malha salva: a conferência de comprimento não se
    /// aplica a ela. A diferença de altura ou espessura para o corpo do registro está em
    /// [`Relatorio::paredes_com_malha_divergente`].
    JaEmMalha,
}

impl MotivoDeConferir {
    /// Texto para a pessoa.
    pub fn texto(self) -> &'static str {
        match self {
            Self::AlturaOuEspessura => {
                "base, topo ou espessura calculada diferente do último desenho salvo pelo Revit: vale o desenho, que não garante o comprimento"
            }
            Self::Comprimento => "comprimento diferente do último desenho salvo pelo Revit",
            Self::SemMalha => "sem desenho salvo pelo Revit para conferir",
            Self::JaEmMalha => {
                "desenhada pelo último desenho salvo pelo Revit, que não garante o comprimento"
            }
        }
    }
}

/// Parede que a pessoa deve conferir.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParedeAConferir {
    /// GlobalId da parede no IFC gerado. Vazio quando ela não tem GlobalId.
    pub global_id: String,
    /// Só o primeiro que valer, na ordem de [`MotivoDeConferir`].
    pub motivo: MotivoDeConferir,
    /// A maior diferença do motivo, em mm inteiros. `None` quando não houve comparação
    /// ([`MotivoDeConferir::SemMalha`] e [`MotivoDeConferir::JaEmMalha`]).
    pub diferenca_mm: Option<u32>,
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
    /// Elementos que a biblioteca tirou do IFC porque o desenho salvo deles é vazio: a família feita só
    /// de outras famílias, que saem cada uma por si, e a que só recorta. Não entram em `elementos`, e
    /// segundo a biblioteca o IFC do Revit também não os traz. É aviso, não sinal de incompleto.
    pub sem_desenho_proprio: usize,
    /// GlobalIds das paredes desenhadas pela malha salva do Revit. O **comprimento delas é "a
    /// conferir" em qualquer modo**: a malha divide os cantos de outro jeito que o IFC do Revit, então
    /// uma parede sozinha não serve para orçar nem para cortar. Com
    /// [`Paredes::PelaMalha`](crate::Paredes::PelaMalha) são quase todas; no padrão, as que a própria
    /// exportação põe em malha e as que a malha contradiz na altura ou na espessura; com
    /// [`Paredes::SoCalculada`](crate::Paredes::SoCalculada), só as da exportação.
    pub paredes_da_malha: Vec<String>,
    /// GlobalIds das paredes com forma que **não** vieram da malha: ficaram com o contorno calculado
    /// (ou com a caixa do registro; nesse caso estão também em `aproximados`).
    pub paredes_calculadas: Vec<String>,
    /// As paredes que pedem conferência, com o motivo: das `paredes_calculadas`, as que a malha salva
    /// contradiz ou que não têm malha para comparar; e todas as `paredes_da_malha`. A que passou para a
    /// malha por causa da altura ou da espessura traz esse motivo e a diferença em mm. Só com
    /// [`Paredes::CalculadaConferida`](crate::Paredes::CalculadaConferida); nos outros modos sai vazia.
    /// **Estar fora da lista não é garantia:** nos projetos comparados ficaram de fora cerca de 4 em
    /// cada 10 paredes que seguem erradas (`docs/leitor-rvt-resultado-v031.md`).
    pub paredes_a_conferir: Vec<ParedeAConferir>,
    /// Das `paredes_da_malha`, os GlobalIds daquelas em que a malha difere do cálculo em mais de 5 mm
    /// na base, no topo ou na espessura (no padrão, todas as que passaram para a malha por isso). A malha
    /// é o último desenho salvo e pode estar desatualizada: a conferir.
    pub paredes_com_malha_divergente: Vec<String>,
    /// Vãos das peças que vieram da malha (ver [`VinculoDeVao`]). É por aqui que a porta ou a janela
    /// chega à parede, porque o IFC gerado não traz esse corte. O corte da parede calculada continua
    /// no IFC.
    pub vinculos_de_vaos: Vec<VinculoDeVao>,
    /// Avisos da biblioteca e da exportação, como a `rvt` os escreve (em inglês; este leitor não os
    /// traduz). O nome do arquivo salvo, quando a `rvt` o informa, sai trocado por `(arquivo)`. No
    /// fim podem vir avisos deste leitor, em português: elementos sem desenho próprio, pavimentos que não
    /// puderam ir para a altura deles e malha salva.
    pub avisos: Vec<String>,
    /// O que indica que o modelo pode estar **incompleto**, em português. Vazio = nada indica falta.
    /// Preenchido por: paradas no orçamento de trabalho da `rvt`, limite de varredura do leitor
    /// (`walker-max-*`), gráficos salvos não lidos, registros de elemento que não foram exportados
    /// por falta de ElementId declarado, nenhum pavimento recuperado, tabela de elementos não
    /// reconhecida, registros que a busca de áreas não interpretou, fases não lidas, escadas de
    /// vários pavimentos que não puderam ser lidas ou ficaram sem cópia dos andares de cima, e
    /// guarda-corpos e terrenos que a biblioteca deixou sem forma.
    /// Com [`Paredes::PelaMalha`](crate::Paredes::PelaMalha), também quando a malha salva não pôde ser
    /// lida, inclusive por um limite de tamanho passado só nessa etapa: as paredes ficam com o contorno
    /// calculado. No modo padrão isso é só aviso, e elas entram em `paredes_a_conferir`. Uma parte que
    /// a exportação deixou de ler não chega aqui: vira erro
    /// ([`Erro::ConteudoGrande`](crate::Erro::ConteudoGrande) pelo limite de tamanho,
    /// [`Erro::Danificado`](crate::Erro::Danificado) quando o arquivo está cortado). A leitura
    /// continua `Ok`.
    pub incompleto: Vec<String>,
    /// Tempo de abrir o contêiner e conferir que é projeto do Revit.
    pub tempo_abrir: Duration,
    /// Tempo de montar o modelo (a exportação da `rvt`), sem a segunda passada.
    pub tempo_converter: Duration,
    /// Tempo da segunda passada, que confere ou desenha as paredes pela malha salva. Zero quando ela
    /// não rodou.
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
