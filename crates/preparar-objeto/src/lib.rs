//! Preparação de objetos para o acervo de objetos (ferramenta de curadoria, fora do programa entregue).
//!
//! Entrada: um GLB ou glTF (com a pasta dos arquivos externos). Saída: `objeto.glb`, `miniatura.jpg` e o laudo.
//! Etapas, nesta ordem (ver `briefing-pr2.md`, T4, e `correcoes-pr2.md`):
//! 1. leitura com o `importador` e uso real do programa (`laudo::uso_no_programa`); `alphaMode` lido do JSON;
//! 2. texturas de cor: o que o programa desenha (alfa achatado ou recusado, suspeitos só com `--conferido`);
//! 3. malha acima de 40.000 triângulos (por nó visível): redução com o simplificador do `vista3d`, com desvio e
//!    caixa conferidos; o orçamento é repartido entre as malhas;
//! 4. texturas a 1024 px (sem ampliar); cada textura final tem de passar no decodificador do desenho;
//! 5. exame do `inspecao`: achado Bloqueante recusa, os demais vão para o laudo;
//! 6. GLB acima de 3 MiB: texturas a 512 px; se ainda passar, recusa;
//! 7. miniatura 256 x 256 JPEG, pelo renderizador de `vista3d` (sem depender da curadoria);
//! 8. laudo com a frase `alterado`.
//!
//! Determinística: a mesma entrada dá o mesmo GLB, byte a byte. A miniatura depende da GPU; o GLB não.

pub mod alfa;
pub mod laudo;
pub mod malha;
pub mod texturas;

use std::path::Path;

use importador::Cena;
use inspecao::{Gravidade, RegrasDeInspecao, inspecionar};
use laudo::{AchadoLaudo, Caixa, Desvio, LaudoDePreparo, TexturaFrase, TexturaLaudo};
use vista3d::wgpu::{Device, Queue};

pub use alfa::ModoDeAlfa;

/// Opções da preparação. `padrao()` traz os valores do briefing; os testes usam valores menores.
#[derive(Debug, Clone, PartialEq)]
pub struct Opcoes {
    /// Teto de triângulos do objeto inteiro, por nó visível (40.000).
    pub triangulos_maximos: usize,
    /// Lado máximo das texturas de cor (1024 px).
    pub lado_textura_px: u32,
    /// Lado das texturas quando o GLB passa do teto (512 px).
    pub lado_textura_glb_px: u32,
    /// Teto do GLB em bytes (3 MiB, o mesmo do acervo).
    pub bytes_glb_maximos: u64,
    /// Desvio máximo fixo, em mm (3 mm).
    pub desvio_maximo_mm: f64,
    /// Desvio máximo relativo à diagonal da caixa (0,5%).
    pub desvio_relativo_diagonal: f64,
    /// Quanto a caixa pode mudar em cada lado (1 mm).
    pub tolerancia_caixa_mm: f64,
    /// Se a miniatura é gerada (precisa de GPU).
    pub miniatura: bool,
    /// Origem do modelo, para a frase `alterado` (ex.: "glTF 1K da API oficial"). Obrigatória.
    pub origem: Option<String>,
    /// Motivo de aceitar os materiais suspeitos (MASK ou BLEND com textura sem alfa), gravado no laudo.
    pub conferido: Option<String>,
}

impl Default for Opcoes {
    fn default() -> Self {
        Self {
            triangulos_maximos: 40_000,
            lado_textura_px: 1024,
            lado_textura_glb_px: 512,
            bytes_glb_maximos: acervo::GLB_OBJETO_MAXIMO_BYTES,
            desvio_maximo_mm: 3.0,
            desvio_relativo_diagonal: 0.005,
            tolerancia_caixa_mm: 1.0,
            miniatura: true,
            origem: None,
            conferido: None,
        }
    }
}

/// Saída aprovada: GLB, miniatura e laudo.
#[derive(Debug, Clone, PartialEq)]
pub struct Objeto {
    pub glb: Vec<u8>,
    pub miniatura: Vec<u8>,
    pub laudo: LaudoDePreparo,
}

/// Recusa: o motivo em português e o laudo até a etapa que recusou.
#[derive(Debug, Clone, PartialEq)]
pub struct Recusa {
    pub motivo: String,
    pub laudo: LaudoDePreparo,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Desfecho {
    Aprovado(Box<Objeto>),
    Recusado(Box<Recusa>),
}

/// Limite do texto de `--conferido` (caracteres).
const LIMITE_DO_CONFERIDO: usize = 200;

/// Erro de uso (origem e `--conferido` fora das regras): a ferramenta nem começa, e não grava nada (código 1).
pub fn validar_uso(opcoes: &Opcoes) -> Result<(), String> {
    origem_valida(opcoes)?;
    match opcoes.conferido.as_deref().map(str::trim) {
        Some(conferido) if conferido.chars().count() > LIMITE_DO_CONFERIDO => Err(format!(
            "o texto de --conferido tem mais de {LIMITE_DO_CONFERIDO} caracteres"
        )),
        _ => Ok(()),
    }
}

/// O primeiro nome de `nomes` que já existe na pasta (a ferramenta não sobrescreve nada), se houver.
pub fn primeiro_existente(pasta: &Path, nomes: &[&str]) -> Option<String> {
    nomes
        .iter()
        .find(|nome| pasta.join(nome).exists())
        .map(|nome| (*nome).to_owned())
}

/// A origem validada: obrigatória, sem passar do limite (a frase não corta nada).
pub fn origem_valida(opcoes: &Opcoes) -> Result<String, String> {
    match opcoes.origem.as_deref().map(str::trim) {
        None | Some("") => Err("falta a origem do modelo (--origem TEXTO)".to_owned()),
        Some(origem) if origem.chars().count() > laudo::LIMITE_DA_ORIGEM => Err(format!(
            "a origem tem {} caracteres; o limite é {}",
            origem.chars().count(),
            laudo::LIMITE_DA_ORIGEM
        )),
        Some(origem) => Ok(origem.to_owned()),
    }
}

/// Prepara uma cena já lida. `modos` é o `alphaMode` de cada material (na ordem do arquivo). `gpu` é o
/// dispositivo para a miniatura (sem ele, com `miniatura` ligada, recusa).
pub fn preparar_cena(
    original: &Cena,
    arquivo: &str,
    bytes_de_entrada: u64,
    modos: &[ModoDeAlfa],
    opcoes: &Opcoes,
    gpu: Option<(&Device, &Queue)>,
) -> Desfecho {
    let origem_texto = opcoes.origem.clone().unwrap_or_default();
    let mut laudo = LaudoDePreparo::novo(arquivo, &origem_texto, bytes_de_entrada);
    laudo.teto_triangulos = opcoes.triangulos_maximos;
    if opcoes.triangulos_maximos != Opcoes::default().triangulos_maximos {
        laudo.avisos.push(format!(
            "teto de triângulos trocado: {} (o padrão do acervo é {})",
            laudo::milhares(opcoes.triangulos_maximos),
            laudo::milhares(Opcoes::default().triangulos_maximos)
        ));
    }
    let origem = match validar_uso(opcoes).and_then(|()| origem_valida(opcoes)) {
        Ok(origem) => origem,
        Err(motivo) => {
            laudo.motivo = Some(motivo.clone());
            return Desfecho::Recusado(Box::new(Recusa { motivo, laudo }));
        }
    };
    match executar(original, modos, opcoes, &origem, gpu, &mut laudo) {
        Ok((glb, miniatura)) => {
            laudo.resultado = "aprovado".to_owned();
            laudo.bytes.glb = Some(glb.len() as u64);
            Desfecho::Aprovado(Box::new(Objeto {
                glb,
                miniatura,
                laudo,
            }))
        }
        Err(motivo) => {
            laudo.motivo = Some(motivo.clone());
            Desfecho::Recusado(Box::new(Recusa { motivo, laudo }))
        }
    }
}

/// Lê o arquivo (GLB ou glTF) e prepara. Erro de leitura vira recusa com laudo.
pub fn preparar_arquivo(
    entrada: &Path,
    opcoes: &Opcoes,
    gpu: Option<(&Device, &Queue)>,
) -> Desfecho {
    let arquivo = entrada
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    let origem = opcoes.origem.clone().unwrap_or_default();
    let bytes_de_entrada = std::fs::metadata(entrada).map(|m| m.len()).unwrap_or(0);
    let recusa = |motivo: String| {
        let mut laudo = LaudoDePreparo::novo(&arquivo, &origem, bytes_de_entrada);
        laudo.teto_triangulos = opcoes.triangulos_maximos;
        laudo.motivo = Some(motivo.clone());
        Desfecho::Recusado(Box::new(Recusa { motivo, laudo }))
    };
    let cena = match importador::ler_arquivo(entrada, &importador::Opcoes::default()) {
        Ok(cena) => cena,
        Err(erro) => return recusa(format!("arquivo não lido pelo importador: {erro}")),
    };
    let modos = match std::fs::read(entrada)
        .map_err(|e| format!("arquivo não lido: {e}"))
        .and_then(|bytes| alfa::modos_do_arquivo(&bytes))
    {
        Ok(modos) => modos,
        Err(motivo) => return recusa(motivo),
    };
    preparar_cena(&cena, &arquivo, bytes_de_entrada, &modos, opcoes, gpu)
}

/// Miniaturas do arquivo como ele vem, sem as travas: para conferir o original, inclusive de um objeto recusado,
/// e o objeto preparado. Devolve a de 256 px (a do acervo) e a de 1024 px (a que o curador olha de perto).
pub fn miniaturas_do_arquivo(
    entrada: &Path,
    gpu: (&Device, &Queue),
) -> Result<(Vec<u8>, Vec<u8>), String> {
    let cena = importador::ler_arquivo(entrada, &importador::Opcoes::default())
        .map_err(|e| format!("arquivo não lido pelo importador: {e}"))?;
    let pequena = vista3d::miniatura::renderizar_miniatura(gpu.0, gpu.1, &cena)
        .map_err(|e| format!("miniatura: {e}"))?;
    let grande = vista3d::miniatura::desenhar_miniatura_em(
        gpu.0,
        gpu.1,
        &cena,
        vista3d::miniatura::LADO_DE_DESENHO_PX,
    )
    .map_err(|e| format!("miniatura grande: {e}"))?;
    Ok((
        vista3d::miniatura::codificar_jpeg(&pequena, 90).map_err(|e| format!("miniatura: {e}"))?,
        vista3d::miniatura::codificar_jpeg(&grande, 90)
            .map_err(|e| format!("miniatura grande: {e}"))?,
    ))
}

/// Etapas 1 a 8. Preenche o laudo conforme avança; devolve o GLB e a miniatura, ou o motivo da recusa.
fn executar(
    original: &Cena,
    modos: &[ModoDeAlfa],
    opcoes: &Opcoes,
    origem: &str,
    gpu: Option<(&Device, &Queue)>,
    laudo: &mut LaudoDePreparo,
) -> Result<(Vec<u8>, Vec<u8>), String> {
    // 1. Antes: triângulos por nó visível, e o GLB que o original daria (mesmo formato do de saída).
    let antes = malha::triangulos(original);
    laudo.triangulos.antes = antes;
    laudo.triangulos.depois = antes;
    laudo.bytes.glb_antes = importador::escrita_glb::escrever_glb(original)
        .ok()
        .map(|g| g.len() as u64);
    let caixa_antes = malha::caixa_em_mm(original);

    // 2. Texturas: alfa que recorta recusa; material suspeito só passa com `--conferido`.
    let planejamento = texturas::planejar(original, modos)?;
    if !planejamento.suspeitos.is_empty() {
        let suspeitos = planejamento.suspeitos.join("; ");
        match opcoes.conferido.as_deref().map(str::trim) {
            None | Some("") => {
                let motivo = format!(
                    "suspeito: {suspeitos}. Veja a imagem em 1024 px com --so-miniatura numa pasta vazia (grava miniatura-1024.jpg). Placa ou retângulo em volta de folha ou chama é recusa. Se o desenho estiver certo, rode de novo com --conferido \"o que você viu\""
                );
                laudo.suspeitos = planejamento.suspeitos.clone();
                laudo.avisos.push(motivo.clone());
                return Err(motivo);
            }
            Some(motivo) => {
                laudo.suspeitos = planejamento.suspeitos.clone();
                laudo.conferido = Some(motivo.to_owned());
            }
        }
    } else if opcoes.conferido.is_some() {
        laudo
            .avisos
            .push("--conferido ignorado: nenhum material suspeito".to_owned());
    }

    // 3. Malha.
    let mut cena = original.clone();
    let reducao = match malha::reduzir(&mut cena, opcoes) {
        Ok(reducao) => reducao,
        Err(recusa) => {
            laudo.triangulos.depois = recusa.depois;
            return Err(recusa.motivo);
        }
    };
    laudo.triangulos.depois = reducao.depois;
    laudo.caixa_mm = Some(Caixa {
        antes: caixa_antes,
        depois: reducao.caixa_depois,
    });
    if reducao.reduziu {
        laudo.desvio = Some(Desvio {
            medido_mm: reducao.desvio_mm,
            limite_mm: reducao.limite_mm,
        });
    }

    // 4. Texturas de cor a 1024 px (sem ampliar), com o alfa que sai.
    let (cena_1024, trocadas) =
        texturas::reduzir_no(&cena, opcoes.lado_textura_px, &planejamento.planos)?;

    // 5. Exame: Bloqueante recusa; os outros achados vão para o laudo.
    let exame = inspecionar(&cena_1024, &RegrasDeInspecao::padrao());
    laudo.exame = exame
        .achados
        .iter()
        .map(|a| AchadoLaudo {
            codigo: format!("{:?}", a.codigo),
            gravidade: format!("{:?}", a.gravidade),
            quantidade: a.quantidade,
        })
        .collect();
    if let Some(bloqueante) = exame
        .achados
        .iter()
        .find(|a| a.gravidade == Gravidade::Bloqueante)
    {
        return Err(format!(
            "exame do inspecao: achado bloqueante {:?} ({} ocorrências)",
            bloqueante.codigo, bloqueante.quantidade
        ));
    }

    // 6. GLB; se passar do teto, texturas a 512 px (a partir da cena original); se ainda passar, recusa.
    let mut cena_final = cena_1024;
    let mut trocadas_finais = trocadas;
    let mut glb = importador::escrita_glb::escrever_glb(&cena_final)
        .map_err(|e| format!("GLB não gravado: {e:?}"))?;
    if glb.len() as u64 > opcoes.bytes_glb_maximos {
        let (cena_512, trocadas_512) =
            texturas::reduzir_no(&cena, opcoes.lado_textura_glb_px, &planejamento.planos)?;
        glb = importador::escrita_glb::escrever_glb(&cena_512)
            .map_err(|e| format!("GLB não gravado: {e:?}"))?;
        if glb.len() as u64 > opcoes.bytes_glb_maximos {
            return Err(format!(
                "o GLB tem {} bytes, acima do teto de {} bytes, mesmo com as texturas em {} px",
                glb.len(),
                opcoes.bytes_glb_maximos,
                opcoes.lado_textura_glb_px
            ));
        }
        cena_final = cena_512;
        trocadas_finais = trocadas_512;
    }

    // 7. O que o desenho do programa lê: cada textura final tem de passar no decodificador dele.
    for plano in &planejamento.planos {
        let bytes = cena_final.texturas[plano.indice]
            .bytes
            .as_deref()
            .unwrap_or(&[]);
        texturas::conferir_desenho(bytes).map_err(|e| {
            format!(
                "textura \"{}\" não passa no desenho do programa: {e}",
                plano.nome
            )
        })?;
    }
    laudo.texturas = trocadas_finais
        .iter()
        .map(|t| TexturaLaudo {
            nome: t.nome.clone(),
            modos_de_alfa: t.modos.iter().map(|m| (*m).to_owned()).collect(),
            alfa_achatado: t.reduzida.transparente,
            formato_antes: t.reduzida.formato_antes.to_owned(),
            formato_depois: if t.reduzida.mudou {
                "JPEG".to_owned()
            } else {
                t.reduzida.formato_antes.to_owned()
            },
            antes: laudo::Dimensoes {
                largura: t.reduzida.antes.0,
                altura: t.reduzida.antes.1,
                bytes: texturas_bytes(original, t.indice),
            },
            depois: laudo::Dimensoes {
                largura: t.reduzida.depois.0,
                altura: t.reduzida.depois.1,
                bytes: texturas_bytes(&cena_final, t.indice),
            },
        })
        .collect();

    // 8. Miniatura, pelo renderizador (a mesma cena final que vai para o GLB).
    let miniatura = if opcoes.miniatura {
        let (dispositivo, fila) =
            gpu.ok_or_else(|| "miniatura: sem adaptador de GPU".to_owned())?;
        let imagem = vista3d::miniatura::renderizar_miniatura(dispositivo, fila, &cena_final)
            .map_err(|e| format!("miniatura: {e}"))?;
        vista3d::miniatura::codificar_jpeg(&imagem, 90).map_err(|e| format!("miniatura: {e}"))?
    } else {
        Vec::new()
    };

    // 9. Frase do manifesto (sem cortar: se passar do limite, recusa).
    let textura = frase_da_textura(&trocadas_finais);
    let frase = laudo::frase_alterado(origem, Some((antes, laudo.triangulos.depois)), textura);
    if frase.chars().count() > laudo::LIMITE_DA_FRASE_ALTERADO {
        return Err(format!(
            "a frase do campo alterado passa de {} caracteres",
            laudo::LIMITE_DA_FRASE_ALTERADO
        ));
    }
    laudo.alterado = frase;
    Ok((glb, miniatura))
}

/// Como a frase descreve a textura: sem textura, ou o mapa de cor com o lado (se reduziu), a recodificação e o
/// alfa achatado.
fn frase_da_textura(trocadas: &[texturas::Trocada]) -> TexturaFrase {
    if trocadas.is_empty() {
        return TexturaFrase::SemTextura;
    }
    let reduziu = trocadas
        .iter()
        .filter(|t| t.reduzida.depois != t.reduzida.antes)
        .map(|t| t.reduzida.depois.0.max(t.reduzida.depois.1))
        .max();
    TexturaFrase::Mapa {
        lado: reduziu,
        recodificada: trocadas
            .iter()
            .any(|t| t.reduzida.mudou && t.reduzida.formato_antes != "JPEG"),
        alfa_achatado: trocadas.iter().any(|t| t.reduzida.transparente),
    }
}

/// Bytes da imagem da textura `indice` (0 se não houver).
fn texturas_bytes(cena: &Cena, indice: usize) -> u64 {
    cena.texturas
        .get(indice)
        .and_then(|t| t.bytes.as_deref())
        .map_or(0, |b| b.len() as u64)
}
