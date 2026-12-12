//! As imagens das texturas (a [`Textura::bytes`]): leitura dos arquivos externos pelo
//! [`Recursos`] e a conferência comum a todos os formatos.
//!
//! Os leitores preenchem a imagem de cada textura de duas formas: embutida (o glTF por
//! `bufferView` ou `data:`, o FBX com o conteúdo do arquivo) ou externa, por nome
//! ([`carregar_arquivos`]: `map_Kd` do OBJ, `init_from` do Collada, o nome do 3DS, o caminho
//! do glTF). Depois [`validar`] roda dentro de [`crate::cena::montar`]: ele confere, para
//! todas as fontes, o tamanho de cada imagem, se é PNG ou JPEG e o total de bytes de imagens
//! da cena. O que não passa vira sem bytes e um aviso; nunca é erro.
//!
//! Só PNG e JPEG: é o que o desenho sabe decodificar (ver `vista3d`). As demais imagens
//! (BMP, TGA, WebP...) viram aviso.

use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use crate::cena::{
    CodigoDeOcorrencia, MAX_BYTES_DE_IMAGENS, MAX_BYTES_POR_IMAGEM, Ocorrencia, Textura,
};
use crate::recursos::{ErroRecurso, Recursos};

const ASSINATURA_PNG: &[u8] = b"\x89PNG\r\n\x1a\n";
const ASSINATURA_JPEG: &[u8] = &[0xFF, 0xD8, 0xFF];

/// Se os bytes começam com a assinatura de PNG ou de JPEG (a decodificação confere o resto).
pub(crate) fn e_png_ou_jpeg(bytes: &[u8]) -> bool {
    bytes.starts_with(ASSINATURA_PNG) || bytes.starts_with(ASSINATURA_JPEG)
}

/// O que ainda pode ser lido de imagens externas numa leitura: o orçamento de bytes do arquivo
/// (`tamanho_max_bytes` menos o que já foi lido) e o total de imagens da cena.
pub(crate) struct Cota<'a> {
    orcamento: &'a mut usize,
    lido: usize,
}

impl<'a> Cota<'a> {
    /// Uma cota sobre o `orcamento` que o leitor ainda tem (cada leitura o desconta).
    pub(crate) fn nova(orcamento: &'a mut usize) -> Self {
        Cota { orcamento, lido: 0 }
    }

    /// Lê a imagem externa `arquivo` de `recursos`. Falha (não achada, fora da pasta, grande
    /// demais, erro do sistema) vira um aviso e `None`; nunca é erro.
    pub(crate) fn ler(
        &mut self,
        recursos: &dyn Recursos,
        arquivo: &str,
        avisos: &mut Vec<String>,
        ocorrencias: &mut Vec<Ocorrencia>,
    ) -> Option<Arc<[u8]>> {
        let teto = MAX_BYTES_POR_IMAGEM
            .min(*self.orcamento)
            .min(MAX_BYTES_DE_IMAGENS.saturating_sub(self.lido));
        match ler_arquivo(arquivo, recursos, teto) {
            Ok(bytes) => {
                *self.orcamento = self.orcamento.saturating_sub(bytes.len());
                self.lido += bytes.len();
                Some(Arc::from(bytes))
            }
            Err(erro) => {
                avisos.push(aviso_de_arquivo(arquivo, &erro));
                let codigo = match erro {
                    ErroRecurso::GrandeDemais { .. } => CodigoDeOcorrencia::TexturaAcimaDoLimite,
                    _ => CodigoDeOcorrencia::TexturaNaoAchada,
                };
                ocorrencias.push(Ocorrencia {
                    codigo,
                    no: None,
                    quantidade: 1,
                    dados: None,
                });
                None
            }
        }
    }
}

/// Lê, do `recursos`, a imagem de cada textura que tem `arquivo` e ainda não tem bytes. Um
/// arquivo citado por várias texturas é lido uma vez, e o `Arc` é compartilhado.
///
/// O nome é tentado como está e, se não achar, sem as pastas (o mesmo critério do `.mtl`).
/// `orcamento` é o que ainda pode ser lido de arquivos externos: cada arquivo lido o desconta.
pub(crate) fn carregar_arquivos(
    texturas: &mut [Textura],
    recursos: &dyn Recursos,
    orcamento: &mut usize,
    avisos: &mut Vec<String>,
    ocorrencias: &mut Vec<Ocorrencia>,
) {
    let mut cota = Cota::nova(orcamento);
    let mut lidas: HashMap<String, Option<Arc<[u8]>>> = HashMap::new();
    for textura in texturas.iter_mut() {
        if textura.bytes.is_some() {
            continue;
        }
        let Some(arquivo) = textura.arquivo.clone() else {
            continue;
        };
        if let Some(ja_lida) = lidas.get(&arquivo) {
            textura.bytes = ja_lida.clone();
            continue;
        }
        let bytes = cota.ler(recursos, &arquivo, avisos, ocorrencias);
        lidas.insert(arquivo, bytes.clone());
        textura.bytes = bytes;
    }
}

/// Lê `nome` (e, se falhar, o nome sem as pastas). Devolve o erro do nome como foi escrito.
fn ler_arquivo(nome: &str, recursos: &dyn Recursos, maximo: usize) -> Result<Vec<u8>, ErroRecurso> {
    let sem_pastas = nome.rsplit(['/', '\\']).next().unwrap_or(nome);
    let mut primeiro_erro = None;
    let candidatos = std::iter::once(nome)
        .chain((!sem_pastas.is_empty() && sem_pastas != nome).then_some(sem_pastas));
    for candidato in candidatos {
        match recursos.ler(candidato, maximo) {
            Ok(bytes) => return Ok(bytes),
            Err(erro) => {
                primeiro_erro.get_or_insert(erro);
            }
        }
    }
    Err(primeiro_erro.unwrap_or(ErroRecurso::NaoEncontrado))
}

pub(crate) fn aviso_de_arquivo(arquivo: &str, erro: &ErroRecurso) -> String {
    let motivo = match erro {
        ErroRecurso::NaoEncontrado => "não foi encontrada".to_string(),
        ErroRecurso::ForaDaPasta => "fica fora da pasta do modelo".to_string(),
        ErroRecurso::GrandeDemais { .. } => "é grande demais para ser carregada".to_string(),
        ErroRecurso::Es(mensagem) => format!("não pôde ser lida ({mensagem})"),
    };
    format!("A imagem da textura \"{arquivo}\" {motivo}; o material fica só com a cor.")
}

/// Confere as imagens de todas as texturas da cena, de qualquer fonte: tira os bytes das que
/// são grandes demais (uma a uma, ou pelo total de [`MAX_BYTES_DE_IMAGENS`], contando cada
/// imagem compartilhada uma vez) e das que não são PNG nem JPEG. Cada uma tirada vira um aviso.
pub(crate) fn validar(
    texturas: &mut [Textura],
    avisos: &mut Vec<String>,
    ocorrencias: &mut Vec<Ocorrencia>,
) {
    validar_com(
        texturas,
        avisos,
        ocorrencias,
        MAX_BYTES_POR_IMAGEM,
        MAX_BYTES_DE_IMAGENS,
    );
}

/// [`validar`] com os limites dados (os testes usam limites pequenos).
fn validar_com(
    texturas: &mut [Textura],
    avisos: &mut Vec<String>,
    ocorrencias: &mut Vec<Ocorrencia>,
    limite_por_imagem: usize,
    limite_total: usize,
) {
    let mut contadas: HashSet<usize> = HashSet::new();
    let mut total = 0usize;
    for textura in texturas.iter_mut() {
        let Some(bytes) = textura.bytes.as_ref() else {
            continue;
        };
        let endereco = Arc::as_ptr(bytes) as *const u8 as usize;
        let tamanho = bytes.len();
        let motivo = if tamanho > limite_por_imagem {
            Some((
                CodigoDeOcorrencia::TexturaAcimaDoLimite,
                format!("é maior que {limite_por_imagem} bytes"),
            ))
        } else if !e_png_ou_jpeg(bytes) {
            Some((
                CodigoDeOcorrencia::TexturaNaoDecodifica,
                "não é PNG nem JPEG".to_string(),
            ))
        } else if !contadas.contains(&endereco) && total + tamanho > limite_total {
            Some((
                CodigoDeOcorrencia::TexturaAcimaDoLimite,
                format!("passa do total de {limite_total} bytes de imagens do modelo"),
            ))
        } else {
            None
        };
        match motivo {
            Some((codigo, motivo)) => {
                let nome = textura
                    .arquivo
                    .as_deref()
                    .or(textura.nome.as_deref())
                    .unwrap_or("sem nome");
                avisos.push(format!(
                    "A imagem da textura \"{nome}\" não foi carregada ({motivo}); o material fica só com a cor."
                ));
                ocorrencias.push(Ocorrencia {
                    codigo,
                    no: None,
                    quantidade: 1,
                    dados: None,
                });
                textura.bytes = None;
            }
            None => {
                if contadas.insert(endereco) {
                    total += tamanho;
                }
            }
        }
    }
}

#[cfg(test)]
mod testes {
    use super::*;
    use crate::recursos::RecursosEmMemoria;

    const PNG_MINIMO: &[u8] = b"\x89PNG\r\n\x1a\nresto";

    fn textura(arquivo: Option<&str>, bytes: Option<Arc<[u8]>>) -> Textura {
        Textura {
            nome: None,
            arquivo: arquivo.map(str::to_string),
            bytes,
        }
    }

    #[test]
    fn assinatura_de_png_e_jpeg() {
        assert!(e_png_ou_jpeg(PNG_MINIMO));
        assert!(e_png_ou_jpeg(&[0xFF, 0xD8, 0xFF, 0xE0]));
        assert!(!e_png_ou_jpeg(b"BM\x00\x00"));
        assert!(!e_png_ou_jpeg(b""));
    }

    #[test]
    fn le_arquivo_pelo_nome_e_sem_as_pastas_e_dedup() {
        let fonte = RecursosEmMemoria::novo().com("texturas/a.png", PNG_MINIMO);
        let mut texturas = vec![
            textura(Some("texturas\\a.png"), None),
            textura(Some("texturas\\a.png"), None),
            textura(Some("a.png"), None),
            textura(Some("sumiu.png"), None),
        ];
        let mut orcamento = 1 << 20;
        let mut avisos = Vec::new();
        carregar_arquivos(
            &mut texturas,
            &fonte,
            &mut orcamento,
            &mut avisos,
            &mut Vec::new(),
        );
        assert!(texturas[0].bytes.is_some());
        assert!(Arc::ptr_eq(
            texturas[0].bytes.as_ref().unwrap(),
            texturas[1].bytes.as_ref().unwrap()
        ));
        assert!(texturas[2].bytes.is_none(), "a.png na raiz não existe");
        assert!(texturas[3].bytes.is_none());
        assert_eq!(avisos.len(), 2);
        assert!(avisos[1].contains("sumiu.png") && avisos[1].contains("não foi encontrada"));
        assert_eq!(orcamento, (1 << 20) - PNG_MINIMO.len());
    }

    #[test]
    fn arquivo_acima_do_orcamento_vira_aviso() {
        let fonte = RecursosEmMemoria::novo().com("a.png", PNG_MINIMO);
        let mut texturas = vec![textura(Some("a.png"), None)];
        let mut orcamento = 4;
        let mut avisos = Vec::new();
        carregar_arquivos(
            &mut texturas,
            &fonte,
            &mut orcamento,
            &mut avisos,
            &mut Vec::new(),
        );
        assert!(texturas[0].bytes.is_none());
        assert_eq!(avisos.len(), 1);
        assert!(avisos[0].contains("grande demais"));
    }

    #[test]
    fn validar_tira_formato_errado_e_conta_imagem_compartilhada_uma_vez() {
        let png: Arc<[u8]> = Arc::from(PNG_MINIMO);
        let bmp: Arc<[u8]> = Arc::from(&b"BM\x00\x00\x00"[..]);
        let mut texturas = vec![
            textura(Some("a.png"), Some(Arc::clone(&png))),
            textura(Some("b.png"), Some(Arc::clone(&png))),
            textura(Some("c.bmp"), Some(bmp)),
            textura(None, None),
        ];
        let mut avisos = Vec::new();
        validar(&mut texturas, &mut avisos, &mut Vec::new());
        assert!(texturas[0].bytes.is_some() && texturas[1].bytes.is_some());
        assert!(texturas[2].bytes.is_none());
        assert!(texturas[3].bytes.is_none());
        assert_eq!(avisos.len(), 1);
        assert!(avisos[0].contains("c.bmp") && avisos[0].contains("não é PNG nem JPEG"));
    }

    #[test]
    fn validar_respeita_o_total_da_cena_e_o_limite_de_cada_imagem() {
        let com_tamanho = |n: usize| -> Arc<[u8]> {
            let mut v = PNG_MINIMO.to_vec();
            v.resize(n, 0);
            Arc::from(v)
        };
        // Limite de 8 000 por imagem e 10 000 no total: a de 6 000 cabe; a de 5 000 passaria do
        // total e sai; a de 2 000 ainda cabe (8 000); a de 9 000 passa do limite por imagem.
        let mut texturas = vec![
            textura(Some("a.png"), Some(com_tamanho(6_000))),
            textura(Some("b.png"), Some(com_tamanho(5_000))),
            textura(Some("c.png"), Some(com_tamanho(2_000))),
            textura(Some("d.png"), Some(com_tamanho(9_000))),
        ];
        let mut avisos = Vec::new();
        validar_com(&mut texturas, &mut avisos, &mut Vec::new(), 8_000, 10_000);
        assert!(texturas[0].bytes.is_some());
        assert!(texturas[1].bytes.is_none());
        assert!(texturas[2].bytes.is_some());
        assert!(texturas[3].bytes.is_none());
        assert_eq!(avisos.len(), 2);
        assert!(avisos[0].contains("b.png") && avisos[0].contains("total"));
        assert!(avisos[1].contains("d.png") && avisos[1].contains("maior"));
    }

    #[test]
    fn imagem_compartilhada_conta_uma_vez_no_total() {
        let png: Arc<[u8]> = {
            let mut v = PNG_MINIMO.to_vec();
            v.resize(6_000, 0);
            Arc::from(v)
        };
        let mut texturas = vec![
            textura(Some("a.png"), Some(Arc::clone(&png))),
            textura(Some("b.png"), Some(Arc::clone(&png))),
        ];
        let mut avisos = Vec::new();
        validar_com(&mut texturas, &mut avisos, &mut Vec::new(), 8_000, 10_000);
        assert!(texturas[0].bytes.is_some() && texturas[1].bytes.is_some());
        assert!(avisos.is_empty());
    }
}
