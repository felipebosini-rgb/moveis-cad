//! Laudo da preparação: o que mudou, o que o programa usa e a frase do campo `alterado` do manifesto.

use serde::Serialize;

/// Limite do campo `alterado` do manifesto (caracteres). A frase que passa dele recusa; não se corta.
pub const LIMITE_DA_FRASE_ALTERADO: usize = 300;

/// Limite da origem (o texto de `--origem`): precisa caber na frase com a parte da malha e da textura.
pub const LIMITE_DA_ORIGEM: usize = 120;

/// Versão do formato do laudo.
pub const VERSAO_DO_LAUDO: u32 = 1;

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Contagem {
    pub antes: usize,
    pub depois: usize,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Desvio {
    pub medido_mm: f64,
    pub limite_mm: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Caixa {
    pub antes: [f64; 6],
    pub depois: [f64; 6],
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Dimensoes {
    pub largura: u32,
    pub altura: u32,
    pub bytes: u64,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct TexturaLaudo {
    pub nome: String,
    /// Os `alphaMode` dos materiais que usam a textura.
    pub modos_de_alfa: Vec<String>,
    /// O alfa foi achatado (sai da imagem): alfa irrelevante ou quase total.
    pub alfa_achatado: bool,
    pub formato_antes: String,
    pub formato_depois: String,
    pub antes: Dimensoes,
    pub depois: Dimensoes,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Bytes {
    /// Tamanho do arquivo de entrada (o .glb, ou só o .gltf; os arquivos externos não entram).
    pub entrada: u64,
    /// GLB que o objeto original daria, sem nenhuma redução (mesmo formato do de saída).
    pub glb_antes: Option<u64>,
    /// GLB final.
    pub glb: Option<u64>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct UsoNoPrograma {
    pub mapa: String,
    pub usado: bool,
    pub onde: String,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct AchadoLaudo {
    pub codigo: String,
    pub gravidade: String,
    pub quantidade: u64,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct LaudoDePreparo {
    pub versao: u32,
    pub arquivo: String,
    pub origem: String,
    pub resultado: String,
    pub motivo: Option<String>,
    /// Triângulos contados por nó visível (uma malha usada por 10 nós conta 10 vezes).
    pub triangulos: Contagem,
    /// O teto de triângulos que valeu (o padrão do acervo é 40.000; se mudou, há um aviso).
    pub teto_triangulos: usize,
    pub desvio: Option<Desvio>,
    pub caixa_mm: Option<Caixa>,
    pub texturas: Vec<TexturaLaudo>,
    pub bytes: Bytes,
    pub uso_no_programa: Vec<UsoNoPrograma>,
    pub exame: Vec<AchadoLaudo>,
    /// Materiais MASK ou BLEND com textura sem alfa (suspeitos). Vazio se não há.
    pub suspeitos: Vec<String>,
    /// O texto de `--conferido`: quem olhou a imagem grande e aceitou os suspeitos, e por quê.
    pub conferido: Option<String>,
    pub avisos: Vec<String>,
    pub alterado: String,
}

impl LaudoDePreparo {
    /// Laudo vazio de um arquivo, antes de qualquer etapa.
    pub fn novo(arquivo: &str, origem: &str, bytes_de_entrada: u64) -> Self {
        Self {
            versao: VERSAO_DO_LAUDO,
            arquivo: arquivo.to_owned(),
            origem: origem.to_owned(),
            resultado: "recusado".to_owned(),
            motivo: None,
            triangulos: Contagem {
                antes: 0,
                depois: 0,
            },
            teto_triangulos: crate::Opcoes::default().triangulos_maximos,
            desvio: None,
            caixa_mm: None,
            texturas: Vec::new(),
            bytes: Bytes {
                entrada: bytes_de_entrada,
                glb_antes: None,
                glb: None,
            },
            uso_no_programa: uso_no_programa(),
            exame: Vec::new(),
            suspeitos: Vec::new(),
            conferido: None,
            avisos: Vec::new(),
            alterado: String::new(),
        }
    }
}

/// O que o programa de fato usa de um material importado. Confirmado nesta versão do código, com os arquivos
/// citados (sem número de linha: o teste `usos_do_programa_citam_trechos_que_existem_no_codigo` confere os trechos).
pub fn uso_no_programa() -> Vec<UsoNoPrograma> {
    let uso = |mapa: &str, usado: bool, onde: &str| UsoNoPrograma {
        mapa: mapa.to_owned(),
        usado,
        onde: onde.to_owned(),
    };
    vec![
        uso(
            "mapa de cor (baseColorTexture)",
            true,
            "lido em crates/importador/src/gltf.rs; usado como cor da malha em crates/vista3d/src/cena/montar.rs; gravado em crates/importador/src/escrita_glb.rs",
        ),
        uso(
            "cor base em fator (baseColorFactor)",
            true,
            "lido em crates/importador/src/gltf.rs; cor do material em crates/vista3d/src/cena/importada.rs",
        ),
        uso(
            "opacidade do material (só para vidro)",
            true,
            "calculada em crates/importador/src/gltf.rs; usada só em material de vidro, em crates/vista3d/src/cena/montar.rs",
        ),
        uso(
            "alphaMode e alfa da textura (MASK, BLEND)",
            false,
            "o programa não recorta por alfa e não desenha alfa de cor: textura com alfa que recorta é recusada, e MASK ou BLEND sem alfa é suspeito (crates/preparar-objeto/src/texturas.rs)",
        ),
        uso(
            "mapa de normal (normalTexture)",
            false,
            "não lido pelo importador (crates/importador/src/gltf.rs não o referencia); sai do GLB",
        ),
        uso(
            "metálico e rugosidade (metallicRoughnessTexture)",
            false,
            "não lido pelo importador; o programa usa rugosidade fixa (RUGOSIDADE_PADRAO_DECORACAO em crates/vista3d/src/cena/tipos.rs); sai do GLB",
        ),
        uso(
            "emissão (emissiveTexture)",
            false,
            "não lido pelo importador (crates/importador/src/gltf.rs não o referencia); sai do GLB",
        ),
        uso(
            "oclusão (occlusionTexture)",
            false,
            "não lido pelo importador (crates/importador/src/gltf.rs não o referencia); sai do GLB",
        ),
    ]
}

/// Formata um número com ponto de milhar (padrão do texto em português): 85210 -> "85.210".
pub fn milhares(n: usize) -> String {
    let digitos = n.to_string();
    let mut saida = String::new();
    for (i, c) in digitos.chars().enumerate() {
        if i > 0 && (digitos.len() - i).is_multiple_of(3) {
            saida.push('.');
        }
        saida.push(c);
    }
    saida
}

/// O que a frase diz da textura: nada (sem textura), ou o mapa de cor e o que mudou nele.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TexturaFrase {
    SemTextura,
    Mapa {
        /// Maior lado da textura final, se ela foi reduzida.
        lado: Option<u32>,
        /// Foi recodificada (PNG para JPEG).
        recodificada: bool,
        /// O alfa saiu da imagem.
        alfa_achatado: bool,
    },
}

/// Monta a frase do campo `alterado` dizendo só o que foi feito.
///
/// `malha` é `Some((antes, depois))` se a malha foi examinada.
pub fn frase_alterado(
    origem: &str,
    malha: Option<(usize, usize)>,
    textura: TexturaFrase,
) -> String {
    let mut partes: Vec<String> = vec![origem.to_owned()];
    match malha {
        Some((antes, depois)) if antes != depois => partes.push(format!(
            "malha reduzida de {} para {} triângulos",
            milhares(antes),
            milhares(depois)
        )),
        Some((antes, _)) => partes.push(format!(
            "malha de {} triângulos, sem redução",
            milhares(antes)
        )),
        None => {}
    }
    match textura {
        TexturaFrase::SemTextura => partes.push("sem textura".to_owned()),
        TexturaFrase::Mapa {
            lado,
            recodificada,
            alfa_achatado,
        } => {
            let mut mapa = String::from("só o mapa de cor");
            match lado {
                Some(lado) => mapa.push_str(&format!(", em {lado} px")),
                None => mapa.push_str(", sem redução de tamanho"),
            }
            if recodificada {
                mapa.push_str(", recodificado em JPEG");
            }
            if alfa_achatado {
                mapa.push_str(", alfa removido");
            }
            partes.push(mapa);
        }
    }
    partes.join("; ")
}

#[cfg(test)]
mod testes {
    use super::*;
    use std::path::Path;

    #[test]
    fn milhares_agrupa_com_ponto() {
        assert_eq!(milhares(0), "0");
        assert_eq!(milhares(999), "999");
        assert_eq!(milhares(1000), "1.000");
        assert_eq!(milhares(85210), "85.210");
        assert_eq!(milhares(1234567), "1.234.567");
    }

    #[test]
    fn frase_do_exemplo_do_briefing() {
        let frase = frase_alterado(
            "glTF 1K da API oficial",
            Some((85210, 40000)),
            TexturaFrase::Mapa {
                lado: Some(1024),
                recodificada: false,
                alfa_achatado: false,
            },
        );
        assert_eq!(
            frase,
            "glTF 1K da API oficial; malha reduzida de 85.210 para 40.000 triângulos; só o mapa de cor, em 1024 px"
        );
    }

    #[test]
    fn objeto_sem_textura_diz_sem_textura() {
        let frase = frase_alterado("origem", Some((50, 50)), TexturaFrase::SemTextura);
        assert_eq!(
            frase,
            "origem; malha de 50 triângulos, sem redução; sem textura"
        );
    }

    #[test]
    fn png_recodificada_e_alfa_removido_aparecem_na_frase() {
        let frase = frase_alterado(
            "origem",
            None,
            TexturaFrase::Mapa {
                lado: None,
                recodificada: true,
                alfa_achatado: true,
            },
        );
        assert_eq!(
            frase,
            "origem; só o mapa de cor, sem redução de tamanho, recodificado em JPEG, alfa removido"
        );
    }

    #[test]
    fn usos_do_programa_citam_trechos_que_existem_no_codigo() {
        // Cada prova: (arquivo, trecho que tem de estar nele). Um trecho que some avisa que a lista envelheceu.
        let raiz = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        let provas: [(&str, &str); 5] = [
            ("crates/importador/src/gltf.rs", "base_color_texture"),
            ("crates/importador/src/gltf.rs", "base_color_factor"),
            ("crates/importador/src/escrita_glb.rs", "base_color_texture"),
            (
                "crates/vista3d/src/cena/tipos.rs",
                "RUGOSIDADE_PADRAO_DECORACAO",
            ),
            ("crates/vista3d/src/cena/montar.rs", "textura_cor_base"),
        ];
        for (arquivo, trecho) in provas {
            let texto = std::fs::read_to_string(raiz.join(arquivo))
                .unwrap_or_else(|e| panic!("{arquivo}: {e}"));
            assert!(texto.contains(trecho), "{arquivo} não tem \"{trecho}\"");
        }
        // Os não usados: se o importador passar a ler um desses mapas, esta lista tem de mudar junto.
        let nao_lidos = [
            "normal_texture",
            "metallic_roughness_texture",
            "emissive_texture",
            "occlusion_texture",
        ];
        let importador =
            std::fs::read_to_string(raiz.join("crates/importador/src/gltf.rs")).expect("gltf.rs");
        for trecho in nao_lidos {
            assert!(
                !importador.contains(trecho),
                "o importador passou a ler {trecho}"
            );
        }
    }

    #[test]
    fn usos_nao_citam_numero_de_linha() {
        for uso in uso_no_programa() {
            assert!(uso.onde.contains("crates/"), "{}", uso.mapa);
            assert!(!uso.onde.contains(".rs:"), "{}: {}", uso.mapa, uso.onde);
        }
    }
}
