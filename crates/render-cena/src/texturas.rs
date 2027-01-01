//! Texturas da foto final: cada textura da cena vira até três PNG na pasta da exportação.
//!
//! - **cor** (`cor_{chave}.png`, sRGB, RGB sem alfa): a foto, ou o padrão gerado.
//! - **rugosidade** (`rug_{chave}.png`, formato do glTF): R = 255, G = rugosidade, B = 255.
//!   Com mapa de rugosidade na foto, G é o canal R do mapa; no padrão gerado, G sai do alfa de
//!   `gerar` vezes a rugosidade do material.
//! - **relevo** (`rel_{chave}.png`, convenção OpenGL do glTF: vermelho para a direita, verde para
//!   o topo). Na foto, os bytes do mapa como estão. No padrão gerado, G é `256 − g` do gerador
//!   (que mede V para baixo).
//!
//! Relevo e rugosidade das fotos sempre entram no arquivo, mesmo que o Realista os deixe desligados
//! por padrão (por memória da placa): a foto final não depende dessa opção.
//!
//! Só entram as aparências que algum triângulo exportado usa, e cada textura é feita uma vez: o
//! padrão gerado sai de uma chamada a `gerar`, e o resultado é solto antes da próxima textura.

use std::collections::{BTreeMap, HashSet};
use std::path::{Path, PathBuf};

use modelo::PadraoMaterial;
use vista3d::CenaVista;
use vista3d::exportacao::png::{FormatoPng, codificar_png};
use vista3d::realista::texturas::imagem::{Codificacao, decodificar, decodificar_com};
use vista3d::realista::texturas::{FonteTextura, ImagemDoCatalogo, TexturaCena, fnv1a64, gerar};

use crate::projeto::{ErroDaFoto, conferir_parada};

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

/// O que as aparências usadas pedem de uma textura: o nome da primeira que a pede (para o aviso) e
/// as rugosidades (para o padrão gerado).
pub(crate) struct Uso {
    pub(crate) nome: String,
    pub(crate) rugosidades: Vec<f32>,
}

/// Por índice de textura, só as texturas que as aparências **usadas** pedem. `usadas` são os ids
/// (a partir de 1) das aparências que algum triângulo exportado usa.
pub(crate) fn usos_das_texturas(cena: &CenaVista, usadas: &HashSet<u32>) -> BTreeMap<usize, Uso> {
    let mut usos: BTreeMap<usize, Uso> = BTreeMap::new();
    for (indice, a) in cena.aparencias.iter().enumerate() {
        if !usadas.contains(&((indice + 1) as u32)) {
            continue;
        }
        let Some(i) = a.textura_cor.map(|i| i as usize) else {
            continue;
        };
        if i >= cena.texturas.len() {
            continue;
        }
        let uso = usos.entry(i).or_insert_with(|| Uso {
            nome: a.nome.clone(),
            rugosidades: Vec::new(),
        });
        if !uso
            .rugosidades
            .iter()
            .any(|r| r.to_bits() == a.rugosidade.to_bits())
        {
            uso.rugosidades.push(a.rugosidade);
        }
    }
    usos
}

/// Grava os PNG das texturas que as aparências usadas pedem e devolve, por índice de textura, os
/// nomes dos arquivos. Uma textura que não abre fica sem arquivo (com aviso).
pub(crate) fn gravar_texturas(
    cena: &CenaVista,
    usadas: &HashSet<u32>,
    lado: u32,
    esc: &mut Escritor,
    parar: &dyn Fn() -> bool,
) -> Result<BTreeMap<usize, ArquivosDaTextura>, ErroDaFoto> {
    let mut mapa = BTreeMap::new();
    for (i, uso) in usos_das_texturas(cena, usadas) {
        conferir_parada(parar)?;
        let t = &cena.texturas[i];
        let arquivos = match &t.fonte {
            FonteTextura::Gerada(padrao) => {
                gravar_gerada(padrao, t.fonte.chave(), &uso.rugosidades, lado, esc, parar)?
            }
            FonteTextura::Imagem(_) => gravar_foto(t, &uso.nome, esc, parar)?,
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
    parar: &dyn Fn() -> bool,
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
        conferir_parada(parar)?;
        let mapas = gerar(padrao, lado);
        let lado = mapas.lado;
        if !esc.tem(&nome_cor) {
            let png = png(lado, lado, &mapas.cor, FormatoPng::Rgb8Srgb, rgb)?;
            conferir_parada(parar)?;
            esc.gravar(&nome_cor, &png)?;
        }
        if !esc.tem(&nome_relevo) {
            let png = png(lado, lado, &mapas.normal, FormatoPng::Rgb8Dados, |p| {
                [p[0], g_do_relevo(p[1]), p[2]]
            })?;
            conferir_parada(parar)?;
            esc.gravar(&nome_relevo, &png)?;
        }
        for (r, (_, nome)) in rugosidades.iter().zip(&nomes_rugosidade) {
            if !esc.tem(nome) {
                let r = *r;
                let png = png(lado, lado, &mapas.cor, FormatoPng::Rgb8Dados, |p| {
                    [255, g_da_rugosidade(p[3], r), 255]
                })?;
                conferir_parada(parar)?;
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
fn gravar_foto(
    t: &TexturaCena,
    material: &str,
    esc: &mut Escritor,
    parar: &dyn Fn() -> bool,
) -> Result<ArquivosDaTextura, ErroDaFoto> {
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
                conferir_parada(parar)?;
                esc.gravar(&nome_cor, &png)?;
            }
            Err(e) => {
                esc.avisos.push(format!(
                    "material \"{material}\": foto ilegível ({e}): a textura fica de fora e o material usa a cor lisa"
                ));
                return Ok(arquivos);
            }
        }
    }
    arquivos.cor = Some(nome_cor);
    if let Some(mapa) = &t.mapas.relevo {
        let nome = nome_relevo(mapa.chave);
        // Dados, e não Normal: o Normal renormaliza os vetores e mudaria os bytes do mapa. O
        // relevo sai como está; só uma foto maior que 2048 passa pela redução.
        arquivos.relevo = mapa_da_foto(
            esc,
            &nome,
            mapa,
            Codificacao::Dados,
            (material, "mapa de relevo"),
            rgb,
        )?;
    }
    if let Some(mapa) = &t.mapas.rugosidade {
        let nome = nome_rugosidade_foto(mapa.imagem.chave);
        arquivos.rugosidade_da_foto = mapa_da_foto(
            esc,
            &nome,
            &mapa.imagem,
            Codificacao::Dados,
            (material, "mapa de rugosidade"),
            |p| [255, p[0], 255],
        )?;
    }
    Ok(arquivos)
}

/// Um mapa de foto: grava o PNG, ou avisa e devolve `None` se o mapa não abre (só ele fica de fora).
/// `rotulo` é o material e o nome do mapa, para o aviso.
fn mapa_da_foto(
    esc: &mut Escritor,
    nome: &str,
    mapa: &ImagemDoCatalogo,
    cod: Codificacao,
    (material, rotulo): (&str, &str),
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
            esc.avisos.push(format!(
                "material \"{material}\": {rotulo} ilegível ({e}): só ele fica de fora"
            ));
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

/// G do relevo gerado: `256 − g` (no máximo 255), porque o gerador mede V para baixo e o glTF mede
/// para cima.
///
/// No Realista, o relevo dos padrões gerados aparece ao contrário: o shader usa T = −∇u e B = −∇v
/// e não compensa a normal gerada. Aqui sai o fisicamente certo: o rejunte afunda. Corrigir no
/// shader é outra decisão (mexe nos procedurais), e não se faz nesta exportação.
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
    use vista3d::{Aparencia, CenaVista};

    fn madeira() -> PadraoMaterial {
        PadraoMaterial::Madeira {
            cor_clara: [220, 190, 140],
            cor_escura: [120, 80, 40],
            espacamento_mm: 300.0,
            semente: 1,
        }
    }

    fn pasta_unitaria(nome: &str) -> PathBuf {
        let p =
            std::env::temp_dir().join(format!("render-cena-unit-{nome}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&p);
        std::fs::create_dir_all(&p).unwrap();
        p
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

    /// O mesmo padrão com rugosidades 0,3 e 0,6: um arquivo de cor, dois de rugosidade e um de
    /// relevo. Em 64 texels (em debug, 2048 demora demais; a conta de arquivos é a mesma).
    #[test]
    fn padrao_com_duas_rugosidades_um_arquivo_de_cor_e_dois_de_rugosidade() {
        let pasta = pasta_unitaria("rug");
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
        cena.texturas = vec![TexturaCena::gerada(madeira())];
        let usadas: HashSet<u32> = [1, 2].into_iter().collect();
        let mut esc = Escritor::new(&pasta);
        let arquivos = gravar_texturas(&cena, &usadas, 64, &mut esc, &|| false).unwrap();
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

    /// O padrão gerado em 64 texels: os PNG gravados, decodificados, conferem com `gerar`: a cor
    /// RGB, o G da rugosidade a partir do alfa e o G do relevo por `g_do_relevo`.
    #[test]
    fn padrao_gerado_em_64_confere_com_gerar() {
        let pasta = pasta_unitaria("confere");
        let mut cena = CenaVista::vazia();
        cena.aparencias = vec![Aparencia {
            textura_cor: Some(0),
            ..Aparencia::opaca("Madeira", [255, 255, 255], 0.55, 0.0)
        }];
        cena.texturas = vec![TexturaCena::gerada(madeira())];
        let usadas: HashSet<u32> = [1].into_iter().collect();
        let mut esc = Escritor::new(&pasta);
        let arquivos = gravar_texturas(&cena, &usadas, 64, &mut esc, &|| false).unwrap();
        let a = &arquivos[&0];
        let mapas = gerar(&madeira(), 64);

        let ler = |nome: &String, cod: Codificacao| {
            decodificar_com(&std::fs::read(pasta.join(nome)).unwrap(), cod).unwrap()
        };
        let cor = ler(a.cor.as_ref().unwrap(), Codificacao::Dados);
        let rug = ler(&a.rugosidade_para(0.55).unwrap(), Codificacao::Dados);
        let rel = ler(a.relevo.as_ref().unwrap(), Codificacao::Dados);
        for i in 0..(64 * 64) {
            let (c, m, n) = (
                &cor.dados[i * 4..i * 4 + 4],
                &mapas.cor[i * 4..i * 4 + 4],
                &mapas.normal[i * 4..i * 4 + 4],
            );
            assert_eq!(&c[0..3], &m[0..3], "cor RGB no pixel {i}");
            assert_eq!(rug.dados[i * 4], 255, "R da rugosidade no pixel {i}");
            assert_eq!(
                rug.dados[i * 4 + 1],
                g_da_rugosidade(m[3], 0.55),
                "G da rugosidade a partir do alfa no pixel {i}"
            );
            assert_eq!(rug.dados[i * 4 + 2], 255, "B da rugosidade no pixel {i}");
            assert_eq!(rel.dados[i * 4], n[0], "R do relevo no pixel {i}");
            assert_eq!(
                rel.dados[i * 4 + 1],
                g_do_relevo(n[1]),
                "G do relevo por g_do_relevo no pixel {i}"
            );
            assert_eq!(rel.dados[i * 4 + 2], n[2], "B do relevo no pixel {i}");
        }
        let _ = std::fs::remove_dir_all(&pasta);
    }
}
