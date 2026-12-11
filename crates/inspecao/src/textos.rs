//! Textos em português simples para cada código de achado do exame de blocos.
//!
//! Todos os textos ficam centralizados aqui para facilitar revisão: três frases curtas por código
//! (**o que é**, **o que acontece se ignorar**, **o que fazer**), escritas para a arquiteta sem
//! jargão técnico.

use crate::{Achado, Codigo};

/// As três frases de explicação exibidas na tela "Saúde do bloco".
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TextosDoAchado {
    pub o_que_e: String,
    pub o_que_acontece: String,
    pub o_que_fazer: String,
}

/// Devolve os três textos em português simples para um [`Achado`].
pub fn textos(achado: &Achado) -> TextosDoAchado {
    let (e, a, f) = match achado.codigo {
        Codigo::B01 => (
            "Alguns pontos ou posições deste bloco têm coordenadas inválidas.",
            "No render isso pode estourar a luz ou fazer o bloco sumir da imagem.",
            "O programa removeu ou isolou as partes afetadas; confira se o bloco ficou inteiro.",
        ),
        Codigo::B02 => (
            "O bloco contém triângulos sem área ou com vértices repetidos.",
            "Eles aumentam o peso do arquivo sem acrescentar forma visível.",
            "O programa removeu esses triângulos automaticamente.",
        ),
        Codigo::B02i => (
            "O bloco tem detalhes bem pequenos de superfície curva.",
            "Isso é normal em curvas detalhadas e não causa erro na imagem.",
            "Nenhuma ação é necessária; os triângulos foram mantidos.",
        ),
        Codigo::B03 => (
            "Existem faces idênticas exatamente no mesmo lugar dentro do bloco.",
            "Na tela e no render essas faces podem cintilar ou manchar a superfície.",
            "O programa removeu as cópias duplicadas automaticamente.",
        ),
        Codigo::B04 => (
            "Parte do bloco fechado está com o lado de fora virado para dentro.",
            "Isso pode causar sombras escuras ou reflexos estranhos no render.",
            "O programa corrigiu a orientação das faces automaticamente.",
        ),
        Codigo::B04i => (
            "Uma superfície aberta deste bloco mistura frente e verso.",
            "No SketchUp isso é comum e normalmente não estraga o render.",
            "Nenhuma ação obrigatória; revise apenas se notar sombreamento estranho.",
        ),
        Codigo::B05 => (
            "Uma peça deste bloco foi espelhada com escala invertida.",
            "Sem ajuste, a iluminação pode interpretar a face ao contrário.",
            "O programa ajustou a orientação dos triângulos automaticamente.",
        ),
        Codigo::B05a => (
            "Uma peça deste bloco está completamente achatada em uma dimensão.",
            "Ela não consegue ser iluminada direito e pode gerar falhas no render.",
            "Essa parte foi colocada em quarentena; troque ou exclua a peça.",
        ),
        Codigo::B06 => (
            "O tamanho deste bloco parece muito fora do padrão esperado.",
            "Ele pode aparecer gigante cobrindo o projeto ou minúsculo e difícil de achar.",
            "Confira a unidade ou aplique o fator de escala sugerido antes de usar.",
        ),
        Codigo::B07 => (
            "O bloco foi desenhado muito longe do ponto zero do arquivo.",
            "Modelos muito distantes perdem precisão e podem tremer na tela.",
            "O programa recentrou a geometria mantendo o bloco na posição correta.",
        ),
        Codigo::B08 => (
            "Este bloco usa material transparente, como vidro ou cúpula.",
            "Sem conversão, o material transparente apareceria opaco na visualização.",
            "O programa converteu esse material automaticamente para o vidro do Axiordos.",
        ),
        Codigo::B09 => (
            "Um material do bloco tem valores de cor fora da faixa permitida.",
            "Cores inválidas podem causar manchas ou estouros de luz no render.",
            "O programa ajustou a cor para a faixa válida automaticamente.",
        ),
        Codigo::B10 => (
            "Uma textura usada pelo bloco está faltando ou não pôde ser lida.",
            "A peça vai aparecer apenas com a cor lisa do material, sem a imagem.",
            "Se precisar da estampa, reimporte com a imagem na mesma pasta ou troque o material.",
        ),
        Codigo::B11 => (
            "O bloco traz imagens de textura maiores do que o necessário.",
            "Texturas gigantes deixam o arquivo pesado e consomem muita memória.",
            "O programa reduziu a imagem automaticamente mantendo boa qualidade.",
        ),
        Codigo::B12 => (
            "Este bloco tem muitos polígonos para um objeto de decoração.",
            "Blocos muito pesados deixam a navegação lenta e aproximam o projeto do limite.",
            "Use a simplificação com prévia para reduzir o peso sem perder a forma.",
        ),
        Codigo::B13 => (
            "O arquivo original contém materiais, texturas ou nós vazios sem uso.",
            "Esse excesso ocupa espaço à toa no projeto.",
            "A versão limpa descartou automaticamente tudo o que não é usado.",
        ),
        Codigo::B14 => (
            "O bloco traz luzes ou emissão de brilho embutidas no arquivo original.",
            "Luzes escondidas em blocos costumam estourar o brilho do render inteiro.",
            "As luzes do arquivo foram ignoradas; use o botão para inserir uma luminária nossa no lugar.",
        ),
        Codigo::B15 => (
            "O arquivo do SketchUp continha peças ou etiquetas ocultas.",
            "Peças escondidas pesam no arquivo e podem aparecer fora do lugar.",
            "As partes ocultas foram deixadas de fora da versão limpa.",
        ),
        Codigo::B16 => (
            "Este bloco não tem nenhuma superfície visível para desenhar.",
            "Ele entraria no projeto sem aparecer na tela nem na planta.",
            "O bloco foi colocado em quarentena; verifique o arquivo original ou exclua.",
        ),
        Codigo::B17 => (
            "Há pontos soltos perdidos muito longe do corpo principal do bloco.",
            "Isso aumenta artificialmente a caixa de seleção e atrapalha o enquadramento.",
            "Confirme a remoção dessas partes perdidas para corrigir a caixa do bloco.",
        ),
        Codigo::B18 => (
            "Não foi possível abrir ou ler este arquivo de bloco.",
            "O arquivo pode estar corrompido, incompleto ou em um formato incompatível.",
            "Nada foi adicionado ao projeto; baixe o arquivo novamente ou exporte em GLB/OBJ.",
        ),
    };
    TextosDoAchado {
        o_que_e: e.to_owned(),
        o_que_acontece: a.to_owned(),
        o_que_fazer: f.to_owned(),
    }
}
