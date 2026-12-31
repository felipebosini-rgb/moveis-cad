//! Texturas da foto final: cada textura da cena vira até três PNG na pasta da exportação.
//!
//! - **cor** (`cor_{chave}.png`, sRGB, RGB sem alfa): a foto, ou o padrão gerado.
//! - **rugosidade** (`rug_{chave}.png`, formato do glTF): R = 255, G = rugosidade, B = 255.
//!   Com mapa de rugosidade na foto, G é o canal R do mapa; no padrão gerado, G sai do alfa de
//!   `gerar` vezes a rugosidade do material.
//! - **relevo** (`rel_{chave}.png`, convenção OpenGL do glTF: vermelho para a direita, verde para
//!   o topo). Na foto, os bytes do mapa como estão. No padrão gerado, G é `256 - g` do gerador
//!   (que mede V para baixo).
//!
//! Uma textura de cada vez: o padrão gerado é feito uma vez e solto antes da próxima.

use std::collections::{BTreeMap, HashSet};
use std::path::{Path, PathBuf};

use modelo::PadraoMaterial;
use vista3d::CenaVista;
use vista3d::exportacao::png::{FormatoPng, codificar_png};
use vista3d::realista::texturas::imagem::{Codificacao, decodificar, decodificar_com};
use vista3d::realista::texturas::{FonteTextura, ImagemDoCatalogo, TexturaCena, fnv1a64, gerar};

use crate::projeto::ErroDaFoto;

/// Lado das texturas geradas, em texels (o máximo da tabela de texturas do Realista).
pub(crate) const LADO_DAS_GERADAS: u32 = 2048;

/// Os arquivos de uma textura da cena, já gravados. `None` = o arquivo não existe (a foto não
/// abriu, ou o mapa não abriu).
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct ArquivosDaTextura {
    pub cor: Option<String>,
    pub relevo: Option<String>,
    /// Rugosidade de uma foto com mapa de rugosidade.
    pub rugosidade_da_foto: Option<String>,
    /// Rugosidade de um padrão gerado, por rugosidade do material (bits de `f32`).
    pub rugosidade_gerada: Vec<(u32, String)>,
}

impl ArquivosDaTextura {
    /// O arquivo de rugosidade que vale para um material com `rugosidade`.
    pub(crate) fn rugosidade_para(&self, rugosidade: f32) -> Option<String> {
        self.rugosidade_da_foto.clone().or_else(|| {
            let bits = rugosidade.to_bits();
            self.rugosidade_gerada
                .iter()
                .find(|(b, _)| *b == bits)
                .map(|(_, nome)| nome.clone())
        })
    }
}

/// Grava os arquivos na pasta, sem regravar o que já foi gravado nesta exportação.
pub(crate) struct Escritor {
    pasta: PathBuf,
    nomes: HashSet<String>,
    pub(crate) avisos: Vec<String>,
    /// Quantos PNG foram gravados.
    pub(crate) arquivos: usize,
}

impl Escritor {
    pub(crate) fn new(pasta: &Path) -> Self {
        Self {
            pasta: pasta.to_path_buf(),
            nomes: HashSet::new(),
            avisos: Vec::new(),
            arquivos: 0,
        }
    }

    pub(crate) fn tem(&self, nome: &str) -> bool {
        self.nomes.contains(nome)
    }

    pub(crate) fn gravar(&mut self, nome: &str, bytes: &[u8]) -> Result<(), ErroDaFoto> {
        std::fs::write(self.pasta.join(nome), bytes).map_err(ErroDaFoto::Disco)?;
        self.nomes.insert(nome.to_string());
        self.arquivos += 1;
        Ok(())
    }
}

/// Por índice de textura (só as usadas por alguma aparência), as rugosidades que as aparências
/// pedem, na ordem em que aparecem.
pub(crate) fn usos_das_texturas(cena: &CenaVista) -> BTreeMap<usize, Vec<f32>> {
    let mut usos: BTreeMap<usize, Vec<f32>> = BTreeMap::new();
    for a in &cena.aparencias {
        let Some(i) = a.textura_cor.map(|i| i as usize) else {
            continue;
        };
        if i >= cena.texturas.len() {
            continue;
        }
        let lista = usos.entry(i).or_default();
        if !lista.iter().any(|r| r.to_bits() == a.rugosidade.to_bits()) {
            lista.push(a.rugosidade);
        }
    }
    usos
}

/// Grava os PNG de todas as texturas usadas e devolve, por índice de textura, os nomes dos
/// arquivos. Uma textura que não abre fica sem arquivo (com aviso).
pub(crate) fn gravar_texturas(
    cena: &CenaVista,
    lado: u32,
    esc: &mut Escritor,
) -> Result<BTreeMap<usize, ArquivosDaTextura>, ErroDaFoto> {
    let mut mapa = BTreeMap::new();
    for (i, rugosidades) in usos_das_texturas(cena) {
        let t = &cena.texturas[i];
        let arquivos = match &t.fonte {
            FonteTextura::Gerada(padrao) => {
                gravar_gerada(padrao, t.fonte.chave(), &rugosidades, lado, esc)?
            }
            FonteTextura::Imagem(_) => gravar_foto(t, esc)?,
        };
        mapa.insert(i, arquivos);
    }
    Ok(mapa)
}

/// O padrão gerado: uma chamada a `gerar` para a cor, o relevo e todas as rugosidades pedidas.
fn gravar_gerada(
    padrao: &PadraoMaterial,
    chave: u64,
    rugosidades: &[f32],
    lado: u32,
    esc: &mut Escritor,
) -> Result<ArquivosDaTextura, ErroDaFoto> {
    let nome_cor = nome_cor(chave);
    let nome_relevo = nome_relevo(chave);
    let nomes_rugosidade: Vec<(u32, String)> = rugosidades
        .iter()
        .map(|r| (r.to_bits(), nome_rugosidade_gerada(chave, *r)))
        .collect();
    let falta_base = !esc.tem(&nome_cor) || !esc.tem(&nome_relevo);
    let falta_rugosidade = nomes_rugosidade.iter().any(|(_, n)| !esc.tem(n));
    if falta_base || falta_rugosidade {
        let mapas = gerar(padrao, lado);
        let lado = mapas.lado;
        if !esc.tem(&nome_cor) {
            let png = png(lado, lado, &mapas.cor, FormatoPng::Rgb8Srgb, |p| {
                [p[0], p[1], p[2]]
            })?;
            esc.gravar(&nome_cor, &png)?;
        }
        if !esc.tem(&nome_relevo) {
            let png = png(lado, lado, &mapas.normal, FormatoPng::Rgb8Dados, |p| {
                [p[0], g_do_relevo(p[1]), p[2]]
            })?;
            esc.gravar(&nome_relevo, &png)?;
        }
        for (r, (_, nome)) in rugosidades.iter().zip(&nomes_rugosidade) {
            if !esc.tem(nome) {
                let r = *r;
                let png = png(lado, lado, &mapas.cor, FormatoPng::Rgb8Dados, |p| {
                    [255, g_da_rugosidade(p[3], r), 255]
                })?;
                esc.gravar(nome, &png)?;
            }
        }
    }
    Ok(ArquivosDaTextura {
        cor: Some(nome_cor),
        relevo: Some(nome_relevo),
        rugosidade_da_foto: None,
        rugosidade_gerada: nomes_rugosidade,
    })
}

/// A foto: a cor (se não abrir, a textura inteira fica de fora), e cada mapa por conta própria.
fn gravar_foto(t: &TexturaCena, esc: &mut Escritor) -> Result<ArquivosDaTextura, ErroDaFoto> {
    let FonteTextura::Imagem(imagem) = &t.fonte else {
        return Ok(ArquivosDaTextura::default());
    };
    let mut arquivos = ArquivosDaTextura::default();
    let nome_cor = nome_cor(t.fonte.chave());
    if !esc.tem(&nome_cor) {
        match decodificar(&imagem.bytes) {
            Ok(cor) => {
                let png = png(
                    cor.largura,
                    cor.altura,
                    &cor.dados,
                    FormatoPng::Rgb8Srgb,
                    rgb,
                )?;
                esc.gravar(&nome_cor, &png)?;
            }
            Err(e) => {
                esc.avisos.push(format!(
                    "foto ilegível ({e}): a textura fica de fora e o material usa a cor lisa"
                ));
                return Ok(arquivos);
            }
        }
    }
    arquivos.cor = Some(nome_cor);
    if let Some(mapa) = &t.mapas.relevo {
        let nome = nome_relevo(mapa.chave);
        arquivos.relevo =
            mapa_da_foto(esc, &nome, mapa, Codificacao::Normal, "mapa de relevo", rgb)?;
    }
    if let Some(mapa) = &t.mapas.rugosidade {
        let nome = nome_rugosidade_foto(mapa.imagem.chave);
        arquivos.rugosidade_da_foto = mapa_da_foto(
            esc,
            &nome,
            &mapa.imagem,
            Codificacao::Dados,
            "mapa de rugosidade",
            |p| [255, p[0], 255],
        )?;
    }
    Ok(arquivos)
}

/// Um mapa de foto: grava o PNG, ou avisa e devolve `None` se o mapa não abre (só ele fica de fora).
fn mapa_da_foto(
    esc: &mut Escritor,
    nome: &str,
    mapa: &ImagemDoCatalogo,
    cod: Codificacao,
    rotulo: &str,
    f: impl Fn(&[u8]) -> [u8; 3],
) -> Result<Option<String>, ErroDaFoto> {
    if esc.tem(nome) {
        return Ok(Some(nome.to_string()));
    }
    match decodificar_com(&mapa.bytes, cod) {
        Ok(m) => {
            let png = png(m.largura, m.altura, &m.dados, FormatoPng::Rgb8Dados, f)?;
            esc.gravar(nome, &png)?;
            Ok(Some(nome.to_string()))
        }
        Err(e) => {
            esc.avisos
                .push(format!("{rotulo} ilegível ({e}): só ele fica de fora"));
            Ok(None)
        }
    }
}

/// Os canais RGB de um pixel RGBA (sem o alfa).
fn rgb(p: &[u8]) -> [u8; 3] {
    [p[0], p[1], p[2]]
}

/// Codifica um PNG de `largura` × `altura` a partir de RGBA, com `f` dizendo os três bytes de cada
/// pixel.
fn png(
    largura: u32,
    altura: u32,
    rgba: &[u8],
    formato: FormatoPng,
    f: impl Fn(&[u8]) -> [u8; 3],
) -> Result<Vec<u8>, ErroDaFoto> {
    let mut dados = Vec::with_capacity(rgba.len() / 4 * 3);
    for p in rgba.as_chunks::<4>().0 {
        dados.extend_from_slice(&f(p));
    }
    codificar_png(largura, altura, &dados, formato, &[])
        .map_err(|e| ErroDaFoto::Imagem(e.to_string()))
}

/// G da rugosidade gerada: `round(255 × clamp(rugosidade × alfa / 128, 0, 1))`. O alfa 128 é o
/// neutro (a rugosidade do material); 255 satura em 1.
pub(crate) fn g_da_rugosidade(alfa: u8, rugosidade: f32) -> u8 {
    let r = (rugosidade * f32::from(alfa) / 128.0).clamp(0.0, 1.0);
    (255.0 * r).round() as u8
}

/// G do relevo gerado: o gerador mede V para baixo e o glTF mede para cima, então `256 − g`
/// (no máximo 255).
pub(crate) fn g_do_relevo(g: u8) -> u8 {
    (256 - u16::from(g)).min(255) as u8
}

fn nome_cor(chave: u64) -> String {
    format!("cor_{chave:016x}.png")
}

fn nome_relevo(chave: u64) -> String {
    format!("rel_{chave:016x}.png")
}

fn nome_rugosidade_foto(chave: u64) -> String {
    format!("rug_{chave:016x}.png")
}

/// Chave do arquivo de rugosidade gerada: a da fonte e a rugosidade do material (o mesmo padrão
/// com rugosidade diferente dá arquivo diferente).
fn nome_rugosidade_gerada(chave_da_fonte: u64, rugosidade: f32) -> String {
    let mut bytes = Vec::with_capacity(12);
    bytes.extend_from_slice(&chave_da_fonte.to_le_bytes());
    bytes.extend_from_slice(&rugosidade.to_bits().to_le_bytes());
    format!("rug_{:016x}.png", fnv1a64(&bytes))
}

#[cfg(test)]
mod testes {
    use super::*;
    use modelo::PadraoMaterial;
    use vista3d::{Aparencia, CenaVista};

    /// O mesmo padrão com rugosidades 0,3 e 0,6: um arquivo de cor, dois de rugosidade e um de
    /// relevo. Em 64 texels (em debug, 2048 demora demais; a conta de arquivos é a mesma).
    #[test]
    fn padrao_com_duas_rugosidades_um_arquivo_de_cor_e_dois_de_rugosidade() {
        let pasta =
            std::env::temp_dir().join(format!("render-cena-unit-rug-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&pasta);
        std::fs::create_dir_all(&pasta).unwrap();
        let mut cena = CenaVista::vazia();
        cena.aparencias = vec![
            Aparencia {
                textura_cor: Some(0),
                ..Aparencia::opaca("Madeira 0,3", [255, 255, 255], 0.3, 0.0)
            },
            Aparencia {
                textura_cor: Some(0),
                ..Aparencia::opaca("Madeira 0,6", [255, 255, 255], 0.6, 0.0)
            },
        ];
        cena.texturas = vec![TexturaCena::gerada(PadraoMaterial::Madeira {
            cor_clara: [220, 190, 140],
            cor_escura: [120, 80, 40],
            espacamento_mm: 300.0,
            semente: 1,
        })];
        let mut esc = Escritor::new(&pasta);
        let arquivos = gravar_texturas(&cena, 64, &mut esc).unwrap();
        let da_textura = &arquivos[&0];
        let nomes_rug: HashSet<&String> = da_textura
            .rugosidade_gerada
            .iter()
            .map(|(_, n)| n)
            .collect();
        assert_eq!(nomes_rug.len(), 2);
        assert!(da_textura.cor.is_some() && da_textura.relevo.is_some());
        assert_eq!(esc.arquivos, 4, "uma cor, um relevo e duas rugosidades");
        let _ = std::fs::remove_dir_all(&pasta);
    }

    #[test]
    fn rugosidade_gerada_segue_os_exemplos() {
        // Material com 0,55: alfa 128 dá 140; alfa 64 dá 70; alfa 255 satura em 255.
        assert_eq!(g_da_rugosidade(128, 0.55), 140);
        assert_eq!(g_da_rugosidade(64, 0.55), 70);
        assert_eq!(g_da_rugosidade(255, 0.55), 255);
    }

    #[test]
    fn relevo_gerado_inverte_g_para_cima() {
        assert_eq!(g_do_relevo(128), 128);
        assert_eq!(g_do_relevo(200), 56);
        assert_eq!(g_do_relevo(0), 255);
    }

    #[test]
    fn nomes_de_arquivo_so_tem_letras_minusculas_numeros_e_sublinhado() {
        for nome in [
            nome_cor(0xabc),
            nome_relevo(1),
            nome_rugosidade_foto(u64::MAX),
            nome_rugosidade_gerada(7, 0.3),
        ] {
            assert!(
                nome.chars()
                    .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_' || c == '.'),
                "{nome}"
            );
        }
    }

    #[test]
    fn rugosidades_diferentes_do_mesmo_padrao_dao_arquivos_diferentes() {
        assert_ne!(
            nome_rugosidade_gerada(7, 0.3),
            nome_rugosidade_gerada(7, 0.6)
        );
    }
}
