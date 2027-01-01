//! Textos da interface: medidas em milímetros no jeito brasileiro (ponto nos milhares,
//! vírgula nos decimais) e as legendas das ferramentas.

use editor::{EsquemaMouse, Ferramenta};

/// Medida em mm para a tela: `1164` → `1.164`, `582,5` → `582,5`, `18` → `18`. Mostra no
/// máximo um decimal.
pub fn mm(valor: f64) -> String {
    if !valor.is_finite() {
        return "–".into();
    }
    let decimos = (valor.abs() * 10.0).round() as u64;
    let (inteiro, decimal) = (decimos / 10, decimos % 10);
    let digitos = inteiro.to_string();
    let mut agrupado = String::new();
    for (i, c) in digitos.chars().enumerate() {
        if i > 0 && (digitos.len() - i) % 3 == 0 {
            agrupado.push('.');
        }
        agrupado.push(c);
    }
    let sinal = if valor < 0.0 && decimos > 0 { "-" } else { "" };
    if decimal == 0 {
        format!("{sinal}{agrupado}")
    } else {
        format!("{sinal}{agrupado},{decimal}")
    }
}

/// "1 peça", "7 peças".
pub fn pecas(n: usize) -> String {
    if n == 1 {
        "1 peça".into()
    } else {
        format!("{n} peças")
    }
}

/// O que a barra de rodapé mostra de cada ferramenta ativa: identificador (o mesmo do
/// desenho), nome, dica e o rótulo da caixa de medida. Os textos são os do desenho aprovado.
pub struct InfoFerramenta {
    pub id: &'static str,
    pub nome: &'static str,
    pub dica: &'static str,
    pub medida: &'static str,
}

/// As dicas das ferramentas de câmera dependem do esquema de mouse escolhido (o botão do
/// meio orbita no SketchUp, mas desloca no Promob e no AutoCAD).
pub fn info(ferramenta: Ferramenta, esquema: EsquemaMouse) -> InfoFerramenta {
    match ferramenta {
        Ferramenta::Selecionar => InfoFerramenta {
            id: "selecionar",
            nome: "Selecionar",
            dica: "Clique para selecionar. Shift soma ou tira da seleção. Duplo clique entra no móvel.",
            medida: "Medidas",
        },
        Ferramenta::FitaMetrica => InfoFerramenta {
            id: "fita",
            nome: "Fita métrica",
            dica: "Clique em dois pontos para medir. Digite a medida e tecle Enter para guardar a guia.",
            medida: "Comprimento",
        },
        Ferramenta::Orbitar => InfoFerramenta {
            id: "orbitar",
            nome: "Orbitar",
            dica: match esquema {
                EsquemaMouse::SketchUp => {
                    "Arraste para girar a câmera em volta do modelo. O botão do meio também orbita."
                }
                EsquemaMouse::Promob => {
                    "Arraste para girar a câmera em volta do modelo. O botão do meio com o esquerdo também orbita."
                }
                EsquemaMouse::AutoCad => {
                    "Arraste para girar a câmera em volta do modelo. Shift com o botão do meio também orbita."
                }
            },
            medida: "Medidas",
        },
        Ferramenta::Panoramica => InfoFerramenta {
            id: "panoramica",
            nome: "Panorâmica",
            dica: match esquema {
                EsquemaMouse::SketchUp => {
                    "Arraste para deslocar a vista. Shift com o botão do meio também."
                }
                EsquemaMouse::Promob | EsquemaMouse::AutoCad => {
                    "Arraste para deslocar a vista. O botão do meio também desloca."
                }
            },
            medida: "Medidas",
        },
        Ferramenta::Zoom => InfoFerramenta {
            id: "zoom",
            nome: "Zoom",
            dica: "Arraste para cima para aproximar e para baixo para afastar. A roda também aproxima.",
            // A caixa de medida só vale para a fita; com ela desabilitada o rótulo fica neutro.
            medida: "Medidas",
        },
        Ferramenta::Linha => InfoFerramenta {
            id: "linha",
            nome: "Linha",
            dica: "Clique no início e clique no fim; o fim vira o início da próxima linha. Digite o comprimento e tecle Enter.",
            medida: "Comprimento",
        },
        Ferramenta::Retangulo => InfoFerramenta {
            id: "retangulo",
            nome: "Retângulo",
            dica: "Clique num canto e clique no canto oposto. Ou digite as medidas, por exemplo 600;400, e tecle Enter.",
            medida: "Largura; altura",
        },
        Ferramenta::Circulo => InfoFerramenta {
            id: "circulo",
            nome: "Círculo",
            dica: "Clique no centro e clique no raio. Ou digite o raio e tecle Enter. Digite 32l para mudar o número de lados.",
            medida: "Raio",
        },
        Ferramenta::Puxar => InfoFerramenta {
            id: "empurrar",
            nome: "Puxar",
            dica: "Clique na face que vai puxar e clique de novo, ou digite a distância e tecle Enter. Positivo vai no sentido do cursor; negativo, no contrário.",
            medida: "Distância",
        },
        Ferramenta::Offset => InfoFerramenta {
            id: "deslocar",
            nome: "Contorno paralelo",
            dica: "Clique na face e clique de novo, ou digite a distância e tecle Enter. Positivo vai para o lado do cursor; negativo, para o contrário.",
            medida: "Distância",
        },
        Ferramenta::Mover => InfoFerramenta {
            id: "mover",
            nome: "Mover",
            dica: "Clique na partida e clique no destino, ou digite a distância e tecle Enter. Sem nada escolhido, move o que está sob o cursor. Ctrl, apertado e solto sozinho, copia em vez de mover.",
            medida: "Distância",
        },
        Ferramenta::Girar => InfoFerramenta {
            id: "girar",
            nome: "Girar",
            dica: "Clique no centro, clique na direção de onde o giro começa e clique na direção final, ou digite o ângulo em graus e tecle Enter. Positivo é anti-horário. As setas escolhem o eixo. Ctrl, apertado e solto sozinho, copia em vez de girar.",
            medida: "Ângulo",
        },
        Ferramenta::Escala => InfoFerramenta {
            id: "escala",
            nome: "Escala",
            dica: "Clique no ponto fixo, clique num ponto de referência e clique no tamanho, ou digite o fator (2) ou a medida (900mm) e tecle Enter. As setas escalam num eixo só. Ctrl, apertado e solto sozinho, copia em vez de escalar.",
            medida: "Fator ou medida",
        },
        Ferramenta::Encaixar => InfoFerramenta {
            id: "encaixar",
            nome: "Encaixar na obra",
            dica: "Clique num ponto do modelo do arquiteto e depois no lugar dele na obra.",
            medida: "Medidas",
        },
        Ferramenta::Pintar => InfoFerramenta {
            id: "pintar",
            nome: "Aplicar material",
            dica: "Clique numa face para pintar. Shift pinta a peça inteira, Alt copia o material da face.",
            medida: "Medidas",
        },
        Ferramenta::Borracha => InfoFerramenta {
            id: "borracha",
            nome: "Borracha",
            dica: "Clique numa aresta ou numa linha-guia para apagá-la, ou aperte e arraste por cima. Delete apaga o escolhido.",
            medida: "Medidas",
        },
    }
}

/// A ferramenta de um identificador da paleta, se ela já existe no programa.
pub fn ferramenta_do_id(id: &str) -> Option<Ferramenta> {
    Some(match id {
        "selecionar" => Ferramenta::Selecionar,
        "fita" => Ferramenta::FitaMetrica,
        "orbitar" => Ferramenta::Orbitar,
        "panoramica" => Ferramenta::Panoramica,
        "zoom" => Ferramenta::Zoom,
        "linha" => Ferramenta::Linha,
        "retangulo" => Ferramenta::Retangulo,
        "circulo" => Ferramenta::Circulo,
        "borracha" => Ferramenta::Borracha,
        "empurrar" => Ferramenta::Puxar,
        "deslocar" => Ferramenta::Offset,
        "mover" => Ferramenta::Mover,
        "girar" => Ferramenta::Girar,
        "escala" => Ferramenta::Escala,
        "pintar" => Ferramenta::Pintar,
        "encaixar" => Ferramenta::Encaixar,
        _ => return None,
    })
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn medidas_no_jeito_brasileiro() {
        assert_eq!(mm(18.0), "18");
        assert_eq!(mm(1164.0), "1.164");
        assert_eq!(mm(582.5), "582,5");
        assert_eq!(mm(1_234_567.0), "1.234.567");
        assert_eq!(mm(999.96), "1.000");
        assert_eq!(mm(0.0), "0");
        assert_eq!(mm(-12.5), "-12,5");
        assert_eq!(mm(f64::NAN), "–");
    }

    #[test]
    fn plural_das_pecas() {
        assert_eq!(pecas(1), "1 peça");
        assert_eq!(pecas(7), "7 peças");
    }

    #[test]
    fn dicas_de_camera_seguem_o_esquema_de_mouse() {
        let dica = |f, e| info(f, e).dica;
        // O que cada esquema promete tem de ser o que o esquema faz (editor::mouse).
        assert!(
            dica(Ferramenta::Orbitar, EsquemaMouse::SketchUp)
                .contains("botão do meio também orbita")
        );
        assert!(dica(Ferramenta::Orbitar, EsquemaMouse::Promob).contains("meio com o esquerdo"));
        assert!(
            dica(Ferramenta::Orbitar, EsquemaMouse::AutoCad).contains("Shift com o botão do meio")
        );
        assert!(
            dica(Ferramenta::Panoramica, EsquemaMouse::SketchUp)
                .contains("Shift com o botão do meio")
        );
        for e in [EsquemaMouse::Promob, EsquemaMouse::AutoCad] {
            assert!(dica(Ferramenta::Panoramica, e).contains("botão do meio também desloca"));
            assert!(!dica(Ferramenta::Panoramica, e).contains("Shift"));
        }
    }

    #[test]
    fn so_a_fita_tem_rotulo_de_medida_proprio() {
        for f in [
            Ferramenta::Selecionar,
            Ferramenta::Orbitar,
            Ferramenta::Panoramica,
            Ferramenta::Zoom,
        ] {
            assert_eq!(info(f, EsquemaMouse::SketchUp).medida, "Medidas", "{f:?}");
        }
        assert_eq!(
            info(Ferramenta::FitaMetrica, EsquemaMouse::SketchUp).medida,
            "Comprimento"
        );
    }

    #[test]
    fn todas_as_ferramentas_tem_identificador_que_volta() {
        for f in [
            Ferramenta::Selecionar,
            Ferramenta::FitaMetrica,
            Ferramenta::Orbitar,
            Ferramenta::Panoramica,
            Ferramenta::Zoom,
        ] {
            assert_eq!(
                ferramenta_do_id(info(f, EsquemaMouse::SketchUp).id),
                Some(f)
            );
        }
        assert_eq!(ferramenta_do_id("parede"), None);
    }

    #[test]
    fn apagar_guias_e_comando_e_nao_ferramenta() {
        // "Apagar guias" é um botão de comando, fora da paleta de ferramentas: não tem id de ferramenta.
        assert_eq!(ferramenta_do_id("apagar-guias"), None);
    }

    #[test]
    fn deslocar_tem_o_id_da_paleta_e_a_medida_de_distancia() {
        // O contorno paralelo (2C, parte D) é o botão "deslocar" da paleta, com a tecla F; a caixa diz "Distância".
        assert_eq!(ferramenta_do_id("deslocar"), Some(Ferramenta::Offset));
        let info = info(Ferramenta::Offset, EsquemaMouse::SketchUp);
        assert_eq!(
            (info.id, info.nome, info.medida),
            ("deslocar", "Contorno paralelo", "Distância")
        );
    }

    #[test]
    fn mover_tem_o_id_da_paleta_e_a_medida_de_distancia() {
        // O Mover (2D, parte C) é o botão "mover" da paleta, com a tecla M; a caixa diz "Distância".
        assert_eq!(ferramenta_do_id("mover"), Some(Ferramenta::Mover));
        let info = info(Ferramenta::Mover, EsquemaMouse::SketchUp);
        assert_eq!(
            (info.id, info.nome, info.medida),
            ("mover", "Mover", "Distância")
        );
        assert!(info.dica.contains("Enter"), "{}", info.dica);
        assert!(
            info.dica
                .ends_with("Ctrl, apertado e solto sozinho, copia em vez de mover."),
            "{}",
            info.dica
        );
    }

    #[test]
    fn girar_e_escala_tem_o_id_da_paleta_e_a_medida_de_angulo_e_fator() {
        // O Girar (Q) e a Escala (S), 2D parte E: o botão "girar" e o "escala" da paleta; a caixa diz "Ângulo" e
        // "Fator ou medida". A dica acaba com a frase do Ctrl, como a do Mover.
        assert_eq!(ferramenta_do_id("girar"), Some(Ferramenta::Girar));
        assert_eq!(ferramenta_do_id("escala"), Some(Ferramenta::Escala));
        let girar = info(Ferramenta::Girar, EsquemaMouse::SketchUp);
        assert_eq!(
            (girar.id, girar.nome, girar.medida),
            ("girar", "Girar", "Ângulo")
        );
        assert!(
            girar
                .dica
                .ends_with("Ctrl, apertado e solto sozinho, copia em vez de girar."),
            "{}",
            girar.dica
        );
        let escala = info(Ferramenta::Escala, EsquemaMouse::SketchUp);
        assert_eq!(
            (escala.id, escala.nome, escala.medida),
            ("escala", "Escala", "Fator ou medida")
        );
        assert!(escala.dica.contains("Enter"), "{}", escala.dica);
        assert!(
            escala
                .dica
                .ends_with("Ctrl, apertado e solto sozinho, copia em vez de escalar."),
            "{}",
            escala.dica
        );
    }

    #[test]
    fn pintar_tem_o_id_da_paleta_e_a_medida_de_medidas() {
        // O Pintar (B) é o botão "pintar" da paleta; a caixa do rodapé diz "Medidas", como a do Selecionar.
        assert_eq!(ferramenta_do_id("pintar"), Some(Ferramenta::Pintar));
        let info = info(Ferramenta::Pintar, EsquemaMouse::SketchUp);
        assert_eq!(
            (info.id, info.nome, info.medida),
            ("pintar", "Aplicar material", "Medidas")
        );
        assert!(info.dica.contains("Shift"), "{}", info.dica);
        assert!(info.dica.contains("Alt"), "{}", info.dica);
    }

    #[test]
    fn puxar_tem_o_id_da_paleta_e_a_medida_de_distancia() {
        // A paleta chama o puxar pelo id "empurrar" (o nome antigo do botão); a caixa do rodapé diz "Distância".
        assert_eq!(ferramenta_do_id("empurrar"), Some(Ferramenta::Puxar));
        let info = info(Ferramenta::Puxar, EsquemaMouse::SketchUp);
        assert_eq!(
            (info.id, info.nome, info.medida),
            ("empurrar", "Puxar", "Distância")
        );
        assert!(info.dica.contains("Enter"), "{}", info.dica);
    }
}
