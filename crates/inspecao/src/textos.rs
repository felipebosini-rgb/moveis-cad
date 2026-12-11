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

/// Formata inteiro com ponto a cada três dígitos (`200.000`).
pub fn formatar_inteiro(n: u64) -> String {
    let digitos = n.to_string();
    let mut saida = String::with_capacity(digitos.len() + digitos.len() / 3);
    for (i, c) in digitos.chars().enumerate() {
        if i > 0 && (digitos.len() - i).is_multiple_of(3) {
            saida.push('.');
        }
        saida.push(c);
    }
    saida
}

/// Formata uma medida em mm como metros em português (ex.: `"3.000 m"`, `"2,40 m"`, `"0,003 m"`).
pub fn formatar_metros(mm: f64) -> String {
    let metros = mm / 1000.0;
    if !metros.is_finite() {
        return "0 m".to_owned();
    }
    if metros >= 100.0 {
        format!("{} m", formatar_inteiro(metros.round() as u64))
    } else if metros >= 1.0 {
        format!("{:.2} m", metros).replace('.', ",")
    } else if metros >= 0.01 {
        format!("{:.2} m", metros).replace('.', ",")
    } else {
        format!("{:.4} m", metros).replace('.', ",")
    }
}

/// Formata uma medida em mm como centímetros em português (ex.: `"300 cm"`, `"45,5 cm"`).
pub fn formatar_centimetros(mm: f64) -> String {
    let cm = mm / 10.0;
    if !cm.is_finite() {
        return "0 cm".to_owned();
    }
    if (cm - cm.round()).abs() < 0.05 {
        format!("{} cm", formatar_inteiro(cm.round().max(0.0) as u64))
    } else {
        format!("{:.1} cm", cm).replace('.', ",")
    }
}

/// Devolve os três textos em português simples para um [`Achado`].
pub fn textos(achado: &Achado) -> TextosDoAchado {
    match achado.codigo {
        Codigo::B01 => TextosDoAchado {
            o_que_e: "Alguns pontos ou posições deste bloco têm coordenadas inválidas.".to_owned(),
            o_que_acontece:
                "No render isso pode estourar a luz ou fazer o bloco sumir da imagem.".to_owned(),
            o_que_fazer:
                "O programa removeu ou isolou as partes afetadas; confira se o bloco ficou inteiro."
                    .to_owned(),
        },
        Codigo::B02 => TextosDoAchado {
            o_que_e: "O bloco contém triângulos sem área ou com vértices repetidos.".to_owned(),
            o_que_acontece: "Eles aumentam o peso do arquivo sem acrescentar forma visível."
                .to_owned(),
            o_que_fazer: "O programa removeu esses triângulos automaticamente.".to_owned(),
        },
        Codigo::B02i => TextosDoAchado {
            o_que_e: "O bloco tem detalhes bem pequenos de superfície curva.".to_owned(),
            o_que_acontece: "Isso é normal em curvas detalhadas e não causa erro na imagem."
                .to_owned(),
            o_que_fazer: "Nenhuma ação é necessária; os triângulos foram mantidos.".to_owned(),
        },
        Codigo::B03 => TextosDoAchado {
            o_que_e: "Existem faces idênticas exatamente no mesmo lugar dentro do bloco.".to_owned(),
            o_que_acontece:
                "Na tela e no render essas faces podem cintilar ou manchar a superfície."
                    .to_owned(),
            o_que_fazer: "O programa removeu as cópias duplicadas automaticamente.".to_owned(),
        },
        Codigo::B04 => TextosDoAchado {
            o_que_e: "Parte do bloco fechado está com o lado de fora virado para dentro."
                .to_owned(),
            o_que_acontece: "Isso pode causar sombras escuras ou reflexos estranhos no render."
                .to_owned(),
            o_que_fazer: "O programa corrigiu a orientação das faces automaticamente.".to_owned(),
        },
        Codigo::B04i => TextosDoAchado {
            o_que_e: "Uma superfície aberta deste bloco mistura frente e verso.".to_owned(),
            o_que_acontece: "No SketchUp isso é comum e normalmente não estraga o render."
                .to_owned(),
            o_que_fazer: "Nenhuma ação obrigatória; revise apenas se notar sombreamento estranho."
                .to_owned(),
        },
        Codigo::B05 => TextosDoAchado {
            o_que_e: "Uma peça deste bloco foi espelhada com escala invertida.".to_owned(),
            o_que_acontece: "Sem ajuste, a iluminação pode interpretar a face ao contrário."
                .to_owned(),
            o_que_fazer: "O programa ajustou a orientação dos triângulos automaticamente."
                .to_owned(),
        },
        Codigo::B05a => TextosDoAchado {
            o_que_e: "Uma peça deste bloco está completamente achatada em uma dimensão.".to_owned(),
            o_que_acontece:
                "Ela não consegue ser iluminada direito e pode gerar falhas no render.".to_owned(),
            o_que_fazer: "Essa parte foi colocada em quarentena; troque ou exclua a peça."
                .to_owned(),
        },
        Codigo::B06 => {
            let o_que_e = match achado.medida.filter(|m| m.is_finite() && *m > 0.0) {
                Some(mm) => format!(
                    "Parece que a unidade está errada: o bloco tem {}.",
                    formatar_metros(mm)
                ),
                None => "O tamanho deste bloco parece muito fora do padrão esperado.".to_owned(),
            };
            TextosDoAchado {
                o_que_e,
                o_que_acontece:
                    "Ele pode aparecer gigante cobrindo o projeto ou minúsculo e difícil de achar."
                        .to_owned(),
                o_que_fazer:
                    "Confira a unidade ou aplique o fator de escala sugerido antes de usar."
                        .to_owned(),
            }
        }
        Codigo::B07 => TextosDoAchado {
            o_que_e: "O bloco foi desenhado muito longe do ponto zero do arquivo.".to_owned(),
            o_que_acontece: "Modelos muito distantes perdem precisão e podem tremer na tela."
                .to_owned(),
            o_que_fazer: "O programa recentrou a geometria mantendo o bloco na posição correta."
                .to_owned(),
        },
        Codigo::B08 => {
            let o_que_e = if achado.quantidade == 1 {
                "1 material transparente virou vidro.".to_owned()
            } else {
                format!(
                    "{} materiais transparentes viraram vidro.",
                    formatar_inteiro(achado.quantidade)
                )
            };
            TextosDoAchado {
                o_que_e,
                o_que_acontece:
                    "Sem conversão, o material transparente apareceria opaco na visualização."
                        .to_owned(),
                o_que_fazer:
                    "O programa converteu esse material automaticamente para o vidro do Axiordos."
                        .to_owned(),
            }
        }
        Codigo::B09 => TextosDoAchado {
            o_que_e: "Um material do bloco tem valores de cor fora da faixa permitida.".to_owned(),
            o_que_acontece: "Cores inválidas podem causar manchas ou estouros de luz no render."
                .to_owned(),
            o_que_fazer: "O programa ajustou a cor para a faixa válida automaticamente.".to_owned(),
        },
        Codigo::B10 => TextosDoAchado {
            o_que_e: "Uma textura usada pelo bloco está faltando ou não pôde ser lida.".to_owned(),
            o_que_acontece: "A peça vai aparecer apenas com a cor lisa do material, sem a imagem."
                .to_owned(),
            o_que_fazer:
                "Se precisar da estampa, reimporte com a imagem na mesma pasta ou troque o material."
                    .to_owned(),
        },
        Codigo::B11 => TextosDoAchado {
            o_que_e: "O bloco traz imagens de textura maiores do que o necessário.".to_owned(),
            o_que_acontece: "Texturas gigantes deixam o arquivo pesado e consomem muita memória."
                .to_owned(),
            o_que_fazer: "O programa reduziu a imagem automaticamente mantendo boa qualidade."
                .to_owned(),
        },
        Codigo::B12 => {
            let o_que_e = if achado.quantidade > 0 {
                format!(
                    "Este bloco tem {} triângulos; o projeto aguenta até 8 milhões no total.",
                    formatar_inteiro(achado.quantidade)
                )
            } else {
                "Este bloco tem muitos polígonos para um objeto de decoração.".to_owned()
            };
            TextosDoAchado {
                o_que_e,
                o_que_acontece:
                    "Blocos muito pesados deixam a navegação lenta e aproximam o projeto do limite."
                        .to_owned(),
                o_que_fazer:
                    "Use a simplificação com prévia para reduzir o peso sem perder a forma."
                        .to_owned(),
            }
        }
        Codigo::B13 => TextosDoAchado {
            o_que_e: "O arquivo original contém materiais, texturas ou nós vazios sem uso."
                .to_owned(),
            o_que_acontece: "Esse excesso ocupa espaço à toa no projeto.".to_owned(),
            o_que_fazer: "A versão limpa descartou automaticamente tudo o que não é usado."
                .to_owned(),
        },
        Codigo::B14 => TextosDoAchado {
            o_que_e: "O bloco traz luzes ou emissão de brilho embutidas no arquivo original."
                .to_owned(),
            o_que_acontece:
                "Luzes escondidas em blocos costumam estourar o brilho do render inteiro."
                    .to_owned(),
            o_que_fazer:
                "A luz que veio com o bloco foi ignorada. Depois de inserir, use Pôr luminária aqui."
                    .to_owned(),
        },
        Codigo::B15 => {
            let o_que_e = if achado.quantidade == 1 {
                "1 parte oculta do SketchUp ficou de fora.".to_owned()
            } else {
                format!(
                    "{} partes ocultas do SketchUp ficaram de fora.",
                    formatar_inteiro(achado.quantidade)
                )
            };
            TextosDoAchado {
                o_que_e,
                o_que_acontece: "Peças escondidas pesam no arquivo e podem aparecer fora do lugar."
                    .to_owned(),
                o_que_fazer: "As partes ocultas foram deixadas de fora da versão limpa.".to_owned(),
            }
        }
        Codigo::B16 => TextosDoAchado {
            o_que_e: "Este bloco não tem nenhuma superfície visível para desenhar.".to_owned(),
            o_que_acontece: "Ele entraria no projeto sem aparecer na tela nem na planta."
                .to_owned(),
            o_que_fazer:
                "O bloco foi colocado em quarentena; verifique o arquivo original ou exclua."
                    .to_owned(),
        },
        Codigo::B17 => {
            let o_que_e = if achado.quantidade == 1 {
                "Há 1 ponto muito longe do resto do bloco.".to_owned()
            } else {
                format!(
                    "Há {} pontos muito longe do resto do bloco.",
                    formatar_inteiro(achado.quantidade)
                )
            };
            TextosDoAchado {
                o_que_e,
                o_que_acontece:
                    "Isso aumenta artificialmente a caixa de seleção e atrapalha o enquadramento."
                        .to_owned(),
                o_que_fazer:
                    "Confirme a remoção dessas partes perdidas para corrigir a caixa do bloco."
                        .to_owned(),
            }
        }
        Codigo::B18 => {
            let motivo = achado
                .dados_extras
                .as_ref()
                .and_then(|d| d.get("motivo"))
                .and_then(|v| v.as_str())
                .map(str::trim)
                .filter(|s| !s.is_empty());
            let o_que_e = match motivo {
                Some(m) => format!("Não foi possível abrir ou ler este arquivo: {m}"),
                None => "Não foi possível abrir ou ler este arquivo de bloco.".to_owned(),
            };
            TextosDoAchado {
                o_que_e,
                o_que_acontece:
                    "O arquivo pode estar corrompido, incompleto ou em um formato incompatível."
                        .to_owned(),
                o_que_fazer:
                    "Nada foi adicionado ao projeto; baixe o arquivo novamente ou exporte em GLB/OBJ."
                        .to_owned(),
            }
        }
        Codigo::B19 => TextosDoAchado {
            o_que_e: "Este bloco causou erro de luz ou brilho anômalo durante o render.".to_owned(),
            o_que_acontece:
                "No render isso pode estourar a luz, criar manchas ou escurecer a imagem final."
                    .to_owned(),
            o_que_fazer:
                "Mantenha o bloco em quarentena, troque por outro arquivo ou exclua do projeto."
                    .to_owned(),
        },
    }
}
