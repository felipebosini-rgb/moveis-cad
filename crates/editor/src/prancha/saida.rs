//! Exportar o PDF e imprimir pelo PDF (etapa 6C), sem tela e sem disco.
//!
//! # Exportar
//!
//! [`gerar_pdfs`] monta as pranchas pedidas (com o cache de vistas da sessão), acha a tabela de
//! penas de cada uma ([`resolver_tabela`](cad2d::penas::resolver_tabela): tabela ausente = aviso
//! e a padrão), gera um PDF com uma página por prancha ou um PDF por prancha e devolve os
//! **bytes** e **todos os avisos** (da montagem, das penas e do PDF), para a tela mostrar **antes
//! de gravar**. Quem grava (o pacote `app`) escolhe o destino com o diálogo do sistema.
//!
//! - **A data de hoje** entra no carimbo na hora de gerar, como parâmetro (`hoje`, `AAAA-MM-DD`):
//!   o modelo e o PDF não têm relógio, e o PDF segue **determinístico** (os mesmos bytes) para a
//!   mesma entrada. O carimbo que tem data de emissão própria usa a dele.
//! - Os metadados do PDF levam o nome do projeto (título), o responsável (autor) e o nome da
//!   prancha (assunto), **sem data**.
//!
//! # Exportar DXF (etapa 6D)
//!
//! [`gerar_dxfs`] usa o mesmo pedido ([`PedidoDeExportacao`]: quais, como, hoje) e devolve os
//! **bytes** do DXF (cada prancha é um layout; as vistas vão para o espaço do modelo, lado a lado;
//! ver [`cad2d::saida::dxf`]) e todos os avisos, para a tela mostrar antes de gravar.
//! [`ComoSai::UmPdf`] quer dizer "um arquivo só" e [`ComoSai::UmPorPrancha`] "um por prancha".
//! O DXF não usa tabela de penas (as penas são do PDF).
//!
//! # Imprimir (pelo PDF)
//!
//! Decisão do Felipe: imprimir é **gerar o PDF numa pasta temporária e abri-lo no leitor de PDF
//! do sistema**, já no tamanho da folha (o PDF leva `PrintScaling /None`). [`preparar_impressao`]
//! devolve os bytes, o nome do arquivo temporário (único por impressão, ver
//! [`nome_do_temporario`]) e o aviso que a tela mostra: "Imprima em tamanho real (100%), sem
//! ajustar à página". [`comando_de_abrir`] monta o programa e os argumentos que abrem o arquivo
//! (Windows, macOS, Linux), **sem executá-los**: o `app` os roda com `std::process::Command`.
//! [`e_temporario_do_programa`] reconhece os arquivos que o programa deixou na pasta temporária,
//! para a limpeza dos antigos.

use std::ffi::OsString;
use std::path::Path;

use cad2d::caderno::TipoDeCaderno;
use cad2d::penas::{OrigemDaTabela, TabelaDePenas, resolver_tabela};
use cad2d::prancha::{CacheDeVistas, OpcoesDaPrancha, VersaoDoModelo, montar_prancha};
use cad2d::saida::dxf::{ErroDoDxf, OpcoesDoDxf, gerar_dxf_das_pranchas};
use cad2d::saida::pdf::{
    ImagemDaPagina, MetadadosDoPdf, OpcoesDoPdf, PaginaDoPdf, gerar_pdf_com_imagens,
    gerar_pdfs_separados_com_imagens,
};
use modelo::{Id, Prancha, Projeto, data_valida};

/// O aviso que a tela mostra ao imprimir.
pub const AVISO_DE_TAMANHO_REAL: &str =
    "Imprima em tamanho real (100%), sem ajustar à página: a escala das vistas só vale assim.";

/// Quais pranchas exportar.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Quais {
    /// Todas, em ordem de número.
    Todas,
    /// As marcadas (em ordem de número; as que não existem mais são ignoradas).
    Marcadas(Vec<Id<Prancha>>),
}

/// Como sai: um PDF só (uma página por prancha) ou um PDF por prancha.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ComoSai {
    UmPdf,
    UmPorPrancha,
}

/// O pedido de exportação.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PedidoDeExportacao {
    pub quais: Quais,
    pub como: ComoSai,
    /// A data de hoje, `AAAA-MM-DD` (entra no carimbo sem data de emissão).
    pub hoje: String,
}

/// De onde veio um aviso.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OrigemDoAviso {
    /// A montagem da prancha (vista apagada, carimbo que não cabe...).
    Montagem,
    /// A tabela de penas (não existe, inválida).
    Penas,
    /// A geração do PDF (texto fora da codificação, coordenada ruim...).
    Pdf,
    /// A geração do DXF (vista indisponível, janela que passa da folha, nome de layout...).
    Dxf,
    /// O caderno: quadro velho de uma folha exportada, ou pendência do caderno que cita a folha.
    Caderno,
}

/// Um aviso da saída, com a prancha a que se refere.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AvisoDaSaida {
    pub prancha: Option<Id<Prancha>>,
    pub origem: OrigemDoAviso,
    pub mensagem: String,
}

/// Um PDF pronto para gravar.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ArquivoGerado {
    /// O nome sugerido (`Obra - pranchas.pdf`, `01 - Planta e elevação.pdf`), sem pasta e sem
    /// caractere que o sistema recuse.
    pub nome_sugerido: String,
    pub bytes: Vec<u8>,
    /// As pranchas que estão nele, na ordem das páginas.
    pub pranchas: Vec<Id<Prancha>>,
}

/// O que [`gerar_pdfs`] devolve: os arquivos e todos os avisos.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SaidaDePdfs {
    pub arquivos: Vec<ArquivoGerado>,
    pub avisos: Vec<AvisoDaSaida>,
}

/// O que [`gerar_dxfs`] devolve: os arquivos (`ArquivoGerado`, com a extensão `.dxf`) e os avisos.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SaidaDeDxfs {
    pub arquivos: Vec<ArquivoGerado>,
    pub avisos: Vec<AvisoDaSaida>,
}

/// O que [`preparar_impressao`] devolve.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Impressao {
    pub bytes: Vec<u8>,
    /// O nome do PDF temporário (sem pasta), único por impressão.
    pub nome_do_temporario: String,
    /// "Imprima em tamanho real…" mais o formato da folha.
    pub aviso: String,
    pub avisos: Vec<AvisoDaSaida>,
}

/// Troca o que o sistema de arquivos recusa (ou que atrapalha: separadores, `:`, controle, os
/// reservados do Windows) por `-`, apara pontas e limita o tamanho. Nunca devolve vazio.
pub fn nome_de_arquivo_seguro(nome: &str) -> String {
    let mut s: String = nome
        .chars()
        .map(|c| {
            if c.is_control() || "<>:\"/\\|?*".contains(c) {
                '-'
            } else {
                c
            }
        })
        .collect();
    s = s.trim().trim_matches('.').trim().chars().take(80).collect();
    let reservado = {
        let n = s.split('.').next().unwrap_or("").to_uppercase();
        matches!(n.as_str(), "CON" | "PRN" | "AUX" | "NUL")
            || (n.len() == 4
                && (n.starts_with("COM") || n.starts_with("LPT"))
                && n.ends_with(|c: char| c.is_ascii_digit()))
    };
    if s.is_empty() || reservado {
        s = format!("prancha-{s}");
        s = s.trim_end_matches('-').to_owned();
    }
    s
}

fn confere_hoje(hoje: &str) -> Result<(), String> {
    if data_valida(hoje) {
        Ok(())
    } else {
        Err(format!(
            "A data de hoje («{hoje}») não é válida (AAAA-MM-DD)."
        ))
    }
}

struct Montada {
    id: Id<Prancha>,
    nome: String,
    numero: u32,
    exibicao: cad2d::prancha::ExibicaoDaPrancha,
    tabela: TabelaDePenas,
}

/// Os avisos do caderno da saída: uma linha por quadro velho de folha exportada, e as pendências do caderno
/// das folhas exportadas (ou, se nenhuma cita folha exportada, a frase que diz que estão em outras folhas).
/// Recebe o projeto original, sem o selo da cópia de exportação. Vêm antes dos demais avisos.
fn avisos_do_caderno(
    projeto: &Projeto,
    ids: &[Id<Prancha>],
    sai_com_selo: bool,
) -> Vec<AvisoDaSaida> {
    let mut avisos: Vec<AvisoDaSaida> = Vec::new();
    let mut empurrar = |prancha: Option<Id<Prancha>>, mensagem: String| {
        if !avisos.iter().any(|a| a.mensagem == mensagem) {
            avisos.push(AvisoDaSaida {
                prancha,
                origem: OrigemDoAviso::Caderno,
                mensagem,
            });
        }
    };
    for q in cad2d::caderno::quadros_velhos_de(projeto, ids) {
        empurrar(Some(q.prancha), q.mensagem());
    }
    let exportadas: Vec<(Id<Prancha>, &str)> = ids
        .iter()
        .filter_map(|id| projeto.obter(*id).map(|p| (*id, p.nome.as_str())))
        .collect();
    for tipo in [TipoDeCaderno::Arquitetura, TipoDeCaderno::Marcenaria] {
        let presente = exportadas.iter().any(|(id, _)| {
            projeto
                .obter(*id)
                .and_then(|p| cad2d::caderno::caderno_da_prancha(&p.carimbo))
                == Some(tipo)
        });
        if !presente {
            continue;
        }
        let pendencias = cad2d::caderno::pendencias_do_caderno(projeto, tipo);
        if pendencias.is_empty() {
            continue;
        }
        let total = pendencias.len();
        let mut citadas = 0usize;
        for pendencia in &pendencias {
            let alvo = exportadas
                .iter()
                .find(|(_, nome)| pendencia.prancha.split(", ").any(|n| n == *nome));
            let Some((id, nome)) = alvo else { continue };
            citadas += 1;
            if citadas <= LIMITE_DE_PENDENCIAS_NO_CADERNO {
                empurrar(
                    Some(*id),
                    format!("Prancha «{nome}»: {}", pendencia.descricao),
                );
            }
        }
        let quem = match tipo {
            TipoDeCaderno::Arquitetura => "da arquitetura",
            TipoDeCaderno::Marcenaria => "dos móveis",
        };
        if citadas == 0 {
            let texto = if total == 1 {
                "1 pendência".to_owned()
            } else {
                format!("{total} pendências")
            };
            // No PDF e na impressão a folha sai com o selo CONFERIR; no DXF não há selo, então a frase não diz isso.
            let frase = if sai_com_selo {
                format!(
                    "O caderno {quem} tem {texto} em outras folhas; por isso estas saem com CONFERIR."
                )
            } else {
                format!("O caderno {quem} tem {texto} em outras folhas.")
            };
            empurrar(None, frase);
        } else if citadas > LIMITE_DE_PENDENCIAS_NO_CADERNO {
            let resto = citadas - LIMITE_DE_PENDENCIAS_NO_CADERNO;
            let texto = if resto == 1 {
                "1 pendência".to_owned()
            } else {
                format!("{resto} pendências")
            };
            empurrar(None, format!("E mais {texto} do caderno {quem}."));
        }
    }
    avisos
}

/// Quantas pendências do caderno cada caderno lista na saída antes de resumir o resto.
const LIMITE_DE_PENDENCIAS_NO_CADERNO: usize = 20;

fn montar_todas(
    projeto: &Projeto,
    ids: &[Id<Prancha>],
    versao: VersaoDoModelo,
    cache: &mut CacheDeVistas,
    empresa: &[TabelaDePenas],
    hoje: &str,
    avisos: &mut Vec<AvisoDaSaida>,
) -> Result<Vec<Montada>, String> {
    avisos.extend(avisos_do_caderno(projeto, ids, true));
    let opcoes = OpcoesDaPrancha {
        hoje: hoje.to_owned(),
        area_visivel: None,
        moldura_e_carimbo: true,
        // A borda das janelas é só da tela: não sai no PDF nem na impressão.
        bordas_das_janelas: false,
        ..OpcoesDaPrancha::default()
    };
    // R7: as pranchas do caderno saem com o selo da exportação (CONFERIR enquanto houver pendência),
    // como em `exportar_pdf_caderno`. A cópia é só desta exportação; o carimbo gravado não muda.
    let copia = cad2d::caderno::projeto_com_selo_da_exportacao(projeto, ids);
    let projeto: &Projeto = copia.as_ref().unwrap_or(projeto);
    let mut montadas = Vec::new();
    for &id in ids {
        let Some(p) = projeto.obter(id) else { continue };
        let exibicao = montar_prancha(projeto, id, versao, cache, &opcoes)
            .map_err(|e| format!("Prancha «{}»: {e}", p.nome))?;
        for a in &exibicao.avisos {
            avisos.push(AvisoDaSaida {
                prancha: Some(id),
                origem: OrigemDoAviso::Montagem,
                mensagem: format!("Prancha «{}»: {}", p.nome, a.mensagem),
            });
        }
        let resolvida = resolver_tabela(p.tabela_de_penas.as_deref(), empresa);
        if let Some(a) = &resolvida.aviso {
            avisos.push(AvisoDaSaida {
                prancha: Some(id),
                origem: OrigemDoAviso::Penas,
                mensagem: format!("Prancha «{}»: {a}", p.nome),
            });
        }
        debug_assert!(
            resolvida.aviso.is_none() || resolvida.origem == OrigemDaTabela::PadraoPorFalta
        );
        montadas.push(Montada {
            id,
            nome: p.nome.clone(),
            numero: p.numero,
            exibicao,
            tabela: resolvida.tabela,
        });
    }
    Ok(montadas)
}

fn opcoes_do_pdf(projeto: &Projeto, assunto: Option<String>) -> OpcoesDoPdf {
    let meta = projeto.meta();
    OpcoesDoPdf {
        comprimir: true,
        metadados: MetadadosDoPdf {
            titulo: Some(meta.nome.clone()),
            autor: meta.responsavel.clone(),
            assunto,
            data: None,
        },
    }
}

/// Gera o(s) PDF(s) do pedido. `versao` é a [`VersaoDoModelo`] da sessão e `cache` o cache de
/// vistas dela. Ver o módulo.
///
/// # Erros
///
/// Sem pranchas para exportar; data de hoje inválida; folha de tamanho inválido (o PDF recusa).
/// O logotipo de Dados do escritório para o carimbo (R8 da revisão do PR 144): o arquivo e o nome do
/// escritório da configuração. O logotipo só sai nas pranchas gravadas com esse escritório; nas outras a
/// célula fica vazia, com aviso.
#[derive(Clone, Copy, Debug)]
pub struct LogotipoDoEscritorio<'a> {
    pub caminho: &'a Path,
    pub escritorio: &'a str,
}

/// As imagens do logotipo (Dados do escritório) de cada prancha montada, na mesma ordem. Sem logotipo,
/// nenhuma. Logotipo que não abre, ou que é de outro escritório, vira aviso e a célula fica vazia.
fn imagens_do_logotipo_das_pranchas(
    projeto: &Projeto,
    montadas: &[Montada],
    logotipo: Option<LogotipoDoEscritorio<'_>>,
    avisos: &mut Vec<AvisoDaSaida>,
) -> Vec<Vec<ImagemDaPagina>> {
    let Some(l) = logotipo else {
        return Vec::new();
    };
    if l.escritorio.trim().is_empty() {
        // S7 (2ª revisão): o logotipo só ocupa a célula do carimbo de arquitetura; o aviso sai só se alguma
        // prancha montada usa esse carimbo.
        let usa_arquitetura = montadas
            .iter()
            .filter_map(|m| projeto.obter(m.id))
            .any(cad2d::caderno::usa_carimbo_de_arquitetura);
        if usa_arquitetura {
            avisos.push(AvisoDaSaida {
                prancha: None,
                origem: OrigemDoAviso::Pdf,
                mensagem:
                    "Logotipo não desenhado: Dados do escritório está sem o nome do escritório."
                        .to_owned(),
            });
        }
        return Vec::new();
    }
    match cad2d::caderno::carregar_logotipo(l.caminho) {
        Ok(logo) => {
            let pranchas: Vec<Id<Prancha>> = montadas.iter().map(|m| m.id).collect();
            let de_outro = pranchas
                .iter()
                .filter_map(|id| projeto.obter(*id))
                .filter(|p| {
                    cad2d::caderno::caixa_do_logotipo_no_papel(p, logo.largura_px, logo.altura_px)
                        .is_some()
                        && !cad2d::caderno::logotipo_e_do_escritorio(p, l.escritorio)
                })
                .count();
            if de_outro > 0 {
                avisos.push(AvisoDaSaida {
                    prancha: None,
                    origem: OrigemDoAviso::Pdf,
                    mensagem: format!(
                        "Logotipo não desenhado em {de_outro} prancha(s): elas foram geradas com outro \
                         escritório que o da configuração («{}»). A célula do carimbo ficou vazia.",
                        l.escritorio
                    ),
                });
            }
            cad2d::caderno::imagens_do_logotipo(projeto, &pranchas, &logo, l.escritorio)
        }
        Err(erro) => {
            avisos.push(AvisoDaSaida {
                prancha: None,
                origem: OrigemDoAviso::Pdf,
                mensagem: format!(
                    "Logotipo não desenhado: {erro}. A célula do carimbo ficou vazia."
                ),
            });
            Vec::new()
        }
    }
}

pub fn gerar_pdfs(
    projeto: &Projeto,
    versao: VersaoDoModelo,
    cache: &mut CacheDeVistas,
    empresa: &[TabelaDePenas],
    pedido: &PedidoDeExportacao,
    logotipo: Option<LogotipoDoEscritorio<'_>>,
) -> Result<SaidaDePdfs, String> {
    confere_hoje(&pedido.hoje)?;
    let em_ordem = projeto.vista().pranchas_em_ordem();
    let ids: Vec<Id<Prancha>> = match &pedido.quais {
        Quais::Todas => em_ordem.iter().map(|(id, _)| *id).collect(),
        Quais::Marcadas(m) => em_ordem
            .iter()
            .map(|(id, _)| *id)
            .filter(|id| m.contains(id))
            .collect(),
    };
    if ids.is_empty() {
        return Err("Não há prancha para exportar: marque ao menos uma.".to_owned());
    }
    let mut avisos = Vec::new();
    let montadas = montar_todas(
        projeto,
        &ids,
        versao,
        cache,
        empresa,
        &pedido.hoje,
        &mut avisos,
    )?;
    let paginas: Vec<PaginaDoPdf<'_>> = montadas
        .iter()
        .map(|m| PaginaDoPdf {
            prancha: &m.exibicao,
            tabela: &m.tabela,
        })
        .collect();
    // PR 9b, item B: o logotipo do escritório vai à célula do carimbo de arquitetura. Logotipo que não
    // abre não para a exportação: a célula fica vazia e o aviso diz por quê.
    let imagens_do_logo =
        imagens_do_logotipo_das_pranchas(projeto, &montadas, logotipo, &mut avisos);
    let mut arquivos = Vec::new();
    let mut do_pdf = |pagina: Option<usize>, ids_da_saida: &[usize], mensagem: String| {
        avisos.push(AvisoDaSaida {
            prancha: pagina
                .or(ids_da_saida.first().copied())
                .and_then(|i| montadas.get(i))
                .map(|m| m.id),
            origem: OrigemDoAviso::Pdf,
            mensagem,
        });
    };
    match pedido.como {
        ComoSai::UmPdf => {
            let saida =
                gerar_pdf_com_imagens(&paginas, &imagens_do_logo, &opcoes_do_pdf(projeto, None))
                    .map_err(|e| e.to_string())?;
            let todas: Vec<usize> = (0..montadas.len()).collect();
            for a in saida.avisos {
                do_pdf(a.pagina, &todas, a.mensagem);
            }
            arquivos.push(ArquivoGerado {
                nome_sugerido: format!(
                    "{} - pranchas.pdf",
                    nome_de_arquivo_seguro(&projeto.meta().nome)
                ),
                bytes: saida.bytes,
                pranchas: montadas.iter().map(|m| m.id).collect(),
            });
        }
        ComoSai::UmPorPrancha => {
            let saidas = gerar_pdfs_separados_com_imagens(
                &paginas,
                &imagens_do_logo,
                &opcoes_do_pdf(projeto, None),
            )
            .map_err(|e| e.to_string())?;
            for (i, saida) in saidas.into_iter().enumerate() {
                for a in saida.avisos {
                    do_pdf(a.pagina, &[i], a.mensagem);
                }
                let m = &montadas[i];
                arquivos.push(ArquivoGerado {
                    nome_sugerido: format!(
                        "{:02} - {}.pdf",
                        m.numero,
                        nome_de_arquivo_seguro(&m.nome)
                    ),
                    bytes: saida.bytes,
                    pranchas: vec![m.id],
                });
            }
        }
    }
    numerar_nomes_repetidos(&mut arquivos, ".pdf");
    Ok(SaidaDePdfs { arquivos, avisos })
}

/// Nomes repetidos (duas pranchas de mesmo número e nome não existem, mas o nome seguro pode
/// colidir): numera `(2)`, `(3)`...
fn numerar_nomes_repetidos(arquivos: &mut [ArquivoGerado], extensao: &str) {
    let mut vistos: Vec<String> = Vec::new();
    for a in arquivos {
        let base = a.nome_sugerido.clone();
        let mut k = 2;
        while vistos
            .iter()
            .any(|v| v.eq_ignore_ascii_case(&a.nome_sugerido))
        {
            a.nome_sugerido = format!("{} ({k}){extensao}", base.trim_end_matches(extensao));
            k += 1;
        }
        vistos.push(a.nome_sugerido.clone());
    }
}

/// As pranchas do pedido, em ordem de número.
fn pranchas_do_pedido(projeto: &Projeto, quais: &Quais) -> Vec<Id<Prancha>> {
    let em_ordem = projeto.vista().pranchas_em_ordem();
    match quais {
        Quais::Todas => em_ordem.iter().map(|(id, _)| *id).collect(),
        Quais::Marcadas(m) => em_ordem
            .iter()
            .map(|(id, _)| *id)
            .filter(|id| m.contains(id))
            .collect(),
    }
}

/// Gera o(s) DXF(s) do pedido (ver o módulo). Cada arquivo tem uma prancha por layout.
///
/// # Erros
///
/// Sem pranchas para exportar; data de hoje inválida; a gravação do DXF recusa (número que não é
/// finito).
pub fn gerar_dxfs(projeto: &Projeto, pedido: &PedidoDeExportacao) -> Result<SaidaDeDxfs, String> {
    confere_hoje(&pedido.hoje)?;
    let ids = pranchas_do_pedido(projeto, &pedido.quais);
    if ids.is_empty() {
        return Err("Não há prancha para exportar: marque ao menos uma.".to_owned());
    }
    let opcoes = OpcoesDoDxf {
        hoje: pedido.hoje.clone(),
        ..OpcoesDoDxf::default()
    };
    let mut avisos: Vec<AvisoDaSaida> = avisos_do_caderno(projeto, &ids, false);
    let mut arquivos: Vec<ArquivoGerado> = Vec::new();
    let gerar = |grupo: &[Id<Prancha>],
                 nome: String,
                 avisos: &mut Vec<AvisoDaSaida>,
                 arquivos: &mut Vec<ArquivoGerado>|
     -> Result<(), ErroDoDxf> {
        let saida = gerar_dxf_das_pranchas(projeto, grupo, &opcoes)?;
        for a in saida.avisos {
            avisos.push(AvisoDaSaida {
                prancha: a.prancha,
                origem: OrigemDoAviso::Dxf,
                mensagem: a.mensagem,
            });
        }
        arquivos.push(ArquivoGerado {
            nome_sugerido: nome,
            bytes: saida.bytes,
            pranchas: saida.layouts.iter().map(|l| l.prancha).collect(),
        });
        Ok(())
    };
    match pedido.como {
        ComoSai::UmPdf => gerar(
            &ids,
            format!(
                "{} - pranchas.dxf",
                nome_de_arquivo_seguro(&projeto.meta().nome)
            ),
            &mut avisos,
            &mut arquivos,
        )
        .map_err(|e| e.to_string())?,
        ComoSai::UmPorPrancha => {
            // Uma prancha que não sai (desenho fora de milímetros, número que o DXF recusa) vira
            // aviso e as outras saem, como no modo de um arquivo só. Só se nenhuma saiu há recusa.
            let mut recusas: Vec<String> = Vec::new();
            for &id in &ids {
                let Some(p) = projeto.obter(id) else { continue };
                let nome = format!("{:02} - {}.dxf", p.numero, nome_de_arquivo_seguro(&p.nome));
                if let Err(e) = gerar(&[id], nome, &mut avisos, &mut arquivos) {
                    let motivo = match e {
                        ErroDoDxf::SemPranchas => {
                            "o desenho dela não está em milímetros.".to_owned()
                        }
                        outro => outro.to_string(),
                    };
                    let mensagem = format!("A prancha «{}» não foi exportada: {motivo}", p.nome);
                    recusas.push(mensagem.clone());
                    avisos.push(AvisoDaSaida {
                        prancha: Some(id),
                        origem: OrigemDoAviso::Dxf,
                        mensagem,
                    });
                }
            }
            if arquivos.is_empty() {
                return Err(recusas
                    .into_iter()
                    .next()
                    .unwrap_or_else(|| "Não há prancha para exportar em DXF.".to_owned()));
            }
        }
    }
    numerar_nomes_repetidos(&mut arquivos, ".dxf");
    Ok(SaidaDeDxfs { arquivos, avisos })
}

/// Prepara a impressão da prancha `prancha`: o PDF (no tamanho da folha), o nome do temporário e o
/// aviso de tamanho real. `(pid, sequencia)`: `sequencia` é um número que muda a cada impressão do programa (um
/// contador); junto do `pid` do processo, o nome do temporário é único.
#[allow(clippy::too_many_arguments)]
pub fn preparar_impressao(
    projeto: &Projeto,
    versao: VersaoDoModelo,
    cache: &mut CacheDeVistas,
    empresa: &[TabelaDePenas],
    prancha: Id<Prancha>,
    hoje: &str,
    (pid, sequencia): (u32, u64),
    logotipo: Option<LogotipoDoEscritorio<'_>>,
) -> Result<Impressao, String> {
    confere_hoje(hoje)?;
    let p = projeto
        .obter(prancha)
        .ok_or_else(|| "A prancha não existe mais.".to_owned())?;
    let mut avisos = Vec::new();
    let montadas = montar_todas(
        projeto,
        &[prancha],
        versao,
        cache,
        empresa,
        hoje,
        &mut avisos,
    )?;
    let paginas: Vec<PaginaDoPdf<'_>> = montadas
        .iter()
        .map(|m| PaginaDoPdf {
            prancha: &m.exibicao,
            tabela: &m.tabela,
        })
        .collect();
    let imagens_do_logo =
        imagens_do_logotipo_das_pranchas(projeto, &montadas, logotipo, &mut avisos);
    let saida = gerar_pdf_com_imagens(
        &paginas,
        &imagens_do_logo,
        &opcoes_do_pdf(projeto, Some(p.nome.clone())),
    )
    .map_err(|e| e.to_string())?;
    for a in saida.avisos {
        avisos.push(AvisoDaSaida {
            prancha: Some(prancha),
            origem: OrigemDoAviso::Pdf,
            mensagem: a.mensagem,
        });
    }
    let (l, a) = p.formato.dimensoes();
    Ok(Impressao {
        bytes: saida.bytes,
        nome_do_temporario: nome_do_temporario(&p.nome, pid, sequencia),
        aviso: format!(
            "{AVISO_DE_TAMANHO_REAL} Folha {} ({l} x {a} mm).",
            p.formato.rotulo()
        ),
        avisos,
    })
}

// ---------------------------------------------------------------------------------------
// O temporário e o "abrir"
// ---------------------------------------------------------------------------------------

/// O começo do nome de todo PDF temporário do programa.
pub const PREFIXO_DO_TEMPORARIO: &str = "axiordos-impressao-";

/// O nome do PDF temporário de uma impressão: `axiordos-impressao-<pid>-<sequência>-<nome>.pdf`.
/// Único por impressão (o `pid` separa dois programas abertos, a sequência separa duas impressões
/// do mesmo).
pub fn nome_do_temporario(nome_da_prancha: &str, pid: u32, sequencia: u64) -> String {
    let nome: String = nome_de_arquivo_seguro(nome_da_prancha)
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() { c } else { '_' })
        .take(40)
        .collect();
    format!("{PREFIXO_DO_TEMPORARIO}{pid}-{sequencia}-{nome}.pdf")
}

/// O arquivo é um temporário que o programa deixou (pelo nome)? Só estes se apagam na limpeza.
pub fn e_temporario_do_programa(nome_do_arquivo: &str) -> bool {
    nome_do_arquivo.starts_with(PREFIXO_DO_TEMPORARIO) && nome_do_arquivo.ends_with(".pdf")
}

/// O sistema em que se abre o arquivo.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SistemaDeAbrir {
    Windows,
    MacOs,
    Linux,
}

impl SistemaDeAbrir {
    /// O sistema para o qual o programa foi compilado.
    pub const fn atual() -> Self {
        if cfg!(windows) {
            SistemaDeAbrir::Windows
        } else if cfg!(target_os = "macos") {
            SistemaDeAbrir::MacOs
        } else {
            SistemaDeAbrir::Linux
        }
    }
}

/// O programa e os argumentos que abrem um arquivo no aplicativo padrão do sistema.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ComandoDeAbrir {
    pub programa: String,
    pub argumentos: Vec<OsString>,
}

/// Monta o comando que abre `caminho` no leitor de PDF padrão do sistema, **sem executar**.
///
/// - Windows: `explorer.exe <caminho>` (sem passar pelo `cmd`, que interpreta `&`, `^`, `%`).
/// - macOS: `open <caminho>`. Linux: `xdg-open <caminho>`.
///
/// O caminho tem de ser **absoluto** (um caminho que começa com `-` viraria opção do programa) e
/// sem caractere de controle.
pub fn comando_de_abrir(sistema: SistemaDeAbrir, caminho: &Path) -> Result<ComandoDeAbrir, String> {
    if !caminho.is_absolute() {
        return Err(format!(
            "O caminho «{}» não é absoluto: o PDF não foi aberto.",
            caminho.display()
        ));
    }
    if caminho.to_string_lossy().chars().any(char::is_control) {
        return Err("O caminho do PDF tem caractere de controle: não foi aberto.".to_owned());
    }
    let programa = match sistema {
        SistemaDeAbrir::Windows => "explorer.exe",
        SistemaDeAbrir::MacOs => "open",
        SistemaDeAbrir::Linux => "xdg-open",
    };
    Ok(ComandoDeAbrir {
        programa: programa.to_owned(),
        argumentos: vec![caminho.as_os_str().to_owned()],
    })
}

#[cfg(test)]
mod testes {
    use super::*;
    use std::path::PathBuf;

    /// R7 (revisão do PR 130): o PDF do editor recalcula o selo CONFERIR das pranchas do caderno,
    /// como `exportar_pdf_caderno`. Prancha gerada sem pendência; depois aparece uma pendência (cobertura
    /// sem caimento): a exportação tem de sair com CONFERIR, sem o carimbo gravado.
    #[test]
    fn r7_pdf_do_editor_recalcula_o_selo_conferir_do_caderno() {
        use cad2d::caderno::{OpcoesDoCaderno, aplicar, gerar};
        use cad2d::exibicao::FormaPrimitiva;
        use cad2d::prancha::{IdentidadeDoProjeto, VersaoDoModelo};
        use modelo::{Agua, Cobertura, Fase, Nivel, PontoPlanta};
        let mut projeto = Projeto::novo("R7");
        projeto
            .transacao("nível", |tx| {
                tx.inserir(Nivel {
                    nome: "Térreo".into(),
                    elevacao: 0.0,
                    pe_direito: 2800.0,
                    ordem: 0,
                    etiquetas: Vec::new(),
                });
                Ok(())
            })
            .expect("nível");
        let plano = gerar(&projeto, &OpcoesDoCaderno::default());
        let res = aplicar(&mut projeto, &plano).expect("aplicar caderno");
        let nivel = projeto.niveis().iter().next().map(|(id, _)| id).unwrap();
        projeto
            .transacao("cobertura sem caimento", |tx| {
                tx.inserir(Cobertura {
                    nivel,
                    contorno: vec![
                        PontoPlanta::novo(0.0, 0.0),
                        PontoPlanta::novo(4000.0, 0.0),
                        PontoPlanta::novo(4000.0, 3000.0),
                        PontoPlanta::novo(0.0, 3000.0),
                    ],
                    aguas: vec![Agua {
                        aresta_baixa: (0, 1),
                        caimento: None,
                    }],
                    beiral: 0.0,
                    platibanda: None,
                    material: None,
                    acabamento: String::new(),
                    fase: Fase::Existente,
                    etiquetas: Vec::new(),
                });
                Ok(())
            })
            .expect("cobertura");
        let versao = VersaoDoModelo {
            projeto: IdentidadeDoProjeto::de_numero(1),
            numero: 1,
        };
        let mut cache = CacheDeVistas::novo();
        let mut avisos = Vec::new();
        let montadas = montar_todas(
            &projeto,
            &res.pranchas_criadas,
            versao,
            &mut cache,
            &[],
            "2026-12-14",
            &mut avisos,
        )
        .expect("montar pranchas");
        let conferir = montadas.iter().any(|m| {
            m.exibicao.exibicao.primitivas.iter().any(
                |p| matches!(&p.forma, FormaPrimitiva::Texto(t) if t.texto.contains("CONFERIR")),
            )
        });
        assert!(
            conferir,
            "a exportação do editor não mostra CONFERIR com a pendência aberta"
        );
    }

    #[test]
    fn nomes_de_arquivo_seguros() {
        assert_eq!(
            nome_de_arquivo_seguro("Planta e elevação"),
            "Planta e elevação"
        );
        assert_eq!(
            nome_de_arquivo_seguro("a/b\\c:d*e?f\"g<h>i|j"),
            "a-b-c-d-e-f-g-h-i-j"
        );
        let h = nome_de_arquivo_seguro("..\\..\\x");
        assert!(
            !h.contains('\\') && !h.contains('/') && !h.starts_with('.'),
            "{h}"
        );
        for ruim in ["", "   ", "...", "CON", "nul.txt", "COM1", "lpt9"] {
            let n = nome_de_arquivo_seguro(ruim);
            assert!(!n.is_empty(), "{ruim:?}");
            assert!(n.starts_with("prancha"), "{ruim:?} -> {n:?}");
        }
        assert!(nome_de_arquivo_seguro(&"x".repeat(500)).chars().count() <= 80);
        assert!(
            !nome_de_arquivo_seguro("a\u{0}b\nc")
                .chars()
                .any(char::is_control)
        );
    }

    #[test]
    fn temporario_unico_e_reconhecivel() {
        let a = nome_do_temporario("Planta e elevação", 10, 1);
        let b = nome_do_temporario("Planta e elevação", 10, 2);
        let c = nome_do_temporario("Planta e elevação", 11, 1);
        assert!(a != b && a != c && b != c);
        assert!(a.is_ascii(), "{a}");
        assert!(e_temporario_do_programa(&a));
        assert!(!e_temporario_do_programa("obra.pdf"));
        assert!(!e_temporario_do_programa("axiordos-impressao-1.txt"));
        // Nome hostil da prancha não escapa da pasta.
        let h = nome_do_temporario("../../etc/passwd\0", 1, 1);
        assert!(
            !h.contains('/') && !h.contains('\\') && !h.contains('\0'),
            "{h}"
        );
    }

    #[test]
    fn comando_de_abrir_por_sistema() {
        let c = PathBuf::from(if cfg!(windows) {
            "C:\\Temp\\a b.pdf"
        } else {
            "/tmp/a b.pdf"
        });
        for (sis, prog) in [
            (SistemaDeAbrir::Windows, "explorer.exe"),
            (SistemaDeAbrir::MacOs, "open"),
            (SistemaDeAbrir::Linux, "xdg-open"),
        ] {
            let cmd = comando_de_abrir(sis, &c).unwrap();
            assert_eq!(cmd.programa, prog);
            assert_eq!(
                cmd.argumentos,
                vec![c.as_os_str().to_owned()],
                "um argumento só, com espaço"
            );
        }
    }

    #[test]
    fn o_pdf_e_a_impressao_saem_sem_a_borda_das_janelas_e_com_o_nome_da_vista() {
        use crate::planta::Mundo;
        use cad2d::exibicao::FormaPrimitiva;
        use modelo::{EscopoDaVista, FormatoDaPrancha, Historico, TipoDaVista};
        let mut projeto = Projeto::novo("T");
        let mut historico = Historico::default();
        let (prancha, janela) = {
            let mut m = Mundo::novo(&mut projeto, &mut historico);
            let prancha =
                super::super::operacoes::criar_prancha(&mut m, "P", FormatoDaPrancha::A3_PAISAGEM)
                    .unwrap();
            let vista = super::super::operacoes::criar_vista(
                &mut m,
                "Planta térrea",
                50,
                TipoDaVista::Planta {
                    escopo: EscopoDaVista::Nivel { nivel: None },
                },
            )
            .unwrap();
            let janela =
                super::super::operacoes::criar_janela(&mut m, prancha, vista, None, None).unwrap();
            (prancha, janela)
        };
        let versao = VersaoDoModelo::nova(cad2d::prancha::IdentidadeDoProjeto::nova(), 1);
        let mut cache = CacheDeVistas::novo();
        let mut avisos = Vec::new();
        let montadas = montar_todas(
            &projeto,
            &[prancha],
            versao,
            &mut cache,
            &[],
            "2026-12-07",
            &mut avisos,
        )
        .unwrap();
        let x = &montadas[0].exibicao.exibicao;
        let bordas = |x: &cad2d::exibicao::Exibicao| {
            x.primitivas
                .iter()
                .filter(|p| p.origem == Some(janela))
                .count()
        };
        assert_eq!(bordas(x), 0, "o PDF não leva a borda da janela");
        // O mesmo projeto montado para a tela tem a borda (4 lados).
        let tela =
            montar_prancha(&projeto, prancha, versao, &mut cache, &Default::default()).unwrap();
        assert_eq!(bordas(&tela.exibicao), 4);
        // E o nome e a escala da vista saem embaixo da janela, no PDF também.
        let textos: Vec<&str> = x
            .primitivas
            .iter()
            .filter_map(|p| match &p.forma {
                FormaPrimitiva::Texto(t) => Some(t.texto.as_str()),
                _ => None,
            })
            .collect();
        assert!(textos.contains(&"Planta térrea") && textos.contains(&"ESC. 1:50"));
    }

    #[test]
    fn comando_de_abrir_recusa_caminho_relativo_ou_com_controle() {
        assert!(comando_de_abrir(SistemaDeAbrir::Linux, Path::new("-rf")).is_err());
        assert!(comando_de_abrir(SistemaDeAbrir::Linux, Path::new("a.pdf")).is_err());
        if !cfg!(windows) {
            assert!(comando_de_abrir(SistemaDeAbrir::Linux, Path::new("/tmp/a\nb.pdf")).is_err());
        }
    }
}

#[cfg(test)]
mod testes_logotipo {
    use super::*;
    use cad2d::caderno::{DadosDoCarimboDoCaderno, OpcoesDoCaderno, aplicar, gerar_com_dados};
    use cad2d::prancha::IdentidadeDoProjeto;
    use modelo::{Nivel, Projeto};

    /// O nome do escritório da casa de teste, no caderno e na configuração (R8: têm de bater).
    const ESCRITORIO: &str = "Atelier Exemplo";

    /// Um projeto com o caderno gerado (as pranchas do carimbo de arquitetura), com o escritório
    /// `ESCRITORIO`.
    fn projeto_com_caderno_do(escritorio: &str) -> Projeto {
        let mut projeto = Projeto::novo("Logotipo");
        projeto
            .transacao("nível", |tx| {
                tx.inserir(Nivel {
                    nome: "Térreo".into(),
                    elevacao: 0.0,
                    pe_direito: 2800.0,
                    ordem: 0,
                    etiquetas: Vec::new(),
                });
                Ok(())
            })
            .expect("nível");
        let dados = DadosDoCarimboDoCaderno {
            escritorio: escritorio.into(),
            arquiteto: "Ana".into(),
            registro: "CAU A1".into(),
            telefone: String::new(),
            email: String::new(),
            site: String::new(),
            carimbo_da_empresa: None,
        };
        let plano = gerar_com_dados(&projeto, &OpcoesDoCaderno::default(), &dados);
        aplicar(&mut projeto, &plano).expect("aplicar caderno");
        projeto
    }

    fn projeto_com_caderno() -> Projeto {
        projeto_com_caderno_do(ESCRITORIO)
    }

    /// Um PNG de 4 x 2 px (cor azul-escura), gravado numa pasta temporária. O editor não tem o crate
    /// `image` (quem decodifica é o `cad2d`): o arquivo vem escrito aqui.
    fn png_de_teste() -> std::path::PathBuf {
        const PNG: [u8; 73] = [
            0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a, 0x00, 0x00, 0x00, 0x0d, 0x49, 0x48,
            0x44, 0x52, 0x00, 0x00, 0x00, 0x04, 0x00, 0x00, 0x00, 0x02, 0x08, 0x02, 0x00, 0x00,
            0x00, 0xf0, 0xca, 0xea, 0x34, 0x00, 0x00, 0x00, 0x10, 0x49, 0x44, 0x41, 0x54, 0x78,
            0x9c, 0x63, 0x90, 0xb3, 0x89, 0x82, 0x23, 0x06, 0x64, 0x0e, 0x00, 0x47, 0x5a, 0x05,
            0xa1, 0x63, 0x07, 0xa2, 0x97, 0x00, 0x00, 0x00, 0x00, 0x49, 0x45, 0x4e, 0x44, 0xae,
            0x42, 0x60, 0x82,
        ];
        let pasta =
            std::env::temp_dir().join(format!("axiordos-logotipo-saida-{}", std::process::id()));
        std::fs::create_dir_all(&pasta).unwrap();
        let caminho = pasta.join("logo.png");
        std::fs::write(&caminho, PNG).unwrap();
        caminho
    }

    fn pedido() -> PedidoDeExportacao {
        PedidoDeExportacao {
            quais: Quais::Todas,
            como: ComoSai::UmPdf,
            hoje: "2026-12-16".into(),
        }
    }

    fn exportar(projeto: &Projeto, logotipo: Option<LogotipoDoEscritorio<'_>>) -> SaidaDePdfs {
        let mut cache = CacheDeVistas::novo();
        let versao = VersaoDoModelo {
            projeto: IdentidadeDoProjeto::de_numero(1),
            numero: 1,
        };
        gerar_pdfs(projeto, versao, &mut cache, &[], &pedido(), logotipo)
            .expect("o PDF do caderno sai")
    }

    #[test]
    fn logotipo_sai_no_pdf_do_caderno_como_imagem_e_sem_ele_nao() {
        let projeto = projeto_com_caderno();
        let logo = png_de_teste();
        let com = exportar(
            &projeto,
            Some(LogotipoDoEscritorio {
                caminho: &logo,
                escritorio: ESCRITORIO,
            }),
        );
        let sem = exportar(&projeto, None);
        let com_bytes = &com.arquivos[0].bytes;
        assert!(
            com_bytes
                .windows(b"/Subtype /Image".len())
                .any(|w| w == b"/Subtype /Image"),
            "o PDF com logotipo traz o XObject de imagem"
        );
        assert!(
            !sem.arquivos[0]
                .bytes
                .windows(b"/Image".len())
                .any(|w| w == b"/Image"),
            "sem logotipo, o PDF não tem imagem"
        );
        assert_ne!(com_bytes, &sem.arquivos[0].bytes);
    }

    /// R8: o logotipo de um escritório não sai numa prancha gerada com outro escritório: o PDF sai igual
    /// ao sem logotipo, e o aviso diz por quê.
    #[test]
    fn logotipo_de_outro_escritorio_nao_sai_e_avisa() {
        let projeto = projeto_com_caderno_do("Outro Escritório");
        let logo = png_de_teste();
        let de_outro = exportar(
            &projeto,
            Some(LogotipoDoEscritorio {
                caminho: &logo,
                escritorio: ESCRITORIO,
            }),
        );
        let sem = exportar(&projeto, None);
        assert_eq!(
            de_outro.arquivos[0].bytes, sem.arquivos[0].bytes,
            "o PDF sai igual ao sem logotipo"
        );
        assert!(
            de_outro
                .avisos
                .iter()
                .any(|a| a.mensagem.starts_with("Logotipo não desenhado em")),
            "o aviso diz que o logotipo é de outro escritório"
        );
    }

    #[test]
    fn logotipo_que_nao_abre_deixa_a_celula_vazia_com_aviso() {
        let projeto = projeto_com_caderno();
        let inexistente = std::env::temp_dir().join("axiordos-logotipo-que-nao-existe-saida.png");
        let com_erro = exportar(
            &projeto,
            Some(LogotipoDoEscritorio {
                caminho: &inexistente,
                escritorio: ESCRITORIO,
            }),
        );
        let sem = exportar(&projeto, None);
        assert_eq!(
            com_erro.arquivos[0].bytes, sem.arquivos[0].bytes,
            "o PDF sai igual ao sem logotipo"
        );
        assert!(
            com_erro
                .avisos
                .iter()
                .any(|a| a.mensagem.starts_with("Logotipo não desenhado")),
            "o aviso diz que o logotipo não foi desenhado"
        );
        assert!(
            sem.avisos
                .iter()
                .all(|a| !a.mensagem.starts_with("Logotipo"))
        );
    }
}
